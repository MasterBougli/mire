//! Langue de l'interface : français (la langue du code) ou anglais.
//!
//! Les textes sont écrits en français et passés à `t("…")`, qui renvoie leur traduction
//! quand l'interface est en anglais. Les traductions sont dans `i18n_en.rs` ; un test
//! vérifie que chaque texte passé à `t` ou `tf` y figure.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Lang {
    /// La langue de Windows : français si Windows est en français, anglais sinon.
    #[default]
    Auto,
    Fr,
    En,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::Auto, Lang::Fr, Lang::En];

    pub fn label(self) -> &'static str {
        match self {
            Lang::Auto => t("Automatique (langue de Windows)"),
            Lang::Fr => "Français",
            Lang::En => "English",
        }
    }

    pub fn is_english(self) -> bool {
        match self {
            Lang::Auto => !system_is_french(),
            Lang::Fr => false,
            Lang::En => true,
        }
    }
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Choisit la langue de tous les textes affichés par ce processus.
pub fn set(lang: Lang) {
    ENGLISH.store(lang.is_english(), Ordering::Relaxed);
}

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

fn system_is_french() -> bool {
    // Langue principale de l'interface de Windows (0x0C = français).
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    id & 0x3FF == 0x0C
}

fn table() -> &'static HashMap<&'static str, &'static str> {
    static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| crate::i18n_en::EN.iter().copied().collect())
}

/// Traduction anglaise d'un texte français, si elle existe.
pub fn en(s: &str) -> Option<&'static str> {
    table().get(s).copied()
}

/// Le texte dans la langue de l'interface.
pub fn t<'a>(s: &'a str) -> &'a str {
    if english() { en(s).unwrap_or(s) } else { s }
}

/// Texte à trous dans la langue de l'interface : `{}` prend les valeurs dans l'ordre,
/// `{0}`, `{1}`… les prennent par leur numéro (l'ordre des mots change d'une langue à l'autre).
pub fn tf(s: &str, args: &[&dyn Display]) -> String {
    fill(t(s), args)
}

pub fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut next = 0usize;
    let mut rest = template;
    while let Some(a) = rest.find('{') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        let Some(b) = after.find('}') else {
            out.push_str(&rest[a..]);
            return out;
        };
        let inner = &after[..b];
        let idx = if inner.is_empty() {
            next += 1;
            Some(next - 1)
        } else {
            inner.parse::<usize>().ok()
        };
        match idx.and_then(|i| args.get(i)) {
            Some(v) => out.push_str(&v.to_string()),
            None => {
                out.push('{');
                out.push_str(inner);
                out.push('}');
            }
        }
        rest = &after[b + 1..];
    }
    out.push_str(rest);
    out
}

