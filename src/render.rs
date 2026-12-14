//! Rendu des calques et moteur d'animation.
//!
//! Le même code dessine l'overlay à l'écran et l'aperçu dans les réglages :
//! ce que tu vois dans l'éditeur est exactement ce qui s'affiche en jeu.

use crate::config::*;
use crate::i18n::{t, tf};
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
    /// Changement de couleur : couleur visée et avancement (0 = couleur du calque).
    pub tint: Option<(Rgb, f32)>,
    /// Écart ajouté à chaque branche (haut, droite, bas, gauche).
    pub arm_gap: [f32; 4],
    /// Longueur ajoutée à chaque branche.
    pub arm_len: [f32; 4],
    /// Déplacement de chaque branche (x, y).
    pub arm_dx: [f32; 4],
    pub arm_dy: [f32; 4],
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
            tint: None,
            arm_gap: [0.0; 4],
            arm_len: [0.0; 4],
            arm_dx: [0.0; 4],
            arm_dy: [0.0; 4],
        }
    }
}

impl LayerFx {
    /// Ajoute l'effet d'une autre animation du même calque : les déplacements
    /// s'additionnent, les échelles et opacités se multiplient, la dernière couleur gagne.
    fn merge(&mut self, o: &LayerFx) {
        self.spread += o.spread;
        self.dx += o.dx;
        self.dy += o.dy;
        self.scale *= o.scale;
        self.rot += o.rot;
        self.alpha *= o.alpha;
        if o.hue.is_some() {
            self.hue = o.hue;
        }
        if o.tint.is_some() {
            self.tint = o.tint;
        }
        for i in 0..4 {
            self.arm_gap[i] += o.arm_gap[i];
            self.arm_len[i] += o.arm_len[i];
            self.arm_dx[i] += o.arm_dx[i];
            self.arm_dy[i] += o.arm_dy[i];
        }
    }
}

/// État des boutons de la souris et des touches utilisé par les déclencheurs.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Input {
    pub left: bool,
    pub right: bool,
    /// Touches du clavier maintenues : un bit par code de touche virtuelle.
    pub keys: [u64; 4],
}

impl Input {
    /// Tous les déclencheurs actifs ou aucun (aperçus de la bibliothèque, images du MCP).
    pub fn all(held: bool) -> Input {
        Input {
            left: held,
            right: held,
            keys: [if held { u64::MAX } else { 0 }; 4],
        }
    }

    pub fn key(&self, vk: u32) -> bool {
        vk < 256 && self.keys[(vk / 64) as usize] & (1 << (vk % 64)) != 0
    }

    pub fn set_key(&mut self, vk: u32, down: bool) {
        if vk >= 256 {
            return;
        }
        let bit = 1u64 << (vk % 64);
        if down {
            self.keys[(vk / 64) as usize] |= bit;
        } else {
            self.keys[(vk / 64) as usize] &= !bit;
        }
    }

    /// Le déclencheur de cette animation est-il actif ?
    pub fn triggers(&self, a: &Animation) -> bool {
        match a.trigger {
            Trigger::Always => true,
            Trigger::LeftHeld => self.left,
            Trigger::RightHeld => self.right,
            Trigger::KeyHeld => self.key(a.key),
        }
    }
}

/// Touches qui déclenchent une animation de ces calques.
pub fn trigger_keys(layers: &[Layer]) -> impl Iterator<Item = u32> + '_ {
    layers
        .iter()
        .filter(|l| l.visible)
        .flat_map(|l| l.active_anims())
        .filter(|a| a.trigger == Trigger::KeyHeld)
        .map(|a| a.key)
}

#[derive(Clone, Copy, Default)]
struct AnimState {
    /// Avancement linéaire de 0 (repos) à 1 (effet complet).
    p: f32,
    /// Vrai pendant la montée, faux pendant le retour.
    rising: bool,
    /// Temps passé bouton enfoncé (pour le délai de déclenchement), en ms.
    held_ms: f32,
    angle: f32,
    /// Faux tant que l'animation évolue d'elle-même (montée, retour, boucle…).
    settled: bool,
    /// Écart à rattraper quand l'intensité au changement de sens est hors de portée de
    /// la nouvelle courbe (rebond relâché pendant son dépassement) : il s'estompe
    /// progressivement au lieu de créer un saut.
    bias: f32,
    bias_from: f32,
}

impl AnimState {
    fn intensity(&self, c: Curve) -> f32 {
        let base = shaped(c, self.p, self.rising);
        if self.bias == 0.0 {
            return base;
        }
        let (left, span) = if self.rising {
            (1.0 - self.p, 1.0 - self.bias_from)
        } else {
            (self.p, self.bias_from)
        };
        if span <= 1e-6 {
            return base;
        }
        base + self.bias * (left / span).clamp(0.0, 1.0)
    }
}

#[derive(Default)]
pub struct Animator {
    t: f64,
    /// Un état par animation de chaque calque.
    states: Vec<Vec<AnimState>>,
}

impl Animator {
    pub fn reset(&mut self) {
        self.states.clear();
    }

    pub fn update(&mut self, layers: &[Layer], input: Input, dt: f32) -> Vec<LayerFx> {
        let dt = dt.clamp(0.0, 0.25);
        self.t += dt as f64;
        if self.states.len() != layers.len() {
            self.states.resize(layers.len(), Vec::new());
        }
        let t = self.t;
        layers
            .iter()
            .zip(self.states.iter_mut())
            .map(|(l, sts)| {
                if sts.len() != l.anim_count() {
                    sts.resize(l.anim_count(), AnimState::default());
                }
                let mut fx = LayerFx::default();
                for (a, st) in l.anims().zip(sts.iter_mut()) {
                    fx.merge(&animate(l, a, st, input, dt, t));
                }
                fx
            })
            .collect()
    }

    /// Vrai si une animation est en cours : il faut redessiner à chaque image.
    /// Faux quand tout est au repos : seul un clic peut alors changer l'affichage.
    pub fn busy(&self, layers: &[Layer]) -> bool {
        layers.iter().zip(&self.states).any(|(l, sts)| {
            sts.len() != l.anim_count() || (l.visible && sts.iter().any(|st| !st.settled))
        }) || self.states.len() != layers.len()
    }
}

/// Courbe d'animation appliquée à un avancement `x` entre 0 et 1.
pub fn ease(c: Curve, x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    match c {
        Curve::Smooth => x * x * (3.0 - 2.0 * x),
        Curve::Linear => x,
        Curve::Snap => 1.0 - (1.0 - x).powi(3),
        Curve::Bounce => {
            // Dépassement d'environ 10 % puis retour à la cible.
            let (c1, c3) = (1.70158, 2.70158);
            let y = x - 1.0;
            1.0 + c3 * y * y * y + c1 * y * y
        }
    }
}

/// Intensité affichée : la courbe à l'aller, la courbe inversée au retour
/// (le retour part lui aussi vite avec « Coup sec »).
fn shaped(c: Curve, p: f32, rising: bool) -> f32 {
    if rising {
        ease(c, p)
    } else {
        1.0 - ease(c, 1.0 - p)
    }
}

/// Avancement qui donne l'intensité `k` dans le sens indiqué (pour changer de sens
/// en cours de route sans saut).
fn invert(c: Curve, k: f32, rising: bool) -> f32 {
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if shaped(c, mid, rising) < k {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) / 2.0
}

/// Vrai si au moins un calque visible est animé.
pub fn has_animation(layers: &[Layer]) -> bool {
    layers.iter().any(|l| l.visible && l.is_animated())
}

/// Effets figés à un instant donné (sans état), pour les aperçus et le serveur MCP.
/// `progress` : 0 = au repos, 1 = bouton maintenu jusqu'au bout de l'animation ;
/// pour les animations en boucle, 1 = sommet du cycle.
pub fn fx_at(layers: &[Layer], input: Input, progress: f32) -> Vec<LayerFx> {
    let p = progress.clamp(0.0, 1.0);
    layers
        .iter()
        .map(|l| {
            let mut fx = LayerFx::default();
            for a in l.anims() {
                let held = input.triggers(a);
                let total = (a.duration_ms.max(1.0) + a.return_ms.max(1.0)).max(60.0);
                let up = a.duration_ms.max(1.0) / total;
                // Pour une boucle : instant du cycle où l'aller atteint `p`.
                let t = (p * up * total / 1000.0) as f64;
                let mut st = AnimState {
                    p: if held { p } else { 0.0 },
                    rising: true,
                    held_ms: f32::MAX,
                    angle: a.amount * p,
                    settled: true,
                    bias: 0.0,
                    bias_from: 0.0,
                };
                fx.merge(&animate(l, a, &mut st, input, 0.0, t));
            }
            fx
        })
        .collect()
}

