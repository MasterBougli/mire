//! Import et export des codes de réticule Valorant (« 0;P;c;5;h;0;0l;4;… »).
//!
//! Riot ne documente pas ce format : la table des clés vient des outils de la
//! communauté. Seul le réticule principal (section P) est pris en charge. Les erreurs
//! de mouvement et de tir dépendent de l'arme : elles ne sont pas reproduites, le
//! réticule est importé au repos, et exporté sans elles.

use crate::config::*;
use crate::i18n::{t, tf};
use std::collections::HashMap;

/// Couleurs prédéfinies du jeu, dans l'ordre de la clé `c` (8 = couleur personnalisée `u`).
const COLORS: [Rgb; 8] = [
    [255, 255, 255], // blanc
    [0, 255, 0],     // vert
    [127, 255, 0],   // vert-jaune
    [223, 255, 0],   // jaune-vert
    [255, 255, 0],   // jaune
    [0, 255, 255],   // cyan
    [255, 0, 255],   // rose
    [255, 0, 0],     // rouge
];

struct Section<'a> {
    keys: HashMap<&'a str, &'a str>,
}

impl Section<'_> {
    fn num(&self, key: &str, default: f32) -> Result<f32, String> {
        match self.keys.get(key) {
            None => Ok(default),
            Some(v) => v
                .parse::<f32>()
                .ok()
                .filter(|x| x.is_finite())
                .ok_or_else(|| tf("valeur « {} » invalide pour la clé « {} »", &[&v, &key])),
        }
    }

    fn flag(&self, key: &str, default: bool) -> Result<bool, String> {
        Ok(self.num(key, if default { 1.0 } else { 0.0 })? != 0.0)
    }

    fn color(&self) -> Result<Rgb, String> {
        let i = self.num("c", 0.0)? as i64;
        if (0..8).contains(&i) {
            return Ok(COLORS[i as usize]);
        }
        let Some(hex) = self.keys.get("u") else {
            return Ok(COLORS[0]);
        };
        let hex = hex.trim_start_matches('#');
        if hex.len() < 6 || !hex.is_char_boundary(6) {
            return Err(tf("couleur personnalisée « {} » invalide", &[&hex]));
        }
        let byte = |k: usize| u8::from_str_radix(&hex[k..k + 2], 16);
        match (byte(0), byte(2), byte(4)) {
            (Ok(r), Ok(g), Ok(b)) => Ok([r, g, b]),
            _ => Err(tf("couleur personnalisée « {} » invalide", &[&hex])),
        }
    }
}

/// Lignes intérieures (préfixe 0) ou extérieures (préfixe 1).
struct Lines {
    show: bool,
    thickness: f32,
    length: f32,
    vertical: f32,
    offset: f32,
    opacity: f32,
}

fn lines(s: &Section, prefix: &str, d: [f32; 4], show: bool) -> Result<Lines, String> {
    let k = |name: &str| format!("{prefix}{name}");
    let length = s.num(&k("l"), d[1])?;
    // La longueur verticale n'est utilisée que si elle est dissociée de l'horizontale.
    let vertical = if s.flag(&k("g"), false)? {
        s.num(&k("v"), length)?
    } else {
        length
    };
    Ok(Lines {
        show: s.flag(&k("b"), show)?,
        thickness: s.num(&k("t"), d[0])?,
        length,
        vertical,
        offset: s.num(&k("o"), d[2])?,
        opacity: s.num(&k("a"), d[3])?.clamp(0.0, 1.0),
    })
}

