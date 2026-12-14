//! Mire — réticule en overlay pour n'importe quel jeu.
//!
//! Deux modes dans le même exécutable :
//! - sans argument : l'overlay (icône de notification, raccourcis, dessin du réticule) ;
//! - `--settings` : la fenêtre de réglages, lancée à la demande par l'overlay ;
//! - `--mcp` : serveur MCP sur l'entrée / la sortie standard (pour un assistant IA) ;
//! - `--after-update` : relance après une mise à jour (attend la fin de l'ancienne version).

#![windows_subsystem = "windows"]

mod backup;
mod changelog;
mod config;
mod cs2;
mod i18n;
mod i18n_en;
mod icon;
mod mcp;
mod overlay;
mod presets;
mod render;
mod settings;
mod text;
mod uictl;
mod update;
mod valorant;
mod win;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);

    if has("--mcp") {
        mcp::run();
    } else if has("--settings") {
        settings::run();
    } else if has("--after-update") {
        win::wait_for_previous_instance();
        overlay::run(true);
    } else {
        let quiet = has("--autostart") || has("--no-settings");
        overlay::run(!quiet);
    }
}