fn animate(l: &Layer, a: &Animation, st: &mut AnimState, input: Input, dt: f32, t: f64) -> LayerFx {
    let mut fx = LayerFx::default();
    if a.effect == Effect::None {
        st.p = 0.0;
        st.settled = true;
        return fx;
    }
    let always = a.trigger == Trigger::Always;
    let pressed = input.triggers(a);
    // Délai : l'effet ne démarre qu'après `delay_ms` de bouton maintenu (un tir isolé
    // ne déclenche rien).
    if pressed && !always {
        st.held_ms += dt * 1000.0;
    } else {
        st.held_ms = 0.0;
    }
    let waiting = pressed && !always && st.held_ms < a.delay_ms;
    let held = pressed && !waiting;

    if always {
        st.p = 1.0;
        st.rising = true;
        st.bias = 0.0;
    } else {
        if held != st.rising {
            // Changement de sens : on repart de l'intensité actuelle, sans saut.
            let k = st.intensity(a.curve);
            st.rising = held;
            st.p = invert(a.curve, k, held);
            st.bias = k - shaped(a.curve, st.p, held);
            st.bias_from = st.p;
        }
        if held {
            st.p = (st.p + dt * 1000.0 / a.duration_ms.max(1.0)).min(1.0);
        } else {
            st.p = (st.p - dt * 1000.0 / a.return_ms.max(1.0)).max(0.0);
        }
    }
    let p = st.intensity(a.curve);

    // Oscillation aller / retour pour les effets en boucle.
    let total = (a.duration_ms.max(1.0) + a.return_ms.max(1.0)).max(60.0);
    let period = (total / 1000.0) as f64;
    let phase = (t % period) / period;
    let up = (a.duration_ms.max(1.0) / total) as f64;
    let osc = if phase < up {
        ease(a.curve, (phase / up) as f32)
    } else {
        1.0 - ease(a.curve, ((phase - up) / (1.0 - up)) as f32)
    };
    let k = if always { osc } else { p };

    // Au repos tant que rien n'évolue tout seul : pas de boucle, montée ou retour
    // terminés, pas d'effet continu (rotation, clignotement, arc-en-ciel) en cours.
    let continuous = matches!(a.effect, Effect::Rotate | Effect::Blink | Effect::Rainbow);
    st.settled = !always
        && !waiting
        && (if held { st.p >= 1.0 } else { st.p <= 0.0 })
        && !(continuous && st.p > 0.0);

    match a.effect {
        Effect::None => {}
        Effect::Spread => {
            if a.per_arm && l.kind == LayerKind::Cross {
                for i in 0..4 {
                    fx.arm_gap[i] = a.arm_gap[i] * k;
                    fx.arm_len[i] = a.arm_length[i] * k;
                    fx.arm_dx[i] = a.arm_dx[i] * k;
                    fx.arm_dy[i] = a.arm_dy[i] * k;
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
        Effect::Color => {
            let k = k.clamp(0.0, 1.0);
            if k > 0.0 {
                fx.tint = Some((a.color, k));
            }
        }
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
        // Les animations d'un même calque s'ajoutent.
        let (mut spread, mut arm_extra, mut scale, mut mv) = (0.0f32, 0.0f32, 1.0f32, 0.0f32);
        for a in l.active_anims() {
            // Amplitude maximale de la courbe (le rebond dépasse un peu la cible, dans
            // les deux sens) appliquée à une valeur animée.
            let km = a.curve.max_value();
            let reach = |v: f32| v.max(0.0) * km + (-v).max(0.0) * (km - 1.0);
            match a.effect {
                // Écart + longueur + déplacement de la branche qui s'étend le plus.
                Effect::Spread if a.per_arm && l.kind == LayerKind::Cross => {
                    arm_extra += (0..4)
                        .map(|i| {
                            reach(a.arm_gap[i])
                                + reach(a.arm_length[i])
                                + a.arm_dx[i].hypot(a.arm_dy[i]) * km
                        })
                        .fold(0.0, f32::max);
                }
                Effect::Spread => spread += reach(a.amount),
                Effect::Pulse => scale *= 1.0 + reach(a.amount) / 100.0,
                Effect::Move => mv += a.move_x.hypot(a.move_y) * km,
                _ => {}
            }
        }
        let mut o = if l.outline {
            l.outline_thickness.max(0.0)
        } else {
            0.0
        };
        if l.kind.is_polygon() {
            // Le contour dépasse davantage aux angles pointus (jusqu'au double).
            o *= 2.0;
        }
        if l.glow && l.kind != LayerKind::Image {
            o += l.glow_size.max(0.0) * 2.0 + 2.0;
        }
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
            LayerKind::Triangle => (l.size + 2.0 * spread).max(0.0) * 0.62 + l.thickness.max(0.0),
            LayerKind::Diamond => {
                (l.size.max(l.length) / 2.0 + spread).max(0.0) + l.thickness.max(0.0)
            }
            LayerKind::Chevron => {
                let t = l.thickness.max(0.0);
                let half = (l.size / 2.0).max(0.5);
                // Épaisseur du trait mesurée à la verticale (voir `chevron`).
                let tv = t * (l.length.max(0.5) / half).hypot(1.0).min(CHEVRON_MAX_SLANT);
                (half + t).hypot(l.gap.abs() + spread.max(0.0) + l.length.max(0.0) + tv + t)
            }
            LayerKind::Arc => (l.radius + spread).max(0.0) + l.thickness.max(0.0),
        } + o;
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

/// Caches du rendu : images décodées et calques déjà dessinés.
#[derive(Default)]
pub struct ImageCache {
    images: Images,
    layers: Vec<Option<CachedLayer>>,
}

/// Un calque dessiné seul, réutilisé tant que ni le calque ni son animation ne changent.
struct CachedLayer {
    layer: Layer,
    fx: LayerFx,
    n: u32,
    ring_ref: Option<f32>,
    pm: Pixmap,
}

/// Au-delà de cette taille de canevas, on ne garde pas les calques en mémoire.
const MAX_CACHED_CANVAS: u32 = 512;

#[derive(Default)]
struct Images {
    map: HashMap<u64, Option<Pixmap>>,
}

impl Images {
    fn get(&mut self, b64: &str) -> Option<&Pixmap> {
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
    let img = Pixmap::decode_png(bytes).map_err(|e| tf("PNG illisible : {}", &[&e]))?;
    const MAX: u32 = 256;
    let (w, h) = (img.width(), img.height());
    let img = if w > MAX || h > MAX {
        let s = MAX as f32 / w.max(h) as f32;
        let (nw, nh) = (
            ((w as f32 * s).round() as u32).max(1),
            ((h as f32 * s).round() as u32).max(1),
        );
        let mut out = Pixmap::new(nw, nh).ok_or(t("image trop petite"))?;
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
    let use_cache = n <= MAX_CACHED_CANVAS;
    cache.layers.resize_with(layers.len(), || None);
    for (i, l) in layers.iter().enumerate() {
        if !l.visible {
            continue;
        }
        let f = fx.and_then(|f| f.get(i)).copied().unwrap_or_default();
        if !use_cache {
            draw_layer(&mut pm, l, &f, c, ring_ref, &mut cache.images);
            continue;
        }
        // Chaque calque est dessiné seul puis superposé : un calque fixe n'est
        // redessiné que s'il change, même quand un autre calque est animé.
        let hit = cache.layers[i]
            .as_ref()
            .is_some_and(|e| e.n == n && e.fx == f && e.ring_ref == ring_ref && e.layer == *l);
        if !hit {
            let mut lp = Pixmap::new(n, n).expect("taille de canevas valide");
            draw_layer(&mut lp, l, &f, c, ring_ref, &mut cache.images);
            cache.layers[i] = Some(CachedLayer {
                layer: l.clone(),
                fx: f,
                n,
                ring_ref,
                pm: lp,
            });
        }
        if let Some(e) = &cache.layers[i] {
            pm.draw_pixmap(
                0,
                0,
                e.pm.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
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

#[derive(Clone)]
enum Prim {
    /// x, y, largeur, hauteur (repère local du calque)
    Rect(f32, f32, f32, f32),
    /// Disque plein : rayon
    Disc(f32),
    /// Anneau : rayon de la ligne médiane, épaisseur, élargissement (contour)
    Ring(f32, f32, f32),
    /// Arcs de cercle : rayon de la ligne médiane, épaisseur, nombre d'arcs,
    /// demi-étendue de chaque arc (radians), élargissement (contour)
    Arcs(f32, f32, u32, f32, f32),
    /// Triangle, losange ou chevron, et son élargissement (contour)
    Shape(Shape, f32),
}

impl Prim {
    fn grown(self, o: f32) -> Prim {
        match self {
            Prim::Rect(x, y, w, h) => Prim::Rect(x - o, y - o, w + 2.0 * o, h + 2.0 * o),
            Prim::Disc(r) => Prim::Disc(r + o),
            Prim::Ring(r, w, g) => Prim::Ring(r, w, g + o),
            Prim::Arcs(r, w, n, half, g) => Prim::Arcs(r, w, n, half, g + o),
            Prim::Shape(s, g) => Prim::Shape(s, g + o),
        }
    }
}

/// Forme à bords droits, décrite par « ce point est-il dedans ? » dans le repère du
/// calque (pixels, y vers le bas). Dessinée point par point plutôt que par un tracé :
/// deux points symétriques donnent exactement le même résultat, donc la forme est
/// parfaitement symétrique à l'écran.
#[derive(Clone)]
enum Shape {
    /// Polygone convexe : un demi-plan par côté `(nx, ny, c)`, la distance d'un point
    /// au côté (positive à l'intérieur) valant `nx·x + ny·y + c`. Avec `stroke`, il ne
    /// reste qu'un trait de cette épaisseur le long du bord.
    Convex {
        planes: Vec<(f32, f32, f32)>,
        stroke: Option<f32>,
        /// Distance du centre au sommet le plus éloigné.
        reach: f32,
    },
    /// Chevron « ^ » : pointe extérieure en (0, `tip_y`), branches de demi-largeur
    /// `half` qui descendent de `slope` pixels par pixel, trait d'épaisseur `t`.
    Chevron {
        half: f32,
        slope: f32,
        t: f32,
        tip_y: f32,
    },
}

/// Tolérance des comparaisons : un point pile sur un bord est traité pareil des deux
/// côtés de la forme.
const EDGE_EPS: f32 = 1e-3;
/// Un contour ne dépasse pas d'un angle pointu de plus de ce nombre de fois son épaisseur.
const MITER: f32 = 2.0;
/// Chevron très pointu : son trait, mesuré à la verticale, ne dépasse pas ce nombre de
/// fois son épaisseur (il s'affine au lieu de s'étirer sans fin).
const CHEVRON_MAX_SLANT: f32 = 4.0;

impl Shape {
    /// Polygone convexe passant par `pts`, plein ou réduit à un trait (`stroke`).
    fn convex(pts: &[(f32, f32)], stroke: Option<f32>) -> Option<Shape> {
        let n = pts.len();
        if n < 3 {
            return None;
        }
        // Sens de parcours : pour que les distances soient positives à l'intérieur.
        let area: f32 = (0..n)
            .map(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % n]);
                a.0 * b.1 - b.0 * a.1
            })
            .sum();
        if area.abs() < 1e-6 {
            return None;
        }
        let k = if area > 0.0 { -1.0 } else { 1.0 };
        let mut planes = Vec::with_capacity(n);
        for i in 0..n {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let (ex, ey) = (b.0 - a.0, b.1 - a.1);
            let len = ex.hypot(ey);
            if len < 1e-6 {
                return None;
            }
            let (nx, ny) = (k * ey / len, -k * ex / len);
            // Le milieu du côté : deux côtés symétriques donnent la même constante.
            let (mx, my) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            planes.push((nx, ny, -(nx * mx + ny * my)));
        }
        let reach = pts.iter().map(|p| p.0.hypot(p.1)).fold(0.0, f32::max);
        Some(Shape::Convex {
            planes,
            stroke,
            reach,
        })
    }

    /// La même forme agrandie `k` fois (animation « Pulsation »).
    fn scaled(&self, k: f32) -> Shape {
        match self {
            Shape::Convex {
                planes,
                stroke,
                reach,
            } => Shape::Convex {
                planes: planes.iter().map(|&(nx, ny, c)| (nx, ny, c * k)).collect(),
                stroke: stroke.map(|t| t * k),
                reach: reach * k,
            },
            &Shape::Chevron {
                half,
                slope,
                t,
                tip_y,
            } => Shape::Chevron {
                half: half * k,
                slope,
                t: t * k,
                tip_y: tip_y * k,
            },
        }
    }

    /// Sans lissage, un trait de moins d'un pixel aurait des trous.
    fn with_min_stroke(mut self, min: f32) -> Shape {
        match &mut self {
            Shape::Convex { stroke, .. } => *stroke = stroke.map(|t| t.max(min)),
            Shape::Chevron { t, .. } => *t = t.max(min),
        }
        self
    }

    /// Rayon d'un cercle centré sur le calque qui contient toute la forme.
    fn reach(&self) -> f32 {
        match self {
            Shape::Convex { reach, .. } => *reach,
            &Shape::Chevron {
                half,
                slope,
                t,
                tip_y,
            } => {
                let bottom = tip_y + slope * half + t * slope.hypot(1.0);
                half.hypot(bottom.abs().max(tip_y.abs()))
            }
        }
    }

    /// Profondeur du point dans la forme élargie de `grow` : positive à l'intérieur,
    /// négative dehors, et jamais plus grande (en valeur absolue) que la distance au bord.
    fn depth(&self, x: f32, y: f32, grow: f32) -> f32 {
        match self {
            Shape::Convex { planes, stroke, .. } => {
                let mut d = f32::MAX;
                for &(nx, ny, c) in planes {
                    d = d.min(nx * x + ny * y + c);
                }
                let d = match stroke {
                    Some(t) => (d + grow).min(t + grow - d),
                    None => d + grow,
                };
                if grow > 0.0 {
                    d.min(self.reach() + MITER * grow - x.hypot(y))
                } else {
                    d
                }
            }
            &Shape::Chevron {
                half,
                slope,
                t,
                tip_y,
            } => {
                let ax = x.abs();
                let top = (y - tip_y - slope * ax) / slope.hypot(1.0);
                (top + grow)
                    .min(t + grow - top)
                    .min(half - ax + grow)
                    .min(y - tip_y + MITER * grow)
            }
        }
    }

    /// Le point est-il dans la forme élargie de `grow` ? Un point pile sur le bord
    /// extérieur est dehors, un point pile sur le bord intérieur d'un trait est dedans :
    /// un trait garde ainsi son épaisseur même quand ses bords tombent au centre des pixels.
    fn contains(&self, x: f32, y: f32, grow: f32) -> bool {
        match self {
            Shape::Convex { planes, stroke, .. } => {
                let mut d = f32::MAX;
                for &(nx, ny, c) in planes {
                    d = d.min(nx * x + ny * y + c);
                }
                d + grow > EDGE_EPS
                    && stroke.is_none_or(|t| d <= t + grow + EDGE_EPS)
                    // Contour : la pointe d'un angle aigu est coupée.
                    && (grow <= 0.0 || x.hypot(y) <= self.reach() + MITER * grow)
            }
            &Shape::Chevron {
                half,
                slope,
                t,
                tip_y,
            } => {
                let ax = x.abs();
                let top = (y - tip_y - slope * ax) / slope.hypot(1.0);
                top + grow > EDGE_EPS
                    && top <= t + grow + EDGE_EPS
                    && half - ax + grow > EDGE_EPS
                    && y - tip_y + MITER * grow >= 0.0
            }
        }
    }
}

/// Dessine une forme centrée en (cx, cy), tournée de l'angle dont (`cos`, `sin`) sont le
/// cosinus et le sinus. Avec lissage : couverture par suréchantillonnage 8×8. Sans : un
/// pixel est allumé si son centre est dans la forme.
fn fill_shape(
    pm: &mut Pixmap,
    cx: f32,
    cy: f32,
    (cos, sin): (f32, f32),
    s: &Shape,
    g: f32,
    pen: Pen,
) {
    const SS: i32 = 8;
    const HALF_DIAG: f32 = 0.7072;
    let r = s.reach() + g.max(0.0) * 2.0 + 2.0;
    let (w, h) = (pm.width() as i32, pm.height() as i32);
    let x0 = ((cx - r).floor() as i32).max(0);
    let x1 = ((cx + r).ceil() as i32).min(w);
    let y0 = ((cy - r).floor() as i32).max(0);
    let y1 = ((cy + r).ceil() as i32).min(h);
    // Repère de l'écran → repère du calque (rotation inverse).
    let local = |px: f32, py: f32| (cos * px + sin * py, cos * py - sin * px);
    for y in y0..y1 {
        let py = y as f32 + 0.5 - cy;
        for x in x0..x1 {
            let px = x as f32 + 0.5 - cx;
            let (lx, ly) = local(px, py);
            let cov = if !pen.aa {
                if s.contains(lx, ly, g) { 1.0 } else { 0.0 }
            } else {
                let d = s.depth(lx, ly, g);
                if d <= -HALF_DIAG {
                    0.0
                } else if d >= HALF_DIAG {
                    1.0
                } else {
                    let mut hit = 0;
                    for j in 0..SS {
                        let sy = py + (j as f32 + 0.5) / SS as f32 - 0.5;
                        for i in 0..SS {
                            let sx = px + (i as f32 + 0.5) / SS as f32 - 0.5;
                            let (lx, ly) = local(sx, sy);
                            if s.contains(lx, ly, g) {
                                hit += 1;
                            }
                        }
                    }
                    hit as f32 / (SS * SS) as f32
                }
            };
            blend(pm, x, y, pen.rgb, cov);
        }
    }
}

/// Polygone convexe passant par `pts`. Avec `stroke`, il est évidé : il ne reste qu'un
/// trait de cette épaisseur le long du bord.
fn polygon(pts: &[(f32, f32)], stroke: Option<f32>) -> Option<Prim> {
    Shape::convex(pts, stroke).map(|s| Prim::Shape(s, 0.0))
}

/// Chevron : un « V » retourné dont la pointe extérieure est à `tip_y` sous le centre.
fn chevron(width: f32, height: f32, t: f32, tip_y: f32) -> Option<Prim> {
    let half = (width / 2.0).max(0.5);
    let slope = height / half;
    // Mesuré à la verticale, le trait fait `t × slant` : on le borne pour les chevrons
    // très pointus.
    let slant = slope.hypot(1.0);
    let t = t * (CHEVRON_MAX_SLANT / slant).min(1.0);
    Some(Prim::Shape(
        Shape::Chevron {
            half,
            slope,
            t,
            tip_y,
        },
        0.0,
    ))
}

#[derive(Clone, Copy)]
struct Pen {
    rgb: Rgb,
    aa: bool,
}

/// Nombre maximal d'arcs d'un calque « Arcs de cercle ».
pub const MAX_SEGMENTS: u32 = 24;

/// Formes d'un calque, chacune avec sa branche (0 pour les formes d'un seul tenant),
/// pour donner à chaque branche d'une croix sa couleur.
fn layer_prims(l: &Layer, f: &LayerFx) -> Vec<(Prim, usize)> {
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
                let (dx, dy) = (f.arm_dx[i], f.arm_dy[i]);
                let rect = match i {
                    0 => Prim::Rect(-h + dx, -gap - len + dy, t, len),
                    1 => Prim::Rect(gap + dx, -h + dy, len, t),
                    2 => Prim::Rect(-h + dx, gap + dy, t, len),
                    _ => Prim::Rect(-gap - len + dx, -h + dy, len, t),
                };
                v.push((rect, i));
            }
        }
        LayerKind::Dot => {
            let d = (l.size + spread).max(0.5);
            if l.round {
                v.push((Prim::Disc(d / 2.0), 0));
            } else {
                v.push((Prim::Rect(-d / 2.0, -d / 2.0, d, d), 0));
            }
        }
        LayerKind::Circle => {
            let r = (l.radius + spread).max(0.5);
            if l.filled {
                v.push((Prim::Disc(r), 0));
            } else {
                v.push((Prim::Ring(r, t, 0.0), 0));
            }
        }
        LayerKind::Square => {
            let d = (l.size + 2.0 * spread).max(0.5);
            let a = -d / 2.0;
            if l.filled || d <= 2.0 * t {
                v.push((Prim::Rect(a, a, d, d), 0));
            } else {
                v.push((Prim::Rect(a, a, d, t), 0));
                v.push((Prim::Rect(a, -a - t, d, t), 0));
                v.push((Prim::Rect(a, a + t, t, d - 2.0 * t), 0));
                v.push((Prim::Rect(-a - t, a + t, t, d - 2.0 * t), 0));
            }
        }
        LayerKind::Image => {}
        LayerKind::Triangle => {
            // Triangle équilatéral, pointe en haut, centré sur son centre de gravité.
            let s = (l.size + 2.0 * spread).max(1.0);
            let h = s * 0.866_025_4;
            let pts = [
                (0.0, -2.0 * h / 3.0),
                (s / 2.0, h / 3.0),
                (-s / 2.0, h / 3.0),
            ];
            v.extend(polygon(&pts, (!l.filled).then_some(t)).map(|p| (p, 0)));
        }
        LayerKind::Diamond => {
            let a = (l.size / 2.0 + spread).max(0.5);
            let b = (l.length / 2.0 + spread).max(0.5);
            let pts = [(0.0, -b), (a, 0.0), (0.0, b), (-a, 0.0)];
            v.extend(polygon(&pts, (!l.filled).then_some(t)).map(|p| (p, 0)));
        }
        LayerKind::Chevron => {
            let p = chevron(l.size.max(1.0), l.length.max(0.5), t, l.gap + spread);
            v.extend(p.map(|p| (p, 0)));
        }
        LayerKind::Arc => {
            let r = (l.radius + spread).max(0.5);
            let n = l.segments.clamp(1, MAX_SEGMENTS);
            let half = (l.arc_span.clamp(1.0, 360.0) / 2.0).to_radians();
            v.push((Prim::Arcs(r, t, n, half, 0.0), 0));
        }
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
        Prim::Arcs(r, w, n, half, g) => {
            let s = scale_of(ts);
            let (r, w, g) = (r * s, w * s, g * s);
            let w = if pen.aa { w.max(0.1) } else { w.max(1.0) };
            // Le premier arc est en haut ; la rotation du calque les fait tourner.
            let first = ts.ky.atan2(ts.sx) - std::f32::consts::FRAC_PI_2;
            let arcs = Arcs {
                r_in: r - w / 2.0,
                r_out: r + w / 2.0,
                grow: g,
                count: n,
                half,
                first,
            };
            fill_arcs(pm, ts.tx, ts.ty, arcs, pen);
        }
        Prim::Shape(shape, g) => {
            let s = scale_of(ts);
            if s <= 0.0 {
                return;
            }
            let mut shape = shape.scaled(s);
            if !pen.aa {
                shape = shape.with_min_stroke(1.0);
            }
            // Sans rotation : cosinus 1 et sinus 0 exacts, donc aucune erreur d'arrondi.
            fill_shape(pm, ts.tx, ts.ty, (ts.sx / s, ts.ky / s), &shape, g * s, pen);
        }
    }
}

/// Arcs répartis régulièrement sur un cercle (voir `Prim::Arcs`).
#[derive(Clone, Copy)]
struct Arcs {
    r_in: f32,
    r_out: f32,
    /// Élargissement dans toutes les directions (contour).
    grow: f32,
    count: u32,
    /// Demi-étendue de chaque arc, en radians.
    half: f32,
    /// Angle du milieu du premier arc.
    first: f32,
}

impl Arcs {
    /// Le point (x, y), relatif au centre, est-il dans un arc ?
    fn contains(&self, x: f32, y: f32) -> bool {
        let (r0, r1) = (self.r_in - self.grow, self.r_out + self.grow);
        let d = x.hypot(y);
        if d < r0 || d >= r1 {
            return false;
        }
        let step = std::f32::consts::TAU / self.count as f32;
        // Angle par rapport au milieu de l'arc le plus proche.
        let rel = (y.atan2(x) - self.first + step / 2.0).rem_euclid(step) - step / 2.0;
        let over = rel.abs() - self.half;
        if over <= 0.0 {
            return true;
        }
        if self.grow <= 0.0 || over >= std::f32::consts::FRAC_PI_2 {
            return false;
        }
        // Au-delà du bout de l'arc : une bande de `grow` pixels le long de ce bout.
        d * over.sin() <= self.grow && d * over.cos() >= r0
    }
}

/// Remplit des arcs de cercle centrés en (cx, cy), avec ou sans anticrénelage.
fn fill_arcs(pm: &mut Pixmap, cx: f32, cy: f32, a: Arcs, pen: Pen) {
    let (r0, r1) = (a.r_in - a.grow, a.r_out + a.grow);
    if r1 <= 0.0 || r1 <= r0 || a.count == 0 {
        return;
    }
    if a.half >= std::f32::consts::PI / a.count as f32 - 1e-4 {
        // Les arcs se touchent : c'est un anneau complet.
        return fill_annulus(pm, cx, cy, r0, r1, pen);
    }
    const SS: i32 = 4;
    const HALF_DIAG: f32 = 0.7072;
    let (w, h) = (pm.width() as i32, pm.height() as i32);
    let x0 = ((cx - r1 - 1.0).floor() as i32).max(0);
    let x1 = ((cx + r1 + 1.0).ceil() as i32).min(w);
    let y0 = ((cy - r1 - 1.0).floor() as i32).max(0);
    let y1 = ((cy + r1 + 1.0).ceil() as i32).min(h);
    for y in y0..y1 {
        let py = y as f32 + 0.5 - cy;
        for x in x0..x1 {
            let px = x as f32 + 0.5 - cx;
            let d = px.hypot(py);
            if d - HALF_DIAG >= r1 || d + HALF_DIAG <= r0 {
                continue;
            }
            let cov = if !pen.aa {
                if a.contains(px, py) { 1.0 } else { 0.0 }
            } else {
                let mut hit = 0;
                for j in 0..SS {
                    let sy = py + (j as f32 + 0.5) / SS as f32 - 0.5;
                    for i in 0..SS {
                        let sx = px + (i as f32 + 0.5) / SS as f32 - 0.5;
                        if a.contains(sx, sy) {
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
    cache: &mut Images,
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
        LayerKind::Circle | LayerKind::Arc => ring_ref.unwrap_or(2.0 * l.radius + l.thickness),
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
    // L'arc-en-ciel colore tout le calque ; sinon chaque branche garde sa couleur,
    // en route vers la couleur visée pendant un changement de couleur.
    let hue = f.hue.map(|h| hsv_to_rgb(h, 1.0, 1.0));
    let tinted = |c: Rgb| match f.tint {
        Some((to, k)) => mix(c, to, k),
        None => c,
    };
    let color_of = |arm: usize| hue.unwrap_or_else(|| tinted(l.arm_color(arm)));
    let n = pm.width();

    // Remplissage opaque dans un calque temporaire, opacité appliquée à la fusion :
    // les formes qui se chevauchent ne s'additionnent pas.
    let Some(mut fill) = Pixmap::new(n, n) else {
        return;
    };
    for (p, arm) in &prims {
        let pen = Pen {
            rgb: color_of(*arm),
            aa: l.antialias,
        };
        draw_prim(&mut fill, p.clone(), pen, ts, snap_at);
    }

    // Halo lumineux : la forme floutée, dessinée sous le contour et la forme.
    let glow_alpha = (l.glow_opacity * f.alpha).clamp(0.0, 1.0);
    if l.glow && l.glow_size > 0.0 && glow_alpha > 0.002 {
        let color = l.glow_custom.then_some(l.glow_color);
        if let Some(g) = glow_of(&fill, l.glow_size * f.scale, color) {
            pm.draw_pixmap(
                0,
                0,
                g.as_ref(),
                &PixmapPaint {
                    opacity: glow_alpha,
                    ..Default::default()
                },
                Transform::identity(),
                None,
            );
        }
    }

    let outline_alpha = (l.outline_opacity * f.alpha).clamp(0.0, 1.0);
    if l.outline && l.outline_thickness > 0.0 && outline_alpha > 0.002 {
        if let Some(mut out) = Pixmap::new(n, n) {
            let open = Pen {
                rgb: l.outline_color,
                aa: l.antialias,
            };
            for (p, _) in &prims {
                let grown = p.clone().grown(l.outline_thickness);
                draw_prim(&mut out, grown, open, ts, snap_at);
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

/// Couleur entre `a` (k = 0) et `b` (k = 1).
pub fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let k = k.clamp(0.0, 1.0);
    let ch = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * k).round() as u8;
    [ch(0), ch(1), ch(2)]
}

/// Flou par moyenne glissante sur les lignes (`w` × `h` pixels, `ch` valeurs par pixel).
fn blur_rows(src: &[f32], dst: &mut [f32], w: usize, h: usize, ch: usize, r: usize) {
    let inv = 1.0 / (2 * r + 1) as f32;
    for y in 0..h {
        let row = y * w * ch;
        for c in 0..ch {
            let at = |x: usize| row + x * ch + c;
            let mut sum: f32 = (0..=r.min(w - 1)).map(|x| src[at(x)]).sum();
            for x in 0..w {
                dst[at(x)] = sum * inv;
                if x + r + 1 < w {
                    sum += src[at(x + r + 1)];
                }
                if x >= r {
                    sum -= src[at(x - r)];
                }
            }
        }
    }
}

/// Même flou sur les colonnes.
fn blur_cols(src: &[f32], dst: &mut [f32], w: usize, h: usize, ch: usize, r: usize) {
    let inv = 1.0 / (2 * r + 1) as f32;
    for x in 0..w {
        for c in 0..ch {
            let at = |y: usize| (y * w + x) * ch + c;
            let mut sum: f32 = (0..=r.min(h - 1)).map(|y| src[at(y)]).sum();
            for y in 0..h {
                dst[at(y)] = sum * inv;
                if y + r + 1 < h {
                    sum += src[at(y + r + 1)];
                }
                if y >= r {
                    sum -= src[at(y - r)];
                }
            }
        }
    }
}

/// Halo d'une forme : la forme floutée sur environ `size` pixels, avec sa propre couleur
/// ou la couleur `color`. `None` si la forme est vide.
fn glow_of(shape: &Pixmap, size: f32, color: Option<Rgb>) -> Option<Pixmap> {
    let (w, h) = (shape.width() as usize, shape.height() as usize);
    let data = shape.data();
    // Zone occupée par la forme : on ne floute que là où il y a quelque chose.
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
    for y in 0..h {
        for x in 0..w {
            if data[(y * w + x) * 4 + 3] != 0 {
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        }
    }
    if x0 > x1 {
        return None;
    }
    // Trois passes de moyenne glissante donnent un flou doux, proche d'un flou gaussien.
    let sigma = (size / 2.0).max(0.5);
    let r = ((((4.0 * sigma * sigma + 1.0).sqrt() - 1.0) / 2.0).round() as usize).max(1);
    let pad = 3 * r + 1;
    let (x0, y0) = (x0.saturating_sub(pad), y0.saturating_sub(pad));
    let (x1, y1) = ((x1 + pad).min(w - 1), (y1 + pad).min(h - 1));
    let (bw, bh) = (x1 - x0 + 1, y1 - y0 + 1);
    // Couleur imposée : seule l'opacité est floutée. Sinon les quatre composantes.
    let ch = if color.is_some() { 1 } else { 4 };
    let mut a = vec![0.0f32; bw * bh * ch];
    for y in 0..bh {
        for x in 0..bw {
            let s = ((y + y0) * w + x + x0) * 4;
            let d = (y * bw + x) * ch;
            if ch == 1 {
                a[d] = data[s + 3] as f32;
            } else {
                for c in 0..4 {
                    a[d + c] = data[s + c] as f32;
                }
            }
        }
    }
    let mut b = vec![0.0f32; a.len()];
    for _ in 0..3 {
        blur_rows(&a, &mut b, bw, bh, ch, r);
        blur_cols(&b, &mut a, bw, bh, ch, r);
    }
    // Un trait fin flouté devient très pâle : on le renforce pour qu'il brille.
    const GAIN: f32 = 2.4;
    let mut out = Pixmap::new(w as u32, h as u32)?;
    let od = out.data_mut();
    for y in 0..bh {
        for x in 0..bw {
            let s = (y * bw + x) * ch;
            let d = ((y + y0) * w + x + x0) * 4;
            let alpha = a[s + ch - 1];
            if alpha <= 0.2 {
                continue;
            }
            let lit = (alpha * GAIN).min(255.0);
            // Couleurs prémultipliées : elles suivent l'opacité.
            let k = lit / alpha;
            for c in 0..3 {
                let v = match color {
                    Some(rgb) => rgb[c] as f32 * lit / 255.0,
                    None => a[s + c] * k,
                };
                od[d + c] = v.round().min(lit.round()) as u8;
            }
            od[d + 3] = lit.round() as u8;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLUE: Rgb = [0, 0, 255];

    fn rgb_at(pm: &Pixmap, x: u32, y: u32) -> Rgb {
        let p = pm.pixel(x, y).unwrap().demultiply();
        [p.red(), p.green(), p.blue()]
    }

    fn colored_cross() -> Layer {
        let mut l = Layer::new(LayerKind::Cross);
        l.length = 5.0;
        l.gap = 3.0;
        l.thickness = 2.0;
        l.arm_colors = Some([RED, GREEN, BLUE, WHITE]);
        l
    }

    #[test]
    fn each_arm_gets_its_color() {
        let mut l = colored_cross();
        l.outline = false;
        let pm = render(&[l], None, &mut Default::default());
        let c = pm.width() / 2;
        assert_eq!(rgb_at(&pm, c, c - 4), RED, "haut");
        assert_eq!(rgb_at(&pm, c + 4, c), GREEN, "droite");
        assert_eq!(rgb_at(&pm, c, c + 4), BLUE, "bas");
        assert_eq!(rgb_at(&pm, c - 5, c), WHITE, "gauche");
    }

    #[test]
    fn a_split_cross_looks_the_same() {
        let mut cache = Default::default();
        for arms in [[true; 4], [false, true, true, true]] {
            let mut l = colored_cross();
            l.arms = arms;
            let parts = l.split_arms();
            assert_eq!(parts.len(), arms.iter().filter(|&&a| a).count());
            // La branche du haut (ou la première visible) est dessinée en dernier.
            let top = arms.iter().position(|&a| a).unwrap();
            assert!(parts.last().unwrap().arms[top]);
            assert!(parts.iter().all(|p| p.arm_colors.is_none()));
            let n = canvas_size(std::slice::from_ref(&l));
            let whole = render_sized(&[l], None, &mut cache, n);
            let split = render_sized(&parts, None, &mut cache, n);
            assert!(whole.data() == split.data(), "branches {arms:?}");
        }
    }

    #[test]
    fn key_trigger_only_reacts_to_its_key() {
        let mut l = Layer::new(LayerKind::Cross);
        l.anim = Animation {
            effect: Effect::Spread,
            trigger: Trigger::KeyHeld,
            key: 0x20,
            amount: 8.0,
            duration_ms: 50.0,
            ..Animation::default()
        };
        let layers = [l];
        let mut space = Input::default();
        space.set_key(0x20, true);
        let mut ctrl = Input::default();
        ctrl.set_key(0x11, true);
        assert!(space.key(0x20) && !space.key(0x11));
        let mut a = Animator::default();
        for _ in 0..30 {
            a.update(&layers, ctrl, 0.01);
        }
        assert_eq!(a.update(&layers, ctrl, 0.01)[0].spread, 0.0);
        assert_eq!(
            a.update(
                &layers,
                Input {
                    left: true,
                    ..Default::default()
                },
                0.01
            )[0]
            .spread,
            0.0
        );
        for _ in 0..30 {
            a.update(&layers, space, 0.01);
        }
        assert!((a.update(&layers, space, 0.01)[0].spread - 8.0).abs() < 0.01);
        assert_eq!(trigger_keys(&layers).collect::<Vec<_>>(), vec![0x20]);
        space.set_key(0x20, false);
        assert_eq!(space, Input::default());
    }

    fn alpha_at(pm: &Pixmap, x: i32, y: i32) -> u8 {
        pm.pixel(x as u32, y as u32).map_or(0, |p| p.alpha())
    }

    fn shape(kind: LayerKind) -> Layer {
        let mut l = Layer::new(kind);
        l.outline = false;
        l
    }

    #[test]
    fn new_shapes_are_perfectly_symmetric() {
        for aa in [false, true] {
            for outline in [false, true] {
                for filled in [false, true] {
                    for size in [5.0, 8.0, 13.0, 14.0, 21.5] {
                        for t in [1.0, 1.5, 2.0, 3.0] {
                            let set = |kind| {
                                let mut l = Layer::new(kind);
                                (l.size, l.length, l.thickness) = (size, size, t);
                                (l.antialias, l.outline, l.filled) = (aa, outline, filled);
                                l
                            };
                            let what = format!("taille {size} trait {t} aa{aa} contour{outline}");
                            // Triangle et chevron : la gauche et la droite se répondent.
                            for kind in [LayerKind::Triangle, LayerKind::Chevron] {
                                let l = set(kind);
                                let pm = render(&[l.clone()], None, &mut Default::default());
                                assert!(
                                    symmetry(&pm).0.is_some(),
                                    "{kind:?} {what}\n{}",
                                    ascii(&[l])
                                );
                            }
                            // Losange : dans les deux sens, y compris aplati.
                            for h in [size, size / 2.0] {
                                let mut l = set(LayerKind::Diamond);
                                l.length = h;
                                let pm = render(&[l.clone()], None, &mut Default::default());
                                let (sx, sy) = symmetry(&pm);
                                assert!(
                                    sx.is_some() && sy.is_some(),
                                    "losange {what} hauteur {h}\n{}",
                                    ascii(&[l])
                                );
                            }
                        }
                    }
                }
                // Arcs : quatre arcs sont symétriques dans les deux sens.
                for r2 in [8, 15, 20, 31] {
                    let mut l = Layer::new(LayerKind::Arc);
                    (l.radius, l.antialias, l.outline) = (r2 as f32 / 2.0, aa, outline);
                    let pm = render(&[l.clone()], None, &mut Default::default());
                    let (sx, sy) = symmetry(&pm);
                    assert!(
                        sx.is_some() && sx == sy,
                        "arcs r{} aa{aa}\n{}",
                        r2 as f32 / 2.0,
                        ascii(&[l])
                    );
                }
            }
        }
    }

    #[test]
    fn hollow_shapes_keep_their_line_thickness() {
        // Losange net de 14 px : ses bords passent pile au centre des pixels. Le trait
        // doit garder la même épaisseur des deux côtés (c'était 2 px à gauche, 3 à droite).
        let mut l = shape(LayerKind::Diamond);
        (l.size, l.length, l.thickness, l.antialias) = (14.0, 14.0, 1.5, false);
        let pm = render(&[l], None, &mut Default::default());
        let c = pm.width() as i32 / 2;
        for y in 0..pm.height() as i32 {
            let lit: Vec<i32> = (0..pm.width() as i32)
                .filter(|&x| alpha_at(&pm, x, y) > 0)
                .collect();
            let left = lit.iter().filter(|&&x| x < c).count();
            let right = lit.iter().filter(|&&x| x >= c).count();
            assert_eq!(left, right, "ligne {y}");
        }
        // Le centre d'une forme creuse reste vide, celui d'une forme pleine est rempli.
        assert_eq!(alpha_at(&pm, c, c), 0);
        for kind in [LayerKind::Triangle, LayerKind::Diamond] {
            let mut l = shape(kind);
            l.filled = true;
            let pm = render(&[l], None, &mut Default::default());
            let c = pm.width() as i32 / 2;
            assert_eq!(alpha_at(&pm, c, c), 255, "{kind:?} plein");
        }
    }

    #[test]
    fn chevron_points_at_the_center() {
        let mut l = shape(LayerKind::Chevron);
        (l.size, l.length, l.thickness, l.gap, l.antialias) = (14.0, 7.0, 2.0, 3.0, false);
        let pm = render(&[l], None, &mut Default::default());
        let c = pm.width() as i32 / 2;
        // Rien au centre ni au-dessus ; la pointe commence « Écart » pixels plus bas.
        for y in 0..c + 3 {
            for x in 0..pm.width() as i32 {
                assert_eq!(alpha_at(&pm, x, y), 0, "({x}, {y})");
            }
        }
        assert_eq!(alpha_at(&pm, c, c + 4), 255, "pointe");
        // Les branches s'écartent en descendant, sur 14 px de large en tout.
        assert_eq!(alpha_at(&pm, c, c + 9), 0, "entre les branches");
        assert_eq!(alpha_at(&pm, c - 7, c + 10), 255, "branche gauche");
        assert_eq!(alpha_at(&pm, c + 6, c + 10), 255, "branche droite");
        assert_eq!(alpha_at(&pm, c - 8, c + 10), 0);
        assert_eq!(alpha_at(&pm, c + 7, c + 10), 0);
    }

    #[test]
    fn arcs_leave_gaps_between_them() {
        let mut l = shape(LayerKind::Arc);
        (l.radius, l.thickness, l.segments, l.arc_span) = (10.0, 2.0, 4, 50.0);
        let c = canvas_size(std::slice::from_ref(&l)) as i32 / 2;
        let pm = render(&[l.clone()], None, &mut Default::default());
        // Un arc en haut, à droite, en bas et à gauche ; rien dans les diagonales.
        assert_eq!(alpha_at(&pm, c, c - 10), 255, "haut");
        assert_eq!(alpha_at(&pm, c + 9, c), 255, "droite");
        assert_eq!(alpha_at(&pm, c + 7, c - 7), 0, "diagonale");
        // Tourné de 45° : c'est l'inverse.
        l.rotation = 45.0;
        let pm = render(&[l.clone()], None, &mut Default::default());
        assert_eq!(alpha_at(&pm, c, c - 10), 0, "haut, tourné");
        assert_eq!(alpha_at(&pm, c + 7, c - 7), 255, "diagonale, tourné");
        // 360° : un anneau complet.
        l.arc_span = 360.0;
        let pm = render(&[l], None, &mut Default::default());
        assert_eq!(alpha_at(&pm, c + 7, c - 7), 255, "anneau");
        assert_eq!(alpha_at(&pm, c, c), 0, "centre");
    }

    #[test]
    fn glow_lights_up_the_surroundings() {
        let mut l = shape(LayerKind::Dot);
        (l.size, l.color) = (4.0, GREEN);
        let plain = render(&[l.clone()], None, &mut Default::default());
        let c0 = plain.width() as i32 / 2;
        assert_eq!(alpha_at(&plain, c0 + 5, c0), 0);

        (l.glow, l.glow_size, l.glow_opacity) = (true, 6.0, 1.0);
        let pm = render(&[l.clone()], None, &mut Default::default());
        let c = pm.width() as i32 / 2;
        // La forme reste nette et opaque, la lueur de sa couleur s'estompe autour.
        assert_eq!(rgb_at(&pm, c as u32, c as u32), GREEN);
        assert_eq!(alpha_at(&pm, c, c), 255);
        let (near, far) = (alpha_at(&pm, c + 4, c), alpha_at(&pm, c + 8, c));
        assert!(near > far && far > 0, "lueur {near} puis {far}");
        assert_eq!(rgb_at(&pm, (c + 4) as u32, c as u32), GREEN);
        // Elle ne touche pas le bord du canevas (elle serait coupée à l'écran).
        let n = pm.width() as i32;
        for i in 0..n {
            for (x, y) in [(i, 0), (i, n - 1), (0, i), (n - 1, i)] {
                assert_eq!(alpha_at(&pm, x, y), 0, "bord ({x}, {y})");
            }
        }
        // Symétrique, comme la forme.
        assert_eq!(alpha_at(&pm, c + 4, c), alpha_at(&pm, c - 5, c));
        assert_eq!(alpha_at(&pm, c, c + 4), alpha_at(&pm, c, c - 5));

        // Une autre couleur pour le halo, et une intensité plus faible.
        (l.glow_custom, l.glow_color) = (true, RED);
        let pm = render(&[l.clone()], None, &mut Default::default());
        assert_eq!(rgb_at(&pm, (c + 5) as u32, c as u32), RED);
        l.glow_opacity = 0.3;
        let dim = render(&[l], None, &mut Default::default());
        assert!(alpha_at(&dim, c + 5, c) < alpha_at(&pm, c + 5, c));
    }

    fn color_to(to: Rgb, trigger: Trigger) -> Animation {
        Animation {
            effect: Effect::Color,
            trigger,
            color: to,
            duration_ms: 100.0,
            return_ms: 100.0,
            curve: Curve::Linear,
            ..Animation::default()
        }
    }

    #[test]
    fn color_effect_goes_to_the_target_color_and_back() {
        let mut l = shape(LayerKind::Dot);
        (l.size, l.color) = (4.0, WHITE);
        l.anim = color_to(RED, Trigger::LeftHeld);
        let layers = [l];
        let held = Input {
            left: true,
            ..Default::default()
        };
        let center = |fx: &[LayerFx]| {
            let pm = render(&layers, Some(fx), &mut Default::default());
            rgb_at(&pm, pm.width() / 2, pm.height() / 2)
        };
        assert_eq!(center(&fx_at(&layers, held, 0.0)), WHITE);
        assert_eq!(center(&fx_at(&layers, held, 1.0)), RED);
        let [r, g, b] = center(&fx_at(&layers, held, 0.5));
        assert!(
            r == 255 && (100..160).contains(&g) && g == b,
            "à mi-chemin : {r} {g} {b}"
        );
        // Sans le clic, la couleur ne bouge pas.
        assert_eq!(center(&fx_at(&layers, Input::default(), 1.0)), WHITE);
        // En vrai : elle monte pendant le clic, puis revient.
        let mut a = Animator::default();
        for _ in 0..30 {
            a.update(&layers, held, 0.01);
        }
        assert_eq!(center(&a.update(&layers, held, 0.01)), RED);
        for _ in 0..30 {
            a.update(&layers, Input::default(), 0.01);
        }
        assert_eq!(center(&a.update(&layers, Input::default(), 0.01)), WHITE);
        assert!(!a.busy(&layers));
    }

    #[test]
    fn several_animations_play_together() {
        let mut l = Layer::new(LayerKind::Cross);
        l.anim = Animation {
            effect: Effect::Spread,
            trigger: Trigger::LeftHeld,
            amount: 6.0,
            duration_ms: 50.0,
            ..Animation::default()
        };
        l.extra_anims = vec![
            Animation {
                effect: Effect::Move,
                trigger: Trigger::KeyHeld,
                key: 0x20,
                move_y: -5.0,
                duration_ms: 50.0,
                ..Animation::default()
            },
            Animation {
                key: 0x11,
                ..color_to(RED, Trigger::KeyHeld)
            },
        ];
        let layers = [l];
        let mut keys: Vec<u32> = trigger_keys(&layers).collect();
        keys.sort_unstable();
        assert_eq!(keys, vec![0x11, 0x20]);
        assert!(has_animation(&layers));

        let run = |input: Input| {
            let mut a = Animator::default();
            for _ in 0..60 {
                a.update(&layers, input, 0.01);
            }
            a.update(&layers, input, 0.01)[0]
        };
        let click = Input {
            left: true,
            ..Default::default()
        };
        let mut click_and_jump = click;
        click_and_jump.set_key(0x20, true);
        let mut all = click_and_jump;
        all.set_key(0x11, true);

        // Chaque animation suit son déclencheur, sans gêner les autres.
        let fx = run(click);
        assert!((fx.spread - 6.0).abs() < 0.01 && fx.dy == 0.0 && fx.tint.is_none());
        let fx = run(click_and_jump);
        assert!((fx.spread - 6.0).abs() < 0.01 && (fx.dy + 5.0).abs() < 0.01);
        let fx = run(all);
        assert!((fx.spread - 6.0).abs() < 0.01 && (fx.dy + 5.0).abs() < 0.01);
        assert_eq!(fx.tint.map(|(c, k)| (c, k > 0.99)), Some((RED, true)));
        // Le canevas prévoit la place des deux mouvements réunis.
        let both = extent(&layers);
        let mut only_spread = layers[0].clone();
        only_spread.extra_anims.clear();
        assert!(both >= extent(&[only_spread]) + 5.0);

        // Une animation supplémentaire seule suffit à animer le calque.
        let mut l = Layer::new(LayerKind::Dot);
        l.extra_anims = vec![color_to(RED, Trigger::Always)];
        assert!(l.is_animated() && has_animation(&[l.clone()]));
        assert!(!has_animation(&[l.still()]));
    }

    /// Images du README : `MIRE_FRAMES_DIR=… cargo test readme_frames -- --ignored`.
    #[test]
    #[ignore = "génère les images de la page GitHub"]
    fn readme_frames() {
        let Some(dir) = std::env::var_os("MIRE_FRAMES_DIR") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::icon::draw_icon(256)
            .save_png(dir.join("logo.png"))
            .unwrap();
        let presets = crate::presets::all();
        let names = [
            "Recul : point qui monte",
            "Recul : T levé",
            "Recul : traînée",
            "Recul : cercle qui s'ouvre",
            "Recul : jauge",
            "Recul : barre étirée",
        ];
        // Clic maintenu : montée, tenue, relâchement, repos.
        let mut seq: Vec<(f32, bool)> = Vec::new();
        seq.extend((0..=10).map(|i| (i as f32 / 10.0, true)));
        seq.extend(std::iter::repeat_n((1.0, true), 6));
        seq.extend((0..=8).rev().map(|i| (i as f32 / 8.0, false)));
        seq.extend(std::iter::repeat_n((0.0, false), 6));
        let mut cache = ImageCache::default();
        for (k, name) in names.iter().enumerate() {
            let p = presets.iter().find(|p| p.name == *name).expect(name);
            for (f, (progress, held)) in seq.iter().enumerate() {
                let input = Input {
                    left: *held,
                    right: false,
                    ..Default::default()
                };
                let fx = fx_at(&p.layers, input, *progress);
                let pm = render(&p.layers, Some(&fx), &mut cache);
                pm.save_png(dir.join(format!("{k}_{f:02}.png"))).unwrap();
            }
        }
        std::fs::write(
            dir.join("frames.json"),
            serde_json::to_string(&serde_json::json!({
                "names": names,
                "held": seq.iter().map(|s| s.1).collect::<Vec<_>>(),
            }))
            .unwrap(),
        )
        .unwrap();
    }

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

    fn spread_layer(curve: Curve, delay: f32) -> Layer {
        let mut l = Layer::new(LayerKind::Cross);
        l.anim = Animation {
            effect: Effect::Spread,
            trigger: Trigger::LeftHeld,
            amount: 10.0,
            duration_ms: 200.0,
            return_ms: 300.0,
            curve,
            delay_ms: delay,
            ..Default::default()
        };
        l
    }

    /// Simule des images de 5 ms ; `pressed(ms)` dit si le clic gauche est enfoncé.
    fn simulate(l: &Layer, ms: u32, pressed: impl Fn(u32) -> bool) -> Vec<f32> {
        let mut a = Animator::default();
        let layers = [l.clone()];
        (0..ms / 5)
            .map(|i| {
                let input = Input {
                    left: pressed(i * 5),
                    right: false,
                    ..Default::default()
                };
                a.update(&layers, input, 0.005)[0].spread
            })
            .collect()
    }

    #[test]
    fn curves_have_no_jump_when_the_click_changes() {
        for c in Curve::ALL {
            let l = spread_layer(c, 0.0);
            // Appui, relâché à mi-course, nouvel appui pendant le retour.
            let v = simulate(&l, 1200, |t| t < 100 || (150..400).contains(&t));
            for w in v.windows(2) {
                assert!(
                    (w[1] - w[0]).abs() < 1.5,
                    "{c:?} : saut {} → {}",
                    w[0],
                    w[1]
                );
            }
            let peak = v.iter().cloned().fold(f32::MIN, f32::max);
            assert!(
                peak <= 10.0 * c.max_value() + 1e-3,
                "{c:?} dépasse : {peak}"
            );
            assert!(
                v.last().unwrap().abs() < 1e-3,
                "{c:?} ne revient pas au repos"
            );
        }
        // « Coup sec » part plus vite que « Douce ».
        let snap = simulate(&spread_layer(Curve::Snap, 0.0), 40, |_| true);
        let smooth = simulate(&spread_layer(Curve::Smooth, 0.0), 40, |_| true);
        assert!(snap[3] > smooth[3] * 2.0);
        // Le rebond dépasse la cible avant de s'y poser.
        let b = simulate(&spread_layer(Curve::Bounce, 0.0), 400, |_| true);
        assert!(b.iter().any(|&x| x > 10.3) && (b.last().unwrap() - 10.0).abs() < 1e-3);
    }

    #[test]
    fn delay_ignores_short_clicks() {
        let l = spread_layer(Curve::Smooth, 120.0);
        let tap = simulate(&l, 400, |t| t < 80);
        assert!(
            tap.iter().all(|&x| x == 0.0),
            "un clic bref ne doit rien déclencher"
        );
        let burst = simulate(&l, 400, |t| t < 300);
        assert!(burst[20] == 0.0 && burst[40] > 0.0);
    }

    #[test]
    fn animator_reports_when_it_is_at_rest() {
        let layers = [spread_layer(Curve::Smooth, 0.0)];
        let mut a = Animator::default();
        let held = Input {
            left: true,
            right: false,
            ..Default::default()
        };
        a.update(&layers, Input::default(), 0.005);
        assert!(!a.busy(&layers), "au repos sans clic");
        a.update(&layers, held, 0.005);
        assert!(a.busy(&layers), "montée en cours");
        for _ in 0..60 {
            a.update(&layers, held, 0.005);
        }
        assert!(!a.busy(&layers), "effet complet, clic toujours maintenu");
        a.update(&layers, Input::default(), 0.005);
        assert!(a.busy(&layers), "retour en cours");
        for _ in 0..80 {
            a.update(&layers, Input::default(), 0.005);
        }
        assert!(!a.busy(&layers), "revenu au repos");

        let mut lp = layers[0].clone();
        lp.anim.trigger = Trigger::Always;
        let lp = [lp];
        a.update(&lp, Input::default(), 0.005);
        assert!(a.busy(&lp), "une boucle n'est jamais au repos");
    }

    #[test]
    fn cached_layers_render_like_fresh_ones() {
        // Images successives d'animations : le cache ne doit jamais renvoyer un calque périmé.
        for preset in crate::presets::all() {
            let layers = &preset.layers;
            let mut kept = ImageCache::default();
            let mut a = Animator::default();
            for i in 0..40u32 {
                let input = Input {
                    left: i % 20 < 12,
                    right: i % 30 < 5,
                    ..Default::default()
                };
                let fx = a.update(layers, input, 0.016);
                let cached = render(layers, Some(&fx), &mut kept);
                let fresh = render(layers, Some(&fx), &mut ImageCache::default());
                assert!(cached.data() == fresh.data(), "{} image {i}", preset.name);
            }
        }
    }

    #[test]
    fn per_arm_displacement_moves_one_arm() {
        let mut l = Layer::new(LayerKind::Cross);
        l.outline = false;
        l.anim = Animation {
            effect: Effect::Spread,
            per_arm: true,
            arm_gap: [0.0; 4],
            arm_dx: [6.0, 0.0, 0.0, 0.0],
            ..Default::default()
        };
        let held = Input {
            left: true,
            right: false,
            ..Default::default()
        };
        let layers = [l];
        let rest = render(
            &layers,
            Some(&fx_at(&layers, held, 0.0)),
            &mut ImageCache::default(),
        );
        let moved = render(
            &layers,
            Some(&fx_at(&layers, held, 1.0)),
            &mut ImageCache::default(),
        );
        assert_eq!(rest.width(), moved.width());
        let n = moved.width() as usize;
        let a = |pm: &Pixmap, x: usize, y: usize| pm.data()[(y * n + x) * 4 + 3];
        let y = n / 2 - 8; // hauteur de la branche du haut
        assert!(a(&rest, n / 2, y) > 0 && a(&moved, n / 2, y) == 0);
        assert!(
            a(&moved, n / 2 + 6, y) > 0,
            "la branche du haut s'est décalée de 6 px"
        );
        // Le canevas prévoit la place du déplacement.
        let mut plain = layers[0].clone();
        plain.anim.arm_dx = [0.0; 4];
        assert!(canvas_size(&layers) > canvas_size(&[plain]));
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
