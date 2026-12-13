//! Rendu des calques et moteur d'animation.
//!
//! Le même code dessine l'overlay à l'écran et l'aperçu dans les réglages :
//! ce que tu vois dans l'éditeur est exactement ce qui s'affiche en jeu.

use crate::config::*;
use base64::Engine;
use std::collections::HashMap;
use tiny_skia::{BlendMode, FilterQuality, Paint, Pixmap, PixmapPaint, Point, Rect, Transform};

// ---------------------------------------------------------------------------
// Animation
// ---------------------------------------------------------------------------

/// Modifications calculées pour un calque à un instant donné.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LayerFx {
    pub spread: f32,
    pub dx: f32,
    pub dy: f32,
    pub scale: f32,
    pub rot: f32,
    pub alpha: f32,
    pub hue: Option<f32>,
    /// Écart ajouté à chaque branche (haut, droite, bas, gauche).
    pub arm_gap: [f32; 4],
    /// Longueur ajoutée à chaque branche.
    pub arm_len: [f32; 4],
}

impl Default for LayerFx {
    fn default() -> Self {
        Self {
            spread: 0.0,
            dx: 0.0,
            dy: 0.0,
            scale: 1.0,
            rot: 0.0,
            alpha: 1.0,
            hue: None,
            arm_gap: [0.0; 4],
            arm_len: [0.0; 4],
        }
    }
}

/// État des boutons de la souris utilisé par les déclencheurs.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Input {
    pub left: bool,
    pub right: bool,
}

#[derive(Clone, Copy, Default)]
struct AnimState {
    p: f32,
    angle: f32,
}

#[derive(Default)]
pub struct Animator {
    t: f64,
    states: Vec<AnimState>,
}

impl Animator {
    pub fn reset(&mut self) {
        self.states.clear();
    }

    pub fn update(&mut self, layers: &[Layer], input: Input, dt: f32) -> Vec<LayerFx> {
        let dt = dt.clamp(0.0, 0.25);
        self.t += dt as f64;
        if self.states.len() != layers.len() {
            self.states.resize(layers.len(), AnimState::default());
        }
        let t = self.t;
        layers
            .iter()
            .zip(self.states.iter_mut())
            .map(|(l, st)| animate(l, st, input, dt, t))
            .collect()
    }
}

/// Vrai si au moins un calque visible est animé.
pub fn has_animation(layers: &[Layer]) -> bool {
    layers
        .iter()
        .any(|l| l.visible && l.anim.effect != Effect::None)
}