/// Lit un code Valorant et en fait un profil Mire.
pub fn parse(code: &str) -> Result<Profile, String> {
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let tokens: Vec<&str> = code.split(';').filter(|t| !t.is_empty()).collect();
    let Some(first) = tokens.first() else {
        return Err(t("Code vide.").into());
    };
    if first.parse::<u32>().is_err() {
        return Err(
            t("Code non reconnu : colle un code Mire (MIRE1:…), Valorant (0;P;…) ou CS2 (CS… ou CSGO-…).")
                .into(),
        );
    }

    // Paires clé / valeur, réparties par section : P (principal), A (visée), S (lunette).
    let mut section: Option<&str> = None;
    let mut primary = HashMap::new();
    let mut i = 1;
    while i < tokens.len() {
        let t = tokens[i];
        if matches!(t, "P" | "A" | "S") {
            section = Some(t);
            i += 1;
            continue;
        }
        let Some(v) = tokens.get(i + 1) else {
            return Err(tf(
                "Code incomplet : la clé « {} » n'a pas de valeur.",
                &[&t],
            ));
        };
        if section == Some("P") {
            primary.insert(t, *v);
        }
        i += 2;
    }
    let s = Section { keys: primary };

    let color = s.color()?;
    let outline = s.flag("h", true)?;
    let outline_thickness = s.num("t", 1.0)?;
    let outline_opacity = s.num("o", 0.5)?.clamp(0.0, 1.0);
    let style = |mut l: Layer, opacity: f32| {
        l.color = color;
        l.opacity = opacity;
        l.outline = outline && outline_thickness > 0.0;
        l.outline_thickness = outline_thickness.max(0.5);
        l.outline_color = BLACK;
        l.outline_opacity = outline_opacity;
        l.antialias = false;
        l
    };

    let mut layers = Vec::new();
    let outer = lines(&s, "1", [2.0, 2.0, 10.0, 0.35], true)?;
    let inner = lines(&s, "0", [2.0, 6.0, 3.0, 0.8], true)?;
    for (ln, name) in [
        (&outer, t("Lignes extérieures")),
        (&inner, t("Lignes intérieures")),
    ] {
        if !ln.show || ln.thickness <= 0.0 || ln.opacity <= 0.0 {
            continue;
        }
        let base = Layer {
            name: name.into(),
            thickness: ln.thickness,
            gap: ln.offset,
            ..Layer::new(LayerKind::Cross)
        };
        if (ln.length - ln.vertical).abs() < 1e-3 {
            if ln.length > 0.0 {
                layers.push(style(
                    Layer {
                        length: ln.length,
                        ..base
                    },
                    ln.opacity,
                ));
            }
        } else {
            // Longueurs différentes : un calque pour les branches horizontales, un pour les verticales.
            if ln.length > 0.0 {
                let l = Layer {
                    name: tf("{} (horizontales)", &[&name]),
                    length: ln.length,
                    arms: [false, true, false, true],
                    ..base.clone()
                };
                layers.push(style(l, ln.opacity));
            }
            if ln.vertical > 0.0 {
                let l = Layer {
                    name: tf("{} (verticales)", &[&name]),
                    length: ln.vertical,
                    arms: [true, false, true, false],
                    ..base
                };
                layers.push(style(l, ln.opacity));
            }
        }
    }

    if s.flag("d", false)? {
        let size = s.num("z", 2.0)?;
        let opacity = s.num("a", 1.0)?.clamp(0.0, 1.0);
        if size > 0.0 && opacity > 0.0 {
            let dot = Layer {
                name: t("Point central").into(),
                size,
                ..Layer::new(LayerKind::Dot)
            };
            layers.push(style(dot, opacity));
        }
    }

    if layers.is_empty() {
        return Err(
            t("Ce code ne contient aucun élément visible (lignes et point désactivés).").into(),
        );
    }
    Ok(Profile {
        name: t("Réticule Valorant").into(),
        layers,
        ..Default::default()
    })
}

/// Une série de lignes à exporter (intérieures ou extérieures).
#[derive(Clone, Copy)]
struct LinesOut {
    thickness: f32,
    length: f32,
    vertical: f32,
    offset: f32,
    opacity: f32,
}

/// Valeur entière dans les limites du jeu ; signale si elle a dû être modifiée.
fn fit(v: f32, min: f32, max: f32, what: &str, notes: &mut Vec<String>) -> String {
    let r = v.round().clamp(min, max);
    if (r - v).abs() > 0.01 {
        notes.push(tf(
            "{} : {} devient {} (Valorant n'accepte que des valeurs entières de {} à {}).",
            &[&what, &v, &r, &min, &max],
        ));
    }
    format!("{r}")
}

fn opacity(v: f32) -> String {
    let s = format!("{:.3}", v.clamp(0.0, 1.0));
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() {
        "0".into()
    } else {
        s.to_string()
    }
}