/// Nombre de trous d'un texte (`{}`, `{0}`…).
#[cfg(test)]
fn holes(s: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let mut rest = s;
    while let Some(a) = rest.find('{') {
        let after = &rest[a + 1..];
        let Some(b) = after.find('}') else { break };
        v.push(after[..b].to_string());
        rest = &after[b + 1..];
    }
    v.sort();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCES: [(&str, &str); 12] = [
        ("backup.rs", include_str!("backup.rs")),
        ("config.rs", include_str!("config.rs")),
        ("cs2.rs", include_str!("cs2.rs")),
        ("i18n.rs", include_str!("i18n.rs")),
        ("overlay.rs", include_str!("overlay.rs")),
        ("presets.rs", include_str!("presets.rs")),
        ("render.rs", include_str!("render.rs")),
        ("settings.rs", include_str!("settings.rs")),
        ("text.rs", include_str!("text.rs")),
        ("update.rs", include_str!("update.rs")),
        ("valorant.rs", include_str!("valorant.rs")),
        ("win.rs", include_str!("win.rs")),
    ];

    /// Lit une chaîne Rust à partir du guillemet ouvrant, comme le compilateur.
    fn read_literal(src: &str) -> Option<String> {
        let mut out = String::new();
        let mut it = src.strip_prefix('"')?.chars().peekable();
        while let Some(c) = it.next() {
            match c {
                '"' => return Some(out),
                '\\' => match it.next()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    '\\' => out.push('\\'),
                    '"' => out.push('"'),
                    '\'' => out.push('\''),
                    '\r' | '\n' => {
                        // Fin de ligne échappée : la suite reprend au premier caractère visible.
                        while it.peek().is_some_and(|c| c.is_whitespace()) {
                            it.next();
                        }
                    }
                    'u' => {
                        let mut hex = String::new();
                        it.next(); // {
                        for h in it.by_ref() {
                            if h == '}' {
                                break;
                            }
                            hex.push(h);
                        }
                        out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                    }
                    other => out.push(other),
                },
                c => out.push(c),
            }
        }
        None
    }

    /// Textes passés à `t(…)`, `tf(…)` ou `.named(…)` dans un fichier source.
    fn texts_in(src: &str) -> Vec<String> {
        let mut found = Vec::new();
        let bytes = src.as_bytes();
        for (pat, word) in [("t(", true), ("tf(", true), (".named(", false)] {
            let mut from = 0;
            while let Some(p) = src[from..].find(pat) {
                let at = from + p;
                from = at + pat.len();
                // `t(` doit être un mot entier (pas la fin de `hint(`, `format(`…).
                if word && at > 0 {
                    let prev = bytes[at - 1];
                    if prev.is_ascii_alphanumeric() || prev == b'_' {
                        continue;
                    }
                }
                let after = src[from..].trim_start();
                if let Some(text) = read_literal(after) {
                    found.push(text);
                }
            }
        }
        found
    }

    #[test]
    fn every_text_has_an_english_version() {
        let mut missing: Vec<String> = Vec::new();
        for (file, src) in SOURCES {
            // Les tests de ce fichier contiennent des exemples, pas des textes affichés.
            let src = if file == "i18n.rs" {
                src.split("#[cfg(test)]").next().unwrap_or(src)
            } else {
                src
            };
            for text in texts_in(src) {
                if en(&text).is_none() && !missing.contains(&text) {
                    missing.push(text);
                }
            }
        }
        // Textes choisis par le programme (énumérations, listes) : pas de `t("…")` direct.
        use crate::config::*;
        let mut extra: Vec<&str> = Vec::new();
        extra.extend(LayerKind::ALL.map(|k| k.label()));
        extra.extend(Effect::ALL.map(|e| e.label()));
        extra.extend(Effect::ALL.map(|e| e.help()));
        extra.extend(Trigger::ALL.map(|x| x.label()));
        extra.extend(Curve::ALL.map(|c| c.label()));
        extra.extend(Curve::ALL.map(|c| c.help()));
        extra.extend(AdsMode::ALL.map(|m| m.label()));
        extra.extend(Palette::ALL.map(|p| p.label()));
        extra.extend(Palette::ALL.map(|p| p.help()));
        extra.extend(ANIM_KEYS.map(|(_, n)| n));
        extra.extend(ARM_NAMES);
        for p in crate::presets::all() {
            extra.push(p.name);
            extra.push(p.group);
        }
        for text in extra {
            if en(text).is_none() && !missing.iter().any(|m| m == text) {
                missing.push(text.to_string());
            }
        }
        if !missing.is_empty() {
            let list: Vec<String> = missing
                .iter()
                .map(|m| format!("    ({m:?}, \"\"),"))
                .collect();
            panic!(
                "{} texte(s) sans traduction anglaise (à ajouter dans i18n_en.rs) :\n{}",
                missing.len(),
                list.join("\n")
            );
        }
    }

    #[test]
    fn translations_keep_the_same_holes() {
        let mut seen = std::collections::HashSet::new();
        for (fr, en) in crate::i18n_en::EN {
            assert!(seen.insert(*fr), "traduction en double : {fr:?}");
            assert!(!en.trim().is_empty(), "traduction vide : {fr:?}");
            let (a, b) = (holes(fr), holes(en));
            // `{}` dans l'ordre d'un côté, numérotés de l'autre : seul le nombre compte.
            assert_eq!(a.len(), b.len(), "trous différents : {fr:?} → {en:?}");
        }
    }

    #[test]
    fn holes_are_filled_in_order_or_by_number() {
        assert_eq!(fill("{} sur {}", &[&1, &"deux"]), "1 sur deux");
        assert_eq!(fill("{1} puis {0}", &[&"a", &"b"]), "b puis a");
        assert_eq!(fill("rien", &[&1]), "rien");
        assert_eq!(fill("{} et {}", &[&1]), "1 et {}");
        assert_eq!(fill("accolade { seule", &[&1]), "accolade { seule");
    }

    #[test]
    fn source_texts_are_read_like_the_compiler() {
        let src = "x = t(\"a\\\"b\"); hint(ui, t(\n    \"deux \\\n      lignes\",\n)); format(\"non\"); l.named(\"N\"); tf(\"{} px\", &[&1])";
        assert_eq!(texts_in(src), vec!["a\"b", "deux lignes", "{} px", "N"]);
    }
}
