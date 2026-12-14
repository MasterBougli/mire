//! Nouveautés de chaque version, affichées après une mise à jour.
//!
//! Le texte vient de `CHANGELOG.md` (et `CHANGELOG.en.md`), inclus dans l'exécutable :
//! les mêmes fichiers servent aux notes de version publiées sur GitHub.

const FR: &str = include_str!("../CHANGELOG.md");
const EN: &str = include_str!("../CHANGELOG.en.md");

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub version: String,
    pub items: Vec<String>,
}

fn parse(text: &str) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if let Some(v) = line.strip_prefix("## ") {
            out.push(Entry {
                version: v.trim().to_string(),
                items: Vec::new(),
            });
        } else if let Some(item) = line.strip_prefix("- ") {
            if let Some(e) = out.last_mut() {
                e.items.push(item.trim().to_string());
            }
        } else if !line.trim().is_empty() && !line.starts_with('#') {
            // Suite de la ligne précédente.
            if let Some(last) = out.last_mut().and_then(|e| e.items.last_mut()) {
                last.push(' ');
                last.push_str(line.trim());
            }
        }
    }
    out
}

/// Toutes les versions, la plus récente d'abord, dans la langue de l'interface.
pub fn entries() -> Vec<Entry> {
    parse(if crate::i18n::english() { EN } else { FR })
}

/// Nouveautés à montrer à quelqu'un qui a vu la version `last_seen` : les versions
/// plus récentes, ou seulement la dernière si on ne sait pas d'où il vient.
pub fn since(last_seen: &str) -> Vec<Entry> {
    let all = entries();
    if last_seen.trim().is_empty() {
        return all.into_iter().take(1).collect();
    }
    all.into_iter()
        .filter(|e| crate::update::is_newer(&e.version, last_seen))
        .collect()
}

/// Nouveautés d'une version publiée, lues dans les notes de la page GitHub : la partie
/// entre les marqueurs de langue que le fichier de publication y place.
pub fn from_release_notes(body: &str, english: bool) -> Vec<String> {
    let (start, end) = if english {
        ("<!-- mire:en -->", "<!-- mire:fin -->")
    } else {
        ("<!-- mire:fr -->", "<!-- mire:en -->")
    };
    let Some(a) = body.find(start) else {
        return Vec::new();
    };
    let rest = &body[a + start.len()..];
    let part = rest.find(end).map_or(rest, |b| &rest[..b]);
    part.lines()
        .filter_map(|l| l.trim().strip_prefix("- "))
        .map(|l| l.trim().chars().take(300).collect::<String>())
        .filter(|l| !l.is_empty())
        .take(20)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_current_version_has_its_news_in_both_languages() {
        let v = env!("CARGO_PKG_VERSION");
        let (fr, en) = (parse(FR), parse(EN));
        assert_eq!(
            fr[0].version, v,
            "CHANGELOG.md commence par la version en cours"
        );
        assert_eq!(en[0].version, v);
        assert!(fr[0].items.len() >= 3);
        // Les deux langues annoncent les mêmes versions, avec autant de lignes.
        assert_eq!(fr.len(), en.len());
        for (a, b) in fr.iter().zip(&en) {
            assert_eq!(a.version, b.version);
            assert_eq!(a.items.len(), b.items.len(), "version {}", a.version);
        }
    }

    #[test]
    fn only_newer_versions_are_announced() {
        let all = entries();
        assert_eq!(since("").len(), 1);
        assert_eq!(since(env!("CARGO_PKG_VERSION")).len(), 0);
        assert_eq!(since("0.0.1").len(), all.len());
        let news = since("1.2.0");
        assert!(
            news.iter()
                .all(|e| crate::update::is_newer(&e.version, "1.2.0"))
        );
        assert!(news.iter().any(|e| e.version == "1.3.0"));
    }

    #[test]
    fn release_notes_are_read_between_the_markers() {
        let body = "<!-- mire:fr -->\n### Nouveautés\n- Un\n- Deux\n<!-- mire:en -->\n### What's new\n- One\n<!-- mire:fin -->\nInstallation…\n- pas une nouveauté";
        assert_eq!(from_release_notes(body, false), vec!["Un", "Deux"]);
        assert_eq!(from_release_notes(body, true), vec!["One"]);
        assert!(from_release_notes("rien", false).is_empty());
    }
}