/// Effets figés à un instant donné (sans état), pour les aperçus et le serveur MCP.
/// `progress` : 0 = au repos, 1 = bouton maintenu jusqu'au bout de l'animation ;
/// pour les animations en boucle, 1 = sommet du cycle.
pub fn fx_at(layers: &[Layer], input: Input, progress: f32) -> Vec<LayerFx> {
    let p = progress.clamp(0.0, 1.0);
    layers
        .iter()
        .map(|l| {
            let a = &l.anim;
            let held = match a.trigger {
                Trigger::Always => true,
                Trigger::LeftHeld => input.left,
                Trigger::RightHeld => input.right,
            };
            let total = (a.duration_ms.max(1.0) + a.return_ms.max(1.0)).max(60.0);
            let up = a.duration_ms.max(1.0) / total;
            // Pour une boucle : instant du cycle où l'aller atteint `p`.
            let t = (p * up * total / 1000.0) as f64;
            let mut st = AnimState {
                p: if held { p } else { 0.0 },
                angle: a.amount * p,
            };
            animate(l, &mut st, input, 0.0, t)
        })
        .collect()
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn animate(l: &Layer, st: &mut AnimState, input: Input, dt: f32, t: f64) -> LayerFx {
    let a = &l.anim;
    let mut fx = LayerFx::default();
    if a.effect == Effect::None {
        st.p = 0.0;
        return fx;
    }
    let always = a.trigger == Trigger::Always;
    let held = match a.trigger {
        Trigger::Always => true,
        Trigger::LeftHeld => input.left,
        Trigger::RightHeld => input.right,
    };
    if always {
        st.p = 1.0;
    } else if held {
        st.p = (st.p + dt * 1000.0 / a.duration_ms.max(1.0)).min(1.0);
    } else {
        st.p = (st.p - dt * 1000.0 / a.return_ms.max(1.0)).max(0.0);
    }
    let p = smooth(st.p);

    // Oscillation aller / retour pour les effets en boucle.
    let total = (a.duration_ms.max(1.0) + a.return_ms.max(1.0)).max(60.0);
    let period = (total / 1000.0) as f64;
    let phase = (t % period) / period;
    let up = (a.duration_ms.max(1.0) / total) as f64;
    let osc = if phase < up {
        smooth((phase / up) as f32)
    } else {
        1.0 - smooth(((phase - up) / (1.0 - up)) as f32)
    };
    let k = if always { osc } else { p };

    match a.effect {
        Effect::None => {}
        Effect::Spread => {
            if a.per_arm && l.kind == LayerKind::Cross {
                for i in 0..4 {
                    fx.arm_gap[i] = a.arm_gap[i] * k;
                    fx.arm_len[i] = a.arm_length[i] * k;
                }
            } else {
                fx.spread = a.amount * k;
            }
        }
        Effect::Move => {
            fx.dx = a.move_x * k;
            fx.dy = a.move_y * k;
        }
        Effect::Pulse => fx.scale = (1.0 + a.amount / 100.0 * k).max(0.05),
        Effect::Rotate => {
            let speed = if always { 1.0 } else { p };
            st.angle = (st.angle + a.amount * dt * speed).rem_euclid(360.0);
            fx.rot = st.angle;
        }
        Effect::Blink => {
            if always || held {
                let per = (a.duration_ms.max(40.0) / 1000.0) as f64;
                if (t % per) / per >= 0.5 {
                    fx.alpha = 0.0;
                }
            }
        }
        Effect::Rainbow => {
            if always || p > 0.0 {
                let per = (a.duration_ms.max(100.0) / 1000.0) as f64;
                fx.hue = Some(((t % per) / per * 360.0) as f32);
            }
        }
        Effect::Appear => fx.alpha = if always { 1.0 } else { p },
        Effect::Disappear => fx.alpha = if always { 1.0 } else { 1.0 - p },
    }
    fx
}

// ---------------------------------------------------------------------------
// Taille du canevas
// ---------------------------------------------------------------------------

/// Rayon (en pixels) qui contient tous les calques, animations comprises.
pub fn extent(layers: &[Layer]) -> f32 {
    let mut r: f32 = 6.0;
    for l in layers.iter().filter(|l| l.visible) {
        let a = &l.anim;
        let per_arm = a.effect == Effect::Spread && a.per_arm && l.kind == LayerKind::Cross;
        let spread = if a.effect == Effect::Spread && !per_arm {
            a.amount.max(0.0)
        } else {
            0.0
        };
        // Écart + longueur supplémentaires de la branche qui s'étend le plus.
        let arm_extra = if per_arm {
            (0..4)
                .map(|i| a.arm_gap[i].max(0.0) + a.arm_length[i].max(0.0))
                .fold(0.0, f32::max)
        } else {
            0.0
        };
        let o = if l.outline {
            l.outline_thickness.max(0.0)
        } else {
            0.0
        };
        let base = match l.kind {
            LayerKind::Cross => {
                (l.gap + spread).max(0.0) + l.length.max(0.0) + l.thickness.max(0.0) + arm_extra
            }
            LayerKind::Dot => (l.size + spread).max(0.0) * 0.75,
            LayerKind::Circle => (l.radius + spread).max(0.0) + l.thickness.max(0.0),
            LayerKind::Square => (l.size + 2.0 * spread).max(0.0) * 0.75 + l.thickness.max(0.0),
            LayerKind::Image => {
                let s = (l.image_scale + spread).max(0.0) / 100.0;
                (l.image_w as f32).hypot(l.image_h as f32) * 0.5 * s
            }
        } + o;
        let scale = if a.effect == Effect::Pulse {
            1.0 + a.amount.max(0.0) / 100.0
        } else {
            1.0
        };
        let mv = if a.effect == Effect::Move {
            a.move_x.hypot(a.move_y)
        } else {
            0.0
        };
        r = r.max(base * scale + l.offset_x.hypot(l.offset_y) + mv + 2.0);
    }
    r.min(2000.0)
}

/// Taille (paire) du canevas carré nécessaire pour ces calques.
pub fn canvas_size(layers: &[Layer]) -> u32 {
    (extent(layers).ceil() as u32) * 2 + 4
}

// ---------------------------------------------------------------------------
// Images
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct ImageCache {
    map: HashMap<u64, Option<Pixmap>>,
}

impl ImageCache {
    pub fn get(&mut self, b64: &str) -> Option<&Pixmap> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        b64.hash(&mut h);
        let key = h.finish();
        if self.map.len() > 32 && !self.map.contains_key(&key) {
            self.map.clear();
        }
        self.map
            .entry(key)
            .or_insert_with(|| decode_b64_png(b64))
            .as_ref()
    }
}

