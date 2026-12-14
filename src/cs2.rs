//! Import et export des codes de réticule Counter-Strike 2.
//!
//! Deux sortes de codes existent :
//! - `CSGO-xxxxx-xxxxx-xxxxx-xxxxx-xxxxx` : CS:GO et CS2 avant le 23/09/2026 (version 1,
//!   tailles en unités du jeu), puis les versions 3 et 4 de septembre 2026 (tailles en
//!   pixels pour une hauteur d'écran donnée) ;
//! - `CS` suivi de 44 caractères : le format de CS2 depuis le 30/09/2026 (pixels).
//!
//! Valve ne documente pas ces codes : la disposition des octets vient de la
//! bibliothèque libre « csgo-sharecode », qui la vérifie avec des codes produits par le
//! jeu. Mire exporte toujours dans le format actuel (`CS…`).
//!
//! Le réticule est importé au repos. Les styles « dynamiques » de CS2 s'écartent en
//! bougeant et en tirant : Mire leur ajoute un écartement au clic gauche, sans suivre
//! l'arme ni les déplacements.

use crate::config::*;
use crate::i18n::{t, tf};

const DICT: &[u8; 57] = b"ABCDEFGHJKLMNOPQRSTUVWXYZabcdefhijkmnopqrstuvwxyz23456789";

/// Couleurs prédéfinies de CS:GO (`cl_crosshaircolor` 0 à 4 ; 5 = couleur personnalisée).
const LEGACY_COLORS: [Rgb; 5] = [
    [250, 50, 50],  // rouge
    [50, 250, 50],  // vert
    [250, 250, 50], // jaune
    [50, 50, 250],  // bleu
    [50, 250, 250], // cyan
];

/// Styles de CS2 (`cl_crosshairstyle`, formats en pixels).
const STYLE_DYNAMIC_CROSS: u8 = 0;
const STYLE_DYNAMIC_CIRCLE: u8 = 1;
const STYLE_STATIC_CIRCLE: u8 = 3;
const STYLE_STATIC_CROSS: u8 = 4;
const STYLE_DOT_ONLY: u8 = 6;
const STYLE_DYNAMIC_QUAD: u8 = 7;
const STYLE_STATIC_SQUARE: u8 = 8;
const STYLE_STATIC_QUAD: u8 = 9;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Format {
    /// CS:GO et CS2 jusqu'au 23/09/2026 : tailles en unités du jeu.
    LegacyV1,
    LegacyV3,
    LegacyV4,
    /// CS2 depuis le 30/09/2026.
    Cs2V1,
}

/// Contenu d'un code, tel qu'il est stocké (avant conversion en calques).
#[derive(Clone, Debug, PartialEq)]
struct Raw {
    format: Format,
    style: u8,
    follow_recoil: bool,
    dot: bool,
    t_style: bool,
    rgba: [u8; 4],
    /// 0 : aucun, 1 : complet, 2 : moitié.
    outline_mode: u8,
    outline_rgba: [u8; 4],
    /// Épaisseur du contour (version 1 seulement, en pixels) ; 1 px ailleurs.
    outline_px: f32,
    /// Version 1 : unités de CS:GO. Autres formats : pixels à la hauteur `screen_h`.
    gap: f32,
    length: f32,
    thickness: f32,
    screen_h: u16,
    // Réglages sans équivalent dans Mire, gardés pour réécrire le code à l'identique.
    spread_limit: u8,
    split_distance: u8,
    inner_split: u8,
    outer_split: u8,
    split_ratio: u8,
    scope_dot: u8,
    scope_dot_color: bool,
}

impl Raw {
    /// Valeurs que CS2 met par défaut (celles d'un réticule neuf).
    fn new(format: Format) -> Raw {
        Raw {
            format,
            style: STYLE_STATIC_CROSS,
            follow_recoil: false,
            dot: false,
            t_style: false,
            rgba: [0, 255, 0, 255],
            outline_mode: 0,
            outline_rgba: [0, 0, 0, 255],
            outline_px: 1.0,
            gap: 0.0,
            length: 0.0,
            thickness: 1.0,
            screen_h: 1080,
            spread_limit: 181,
            split_distance: 3,
            inner_split: 100,
            outer_split: 5,
            split_ratio: 0,
            scope_dot: 90,
            scope_dot_color: false,
        }
    }
}