/// Fait d'un profil Mire un code de réticule Valorant. Renvoie le code et des remarques
/// (animations ignorées, valeurs arrondies). Refuse ce que Valorant ne sait pas dessiner.
pub fn export(p: &Profile) -> Result<(String, Vec<String>), String> {
    let mut notes = Vec::new();
    let owned = p
        .layers
        .iter()
        .filter(|l| l.visible && l.opacity > 0.0)
        .map(|l| {
            l.with_single_color().ok_or_else(|| {
                tf(
                    "« {} » a des branches de couleurs différentes : Valorant n'a qu'une couleur.",
                    &[&l.display_name()],
                )
            })
        })
        .collect::<Result<Vec<Layer>, String>>()?;
    let layers: Vec<&Layer> = owned.iter().collect();
    let Some(first) = layers.first() else {
        return Err(t("Ce profil n'a aucun calque visible.").into());
    };

    let mut groups: Vec<(LinesOut, [bool; 2])> = Vec::new(); // [horizontales, verticales]
    let mut dot: Option<&Layer> = None;
    for l in &layers {
        let name = &l.name;
        match l.kind {
            LayerKind::Circle => {
                return Err(tf("« {} » est un cercle : Valorant n'en a pas.", &[&name]));
            }
            LayerKind::Square => {
                return Err(tf("« {} » est un carré : Valorant n'en a pas.", &[&name]));
            }
            LayerKind::Image => {
                return Err(tf(
                    "« {} » est une image : Valorant n'en accepte pas.",
                    &[&name],
                ));
            }
            LayerKind::Triangle | LayerKind::Diamond | LayerKind::Chevron | LayerKind::Arc => {
                return Err(tf(
                    "« {} » est une forme que Valorant n'a pas ({}).",
                    &[name, &l.kind.label().to_lowercase()],
                ));
            }
            _ => {}
        }
        if l.offset_x.abs() > 0.01 || l.offset_y.abs() > 0.01 {
            return Err(tf(
                "« {} » est décalé du centre : Valorant centre toujours le réticule.",
                &[&name],
            ));
        }
        if l.rotation.rem_euclid(360.0) > 0.01 {
            return Err(tf(
                "« {} » est tourné : Valorant ne sait pas tourner le réticule.",
                &[&name],
            ));
        }
        if l.color != first.color {
            return Err(t("Valorant n'a qu'une couleur pour tout le réticule : donne la même couleur à tous les calques.").into());
        }
        if l.kind == LayerKind::Dot {
            if dot.is_some() {
                return Err(t("Valorant n'a qu'un seul point central.").into());
            }
            dot = Some(l);
            continue;
        }
        let (h, v) = match l.arms {
            [true, true, true, true] => (true, true),
            [false, true, false, true] => (true, false),
            [true, false, true, false] => (false, true),
            _ => {
                return Err(tf(
                    "« {} » n'a pas toutes ses branches : Valorant ne sait masquer que les \
                     horizontales ou les verticales ensemble.",
                    &[&name],
                ));
            }
        };
        let line = LinesOut {
            thickness: l.thickness,
            length: if h { l.length } else { 0.0 },
            vertical: if v { l.length } else { 0.0 },
            offset: l.gap,
            opacity: l.opacity,
        };
        // Branches horizontales et verticales réglées à part : un seul jeu de lignes.
        let same = |g: &LinesOut| {
            (g.thickness - line.thickness).abs() < 0.01
                && (g.offset - line.offset).abs() < 0.01
                && (g.opacity - line.opacity).abs() < 0.01
        };
        match groups
            .iter_mut()
            .find(|(g, used)| same(g) && !(used[0] && h) && !(used[1] && v))
        {
            Some((g, used)) => {
                if h {
                    g.length = line.length;
                    used[0] = true;
                }
                if v {
                    g.vertical = line.vertical;
                    used[1] = true;
                }
            }
            None => groups.push((line, [h, v])),
        }
    }
    if groups.len() > 2 {
        return Err(
            t("Valorant n'a que deux séries de lignes (intérieures et extérieures).").into(),
        );
    }
    if layers.iter().any(|l| l.is_animated()) {
        notes.push(
            t("Les animations ne passent pas dans Valorant : le code contient le réticule au repos.")
                .into(),
        );
    }
    if layers.iter().any(|l| l.glow) {
        notes.push(t("Le halo lumineux ne passe pas dans Valorant.").into());
    }
    // Les lignes intérieures sont les plus proches du centre.
    groups.sort_by(|a, b| a.0.offset.total_cmp(&b.0.offset));

    let mut code = vec!["0".to_string(), "P".to_string()];
    let mut kv = |k: &str, v: String| {
        code.push(k.to_string());
        code.push(v);
    };
    match COLORS.iter().position(|c| *c == first.color) {
        Some(i) => kv("c", i.to_string()),
        None => {
            let [r, g, b] = first.color;
            kv("c", "8".into());
            kv("u", format!("{r:02X}{g:02X}{b:02X}FF"));
        }
    }
    let outline = first.outline && first.outline_thickness > 0.0;
    kv("h", (outline as u8).to_string());
    if outline {
        kv(
            "t",
            fit(
                first.outline_thickness,
                1.0,
                6.0,
                t("Épaisseur du contour"),
                &mut notes,
            ),
        );
        kv("o", opacity(first.outline_opacity));
    }
    match dot {
        Some(d) => {
            kv("d", "1".into());
            kv("z", fit(d.size, 1.0, 6.0, t("Taille du point"), &mut notes));
            kv("a", opacity(d.opacity));
        }
        None => kv("d", "0".into()),
    }
    for (i, prefix) in ["0", "1"].iter().enumerate() {
        let k = |name: &str| format!("{prefix}{name}");
        let Some((g, _)) = groups.get(i) else {
            kv(&k("b"), "0".into());
            continue;
        };
        let which = if i == 0 {
            t("Lignes intérieures")
        } else {
            t("Lignes extérieures")
        };
        kv(&k("b"), "1".into());
        kv(
            &k("t"),
            fit(
                g.thickness,
                0.0,
                10.0,
                &tf("{}, épaisseur", &[&which]),
                &mut notes,
            ),
        );
        let length = fit(
            g.length,
            0.0,
            20.0,
            &tf("{}, longueur", &[&which]),
            &mut notes,
        );
        let vertical = fit(
            g.vertical,
            0.0,
            20.0,
            &tf("{}, longueur verticale", &[&which]),
            &mut notes,
        );
        kv(&k("l"), length.clone());
        if vertical != length {
            kv(&k("v"), vertical);
            kv(&k("g"), "1".into());
        }
        kv(
            &k("o"),
            fit(g.offset, 0.0, 20.0, &tf("{}, écart", &[&which]), &mut notes),
        );
        kv(&k("a"), opacity(g.opacity));
        kv(&k("m"), "0".into());
        kv(&k("f"), "0".into());
    }
    Ok((code.join(";"), notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(p: &Profile) -> Vec<(LayerKind, f32, f32, f32)> {
        p.layers
            .iter()
            .map(|l| {
                let a = match l.kind {
                    LayerKind::Dot => l.size,
                    _ => l.length,
                };
                (l.kind, a, l.thickness, l.gap)
            })
            .collect()
    }

    #[test]
    fn default_code_gives_inner_and_outer_lines() {
        let p = parse("0").unwrap();
        assert_eq!(
            kinds(&p),
            vec![
                (LayerKind::Cross, 2.0, 2.0, 10.0),
                (LayerKind::Cross, 6.0, 2.0, 3.0)
            ]
        );
        assert_eq!(p.layers[0].color, [255, 255, 255]);
        assert!((p.layers[0].opacity - 0.35).abs() < 1e-6);
        assert!((p.layers[1].opacity - 0.8).abs() < 1e-6);
        assert!(
            p.layers
                .iter()
                .all(|l| l.outline && (l.outline_opacity - 0.5).abs() < 1e-6)
        );
    }

    #[test]
    fn typical_pro_code() {
        let p = parse("0;s;1;P;c;5;h;0;m;1;0l;4;0o;2;0a;1;0f;0;1b;0;S;c;4;o;1").unwrap();
        assert_eq!(kinds(&p), vec![(LayerKind::Cross, 4.0, 2.0, 2.0)]);
        let l = &p.layers[0];
        assert_eq!(l.color, [0, 255, 255]);
        assert!(!l.outline);
        assert_eq!(l.opacity, 1.0);
    }

    #[test]
    fn dot_only_custom_color_and_split_lengths() {
        let p = parse("0;P;c;1;h;0;d;1;z;3;0b;0;1b;0").unwrap();
        assert_eq!(kinds(&p), vec![(LayerKind::Dot, 3.0, 2.0, 4.0)]);
        assert_eq!(p.layers[0].color, [0, 255, 0]);

        let p = parse("0;P;c;8;u;FF8000FF;1b;0").unwrap();
        assert_eq!(p.layers[0].color, [255, 128, 0]);

        let p = parse("0;P;0l;2;0v;5;0g;1;1b;0").unwrap();
        assert_eq!(p.layers.len(), 2);
        assert_eq!(p.layers[0].arms, [false, true, false, true]);
        assert_eq!(p.layers[0].length, 2.0);
        assert_eq!(p.layers[1].arms, [true, false, true, false]);
        assert_eq!(p.layers[1].length, 5.0);

        // Sans « 0g;1 », la longueur verticale reste liée à l'horizontale.
        assert_eq!(parse("0;P;0l;2;0v;5;1b;0").unwrap().layers.len(), 1);
    }

    fn shape(p: &Profile) -> Vec<(LayerKind, [bool; 4], f32, f32, f32, i32, Rgb)> {
        p.layers
            .iter()
            .map(|l| {
                let a = if l.kind == LayerKind::Dot {
                    l.size
                } else {
                    l.length
                };
                (
                    l.kind,
                    l.arms,
                    a,
                    l.thickness,
                    l.gap,
                    (l.opacity * 1000.0).round() as i32,
                    l.color,
                )
            })
            .collect()
    }

    #[test]
    fn export_then_import_gives_the_same_crosshair() {
        for code in [
            "0",
            "0;s;1;P;c;5;h;0;m;1;0l;4;0o;2;0a;1;0f;0;1b;0;S;c;4;o;1",
            "0;P;c;1;h;0;d;1;z;3;0b;0;1b;0",
            "0;P;c;8;u;FF8000FF;1b;0",
            "0;P;0l;2;0v;5;0g;1;1b;0",
            "0;P;c;7;h;1;t;2;o;0.75;d;1;z;2;a;0.6;0t;3;0l;7;0o;4;0a;0.9;1t;1;1l;3;1o;12;1a;0.4",
        ] {
            let a = parse(code).unwrap();
            let (out, _) = export(&a).unwrap();
            let b = parse(&out).unwrap();
            assert_eq!(shape(&a), shape(&b), "{code} -> {out}");
            assert_eq!(
                a.layers
                    .iter()
                    .map(|l| (l.outline, (l.outline_opacity * 1000.0).round() as i32))
                    .collect::<Vec<_>>(),
                b.layers
                    .iter()
                    .map(|l| (l.outline, (l.outline_opacity * 1000.0).round() as i32))
                    .collect::<Vec<_>>(),
            );
        }
    }

    #[test]
    fn export_refuses_what_valorant_cannot_draw() {
        let mut p = Profile::default();
        p.layers = crate::presets::default_layers();
        let (code, notes) = export(&p).unwrap();
        assert!(code.starts_with("0;P;c;1;"), "{code}");
        assert!(notes.is_empty());

        p.layers[0].anim.effect = Effect::Spread;
        assert!(!export(&p).unwrap().1.is_empty());

        let mut q = p.clone();
        q.layers[1].color = [255, 0, 0];
        assert!(export(&q).is_err());
        let mut q = p.clone();
        q.layers.push(Layer::new(LayerKind::Circle));
        assert!(export(&q).is_err());
        let mut q = p.clone();
        q.layers[0].arms = [false, true, true, true];
        assert!(export(&q).is_err());
        let mut q = p.clone();
        q.layers[0].length = 4.4;
        assert!(!export(&q).unwrap().1.is_empty());
    }

    #[test]
    fn other_sections_and_bad_codes() {
        let p = parse("0;P;c;1;1b;0;A;c;7;S;c;4").unwrap();
        assert_eq!(p.layers[0].color, [0, 255, 0]);
        assert!(parse("bonjour").is_err());
        assert!(parse("0;P;c").is_err());
        assert!(parse("0;P;c;x").is_err());
        assert!(parse("0;P;0b;0;1b;0").is_err());
        assert!(Profile::from_any_code_with_notes("MIRE1:abc", 1080).is_err());
        assert!(Profile::from_any_code_with_notes(" 0;P;c;5 ", 1080).is_ok());
    }
}
