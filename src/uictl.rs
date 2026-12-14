//! Pilotage de la fenêtre de réglages par le serveur MCP : navigation et capture.
//!
//! Le serveur MCP dépose une demande dans un fichier du dossier temporaire ; la fenêtre
//! de réglages la lit, affiche la page demandée, se capture elle-même (sans toucher à
//! la souris ni au clavier) et dépose l'image et la réponse à côté.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct UiRequest {
    pub id: u64,
    /// editor, library, profiles, position ou options
    pub page: String,
    /// Profil à afficher (index), sinon le profil actif.
    pub profile: Option<usize>,
    /// Calque à sélectionner dans l'éditeur (index, 0 = calque du bas).
    pub layer: Option<usize>,
    /// Défilement vertical (en points) de la zone principale de la page.
    pub scroll: f32,
    /// Ouvre toutes les sections repliables.
    pub expand_all: bool,
    /// Ouvre le menu « + Ajouter » de l'éditeur.
    pub open_add_menu: bool,
    /// Bibliothèque : fait jouer l'animation de ce réticule comme s'il était survolé.
    pub hover_preset: Option<usize>,
    /// Fenêtre à afficher par-dessus : `news` (nouveautés), `wizard` (assistant de
    /// démarrage) ou `none` (ferme celle qui est ouverte).
    pub dialog: String,
    /// Étape de l'assistant (0 à 2).
    pub wizard_step: usize,
    /// Éditeur : calques sélectionnés ensemble (index).
    pub select_layers: Vec<usize>,
    /// Profils : texte de la recherche.
    pub search: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct UiResponse {
    pub id: u64,
    pub ok: bool,
    pub error: String,
    /// Chemin de l'image PNG.
    pub png: String,
    pub width: u32,
    pub height: u32,
}

fn dir() -> PathBuf {
    std::env::temp_dir()
}

pub fn request_path() -> PathBuf {
    dir().join("mire_ui_request.json")
}

pub fn response_path() -> PathBuf {
    dir().join("mire_ui_response.json")
}

pub fn capture_path() -> PathBuf {
    dir().join("mire_ui_capture.png")
}

/// Écrit un fichier en le remplaçant d'un coup (jamais lu à moitié écrit).
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    let mut last = Ok(());
    for _ in 0..5 {
        last = std::fs::rename(&tmp, path);
        if last.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    last
}