// --- Conteneur : un grand nombre écrit en base 57 ------------------------------

/// Caractères → octets (grand-boutiste), le premier caractère étant le chiffre de poids faible.
fn chars_to_bytes(chars: &str, len: usize) -> Option<Vec<u8>> {
    let mut bytes = vec![0u8; len];
    for c in chars.bytes().rev() {
        let digit = DICT.iter().position(|&d| d == c)? as u32;
        let mut carry = digit;
        for b in bytes.iter_mut().rev() {
            let v = *b as u32 * 57 + carry;
            *b = (v & 0xff) as u8;
            carry = v >> 8;
        }
        if carry != 0 {
            return None;
        }
    }
    Some(bytes)
}

fn bytes_to_chars(bytes: &[u8], count: usize) -> String {
    let mut num = bytes.to_vec();
    let mut out = String::with_capacity(count);
    for _ in 0..count {
        let mut rem = 0u32;
        for b in num.iter_mut() {
            let v = (rem << 8) | *b as u32;
            *b = (v / 57) as u8;
            rem = v % 57;
        }
        out.push(DICT[rem as usize] as char);
    }
    out
}

fn checksum(bytes: &[u8]) -> u8 {
    bytes[1..].iter().fold(0u8, |a, &b| a.wrapping_add(b))
}

/// Le texte ressemble-t-il à un code de réticule CS2 ou CS:GO ?
pub fn is_code(code: &str) -> bool {
    let c: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    (c.len() == 46 && c.starts_with("CS")) || c.starts_with("CSGO")
}

fn decode(code: &str) -> Result<Raw, String> {
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let invalid =
        || t("Code CS2 invalide : vérifie qu'il est complet et sans faute de frappe.").to_string();
    if code.len() == 46 && code.starts_with("CS") {
        let bytes = chars_to_bytes(&code[2..], 32).ok_or_else(invalid)?;
        if bytes[0] != checksum(&bytes) {
            return Err(invalid());
        }
        return match bytes[1] {
            1 => decode_cs2_v1(&bytes),
            v => Err(tf(
                "Code CS2 d'une version inconnue ({}) : il vient peut-être d'une mise à jour récente du jeu.",
                &[&v],
            )),
        };
    }
    let body = code
        .strip_prefix("CSGO")
        .ok_or_else(invalid)?
        .replace('-', "");
    if body.len() != 25 {
        return Err(invalid());
    }
    let bytes = chars_to_bytes(&body, 18).ok_or_else(invalid)?;
    if bytes[0] != checksum(&bytes) {
        return Err(
            t("Ce code CSGO-… n'est pas un code de réticule (code de match ?) ou contient une faute de frappe.")
                .into(),
        );
    }
    match bytes[1] {
        1 => Ok(decode_legacy_v1(&bytes)),
        3 => Ok(decode_pixels(&bytes, Format::LegacyV3)),
        4 => Ok(decode_pixels(&bytes, Format::LegacyV4)),
        v => Err(tf("Code CS:GO d'une version inconnue ({}).", &[&v])),
    }
}

fn decode_legacy_v1(b: &[u8]) -> Raw {
    let color = (b[10] & 7) as usize;
    let alpha_enabled = (b[13] >> 4) & 4 != 0;
    let rgb = if color < LEGACY_COLORS.len() {
        LEGACY_COLORS[color]
    } else {
        [b[4], b[5], b[6]]
    };
    Raw {
        style: (b[13] & 0xf) >> 1,
        follow_recoil: b[8] & 0x80 != 0,
        dot: (b[13] >> 4) & 1 != 0,
        t_style: (b[13] >> 4) & 8 != 0,
        rgba: [
            rgb[0],
            rgb[1],
            rgb[2],
            if alpha_enabled { b[7] } else { 255 },
        ],
        outline_mode: (b[10] & 8 != 0) as u8,
        outline_px: b[3] as f32 / 2.0,
        gap: b[2] as i8 as f32 / 10.0,
        thickness: b[12] as f32 / 10.0,
        length: b[14] as f32 / 10.0,
        screen_h: 0,
        split_distance: b[8] & 7,
        ..Raw::new(Format::LegacyV1)
    }
}

