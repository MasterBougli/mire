//! Petit moteur de texte pour l'overlay : affiche le nom du profil quand il change.
//!
//! Les contours des lettres viennent d'une police de Windows (lue par skrifa) et sont
//! remplis par tiny-skia, comme les calques du réticule. Pas de crénage ni de mise en
//! forme avancée : il ne s'agit que d'une courte étiquette.

use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};
use std::sync::OnceLock;
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Transform};

/// Police de l'étiquette : Segoe UI gras, présente sur Windows 10 et 11.
fn font_data() -> Option<&'static [u8]> {
    static DATA: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    DATA.get_or_init(|| {
        let dir = std::env::var_os("WINDIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| "C:\\Windows".into())
            .join("Fonts");
        [
            "segoeuib.ttf",
            "seguisb.ttf",
            "arialbd.ttf",
            "segoeui.ttf",
            "arial.ttf",
        ]
        .iter()
        .find_map(|f| std::fs::read(dir.join(f)).ok())
    })
    .as_deref()
}

/// Reçoit les contours d'une lettre (axe Y vers le haut) et les place dans l'image.
struct Pen<'a> {
    path: &'a mut PathBuilder,
    x: f32,
    baseline: f32,
}

impl Pen<'_> {
    fn p(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x, self.baseline - y)
    }
}

impl OutlinePen for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.p(x, y);
        self.path.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.p(x, y);
        self.path.line_to(x, y);
    }
    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let (cx0, cy0) = self.p(cx0, cy0);
        let (x, y) = self.p(x, y);
        self.path.quad_to(cx0, cy0, x, y);
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let (cx0, cy0) = self.p(cx0, cy0);
        let (cx1, cy1) = self.p(cx1, cy1);
        let (x, y) = self.p(x, y);
        self.path.cubic_to(cx0, cy0, cx1, cy1, x, y);
    }
    fn close(&mut self) {
        self.path.close();
    }
}

