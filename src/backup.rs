//! Sauvegardes automatiques de la configuration.
//!
//! Avant chaque séance de réglages (et de temps en temps pendant), Mire copie la
//! configuration dans un dossier `mire_backups` à côté du fichier, et garde les
//! dernières : un profil cassé ou supprimé par erreur se récupère en un clic.

use crate::config::Config;
use crate::i18n::tf;
use std::path::{Path, PathBuf};

/// Nombre de sauvegardes gardées.
pub const KEEP: usize = 10;
const PREFIX: &str = "mire_config_";
const DIR: &str = "mire_backups";

#[derive(Clone, Debug, PartialEq)]
pub struct Backup {
    pub path: PathBuf,
    /// Date et heure locales : (année, mois, jour, heure, minute).
    pub when: (u32, u32, u32, u32, u32),
    pub profiles: usize,
    pub layers: usize,
}

impl Backup {
    /// Date lisible, dans la langue de l'interface.
    pub fn label(&self) -> String {
        let (y, mo, d, h, mi) = self.when;
        tf(
            "{2}/{1}/{0} à {3}:{4}",
            &[
                &y,
                &format!("{mo:02}"),
                &format!("{d:02}"),
                &format!("{h:02}"),
                &format!("{mi:02}"),
            ],
        )
    }
}

pub fn dir() -> PathBuf {
    Config::path()
        .parent()
        .map(|d| d.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
        .join(DIR)
}

/// Date et heure locales, pour le nom du fichier : `2026-12-14_15-30-05`.
fn now_stamp() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut st = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut st) };
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    )
}

fn parse_stamp(name: &str) -> Option<(u32, u32, u32, u32, u32)> {
    let s = name.strip_prefix(PREFIX)?.strip_suffix(".json")?;
    let n: Vec<u32> = s
        .split(['-', '_'])
        .take(5)
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    (n.len() == 5).then(|| (n[0], n[1], n[2], n[3], n[4]))
}

/// Contenu identique, sans compter ce qui change tout seul (profil actif, réticule
/// affiché ou non, zoom de l'aperçu, suivi des versions).
pub fn same_content(a: &Config, b: &Config) -> bool {
    if a.profiles != b.profiles {
        return false;
    }
    let mut o = b.options.clone();
    o.visible = a.options.visible;
    o.preview_bg = a.options.preview_bg;
    o.preview_zoom = a.options.preview_zoom;
    o.last_seen_version = a.options.last_seen_version.clone();
    o.onboarded = a.options.onboarded;
    o.update_seen = a.options.update_seen.clone();
    a.options == o
}

pub fn load(path: &Path) -> Option<Config> {
    let mut c: Config = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    c.sanitize();
    Some(c)
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| parse_stamp(n).is_some())
        })
        .collect();
    // Le nom commence par la date : l'ordre alphabétique est l'ordre du temps.
    v.sort();
    v.reverse();
    v
}

fn list_in(dir: &Path) -> Vec<Backup> {
    files_in(dir)
        .into_iter()
        .filter_map(|path| {
            let when = parse_stamp(path.file_name()?.to_str()?)?;
            let c = load(&path)?;
            Some(Backup {
                path,
                when,
                profiles: c.profiles.len(),
                layers: c.profiles.iter().map(|p| p.layers.len()).sum(),
            })
        })
        .collect()
}

/// Sauvegardes existantes, la plus récente d'abord.
pub fn list() -> Vec<Backup> {
    list_in(&dir())
}

fn snapshot_in(dir: &Path, cfg: &Config, stamp: &str) -> Result<bool, String> {
    let files = files_in(dir);
    if let Some(last) = files.first().and_then(|p| load(p)) {
        if same_content(cfg, &last) {
            return Ok(false);
        }
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // Deux sauvegardes dans la même seconde : la plus récente remplace l'autre.
    let path = dir.join(format!("{PREFIX}{stamp}.json"));
    let json = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    for old in files_in(dir).into_iter().skip(KEEP) {
        let _ = std::fs::remove_file(old);
    }
    Ok(true)
}

/// Garde une copie de `cfg` si elle diffère de la dernière sauvegarde.
/// Renvoie `true` si une sauvegarde a été écrite.
pub fn snapshot(cfg: &Config) -> Result<bool, String> {
    snapshot_in(&dir(), cfg, &now_stamp())
}

/// À appeler avant qu'un outil extérieur à la fenêtre de réglages (le serveur MCP) ne
/// remplace la configuration : garde celle du fichier, au plus une fois toutes les
/// dix minutes pour qu'une série de petites modifications ne chasse pas les autres
/// sauvegardes.
pub fn before_external_change() {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let Ok(mut last) = LAST.lock() else { return };
    if last.is_some_and(|t| t.elapsed() < Duration::from_secs(600)) {
        return;
    }
    if !Config::path().exists() {
        return;
    }
    let current = Config::load();
    if current.options.backups {
        let _ = snapshot(&current);
        *last = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backups_are_kept_pruned_and_skipped_when_identical() {
        let dir = std::env::temp_dir().join(format!("mire_backup_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut c = Config::default();
        assert!(snapshot_in(&dir, &c, "2026-01-01_10-00-00").unwrap());
        // Rien n'a changé (ou seulement le profil actif) : pas de nouvelle copie.
        c.options.visible = !c.options.visible;
        assert!(!snapshot_in(&dir, &c, "2026-01-01_10-00-01").unwrap());
        for i in 0..(KEEP + 3) {
            c.profiles[0].name = format!("P{i}");
            assert!(snapshot_in(&dir, &c, &format!("2026-01-02_10-00-{i:02}")).unwrap());
        }
        let all = list_in(&dir);
        assert_eq!(all.len(), KEEP);
        // La plus récente d'abord, la plus ancienne effacée.
        assert_eq!(all[0].when, (2026, 1, 2, 10, 0));
        assert_eq!(
            load(&all[0].path).unwrap().profiles[0].name,
            format!("P{}", KEEP + 2)
        );
        assert!(all.iter().all(|b| b.when.2 == 2));
        assert_eq!(all[0].profiles, 1);
        assert_eq!(all[0].label(), "02/01/2026 à 10:00");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stamps_come_from_file_names() {
        assert_eq!(
            parse_stamp("mire_config_2026-12-14_15-30-05.json"),
            Some((2026, 12, 14, 15, 30))
        );
        assert_eq!(parse_stamp("mire_config.json"), None);
        assert_eq!(parse_stamp("autre.json"), None);
        assert!(parse_stamp(&format!("{PREFIX}{}.json", now_stamp())).is_some());
    }
}
