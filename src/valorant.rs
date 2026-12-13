//! Import des codes de réticule Valorant (« 0;P;c;5;h;0;0l;4;… »).
//!
//! Riot ne documente pas ce format : la table des clés vient des outils de la
//! communauté. Seul le réticule principal (section P) est importé, sous forme de
//! calques Mire. Les erreurs de mouvement et de tir dépendent de l'arme : elles ne
//! sont pas reproduites, le réticule est importé au repos.

use crate::config::*;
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
                .ok_or_else(|| format!("valeur « {v} » invalide pour la clé « {key} »")),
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
            return Err(format!("couleur personnalisée « {hex} » invalide"));
        }
        let byte = |k: usize| u8::from_str_radix(&hex[k..k + 2], 16);
        match (byte(0), byte(2), byte(4)) {
            (Ok(r), Ok(g), Ok(b)) => Ok([r, g, b]),
            _ => Err(format!("couleur personnalisée « {hex} » invalide")),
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
        return Err("Code vide.".into());
    };
    if first.parse::<u32>().is_err() {
        return Err(
            "Code non reconnu : colle un code Mire (MIRE1:…) ou un code de réticule Valorant (0;P;…)."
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
            return Err(format!("Code incomplet : la clé « {t} » n'a pas de valeur."));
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
    for (ln, name) in [(&outer, "Lignes extérieures"), (&inner, "Lignes intérieures")] {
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
                layers.push(style(Layer { length: ln.length, ..base }, ln.opacity));
            }
        } else {
            // Longueurs différentes : un calque pour les branches horizontales, un pour les verticales.
            if ln.length > 0.0 {
                let l = Layer {
                    name: format!("{name} (horizontales)"),
                    length: ln.length,
                    arms: [false, true, false, true],
                    ..base.clone()
                };
                layers.push(style(l, ln.opacity));
            }
            if ln.vertical > 0.0 {
                let l = Layer {
                    name: format!("{name} (verticales)"),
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
                name: "Point central".into(),
                size,
                ..Layer::new(LayerKind::Dot)
            };
            layers.push(style(dot, opacity));
        }
    }

    if layers.is_empty() {
        return Err("Ce code ne contient aucun élément visible (lignes et point désactivés).".into());
    }
    Ok(Profile {
        name: "Réticule Valorant".into(),
        layers,
        ..Default::default()
    })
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
        assert!(p.layers.iter().all(|l| l.outline && (l.outline_opacity - 0.5).abs() < 1e-6));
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

    #[test]
    fn other_sections_and_bad_codes() {
        let p = parse("0;P;c;1;1b;0;A;c;7;S;c;4").unwrap();
        assert_eq!(p.layers[0].color, [0, 255, 0]);
        assert!(parse("bonjour").is_err());
        assert!(parse("0;P;c").is_err());
        assert!(parse("0;P;c;x").is_err());
        assert!(parse("0;P;0b;0;1b;0").is_err());
        assert!(Profile::from_any_code("MIRE1:abc").is_err());
        assert!(Profile::from_any_code(" 0;P;c;5 ").is_ok());
    }
}