pub fn decode_b64_png(b64: &str) -> Option<Pixmap> {
    if b64.is_empty() {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    Pixmap::decode_png(&bytes).ok()
}

/// Charge un PNG, le réduit à 256 px maximum et le renvoie encodé en base64.
pub fn import_png(bytes: &[u8]) -> Result<(String, u32, u32), String> {
    let img = Pixmap::decode_png(bytes).map_err(|e| format!("PNG illisible : {e}"))?;
    const MAX: u32 = 256;
    let (w, h) = (img.width(), img.height());
    let img = if w > MAX || h > MAX {
        let s = MAX as f32 / w.max(h) as f32;
        let (nw, nh) = (
            ((w as f32 * s).round() as u32).max(1),
            ((h as f32 * s).round() as u32).max(1),
        );
        let mut out = Pixmap::new(nw, nh).ok_or("image trop petite")?;
        out.draw_pixmap(
            0,
            0,
            img.as_ref(),
            &PixmapPaint {
                quality: FilterQuality::Bicubic,
                ..Default::default()
            },
            Transform::from_scale(s, s),
            None,
        );
        out
    } else {
        img
    };
    let png = img.encode_png().map_err(|e| e.to_string())?;
    Ok((
        base64::engine::general_purpose::STANDARD.encode(png),
        img.width(),
        img.height(),
    ))
}

// ---------------------------------------------------------------------------
// Rendu
// ---------------------------------------------------------------------------

/// Dessine les calques dans un canevas dimensionné automatiquement.
pub fn render(layers: &[Layer], fx: Option<&[LayerFx]>, cache: &mut ImageCache) -> Pixmap {
    render_sized(layers, fx, cache, canvas_size(layers))
}

/// Dessine les calques centrés dans un canevas carré de `n` pixels.
/// Le centre du réticule est le centre du pixel (n/2, n/2).
pub fn render_sized(
    layers: &[Layer],
    fx: Option<&[LayerFx]>,
    cache: &mut ImageCache,
    n: u32,
) -> Pixmap {
    let n = n.max(2);
    let mut pm = Pixmap::new(n, n).expect("taille de canevas valide");
    // Centre du pixel n/2 : sur l'écran, c'est le pixel juste à droite / en dessous
    // du milieu exact (le milieu exact est le coin c - 0.5).
    let c = (n / 2) as f32 + 0.5;
    let ring_ref = ring_reference(layers);
    for (i, l) in layers.iter().enumerate() {
        if !l.visible {
            continue;
        }
        let f = fx.and_then(|f| f.get(i)).copied().unwrap_or_default();
        draw_layer(&mut pm, l, &f, c, ring_ref, cache);
    }
    pm
}

/// Centre de symétrie d'une forme qui fait `size` pixels de large :
/// - taille paire → coin entre 4 pixels = milieu exact de l'écran (`c - 0.5`) ;
/// - taille impaire → centre du pixel `c` (le milieu exact tombe entre deux pixels,
///   une forme impaire ne peut pas y être centrée).
fn pixel_center(c: f32, size: f32) -> f32 {
    if (size.round().max(1.0) as i64) % 2 == 0 {
        c - 0.5
    } else {
        c
    }
}

/// Vrai si `a` est au centre d'un pixel (demi-entier), faux si sur un coin (entier).
fn on_pixel_center(a: f32) -> bool {
    (a - a.floor() - 0.5).abs() < 0.25
}

/// Aligne un bord sur la grille de pixels, symétriquement autour du centre `a` :
/// deux bords à la même distance du centre restent à la même distance une fois
/// alignés (les égalités sont arrondies vers le centre).
fn snap_edge(e: f32, a: f32) -> f32 {
    let d = e - a;
    let m = d.abs();
    let m = if on_pixel_center(a) {
        // Distances possibles : 0.5, 1.5, 2.5…
        (m - 1.0).ceil() + 0.5
    } else {
        // Distances possibles : 0, 1, 2…
        (m - 0.5).ceil()
    };
    if d < 0.0 { a - m } else { a + m }
}

/// Taille de référence pour centrer les anneaux : un anneau peut être dessiné
/// symétrique sur un coin comme sur un centre de pixel, il suit donc la croix
/// (ou à défaut le premier point / carré) pour rester concentrique avec elle.
fn ring_reference(layers: &[Layer]) -> Option<f32> {
    let visible = || layers.iter().filter(|l| l.visible);
    visible()
        .find(|l| l.kind == LayerKind::Cross)
        .map(|l| l.thickness)
        .or_else(|| {
            visible().find_map(|l| match l.kind {
                LayerKind::Dot | LayerKind::Square => Some(l.size),
                LayerKind::Circle if l.filled => Some(2.0 * l.radius),
                _ => None,
            })
        })
}

#[derive(Clone, Copy)]
enum Prim {
    /// x, y, largeur, hauteur (repère local du calque)
    Rect(f32, f32, f32, f32),
    /// Disque plein : rayon
    Disc(f32),
    /// Anneau : rayon de la ligne médiane, épaisseur, élargissement (contour)
    Ring(f32, f32, f32),
}

impl Prim {
    fn grown(self, o: f32) -> Prim {
        match self {
            Prim::Rect(x, y, w, h) => Prim::Rect(x - o, y - o, w + 2.0 * o, h + 2.0 * o),
            Prim::Disc(r) => Prim::Disc(r + o),
            Prim::Ring(r, w, g) => Prim::Ring(r, w, g + o),
        }
    }
}

#[derive(Clone, Copy)]
struct Pen {
    rgb: Rgb,
    aa: bool,
}

fn layer_prims(l: &Layer, f: &LayerFx) -> Vec<Prim> {
    let mut v = Vec::new();
    let t = l.thickness.max(0.1);
    let spread = f.spread;
    match l.kind {
        LayerKind::Cross => {
            let h = t / 2.0;
            for i in 0..4 {
                if !l.arms[i] {
                    continue;
                }
                // Chaque branche a son propre écart et sa propre longueur (animation par branche).
                let gap = l.gap + spread + f.arm_gap[i];
                let len = (l.length + f.arm_len[i]).max(0.0);
                if len <= 0.0 {
                    continue;
                }
                v.push(match i {
                    0 => Prim::Rect(-h, -gap - len, t, len),
                    1 => Prim::Rect(gap, -h, len, t),
                    2 => Prim::Rect(-h, gap, t, len),
                    _ => Prim::Rect(-gap - len, -h, len, t),
                });
            }
        }
        LayerKind::Dot => {
            let d = (l.size + spread).max(0.5);
            if l.round {
                v.push(Prim::Disc(d / 2.0));
            } else {
                v.push(Prim::Rect(-d / 2.0, -d / 2.0, d, d));
            }
        }
        LayerKind::Circle => {
            let r = (l.radius + spread).max(0.5);
            if l.filled {
                v.push(Prim::Disc(r));
            } else {
                v.push(Prim::Ring(r, t, 0.0));
            }
        }
        LayerKind::Square => {
            let d = (l.size + 2.0 * spread).max(0.5);
            let a = -d / 2.0;
            if l.filled || d <= 2.0 * t {
                v.push(Prim::Rect(a, a, d, d));
            } else {
                v.push(Prim::Rect(a, a, d, t));
                v.push(Prim::Rect(a, -a - t, d, t));
                v.push(Prim::Rect(a, a + t, t, d - 2.0 * t));
                v.push(Prim::Rect(-a - t, a + t, t, d - 2.0 * t));
            }
        }
        LayerKind::Image => {}
    }
    v
}

/// Facteur d'échelle d'une transformation (rotation + échelle uniforme).
fn scale_of(ts: Transform) -> f32 {
    (ts.sx * ts.sx + ts.ky * ts.ky).sqrt()
}

/// `snap` : centre de symétrie du calque, quand les rectangles doivent être
/// alignés sur la grille de pixels (rotation multiple de 90°).
fn draw_prim(pm: &mut Pixmap, prim: Prim, pen: Pen, ts: Transform, snap: Option<(f32, f32)>) {
    match prim {
        Prim::Rect(x, y, w, h) => {
            if w <= 0.0 || h <= 0.0 {
                return;
            }
            let paint = solid(pen.rgb, pen.aa);
            if let Some((ax, ay)) = snap {
                // Traits parfaitement nets, et symétriques autour du centre du calque.
                let mut pts = [Point::from_xy(x, y), Point::from_xy(x + w, y + h)];
                ts.map_points(&mut pts);
                let (l, r) = (pts[0].x.min(pts[1].x), pts[0].x.max(pts[1].x));
                let (t, b) = (pts[0].y.min(pts[1].y), pts[0].y.max(pts[1].y));
                let (mut x0, mut x1) = (snap_edge(l, ax), snap_edge(r, ax));
                let (mut y0, mut y1) = (snap_edge(t, ay), snap_edge(b, ay));
                if x1 - x0 < 1.0 {
                    x0 = ((l + r) / 2.0 - 0.5).round();
                    x1 = x0 + 1.0;
                }
                if y1 - y0 < 1.0 {
                    y0 = ((t + b) / 2.0 - 0.5).round();
                    y1 = y0 + 1.0;
                }
                if let Some(r) = Rect::from_ltrb(x0, y0, x1, y1) {
                    pm.fill_rect(r, &paint, Transform::identity(), None);
                }
            } else if let Some(r) = Rect::from_xywh(x, y, w, h) {
                pm.fill_rect(r, &paint, ts, None);
            }
        }
        Prim::Disc(r) => {
            let r = r * scale_of(ts);
            fill_annulus(pm, ts.tx, ts.ty, -1.0, r.max(0.5), pen);
        }
        Prim::Ring(r, w, g) => {
            let s = scale_of(ts);
            let (cx, cy) = (ts.tx, ts.ty);
            let (r, w, g) = (r * s, w * s, g * s);
            if !pen.aa && w < 1.5 && r >= 1.5 {
                // Anneau fin et net : vrai cercle « pixel art » (algorithme du point
                // milieu), rayon aligné sur la grille pour une forme bien ronde.
                let g0 = if on_pixel_center(cx) { 0.0 } else { 0.5 };
                let re = (r - g0 + 0.5).floor() + g0;
                if g <= 0.0 {
                    pixel_ring(pm, cx, cy, re, pen);
                } else {
                    fill_annulus(pm, cx, cy, re - 0.5 - g, re + 0.5 + g, pen);
                }
            } else {
                let w = if pen.aa { w.max(0.1) } else { w.max(1.0) };
                fill_annulus(pm, cx, cy, r - w / 2.0 - g, r + w / 2.0 + g, pen);
            }
        }
    }
}

/// Mélange une couleur opaque avec la couverture `cov` (0..1) dans le pixel (x, y).
fn blend(pm: &mut Pixmap, x: i32, y: i32, rgb: Rgb, cov: f32) {
    let (w, h) = (pm.width() as i32, pm.height() as i32);
    if cov <= 0.0 || x < 0 || y < 0 || x >= w || y >= h {
        return;
    }
    let i = (y as usize * w as usize + x as usize) * 4;
    let d = pm.data_mut();
    let a = cov.min(1.0);
    let inv = 1.0 - a;
    for k in 0..3 {
        d[i + k] = (rgb[k] as f32 * a + d[i + k] as f32 * inv)
            .round()
            .min(255.0) as u8;
    }
    d[i + 3] = (255.0 * a + d[i + 3] as f32 * inv).round().min(255.0) as u8;
}

/// Remplit l'anneau `r_in ≤ d < r_out` centré en (cx, cy) (disque si r_in < 0).
/// Avec anticrénelage : couverture exacte par suréchantillonnage 8×8, parfaitement
/// symétrique. Sans : un pixel est allumé si son centre est dans l'anneau.
fn fill_annulus(pm: &mut Pixmap, cx: f32, cy: f32, r_in: f32, r_out: f32, pen: Pen) {
    if r_out <= 0.0 || r_out <= r_in {
        return;
    }
    const SS: i32 = 8;
    const HALF_DIAG: f32 = 0.7072;
    let (w, h) = (pm.width() as i32, pm.height() as i32);
    let x0 = ((cx - r_out - 1.0).floor() as i32).max(0);
    let x1 = ((cx + r_out + 1.0).ceil() as i32).min(w);
    let y0 = ((cy - r_out - 1.0).floor() as i32).max(0);
    let y1 = ((cy + r_out + 1.0).ceil() as i32).min(h);
    for y in y0..y1 {
        let py = y as f32 + 0.5 - cy;
        for x in x0..x1 {
            let px = x as f32 + 0.5 - cx;
            let d = px.hypot(py);
            let cov = if !pen.aa {
                if d >= r_in && d < r_out { 1.0 } else { 0.0 }
            } else if d - HALF_DIAG >= r_out || d + HALF_DIAG <= r_in {
                0.0
            } else if d - HALF_DIAG >= r_in && d + HALF_DIAG <= r_out {
                1.0
            } else {
                let mut hit = 0;
                for j in 0..SS {
                    let sy = py + (j as f32 + 0.5) / SS as f32 - 0.5;
                    for i in 0..SS {
                        let sx = px + (i as f32 + 0.5) / SS as f32 - 0.5;
                        let dd = sx.hypot(sy);
                        if dd >= r_in && dd < r_out {
                            hit += 1;
                        }
                    }
                }
                hit as f32 / (SS * SS) as f32
            };
            blend(pm, x, y, pen.rgb, cov);
        }
    }
}

/// Cercle d'un pixel d'épaisseur, sans trou ni pixel doublé (point milieu).
/// `r` doit être aligné sur la grille des centres de pixels autour de (cx, cy).
fn pixel_ring(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, pen: Pen) {
    let g0 = if on_pixel_center(cx) { 0.0 } else { 0.5 };
    // Arrondi au centre de pixel le plus proche, égalités vers l'intérieur (plus rond).
    let grid = |v: f32| (v - g0 - 0.5).ceil() + g0;
    let mut u = g0;
    loop {
        let v = grid((r * r - u * u).max(0.0).sqrt());
        if u > v {
            break;
        }
        for (a, b) in [(u, v), (v, u)] {
            for (sx, sy) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                let x = (cx + sx * a).floor() as i32;
                let y = (cy + sy * b).floor() as i32;
                blend(pm, x, y, pen.rgb, 1.0);
            }
        }
        u += 1.0;
    }
}