fn decode_pixels(b: &[u8], format: Format) -> Raw {
    let bits = u32::from_le_bytes([b[10], b[11], b[12], b[13]]);
    let outline_mode = match format {
        Format::LegacyV3 => (b[2] & 0x20 != 0) as u8,
        _ => ((b[13] >> 4) & 3).min(2),
    };
    Raw {
        style: b[2] & 0xf,
        follow_recoil: b[2] & 0x10 != 0,
        dot: b[2] & 0x40 != 0,
        t_style: b[2] & 0x80 != 0,
        rgba: [b[3], b[4], b[5], b[6]],
        outline_mode,
        gap: b[7] as f32,
        length: b[8] as f32,
        spread_limit: b[9],
        thickness: ((bits >> 23) & 0x1f) as f32,
        split_distance: (bits & 0x7f) as u8,
        screen_h: u16::from_le_bytes([b[14], b[15]]),
        ..Raw::new(format)
    }
}

fn decode_cs2_v1(b: &[u8]) -> Result<Raw, String> {
    let screen_h = u16::from_le_bytes([b[2], b[3]]);
    if screen_h == 0 {
        return Err(t("Code CS2 invalide (hauteur d'écran nulle).").into());
    }
    let bits = u32::from_le_bytes([b[18], b[19], b[20], b[21]]);
    Ok(Raw {
        style: (b[4] & 0x1f).min(STYLE_STATIC_QUAD),
        follow_recoil: b[4] & 0x20 != 0,
        dot: b[4] & 0x40 != 0,
        t_style: b[4] & 0x80 != 0,
        rgba: [b[5], b[6], b[7], b[8]],
        outline_rgba: [b[9], b[10], b[11], b[12]],
        outline_mode: (b[13] >> 6).min(2),
        thickness: (b[13] & 0x3f).min(32) as f32,
        gap: (i16::from_le_bytes([b[14], b[15]]) as f32).clamp(-3840.0, 3840.0),
        length: b[16] as f32,
        spread_limit: b[17],
        split_distance: (bits & 0x7f) as u8,
        inner_split: (((bits >> 7) & 0x7f) as u8).min(100),
        outer_split: (((bits >> 14) & 0x7f) as u8).min(70),
        split_ratio: (((bits >> 21) & 0x7f) as u8).min(100),
        scope_dot_color: (bits >> 28) & 1 != 0,
        scope_dot: b[22],
        screen_h: screen_h.max(240),
        ..Raw::new(Format::Cs2V1)
    })
}

fn encode_cs2_v1(r: &Raw) -> String {
    let mut b = [0u8; 32];
    b[1] = 1;
    b[2..4].copy_from_slice(&r.screen_h.to_le_bytes());
    b[4] = r.style.min(STYLE_STATIC_QUAD)
        | (r.follow_recoil as u8) << 5
        | (r.dot as u8) << 6
        | (r.t_style as u8) << 7;
    b[5..9].copy_from_slice(&r.rgba);
    b[9..13].copy_from_slice(&r.outline_rgba);
    b[13] = (r.thickness.round().clamp(0.0, 32.0) as u8) | r.outline_mode.min(2) << 6;
    let gap = r.gap.round().clamp(-3840.0, 3840.0) as i16;
    b[14..16].copy_from_slice(&gap.to_le_bytes());
    b[16] = r.length.round().clamp(0.0, 255.0) as u8;
    b[17] = r.spread_limit;
    let bits = (r.split_distance.min(127) as u32)
        | (r.inner_split.min(100) as u32) << 7
        | (r.outer_split.min(70) as u32) << 14
        | (r.split_ratio.min(100) as u32) << 21
        | (r.scope_dot_color as u32) << 28;
    b[18..22].copy_from_slice(&bits.to_le_bytes());
    b[22] = r.scope_dot;
    b[0] = checksum(&b);
    format!("CS{}", bytes_to_chars(&b, 44))
}