/// Étiquette : texte blanc sur une pastille sombre arrondie. `px` : taille du texte.
/// `None` si aucune police n'est disponible ou si le texte est vide.
pub fn label(text: &str, px: f32) -> Option<Pixmap> {
    let text: String = text.chars().take(40).collect();
    if text.trim().is_empty() {
        return None;
    }
    let font = FontRef::new(font_data()?).ok()?;
    let size = Size::new(px);
    let metrics = font.metrics(size, LocationRef::default());
    let advances = font.glyph_metrics(size, LocationRef::default());
    let charmap = font.charmap();
    let outlines = font.outline_glyphs();
    let fallback = charmap.map('?');

    let pad_x = (px * 0.75).round();
    let pad_y = (px * 0.4).round();
    let ascent = metrics.ascent.ceil();
    let descent = (-metrics.descent).max(0.0).ceil();

    let mut path = PathBuilder::new();
    let mut x = pad_x;
    for ch in text.chars() {
        let Some(gid) = charmap.map(ch).or(fallback) else {
            continue;
        };
        if let Some(glyph) = outlines.get(gid) {
            let mut pen = Pen {
                path: &mut path,
                x,
                baseline: pad_y + ascent,
            };
            let _ = glyph.draw(
                DrawSettings::unhinted(size, LocationRef::default()),
                &mut pen,
            );
        }
        x += advances.advance_width(gid).unwrap_or(px * 0.5);
    }

    let w = (x + pad_x).ceil().max(1.0) as u32;
    let h = (pad_y * 2.0 + ascent + descent).ceil().max(1.0) as u32;
    let mut pm = Pixmap::new(w, h)?;

    let mut bg = Paint::default();
    bg.set_color_rgba8(14, 16, 22, 200);
    bg.anti_alias = true;
    if let Some(pill) = rounded_rect(w as f32, h as f32, h as f32 / 2.0) {
        pm.fill_path(&pill, &bg, FillRule::Winding, Transform::identity(), None);
    }
    if let Some(glyphs) = path.finish() {
        let mut ink = Paint::default();
        ink.set_color_rgba8(255, 255, 255, 255);
        ink.anti_alias = true;
        pm.fill_path(
            &glyphs,
            &ink,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    Some(pm)
}

fn rounded_rect(w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w / 2.0).min(h / 2.0);
    // Approximation d'un quart de cercle par une courbe de Bézier.
    let k = r * 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(r, 0.0);
    pb.line_to(w - r, 0.0);
    pb.cubic_to(w - r + k, 0.0, w, r - k, w, r);
    pb.line_to(w, h - r);
    pb.cubic_to(w, h - r + k, w - r + k, h, w - r, h);
    pb.line_to(r, h);
    pb.cubic_to(r - k, h, 0.0, h - r + k, 0.0, h - r);
    pb.line_to(0.0, r);
    pb.cubic_to(0.0, r - k, r - k, 0.0, r, 0.0);
    pb.close();
    pb.finish()
}

/// Place l'étiquette sous le réticule, avec l'opacité donnée. Le centre du réticule
/// reste exactement au centre de l'image renvoyée (l'overlay centre sa fenêtre dessus).
pub fn with_label(cross: &Pixmap, label: &Pixmap, alpha: f32, below: u32) -> Option<Pixmap> {
    let (cw, ch) = (cross.width(), cross.height());
    let (lw, lh) = (label.width(), label.height());
    // Marges ajoutées des deux côtés à parts égales, pour garder le centre.
    let mx = lw.saturating_sub(cw).div_ceil(2) + 1;
    let half = ch / 2;
    let needed = below + lh;
    let my = needed.saturating_sub(half) + 1;
    let (w, h) = (cw + 2 * mx, ch + 2 * my);
    let mut pm = Pixmap::new(w, h)?;
    pm.draw_pixmap(
        mx as i32,
        my as i32,
        cross.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    let paint = PixmapPaint {
        opacity: alpha.clamp(0.0, 1.0),
        ..PixmapPaint::default()
    };
    let x = (w as i32 - lw as i32) / 2;
    let y = (h / 2 + below) as i32;
    pm.draw_pixmap(x, y, label.as_ref(), &paint, Transform::identity(), None);
    Some(pm)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Image de contrôle : `MIRE_OSD_PNG=chemin.png cargo test osd_preview -- --ignored`.
    #[test]
    #[ignore = "écrit une image de contrôle"]
    fn osd_preview() {
        let Some(path) = std::env::var_os("MIRE_OSD_PNG") else {
            return;
        };
        let p = crate::presets::all()
            .into_iter()
            .find(|p| p.name == "Classique + point")
            .unwrap();
        let cross = crate::render::render(&p.layers, None, &mut Default::default());
        let l = label("Pistolet", 15.0).unwrap();
        let out = with_label(&cross, &l, 1.0, cross.height() / 2 + 8).unwrap();
        // Sur un fond de jeu gris-bleu, agrandi ×3.
        let mut bg = Pixmap::new(out.width() * 3, out.height() * 3).unwrap();
        bg.fill(tiny_skia::Color::from_rgba8(96, 112, 128, 255));
        bg.draw_pixmap(
            0,
            0,
            out.as_ref(),
            &PixmapPaint {
                quality: tiny_skia::FilterQuality::Nearest,
                ..PixmapPaint::default()
            },
            Transform::from_scale(3.0, 3.0),
            None,
        );
        bg.save_png(path).unwrap();
    }

    #[test]
    fn label_is_drawn_and_keeps_the_crosshair_centered() {
        let Some(l) = label("Pistolet", 16.0) else {
            // Pas de police Windows (machine de test minimale) : rien à vérifier.
            return;
        };
        assert!(l.width() > 40 && l.height() > 16);
        // Des pixels blancs (lettres) dans l'étiquette.
        assert!(l.pixels().iter().any(|p| p.red() > 200 && p.alpha() > 200));

        let mut cross = Pixmap::new(21, 21).unwrap();
        cross.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        let out = with_label(&cross, &l, 1.0, 20).unwrap();
        // Même parité : le centre du réticule reste le centre de l'image.
        assert_eq!(out.width() % 2, 1);
        assert_eq!(out.height() % 2, 1);
        let c = out.pixel(out.width() / 2, out.height() / 2).unwrap();
        assert_eq!((c.red(), c.alpha()), (255, 255));
        assert!(out.height() as i32 / 2 + 20 + l.height() as i32 <= out.height() as i32);
    }
}
