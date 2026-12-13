//! Mire — réticule en overlay pour n'importe quel jeu.
//!
//! Deux modes dans le même exécutable :
//! - sans argument : l'overlay (icône de notification, raccourcis, dessin du réticule) ;
//! - `--settings` : la fenêtre de réglages, lancée à la demande par l'overlay ;
//! - `--mcp` : serveur MCP sur l'entrée / la sortie standard (pour un assistant IA).

#![windows_subsystem = "windows"]

mod config;
mod icon;
mod mcp;
mod overlay;
mod presets;
mod render;
mod settings;
mod uictl;
mod valorant;
mod win;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);

    if has("--mcp") {
        mcp::run();
    } else if has("--settings") {
        settings::run();
    } else {
        let quiet = has("--autostart") || has("--no-settings");
        overlay::run(!quiet);
    }
}