// --- Code → profil Mire ----------------------------------------------------------

/// Lit un code CS2 ou CS:GO. `screen_h` : hauteur de l'écran en pixels, pour convertir
/// les tailles. Renvoie le profil et des remarques sur la conversion.
pub fn import(code: &str, screen_h: u32) -> Result<(Profile, Vec<String>), String> {
    let r = decode(code)?;
    Ok(to_profile(&r, screen_h.max(240) as f32))
}

fn to_profile(r: &Raw, screen_h: f32) -> (Profile, Vec<String>) {
    let mut notes = Vec::new();
    // Tailles à l'échelle de l'écran.
    let (gap, length, thickness, outline_px, dynamic) = if r.format == Format::LegacyV1 {
        // Unités de CS:GO : longueur et épaisseur suivent la hauteur de l'écran (base 480),
        // l'écart part de 4 unités (base 1200) auxquelles s'ajoute la valeur du code.
        let yres = |v: f32| v * screen_h / 480.0;
        let gap = (4.0 * screen_h / 1200.0 + r.gap).ceil();
        notes.push(tf(
            "Code de l'ancien format : tailles converties pour un écran de {} pixels de haut.",
            &[&screen_h],
        ));
        (
            gap,
            yres(r.length).round(),
            yres(r.thickness).round().max(1.0),
            r.outline_px.round().max(1.0),
            !matches!(r.style, 1 | 4),
        )
    } else {
        let k = screen_h / r.screen_h.max(240) as f32;
        if (k - 1.0).abs() > 0.01 {
            notes.push(tf(
                "Réticule créé pour un écran de {} pixels de haut, mis à l'échelle du tien ({}).",
                &[&r.screen_h, &screen_h],
            ));
        }
        (
            (r.gap * k).round(),
            (r.length * k).round(),
            (r.thickness * k).round().max(1.0),
            k.round().max(1.0),
            matches!(
                r.style,
                STYLE_DYNAMIC_CROSS | 2 | STYLE_DYNAMIC_CIRCLE | STYLE_DYNAMIC_QUAD
            ),
        )
    };
    let gap = if gap < 0.0 {
        notes.push(t("Écart négatif ramené à 0 : les branches touchent le centre.").into());
        0.0
    } else {
        gap
    };

    let [r8, g8, b8, a8] = r.rgba;
    let outline_on = r.outline_mode > 0;
    let style = |mut l: Layer| {
        l.color = [r8, g8, b8];
        l.opacity = a8 as f32 / 255.0;
        l.outline = outline_on;
        l.outline_thickness = outline_px;
        l.outline_color = [r.outline_rgba[0], r.outline_rgba[1], r.outline_rgba[2]];
        l.outline_opacity =
            r.outline_rgba[3] as f32 / 255.0 * if r.outline_mode == 2 { 0.5 } else { 1.0 };
        l.antialias = false;
        l
    };
    if r.outline_mode == 2 {
        notes.push(
            t("Contour « moitié » de CS2 : rendu par un contour à moitié transparent.").into(),
        );
    }

    // CS:GO n'avait que des croix (le style ne change que leur comportement).
    let shape = if r.format == Format::LegacyV1 {
        STYLE_STATIC_CROSS
    } else {
        r.style
    };
    let mut layers = Vec::new();
    match shape {
        STYLE_DOT_ONLY => {}
        STYLE_DYNAMIC_CIRCLE | STYLE_STATIC_CIRCLE => {
            notes.push(t("Cercle de CS2 : sa taille est approchée.").into());
            layers.push(style(Layer {
                name: t("Cercle").into(),
                radius: (gap + length / 2.0).max(2.0),
                thickness,
                ..Layer::new(LayerKind::Circle)
            }));
        }
        STYLE_STATIC_SQUARE => {
            notes.push(t("Carré de CS2 : sa taille est approchée.").into());
            layers.push(style(Layer {
                name: t("Carré").into(),
                size: (2.0 * gap + thickness).max(2.0),
                thickness,
                ..Layer::new(LayerKind::Square)
            }));
        }
        _ => {
            if matches!(r.style, STYLE_DYNAMIC_QUAD | STYLE_STATIC_QUAD)
                && r.format != Format::LegacyV1
            {
                notes.push(t("Style « Quad » de CS2 : dessiné comme une croix.").into());
            }
            if length > 0.0 {
                layers.push(style(Layer {
                    name: t("Croix").into(),
                    length,
                    thickness,
                    gap,
                    arms: if r.t_style {
                        [false, true, true, true]
                    } else {
                        [true; 4]
                    },
                    ..Layer::new(LayerKind::Cross)
                }));
            }
        }
    }
    if dynamic {
        if let Some(l) = layers.first_mut() {
            l.anim = Animation {
                effect: Effect::Spread,
                trigger: Trigger::LeftHeld,
                amount: (4.0 * screen_h / 1080.0).round(),
                duration_ms: 90.0,
                return_ms: 300.0,
                curve: Curve::Snap,
                ..Animation::default()
            };
            notes.push(
                t("Style dynamique : Mire écarte les branches au clic gauche (sans suivre tes déplacements).")
                    .into(),
            );
        }
    }
    if r.dot || shape == STYLE_DOT_ONLY {
        layers.push(style(Layer {
            name: t("Point").into(),
            size: thickness.max(if shape == STYLE_DOT_ONLY { 2.0 } else { 1.0 }),
            ..Layer::new(LayerKind::Dot)
        }));
    }
    if layers.is_empty() {
        // Rien de visible (longueur nulle, pas de point) : on garde au moins un point.
        layers.push(style(Layer {
            name: t("Point").into(),
            size: thickness,
            ..Layer::new(LayerKind::Dot)
        }));
        notes.push(t("Ce code n'a ni branches ni point : Mire affiche un point.").into());
    }
    (
        Profile {
            name: t("Réticule CS2").into(),
            layers,
            ..Default::default()
        },
        notes,
    )
}