fn solid(rgb: Rgb, aa: bool) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
    p.anti_alias = aa;
    p
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Rgb {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    ]
}

fn draw_layer(
    pm: &mut Pixmap,
    l: &Layer,
    f: &LayerFx,
    c: f32,
    ring_ref: Option<f32>,
    cache: &mut ImageCache,
) {
    let alpha = (l.opacity * f.alpha).clamp(0.0, 1.0);
    if alpha <= 0.002 {
        return;
    }
    let rot = l.rotation + f.rot;
    let rem = rot.rem_euclid(90.0);
    // Les formes rondes ne changent pas avec la rotation : toujours alignées.
    let round_shape = l.kind == LayerKind::Circle || (l.kind == LayerKind::Dot && l.round);
    let snap = round_shape || rem < 0.01 || rem > 89.99;
    let (ox, oy) = (l.offset_x + f.dx, l.offset_y + f.dy);

    if l.kind == LayerKind::Image {
        let Some(img) = cache.get(&l.image_png) else {
            return;
        };
        let s = ((l.image_scale + f.spread) / 100.0).max(0.01) * f.scale;
        let (w, h) = (img.width() as f32, img.height() as f32);
        let (ax, ay) = (pixel_center(c, w * s), pixel_center(c, h * s));
        let ts = if snap && rem < 0.01 && (s - 1.0).abs() < 1e-3 {
            Transform::from_translate(
                (ax + ox.round() - w / 2.0).round(),
                (ay + oy.round() - h / 2.0).round(),
            )
        } else {
            Transform::from_translate(ax + ox, ay + oy)
                .pre_rotate(rot)
                .pre_scale(s, s)
                .pre_translate(-w / 2.0, -h / 2.0)
        };
        let quality = if l.antialias {
            FilterQuality::Bicubic
        } else {
            FilterQuality::Nearest
        };
        pm.draw_pixmap(
            0,
            0,
            img.as_ref(),
            &PixmapPaint {
                opacity: alpha,
                blend_mode: BlendMode::SourceOver,
                quality,
            },
            ts,
            None,
        );
        return;
    }

    // Centre du calque : coin ou centre de pixel selon la parité de la forme.
    let size = match l.kind {
        LayerKind::Cross => l.thickness,
        LayerKind::Circle if l.filled => 2.0 * l.radius,
        LayerKind::Circle => ring_ref.unwrap_or(2.0 * l.radius + l.thickness),
        _ => l.size,
    };
    let a = pixel_center(c, size);
    let (tx, ty) = if snap {
        (a + ox.round(), a + oy.round())
    } else {
        (a + ox, a + oy)
    };
    let ts = Transform::from_translate(tx, ty)
        .pre_rotate(rot)
        .pre_scale(f.scale, f.scale);
    let snap_at = snap.then_some((tx, ty));
    let prims = layer_prims(l, f);
    if prims.is_empty() {
        return;
    }
    let color = match f.hue {
        Some(h) => hsv_to_rgb(h, 1.0, 1.0),
        None => l.color,
    };
    let n = pm.width();

    // Remplissage opaque dans un calque temporaire, opacité appliquée à la fusion :
    // les formes qui se chevauchent ne s'additionnent pas.
    let Some(mut fill) = Pixmap::new(n, n) else {
        return;
    };
    let pen = Pen {
        rgb: color,
        aa: l.antialias,
    };
    for &p in &prims {
        draw_prim(&mut fill, p, pen, ts, snap_at);
    }

    let outline_alpha = (l.outline_opacity * f.alpha).clamp(0.0, 1.0);
    if l.outline && l.outline_thickness > 0.0 && outline_alpha > 0.002 {
        if let Some(mut out) = Pixmap::new(n, n) {
            let open = Pen {
                rgb: l.outline_color,
                aa: l.antialias,
            };
            for &p in &prims {
                draw_prim(&mut out, p.grown(l.outline_thickness), open, ts, snap_at);
            }
            // Le contour n'existe qu'autour des formes, jamais dessous.
            out.draw_pixmap(
                0,
                0,
                fill.as_ref(),
                &PixmapPaint {
                    opacity: 1.0,
                    blend_mode: BlendMode::DestinationOut,
                    quality: FilterQuality::Nearest,
                },
                Transform::identity(),
                None,
            );
            pm.draw_pixmap(
                0,
                0,
                out.as_ref(),
                &PixmapPaint {
                    opacity: outline_alpha,
                    ..Default::default()
                },
                Transform::identity(),
                None,
            );
        }
    }

    pm.draw_pixmap(
        0,
        0,
        fill.as_ref(),
        &PixmapPaint {
            opacity: alpha,
            ..Default::default()
        },
        Transform::identity(),
        None,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dessine les calques en ASCII : '#' = couleur, 'o' = contour, '.' = vide.
    /// Les colonnes/lignes marquées '|' et '-' encadrent le vrai centre de l'écran
    /// (coin entre les pixels n/2-1 et n/2).
    pub fn ascii(layers: &[Layer]) -> String {
        let mut cache = ImageCache::default();
        let pm = render(layers, None, &mut cache);
        let n = pm.width() as usize;
        let d = pm.data();
        let mut s = String::new();
        for y in 0..n {
            if y == n / 2 {
                s.push_str(&"-".repeat(n + 1));
                s.push('\n');
            }
            for x in 0..n {
                if x == n / 2 {
                    s.push('|');
                }
                let i = (y * n + x) * 4;
                let (g, a) = (d[i + 1], d[i + 3]);
                s.push(if a < 40 {
                    '.'
                } else if g > a / 2 {
                    '#'
                } else {
                    'o'
                });
            }
            s.push('\n');
        }
        s
    }

    /// Axe de symétrie horizontal et vertical de l'image : Some(true) = centré sur le
    /// coin n/2 (milieu exact de l'écran), Some(false) = centré sur le pixel n/2.
    fn symmetry(pm: &Pixmap) -> (Option<bool>, Option<bool>) {
        let n = pm.width() as usize;
        let d = pm.data();
        let px = |x: usize, y: usize| &d[(y * n + x) * 4..(y * n + x) * 4 + 4];
        let mirror_x = |corner: bool| {
            (0..n).all(|y| {
                (0..n).all(|x| {
                    let m = if corner {
                        n as i64 - 1 - x as i64
                    } else {
                        n as i64 - x as i64
                    };
                    if m < 0 || m >= n as i64 {
                        return px(x, y)[3] == 0;
                    }
                    px(x, y) == px(m as usize, y)
                })
            })
        };
        let mirror_y = |corner: bool| {
            (0..n).all(|y| {
                (0..n).all(|x| {
                    let m = if corner {
                        n as i64 - 1 - y as i64
                    } else {
                        n as i64 - y as i64
                    };
                    if m < 0 || m >= n as i64 {
                        return px(x, y)[3] == 0;
                    }
                    px(x, y) == px(x, m as usize)
                })
            })
        };
        let pick = |f: &dyn Fn(bool) -> bool| {
            if f(true) {
                Some(true)
            } else if f(false) {
                Some(false)
            } else {
                None
            }
        };
        (pick(&mirror_x), pick(&mirror_y))
    }

    fn check(layers: &[Layer], expect_corner: bool, what: &str) {
        let mut cache = ImageCache::default();
        let pm = render(layers, None, &mut cache);
        let (sx, sy) = symmetry(&pm);
        assert!(
            sx == Some(expect_corner) && sy == Some(expect_corner),
            "{what}: symétrie {sx:?}/{sy:?}, attendu {expect_corner}\n{}",
            ascii(layers)
        );
    }

    #[test]
    fn shapes_are_symmetric_and_centered() {
        for aa in [false, true] {
            for outline in [false, true] {
                for t in 1..=4 {
                    for gap in [-3.0, 0.0, 1.0, 4.0, 9.0] {
                        for len in [1.0, 5.0] {
                            let mut l = Layer::new(LayerKind::Cross);
                            (l.thickness, l.gap, l.length, l.antialias, l.outline) =
                                (t as f32, gap, len, aa, outline);
                            check(
                                &[l],
                                t % 2 == 0,
                                &format!("croix t{t} g{gap} l{len} aa{aa}"),
                            );
                        }
                    }
                }
                for size in 1..=9 {
                    for round in [false, true] {
                        let mut l = Layer::new(LayerKind::Dot);
                        (l.size, l.round, l.antialias, l.outline) =
                            (size as f32, round, aa, outline);
                        check(&[l], size % 2 == 0, &format!("point {size} rond {round}"));
                    }
                    let mut l = Layer::new(LayerKind::Square);
                    (l.size, l.antialias, l.outline) = (size as f32 + 4.0, aa, outline);
                    check(&[l], size % 2 == 0, &format!("carré {}", size + 4));
                }
                for r2 in 2..=40 {
                    for t2 in 1..=6 {
                        let (r, t) = (r2 as f32 / 2.0, t2 as f32 / 2.0);
                        let mut ring = Layer::new(LayerKind::Circle);
                        (ring.radius, ring.thickness, ring.antialias, ring.outline) =
                            (r, t, aa, outline);
                        // Seul : centré selon sa propre taille, symétrique.
                        let mut cache = ImageCache::default();
                        let pm = render(&[ring.clone()], None, &mut cache);
                        let (sx, sy) = symmetry(&pm);
                        assert!(
                            sx.is_some() && sx == sy,
                            "anneau r{r} t{t} aa{aa}\n{}",
                            ascii(&[ring])
                        );
                        // Avec une croix : concentrique avec elle.
                        for ct in [1.0, 2.0] {
                            let mut cross = Layer::new(LayerKind::Cross);
                            cross.thickness = ct;
                            check(
                                &[cross, ring.clone()],
                                ct == 2.0,
                                &format!("croix {ct} + anneau r{r} t{t} aa{aa}"),
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn odd_cross_without_gap_has_no_hole() {
        let mut l = Layer::new(LayerKind::Cross);
        (l.thickness, l.gap, l.length, l.outline) = (1.0, 0.0, 4.0, false);
        let mut cache = ImageCache::default();
        let pm = render(&[l], None, &mut cache);
        let n = pm.width() as usize;
        let i = ((n / 2) * n + n / 2) * 4;
        assert_eq!(pm.data()[i + 3], 255, "le pixel central doit être plein");
    }

    #[test]
    fn default_cross_is_on_the_exact_screen_center() {
        // Croix 2 px : elle doit couvrir les pixels n/2-1 et n/2 (le milieu de l'écran
        // est le coin entre eux), pas n/2 et n/2+1.
        let l = Layer::new(LayerKind::Cross);
        assert_eq!(l.thickness, 2.0);
        let mut cache = ImageCache::default();
        let pm = render(&[l], None, &mut cache);
        let n = pm.width() as usize;
        let a = |x: usize, y: usize| pm.data()[(y * n + x) * 4 + 3];
        let y = n / 2 - 8; // sur la branche du haut
        assert!(
            a(n / 2 - 1, y) > 0 && a(n / 2, y) > 0,
            "\n{}",
            ascii(&[Layer::new(LayerKind::Cross)])
        );
    }

    #[test]
    fn dump_user_config() {
        let p = std::path::Path::new("target/debug/mire_config.json");
        let Ok(txt) = std::fs::read_to_string(p) else {
            return;
        };
        let cfg: Config = serde_json::from_str(&txt).unwrap();
        println!("\n{}", ascii(&cfg.profiles[cfg.active].layers));
    }
}
