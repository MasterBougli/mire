//! Icône de l'application, dessinée en code (utilisée par build.rs, la zone de
//! notification et la fenêtre de réglages).

use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

pub const ACCENT: [u8; 3] = [61, 220, 151];

fn paint(rgb: [u8; 3]) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
    p.anti_alias = true;
    p
}

pub fn draw_icon(size: u32) -> Pixmap {
    let s = size as f32;
    let mut pm = Pixmap::new(size, size).expect("taille d'icône valide");

    // Fond carré arrondi.
    let (x0, y0, x1, y1) = (s * 0.03, s * 0.03, s * 0.97, s * 0.97);
    let r = s * 0.22;
    let mut pb = PathBuilder::new();
    pb.move_to(x0 + r, y0);
    pb.line_to(x1 - r, y0);
    pb.quad_to(x1, y0, x1, y0 + r);
    pb.line_to(x1, y1 - r);
    pb.quad_to(x1, y1, x1 - r, y1);
    pb.line_to(x0 + r, y1);
    pb.quad_to(x0, y1, x0, y1 - r);
    pb.line_to(x0, y0 + r);
    pb.quad_to(x0, y0, x0 + r, y0);
    pb.close();
    if let Some(path) = pb.finish() {
        pm.fill_path(
            &path,
            &paint([21, 24, 31]),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    let c = s / 2.0;
    // Anneau.
    if let Some(ring) = PathBuilder::from_circle(c, c, s * 0.25) {
        let stroke = Stroke {
            width: (s * 0.075).max(1.2),
            ..Default::default()
        };
        pm.stroke_path(&ring, &paint(ACCENT), &stroke, Transform::identity(), None);
    }

    // Branches.
    let t = (s * 0.08).max(1.5);
    let (a, b) = (s * 0.11, s * 0.40);
    let light = paint([236, 242, 239]);
    for rect in [
        Rect::from_ltrb(c - t / 2.0, c - b, c + t / 2.0, c - a),
        Rect::from_ltrb(c - t / 2.0, c + a, c + t / 2.0, c + b),
        Rect::from_ltrb(c - b, c - t / 2.0, c - a, c + t / 2.0),
        Rect::from_ltrb(c + a, c - t / 2.0, c + b, c + t / 2.0),
    ]
    .into_iter()
    .flatten()
    {
        pm.fill_rect(rect, &light, Transform::identity(), None);
    }

    // Point central.
    if let Some(dot) = PathBuilder::from_circle(c, c, (s * 0.05).max(1.0)) {
        pm.fill_path(
            &dot,
            &paint(ACCENT),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    pm
}

/// Pixels RGBA non prémultipliés (pour les API qui l'attendent).
#[allow(dead_code)]
pub fn icon_rgba(size: u32) -> Vec<u8> {
    let pm = draw_icon(size);
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for px in pm.pixels() {
        let c = px.demultiply();
        out.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    out
}