// --- Profil Mire → code ------------------------------------------------------------

/// Valeur entière dans les limites du jeu ; signale si elle a dû changer.
fn fit(v: f32, min: f32, max: f32, what: &str, notes: &mut Vec<String>) -> f32 {
    let r = v.round().clamp(min, max);
    if (r - v).abs() > 0.01 {
        notes.push(tf(
            "{} : {} devient {} (CS2 accepte des pixels entiers de {} à {}).",
            &[&what, &v, &r, &min, &max],
        ));
    }
    r
}

/// Fait d'un profil Mire un code de réticule CS2 (format actuel). `screen_h` : hauteur
/// de l'écran, enregistrée dans le code pour que CS2 garde les mêmes tailles.
pub fn export(p: &Profile, screen_h: u32) -> Result<(String, Vec<String>), String> {
    let mut notes = Vec::new();
    let owned = p
        .layers
        .iter()
        .filter(|l| l.visible && l.opacity > 0.0)
        .map(|l| {
            l.with_single_color().ok_or_else(|| {
                tf(
                    "« {} » a des branches de couleurs différentes : CS2 n'a qu'une couleur.",
                    &[&l.display_name()],
                )
            })
        })
        .collect::<Result<Vec<Layer>, String>>()?;
    let layers: Vec<&Layer> = owned.iter().collect();
    if layers.is_empty() {
        return Err(t("Ce profil n'a aucun calque visible.").into());
    }
    let mut cross: Option<&Layer> = None;
    let mut dot: Option<&Layer> = None;
    for l in &layers {
        let name = &l.name;
        match l.kind {
            LayerKind::Cross if cross.is_none() => cross = Some(l),
            LayerKind::Cross => {
                return Err(
                    t("CS2 n'a qu'une seule croix : garde un seul calque « Croix ».").into(),
                );
            }
            LayerKind::Dot if dot.is_none() => dot = Some(l),
            LayerKind::Dot => return Err(t("CS2 n'a qu'un seul point central.").into()),
            LayerKind::Circle => {
                return Err(tf(
                    "« {} » est un cercle : Mire ne sait exporter vers CS2 que des croix et un point.",
                    &[&name],
                ));
            }
            LayerKind::Square => {
                return Err(tf(
                    "« {} » est un carré : Mire ne sait exporter vers CS2 que des croix et un point.",
                    &[&name],
                ));
            }
            LayerKind::Image => {
                return Err(tf("« {} » est une image : CS2 n'en accepte pas.", &[&name]));
            }
            LayerKind::Triangle | LayerKind::Diamond | LayerKind::Chevron | LayerKind::Arc => {
                return Err(tf(
                    "« {} » est une forme que CS2 n'a pas ({}).",
                    &[name, &l.kind.label().to_lowercase()],
                ));
            }
        }
        if l.offset_x.abs() > 0.01 || l.offset_y.abs() > 0.01 {
            return Err(tf(
                "« {} » est décalé du centre : CS2 centre toujours le réticule.",
                &[&name],
            ));
        }
        if l.rotation.rem_euclid(360.0) > 0.01 {
            return Err(tf(
                "« {} » est tourné : CS2 ne sait pas tourner le réticule.",
                &[&name],
            ));
        }
    }
    let main = cross.or(dot).expect("au moins un calque");
    if let (Some(c), Some(d)) = (cross, dot) {
        if c.color != d.color {
            return Err(t("CS2 n'a qu'une couleur pour tout le réticule : donne la même couleur à la croix et au point.").into());
        }
        if (c.opacity - d.opacity).abs() > 0.01 {
            notes.push(t("CS2 n'a qu'une opacité : celle de la croix est utilisée.").into());
        }
    }

    let mut r = Raw::new(Format::Cs2V1);
    r.screen_h = screen_h.clamp(240, 65535) as u16;
    let [cr, cg, cb] = main.color;
    r.rgba = [
        cr,
        cg,
        cb,
        (main.opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
    ];
    if main.outline && main.outline_thickness > 0.0 && main.outline_opacity > 0.0 {
        r.outline_mode = 1;
        let [or, og, ob] = main.outline_color;
        r.outline_rgba = [
            or,
            og,
            ob,
            (main.outline_opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
        ];
        if (main.outline_thickness - 1.0).abs() > 0.01 {
            notes.push(t("CS2 dessine toujours un contour de 1 pixel.").into());
        }
    }
    match cross {
        Some(c) => {
            r.style = STYLE_STATIC_CROSS;
            r.t_style = match c.arms {
                [true, true, true, true] => false,
                [false, true, true, true] => true,
                _ => {
                    return Err(tf(
                        "« {} » n'a pas toutes ses branches : CS2 ne sait masquer que celle du haut (croix en T).",
                        &[&c.name],
                    ));
                }
            };
            r.gap = fit(c.gap, -3840.0, 3840.0, t("Écart"), &mut notes);
            r.length = fit(c.length, 0.0, 255.0, t("Longueur"), &mut notes);
            r.thickness = fit(c.thickness, 1.0, 32.0, t("Épaisseur"), &mut notes);
            if let Some(d) = dot {
                r.dot = true;
                if (d.size - r.thickness).abs() > 0.5 {
                    notes.push(tf(
                        "Dans CS2, le point a l'épaisseur des branches ({} px).",
                        &[&r.thickness],
                    ));
                }
            }
        }
        None => {
            let d = dot.expect("un point");
            r.style = STYLE_DOT_ONLY;
            r.dot = true;
            r.thickness = fit(d.size, 1.0, 32.0, t("Taille du point"), &mut notes);
        }
    }
    if layers.iter().any(|l| l.is_animated()) {
        notes.push(
            t("Les animations ne passent pas dans CS2 : le code contient le réticule au repos.")
                .into(),
        );
    }
    if layers.iter().any(|l| l.glow) {
        notes.push(t("Le halo lumineux ne passe pas dans CS2.").into());
    }
    Ok((encode_cs2_v1(&r), notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Codes produits par le jeu, avec les valeurs relevées dans ses réglages
    /// (exemples de la bibliothèque csgo-sharecode).
    const CS2_V1: &str = "CSvbPubOq37zTGqtsPTP5QTrp5CB4xFXiKRLfzJsm49ZRe";
    const LEGACY_V1: &str = "CSGO-Cn37R-YE7vo-pLCAL-aURmZ-z6zkG";
    const LEGACY_V3: &str = "CSGO-MnUCC-89iG7-2cVar-wy7Yn-amCpF";
    const LEGACY_V4: &str = "CSGO-G8oAC-RyvWc-Hi3CZ-voSwn-QJbfE";

    #[test]
    fn current_format_is_read_and_rewritten_identically() {
        let r = decode(CS2_V1).unwrap();
        assert_eq!(r.format, Format::Cs2V1);
        assert_eq!(r.style, 2);
        assert!(r.dot && !r.t_style && !r.follow_recoil);
        assert_eq!(r.outline_mode, 0);
        assert_eq!(r.rgba, [255, 0, 0, 255]);
        assert_eq!(r.outline_rgba, [0, 0, 0, 255]);
        assert_eq!((r.gap, r.length, r.thickness), (0.0, 5.0, 1.0));
        assert_eq!(r.spread_limit, 181);
        assert_eq!(r.split_distance, 3);
        assert_eq!((r.inner_split, r.outer_split, r.split_ratio), (100, 5, 0));
        assert_eq!(r.screen_h, 768);
        assert_eq!(r.scope_dot, 90);
        // Réécrit, le code est identique : lecture et écriture sont cohérentes.
        assert_eq!(encode_cs2_v1(&r), CS2_V1);
    }

    #[test]
    fn older_formats_are_read() {
        let v1 = decode(LEGACY_V1).unwrap();
        assert_eq!(v1.format, Format::LegacyV1);
        assert_eq!(v1.gap, -1.3);
        assert_eq!(v1.outline_px, 2.0);
        assert_eq!(v1.rgba, [175, 81, 213, 137]);
        assert_eq!(v1.outline_mode, 1);
        assert_eq!((v1.thickness, v1.length), (1.2, 4.6));
        assert!(v1.dot && v1.t_style);
        assert_eq!(v1.style, 2);

        let v3 = decode(LEGACY_V3).unwrap();
        assert_eq!(v3.format, Format::LegacyV3);
        assert_eq!(v3.style, 6);
        assert_eq!(v3.outline_mode, 1);
        assert!(v3.dot);
        assert_eq!(v3.rgba, [252, 15, 192, 255]);
        assert_eq!((v3.gap, v3.length, v3.thickness), (4.0, 8.0, 3.0));
        assert_eq!(v3.screen_h, 1080);

        let v4 = decode(LEGACY_V4).unwrap();
        assert_eq!(v4.format, Format::LegacyV4);
        assert_eq!(v4.style, 8);
        assert_eq!(v4.outline_mode, 1);
        assert_eq!(v4.rgba, [124, 57, 57, 255]);
        assert_eq!((v4.gap, v4.length, v4.thickness), (25.0, 7.0, 20.0));
        assert_eq!(v4.screen_h, 768);
    }

    #[test]
    fn codes_become_profiles() {
        // Même hauteur d'écran que le code : tailles identiques.
        let (p, _) = import(CS2_V1, 768).unwrap();
        let cross = &p.layers[0];
        assert_eq!(cross.kind, LayerKind::Cross);
        assert_eq!((cross.gap, cross.length, cross.thickness), (0.0, 5.0, 1.0));
        assert_eq!(cross.color, [255, 0, 0]);
        assert!(!cross.outline);
        assert_eq!(cross.anim.effect, Effect::Spread); // style 2 : dynamique
        assert_eq!(p.layers[1].kind, LayerKind::Dot);

        // Écran deux fois plus haut : tout double.
        let (p, notes) = import(CS2_V1, 1536).unwrap();
        assert_eq!((p.layers[0].length, p.layers[0].thickness), (10.0, 2.0));
        assert!(!notes.is_empty());

        // Point seul.
        let (p, _) = import(LEGACY_V3, 1080).unwrap();
        assert_eq!(p.layers.len(), 1);
        assert_eq!(p.layers[0].kind, LayerKind::Dot);
        assert_eq!(p.layers[0].size, 3.0);

        // Ancien format : croix en T, couleur personnalisée et transparence.
        let (p, _) = import(LEGACY_V1, 1080).unwrap();
        let c = &p.layers[0];
        assert_eq!(c.arms, [false, true, true, true]);
        assert_eq!(c.color, [175, 81, 213]);
        assert!((c.opacity - 137.0 / 255.0).abs() < 1e-3);
        assert_eq!(c.thickness, (1.2f32 * 1080.0 / 480.0).round());
    }

    #[test]
    fn export_then_import_gives_the_same_crosshair() {
        for (arms, dot, outline) in [
            ([true; 4], true, true),
            ([false, true, true, true], false, false),
            ([true; 4], false, true),
        ] {
            let mut layers = vec![Layer {
                length: 7.0,
                thickness: 2.0,
                gap: 3.0,
                arms,
                color: [0, 255, 255],
                opacity: 0.8,
                outline,
                outline_thickness: 1.0,
                outline_color: [0, 0, 0],
                outline_opacity: 1.0,
                ..Layer::new(LayerKind::Cross)
            }];
            if dot {
                let mut d = layers[0].clone();
                d.kind = LayerKind::Dot;
                d.size = 2.0;
                layers.push(d);
            }
            let p = Profile {
                layers,
                ..Default::default()
            };
            let (code, notes) = export(&p, 1080).unwrap();
            assert!(code.starts_with("CS") && code.len() == 46, "{code}");
            assert!(notes.is_empty(), "{notes:?}");
            let (back, _) = import(&code, 1080).unwrap();
            let (a, b) = (&p.layers[0], &back.layers[0]);
            assert_eq!(
                (a.gap, a.length, a.thickness, a.arms),
                (b.gap, b.length, b.thickness, b.arms)
            );
            assert_eq!((a.color, a.outline), (b.color, b.outline));
            assert!((a.opacity - b.opacity).abs() < 0.01);
            assert_eq!(back.layers.len(), p.layers.len());
        }
        // Point seul.
        let p = Profile {
            layers: vec![Layer {
                size: 4.0,
                ..Layer::new(LayerKind::Dot)
            }],
            ..Default::default()
        };
        let (code, _) = export(&p, 1080).unwrap();
        let (back, _) = import(&code, 1080).unwrap();
        assert_eq!(back.layers.len(), 1);
        assert_eq!(
            (back.layers[0].kind, back.layers[0].size),
            (LayerKind::Dot, 4.0)
        );
    }

    #[test]
    fn bad_codes_and_unsupported_crosshairs_are_refused() {
        assert!(decode("CSGO-12345-12345-12345-12345-12345").is_err());
        // Une lettre changée : la somme de contrôle ne correspond plus.
        let mut bad = CS2_V1.to_string();
        bad.replace_range(10..11, "A");
        assert!(decode(&bad).is_err());
        let p = Profile {
            layers: vec![Layer::new(LayerKind::Circle)],
            ..Default::default()
        };
        assert!(export(&p, 1080).is_err());
        let p = Profile {
            layers: vec![Layer {
                arms: [true, false, true, false],
                ..Layer::new(LayerKind::Cross)
            }],
            ..Default::default()
        };
        assert!(export(&p, 1080).is_err());
    }
}
