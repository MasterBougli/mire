//! Serveur MCP (Model Context Protocol) intégré : `mire.exe --mcp`.
//!
//! JSON-RPC 2.0 sur l'entrée / la sortie standard, un message par ligne. Il permet à
//! un assistant de lire et modifier les réticules, d'en obtenir un rendu (animations
//! comprises) et de capturer les pages de la fenêtre de réglages.
//!
//! Il ne fait que ce que fait l'interface : il lit et écrit `mire_config.json`
//! et prévient l'overlay. Aucun accès au jeu, à sa mémoire ou à ses entrées.

use crate::config::*;
use crate::presets;
use crate::render::{self, ImageCache, Input};
use crate::uictl::{self, UiRequest, UiResponse};
use crate::win;
use base64::Engine;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::time::{Duration, Instant};
use tiny_skia::{Color, FilterQuality, Pixmap, PixmapPaint, Rect, Transform};

const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "Mire dessine un réticule en overlay (fenêtre transparente, \
sans interaction avec le jeu). Un profil contient des calques (index 0 = calque du bas, \
dessiné en premier). Utilise render pour voir un réticule et ses animations, ui_screenshot \
pour voir l'interface. Les modifications sont enregistrées et appliquées tout de suite à \
l'overlay et à la fenêtre de réglages.";

pub fn run() {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(line) {
            Ok(Value::Array(batch)) => {
                for m in &batch {
                    if let Some(r) = handle(m) {
                        send(&mut out, &r);
                    }
                }
            }
            Ok(msg) => {
                if let Some(r) = handle(&msg) {
                    send(&mut out, &r);
                }
            }
            Err(e) => send(
                &mut out,
                &json!({"jsonrpc": "2.0", "id": null,
                        "error": {"code": -32700, "message": format!("JSON invalide : {e}")}}),
            ),
        }
    }
}

fn send(out: &mut impl Write, v: &Value) {
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

fn handle(msg: &Value) -> Option<Value> {
    let method = msg.get("method").and_then(Value::as_str)?;
    // Sans identifiant : notification, pas de réponse.
    let id = msg.get("id")?.clone();
    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
    let result = match method {
        "initialize" => Ok(initialize(&params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => Ok(call(&params)),
        "resources/list" => Ok(json!({ "resources": [] })),
        "prompts/list" => Ok(json!({ "prompts": [] })),
        _ => Err(format!("méthode inconnue : {method}")),
    };
    Some(match result {
        Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
        Err(m) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": m}}),
    })
}

fn initialize(params: &Value) -> Value {
    let asked = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or("");
    let version = if VERSIONS.contains(&asked) {
        asked
    } else {
        VERSIONS[1]
    };
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "mire", "title": "Mire", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

// ---------------------------------------------------------------------------
// Outils
// ---------------------------------------------------------------------------

fn profile_arg() -> Value {
    json!({ "type": ["integer", "string"],
            "description": "Index ou nom du profil (par défaut : le profil actif)." })
}

fn tools() -> Value {
    let layer_fields = "Champs d'un calque : name, visible, kind (Cross|Dot|Circle|Square|Triangle|\
Diamond|Chevron|Arc|Image), \
color [r,g,b], arm_colors (croix : [[r,g,b] ×4] pour une couleur par branche haut, droite, bas, \
gauche, ou null pour une seule couleur), opacity 0-1, thickness, length, gap, \
arms [haut,droite,bas,gauche] (booléens), \
size, radius, filled, round, outline, outline_thickness, outline_color, outline_opacity, \
glow (halo lumineux), glow_size (px), glow_opacity 0-1, glow_custom + glow_color [r,g,b] (halo \
d'une autre couleur que le calque), \
offset_x, offset_y, rotation (degrés), antialias, anim {effect (None|Spread|Move|Pulse|Rotate|\
Blink|Rainbow|Color|Appear|Disappear), trigger (Always|LeftHeld|RightHeld|KeyHeld), key (code de \
touche virtuelle Windows du déclencheur KeyHeld, ex. 17 Ctrl, 32 Espace, 16 Maj), amount, move_x, move_y \
(négatif = vers le haut), color [r,g,b] (couleur visée par l'effet Color), duration_ms, return_ms, \
delay_ms (temps de clic maintenu avant que \
l'effet démarre), curve (Smooth|Linear|Snap|Bounce), per_arm, arm_gap [4], arm_length [4], \
arm_dx [4], arm_dy [4] (déplacement de chaque branche, négatif = vers la gauche / le haut)}, \
extra_anims (liste d'animations de la même forme que anim, jouées en même temps : 3 au plus). \
Formes : Triangle (size = côté, pointe en haut, filled), Diamond (size = largeur, length = hauteur, \
filled), Chevron (size = largeur, length = hauteur, thickness, gap = distance de la pointe sous le \
centre), Arc (radius, thickness, segments = nombre d'arcs, arc_span = étendue de chaque arc en degrés). \
Branches dans l'ordre haut, droite, bas, gauche. Les tailles sont en pixels de l'écran.";
    json!([
        {
            "name": "get_state",
            "title": "État de Mire",
            "description": "Profils (avec le résumé de leurs calques), profil actif, visibilité, \
    options et processus en cours (overlay, réglages).",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "get_profile",
            "title": "Lire un profil",
            "description": format!("Renvoie le JSON complet d'un profil et de ses calques. {layer_fields}"),
            "inputSchema": { "type": "object", "properties": { "profile": profile_arg() } },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "list_presets",
            "title": "Bibliothèque",
            "description": "Liste les réticules prêts à l'emploi de la bibliothèque.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "render",
            "title": "Dessiner un réticule",
            "description": "Dessine un profil, un réticule de la bibliothèque ou des calques donnés, \
    pixel pour pixel comme l'overlay, agrandi. Plusieurs images côte à côte montrent l'animation : \
    frames = avancement de 0 (repos) à 1 (bouton maintenu jusqu'au bout). Les repères rouges \
    marquent le milieu exact de l'écran.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "profile": profile_arg(),
                    "preset": { "type": "string", "description": "Nom d'un réticule de la bibliothèque." },
                    "layers": { "type": "array", "items": { "type": "object" },
                                "description": "Calques à dessiner directement (même format que get_profile)." },
                    "frames": { "type": "array", "items": { "type": "number", "minimum": 0, "maximum": 1 },
                                "description": "Avancements de l'animation (défaut : [0, 0.5, 1] si animé, sinon [0])." },
                    "button": { "type": "string", "enum": ["left", "right", "key"],
                                "description": "Déclencheur maintenu pendant l'animation : left (clic gauche, \
    avec les touches des animations au clavier, par défaut), right (clic droit) ou key (touches seules)." },
                    "zoom": { "type": "integer", "minimum": 1, "maximum": 16, "description": "Agrandissement (défaut 6)." },
                    "background": { "type": "string", "enum": ["dark", "light", "checker"] }
                }
            },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "apply_preset",
            "title": "Appliquer un réticule de la bibliothèque",
            "description": "Remplace les calques du profil actif par ceux d'un réticule de la \
    bibliothèque, ou crée un nouveau profil avec (new_profile).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "new_profile": { "type": "boolean", "description": "Crée un nouveau profil et l'active." }
                },
                "required": ["name"]
            }
        },
        {
            "name": "update_layer",
            "title": "Modifier un calque",
            "description": format!("Modifie des champs d'un calque (fusion : seuls les champs donnés \
    changent, anim compris). {layer_fields}"),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "profile": profile_arg(),
                    "layer": { "type": "integer", "minimum": 0, "description": "Index du calque (0 = bas)." },
                    "changes": { "type": "object" }
                },
                "required": ["layer", "changes"]
            }
        },
        {
            "name": "add_layer",
            "title": "Ajouter un calque",
            "description": format!("Ajoute un calque au-dessus des autres. {layer_fields}"),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "profile": profile_arg(),
                    "kind": { "type": "string", "enum": ["Cross", "Dot", "Circle", "Square"] },
                    "changes": { "type": "object", "description": "Champs à régler tout de suite." }
                },
                "required": ["kind"]
            }
        },
        {
            "name": "move_layer",
            "title": "Déplacer un calque",
            "description": "Change l'ordre des calques : le calque passe à la place « to » \
    (0 = tout en bas, dessiné en premier ; le dernier index = tout en haut, dessiné par-dessus).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "profile": profile_arg(),
                    "layer": { "type": "integer", "minimum": 0 },
                    "to": { "type": "integer", "minimum": 0 }
                },
                "required": ["layer", "to"]
            }
        },
        {
            "name": "split_layer",
            "title": "Séparer les branches d'une croix",
            "description": "Remplace un calque croix par un calque par branche visible (même rendu), \
    pour régler la couleur, le contour, l'animation et l'ordre de chaque branche. \
    La branche du haut finit tout en haut.",
            "inputSchema": {
                "type": "object",
                "properties": { "profile": profile_arg(), "layer": { "type": "integer", "minimum": 0 } },
                "required": ["layer"]
            }
        },
        {
            "name": "remove_layer",
            "title": "Supprimer un calque",
            "description": "Supprime un calque d'un profil.",
            "inputSchema": {
                "type": "object",
                "properties": { "profile": profile_arg(), "layer": { "type": "integer", "minimum": 0 } },
                "required": ["layer"]
            },
            "annotations": { "destructiveHint": true }
        },
        {
            "name": "set_active_profile",
            "title": "Changer de profil",
            "description": "Active un profil (l'overlay l'affiche immédiatement).",
            "inputSchema": { "type": "object", "properties": { "profile": profile_arg() }, "required": ["profile"] }
        },
        {
            "name": "update_profile",
            "title": "Modifier un profil",
            "description": "Modifie le nom, le dossier (folder : range le profil dans ce dossier, \
    texte vide pour l'en sortir), les jeux associés (games : morceaux de titre de fenêtre \
    qui activent ce profil tout seul) ou le décalage (offset_x, offset_y en pixels) d'un profil.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "profile": profile_arg(),
                    "name": { "type": "string" },
                    "folder": { "type": "string" },
                    "games": { "type": "array", "items": { "type": "string" } },
                    "offset_x": { "type": "integer" },
                    "offset_y": { "type": "integer" }
                }
            }
        },
        {
            "name": "import_code",
            "title": "Importer un code de réticule",
            "description": "Importe un code de partage Mire (MIRE1:…) ou un code de réticule Valorant \
    (0;P;…) ou CS2 (CS… ou CSGO-…). Crée un nouveau profil et l'active, ou remplace les \
    calques du profil actif (replace).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "code": { "type": "string" },
                    "replace": { "type": "boolean", "description": "Remplace les calques du profil actif au lieu de créer un profil." }
                },
                "required": ["code"]
            }
        },
        {
            "name": "update_options",
            "title": "Modifier les options",
            "description": "Modifie les options générales (fusion des champs donnés). Champs : visible, \
    ads_mode (Off|Hold|Toggle|Swap), ads_profile (nom du profil affiché en visant avec Swap), \
    game_only (n'afficher le réticule que si le jeu est au premier plan), \
    game_titles (morceaux du titre de la fenêtre du jeu), weapon_keys_on, \
    weapon_keys ([{vk: code de touche virtuelle, ex. 49 pour « 1 », profile: nom du profil}]), \
    check_updates, show_profile_name (nom du profil affiché brièvement quand il change), \
    language (Auto|Fr|En), palette (Standard|RedGreen|BlueYellow|Contrast : pastilles de couleur \
    de l'éditeur), backups (sauvegardes automatiques), \
    start_with_windows, start_minimized, monitor. \
    Les jeux qui activent un profil tout seul se règlent par profil (champ « games » du profil).",
            "inputSchema": {
                "type": "object",
                "properties": { "changes": { "type": "object" } },
                "required": ["changes"]
            }
        },
        {
            "name": "set_visible",
            "title": "Afficher / masquer",
            "description": "Affiche ou masque le réticule de l'overlay.",
            "inputSchema": { "type": "object", "properties": { "visible": { "type": "boolean" } }, "required": ["visible"] }
        },
        {
            "name": "ui_screenshot",
            "title": "Capture de l'interface",
            "description": "Capture la fenêtre de réglages sur une page donnée (elle s'ouvre si besoin). \
    La fenêtre se capture elle-même : la souris et le clavier ne sont pas utilisés.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "page": { "type": "string", "enum": ["editor", "library", "profiles", "position", "options"] },
                    "profile": { "type": "integer", "minimum": 0, "description": "Active ce profil avant la capture." },
                    "layer": { "type": "integer", "minimum": 0, "description": "Calque sélectionné dans l'éditeur." },
                    "scroll": { "type": "number", "minimum": 0, "description": "Défilement de la zone principale (points)." },
                    "expand_all": { "type": "boolean", "description": "Déplie toutes les sections." },
                    "open_add_menu": { "type": "boolean", "description": "Ouvre le menu « + Ajouter »." },
                    "hover_preset": { "type": "integer", "minimum": 0, "description": "Bibliothèque : anime la vignette de ce réticule (index de list_presets), comme au survol." },
                    "select_layers": { "type": "array", "items": { "type": "integer", "minimum": 0 }, "description": "Éditeur : calques sélectionnés ensemble (réglages communs)." },
                    "search": { "type": "string", "description": "Profils : texte tapé dans la recherche." },
                    "dialog": { "type": "string", "enum": ["news", "wizard", "none"], "description": "Fenêtre affichée par-dessus : news (« Quoi de neuf »), wizard (assistant de démarrage), none (ferme celle qui est ouverte et retient qu'elle a été vue)." },
                    "wizard_step": { "type": "integer", "minimum": 0, "maximum": 2, "description": "Étape de l'assistant : 0 réticule, 1 jeu, 2 raccourcis." }
                },
                "required": ["page"]
            },
            "annotations": { "readOnlyHint": true }
        }
    ])
}

type ToolResult = Result<Vec<Value>, String>;

fn call(params: &Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let res: ToolResult = match name {
        "get_state" => get_state(),
        "get_profile" => get_profile(&args),
        "list_presets" => list_presets(),
        "render" => render_tool(&args),
        "apply_preset" => apply_preset(&args),
        "update_layer" => update_layer(&args),
        "add_layer" => add_layer(&args),
        "remove_layer" => remove_layer(&args),
        "move_layer" => move_layer(&args),
        "split_layer" => split_layer(&args),
        "set_active_profile" => set_active_profile(&args),
        "update_profile" => update_profile(&args),
        "set_visible" => set_visible(&args),
        "import_code" => import_code(&args),
        "update_options" => update_options(&args),
        "ui_screenshot" => ui_screenshot(&args),
        _ => Err(format!("outil inconnu : {name}")),
    };
    match res {
        Ok(content) => json!({ "content": content, "isError": false }),
        Err(e) => json!({ "content": [text(e)], "isError": true }),
    }
}

fn text(s: impl Into<String>) -> Value {
    json!({ "type": "text", "text": s.into() })
}

fn image(png: &[u8]) -> Value {
    json!({
        "type": "image",
        "data": base64::engine::general_purpose::STANDARD.encode(png),
        "mimeType": "image/png"
    })
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

// --- Configuration ----------------------------------------------------------

fn resolve_profile(cfg: &Config, v: Option<&Value>) -> Result<usize, String> {
    match v {
        None | Some(Value::Null) => Ok(cfg.active),
        Some(Value::Number(n)) => {
            let i = n.as_u64().ok_or("index de profil invalide")? as usize;
            if i < cfg.profiles.len() {
                Ok(i)
            } else {
                Err(format!(
                    "pas de profil n°{i} ({} profils)",
                    cfg.profiles.len()
                ))
            }
        }
        Some(Value::String(s)) => cfg
            .profiles
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(s.trim()))
            .ok_or_else(|| format!("profil « {s} » introuvable")),
        _ => Err("profil : index ou nom attendu".into()),
    }
}

fn layer_index(cfg: &Config, p: usize, args: &Value) -> Result<usize, String> {
    let i = args
        .get("layer")
        .and_then(Value::as_u64)
        .ok_or("layer (index du calque) manquant")? as usize;
    let n = cfg.profiles[p].layers.len();
    if i < n {
        Ok(i)
    } else {
        Err(format!("pas de calque n°{i} (le profil en a {n})"))
    }
}

/// Enregistre et prévient l'overlay ; la fenêtre de réglages suit le fichier.
///
/// Quand l'overlay tourne, c'est lui qui écrit le fichier : ce serveur peut être lancé
/// depuis une application empaquetée qui ne voit qu'une copie privée de %APPDATA%.
fn commit(mut cfg: Config) -> Result<Config, String> {
    cfg.sanitize();
    // L'overlay garde lui-même l'ancienne configuration avant d'enregistrer.
    if win::send_config_to_host(&cfg, true) {
        return Ok(cfg);
    }
    crate::backup::before_external_change();
    cfg.save()
        .map_err(|e| format!("enregistrement impossible : {e}"))?;
    win::post_host(win::WM_MIRE_RELOAD, 0);
    Ok(cfg)
}

fn layer_summary(i: usize, l: &Layer) -> Value {
    let anims: Vec<String> = l
        .active_anims()
        .map(|a| format!("{} — {}", a.effect.label(), a.trigger.label()))
        .collect();
    let anim = if anims.is_empty() {
        Value::Null
    } else {
        json!(anims.join(" + "))
    };
    json!({
        "index": i,
        "name": l.display_name(),
        "kind": l.kind,
        "visible": l.visible,
        "animation": anim,
    })
}

fn get_state() -> ToolResult {
    let cfg = Config::load();
    let profiles: Vec<Value> = cfg
        .profiles
        .iter()
        .enumerate()
        .map(|(i, p)| {
            json!({
                "index": i,
                "name": p.name,
                "folder": p.folder,
                "layers": p.layers.iter().enumerate().map(|(j, l)| layer_summary(j, l)).collect::<Vec<_>>(),
            })
        })
        .collect();
    let state = json!({
        "overlay_running": win::host_running(),
        "settings_open": !win::find_settings().is_null(),
        "visible": cfg.options.visible,
        "active_profile": cfg.active,
        "profiles": profiles,
        "options": {
            "monitor": cfg.options.monitor,
            "ads_mode": cfg.options.ads_mode,
            "ads_profile": cfg.options.ads_profile,
            "game_only": cfg.options.game_only,
            "game_titles": cfg.options.game_titles,
            "weapon_keys_on": cfg.options.weapon_keys_on,
            "weapon_keys": cfg.options.weapon_keys.iter().map(|k| json!({
                "key": vk_name(k.vk), "vk": k.vk, "profile": k.profile,
            })).collect::<Vec<_>>(),
            "check_updates": cfg.options.check_updates,
            "show_profile_name": cfg.options.show_profile_name,
            "start_with_windows": cfg.options.start_with_windows,
            "hotkeys": {
                "toggle": cfg.options.hotkeys.toggle.map(|h| h.label()),
                "next_profile": cfg.options.hotkeys.next_profile.map(|h| h.label()),
                "prev_profile": cfg.options.hotkeys.prev_profile.map(|h| h.label()),
                "open_settings": cfg.options.hotkeys.open_settings.map(|h| h.label()),
            }
        },
        "config_file": Config::path().to_string_lossy(),
    });
    Ok(vec![text(pretty(&state))])
}

fn get_profile(args: &Value) -> ToolResult {
    let cfg = Config::load();
    let p = resolve_profile(&cfg, args.get("profile"))?;
    let mut v = serde_json::to_value(&cfg.profiles[p]).map_err(|e| e.to_string())?;
    // Les images importées sont longues et inutiles ici.
    if let Some(layers) = v.get_mut("layers").and_then(Value::as_array_mut) {
        for l in layers {
            if let Some(s) = l.get_mut("image_png") {
                if s.as_str().is_some_and(|s| !s.is_empty()) {
                    *s = json!("(image PNG)");
                }
            }
        }
    }
    let valorant = match crate::valorant::export(&cfg.profiles[p]) {
        Ok((code, notes)) if notes.is_empty() => format!("Code Valorant : {code}"),
        Ok((code, notes)) => format!("Code Valorant : {code}\n({})", notes.join(" ")),
        Err(e) => format!("Pas exportable vers Valorant : {e}"),
    };
    let screen_h = crate::win::screen_height(&cfg.options.monitor);
    let cs2 = match crate::cs2::export(&cfg.profiles[p], screen_h) {
        Ok((code, notes)) if notes.is_empty() => format!("Code CS2 : {code}"),
        Ok((code, notes)) => format!("Code CS2 : {code}\n({})", notes.join(" ")),
        Err(e) => format!("Pas exportable vers CS2 : {e}"),
    };
    Ok(vec![text(format!(
        "Profil n°{p} :\n{}\n\n{valorant}\n{cs2}",
        pretty(&v)
    ))])
}

fn list_presets() -> ToolResult {
    let list: Vec<Value> = presets::all()
        .iter()
        .map(|p| {
            json!({
                "name": p.name,
                "group": p.group,
                "animated": p.animated(),
                "layers": p.layers.iter().enumerate().map(|(i, l)| layer_summary(i, l)).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(vec![text(pretty(&json!(list)))])
}

fn find_preset(name: &str) -> Result<presets::Preset, String> {
    let all = presets::all();
    let names: Vec<&str> = all.iter().map(|p| p.name).collect();
    let wanted = name.trim().to_lowercase();
    let idx = names
        .iter()
        .position(|n| n.to_lowercase() == wanted)
        .ok_or_else(|| {
            format!(
                "réticule « {name} » introuvable. Disponibles : {}",
                names.join(", ")
            )
        })?;
    Ok(all.into_iter().nth(idx).expect("index valide"))
}

fn apply_preset(args: &Value) -> ToolResult {
    let name = args
        .get("name")
        .and_then(Value::as_str)
        .ok_or("name manquant")?;
    let preset = find_preset(name)?;
    let mut cfg = Config::load();
    let new_profile = args
        .get("new_profile")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if new_profile {
        cfg.profiles.push(Profile {
            name: cfg.unique_profile_name(preset.name),
            layers: preset.layers.clone(),
            ..Default::default()
        });
        cfg.active = cfg.profiles.len() - 1;
    } else {
        cfg.profile_mut().layers = preset.layers.clone();
    }
    let cfg = commit(cfg)?;
    Ok(vec![text(format!(
        "« {} » appliqué au profil « {} » (n°{}).",
        preset.name,
        cfg.profile().name,
        cfg.active
    ))])
}

/// Fusionne `patch` dans `base` (objets imbriqués compris) en refusant les champs inconnus.
fn merge(base: &mut Value, patch: &Value, path: &str) -> Result<(), String> {
    let (Value::Object(b), Value::Object(p)) = (&mut *base, patch) else {
        *base = patch.clone();
        return Ok(());
    };
    for (k, v) in p {
        let Some(slot) = b.get_mut(k) else {
            let known: Vec<&String> = b.keys().collect();
            return Err(format!(
                "champ inconnu « {path}{k} ». Champs possibles : {}",
                known
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        };
        if slot.is_object() && v.is_object() {
            merge(slot, v, &format!("{path}{k}."))?;
        } else {
            *slot = v.clone();
        }
    }
    Ok(())
}

fn patched(layer: &Layer, changes: Option<&Value>) -> Result<Layer, String> {
    let Some(changes) = changes else {
        return Ok(layer.clone());
    };
    if !changes.is_object() {
        return Err("changes doit être un objet".into());
    }
    let mut v = serde_json::to_value(layer).map_err(|e| e.to_string())?;
    merge(&mut v, changes, "")?;
    serde_json::from_value(v).map_err(|e| format!("valeur invalide : {e}"))
}

fn update_layer(args: &Value) -> ToolResult {
    let mut cfg = Config::load();
    let p = resolve_profile(&cfg, args.get("profile"))?;
    let i = layer_index(&cfg, p, args)?;
    let new = patched(&cfg.profiles[p].layers[i], args.get("changes"))?;
    cfg.profiles[p].layers[i] = new;
    let cfg = commit(cfg)?;
    let v = serde_json::to_value(&cfg.profiles[p].layers[i]).map_err(|e| e.to_string())?;
    Ok(vec![text(format!(
        "Calque n°{i} du profil n°{p} mis à jour :\n{}",
        pretty(&v)
    ))])
}

fn add_layer(args: &Value) -> ToolResult {
    let mut cfg = Config::load();
    let p = resolve_profile(&cfg, args.get("profile"))?;
    let kind: LayerKind = serde_json::from_value(args.get("kind").cloned().unwrap_or(Value::Null))
        .map_err(|_| "kind : Cross, Dot, Circle ou Square")?;
    let layer = patched(&Layer::new(kind), args.get("changes"))?;
    cfg.profiles[p].layers.push(layer);
    let i = cfg.profiles[p].layers.len() - 1;
    commit(cfg)?;
    Ok(vec![text(format!(
        "Calque ajouté au profil n°{p} (index {i})."
    ))])
}

fn remove_layer(args: &Value) -> ToolResult {
    let mut cfg = Config::load();
    let p = resolve_profile(&cfg, args.get("profile"))?;
    let i = layer_index(&cfg, p, args)?;
    let l = cfg.profiles[p].layers.remove(i);
    commit(cfg)?;
    Ok(vec![text(format!(
        "Calque « {} » supprimé.",
        l.display_name()
    ))])
}

fn move_layer(args: &Value) -> ToolResult {
    let mut cfg = Config::load();
    let p = resolve_profile(&cfg, args.get("profile"))?;
    let i = layer_index(&cfg, p, args)?;
    let layers = &mut cfg.profiles[p].layers;
    let to = args
        .get("to")
        .and_then(Value::as_u64)
        .ok_or("to (nouvelle place) manquant")?
        .min(layers.len() as u64 - 1) as usize;
    let l = layers.remove(i);
    let name = l.display_name();
    layers.insert(to, l);
    let n = layers.len();
    commit(cfg)?;
    let place = if to + 1 == n {
        "tout en haut".to_string()
    } else if to == 0 {
        "tout en bas".to_string()
    } else {
        format!("à la place n°{to}")
    };
    Ok(vec![text(format!("Calque « {name} » déplacé {place}."))])
}

fn split_layer(args: &Value) -> ToolResult {
    let mut cfg = Config::load();
    let p = resolve_profile(&cfg, args.get("profile"))?;
    let i = layer_index(&cfg, p, args)?;
    let layers = &mut cfg.profiles[p].layers;
    if layers[i].kind != LayerKind::Cross {
        return Err("seule une croix peut être séparée en branches".into());
    }
    let parts = layers[i].split_arms();
    if parts.len() < 2 {
        return Err("cette croix n'a qu'une branche visible".into());
    }
    let names: Vec<String> = parts.iter().map(Layer::display_name).collect();
    let n = parts.len();
    layers.splice(i..=i, parts);
    commit(cfg)?;
    Ok(vec![text(format!(
        "Croix séparée en {n} calques (n°{i} à n°{}, du bas vers le haut) : {}.",
        i + n - 1,
        names.join(", ")
    ))])
}

fn set_active_profile(args: &Value) -> ToolResult {
    let mut cfg = Config::load();
    let p = resolve_profile(&cfg, args.get("profile"))?;
    cfg.active = p;
    let cfg = commit(cfg)?;
    Ok(vec![text(format!(
        "Profil actif : « {} » (n°{p}).",
        cfg.profile().name
    ))])
}

fn update_profile(args: &Value) -> ToolResult {
    let mut cfg = Config::load();
    let p = resolve_profile(&cfg, args.get("profile"))?;
    let mut changed = Vec::new();
    if let Some(name) = args.get("name").and_then(Value::as_str) {
        let name = name.trim();
        if name.is_empty() {
            return Err("le nom ne peut pas être vide".into());
        }
        let old = cfg.profiles[p].name.clone();
        cfg.profiles[p].name = name.to_string();
        cfg.rename_profile_refs(&old, name);
        changed.push("nom");
    }
    if let Some(folder) = args.get("folder").and_then(Value::as_str) {
        cfg.profiles[p].folder = folder.trim().to_string();
        changed.push("dossier");
    }
    if let Some(v) = args.get("games") {
        let games: Vec<String> =
            serde_json::from_value(v.clone()).map_err(|_| "games : liste de textes attendue")?;
        cfg.profiles[p].games = games
            .into_iter()
            .map(|g| g.trim().to_string())
            .filter(|g| !g.is_empty())
            .collect();
        changed.push("jeux associés");
    }
    for (key, slot) in [("offset_x", 0), ("offset_y", 1)] {
        if let Some(v) = args.get(key) {
            let n = v.as_i64().ok_or(format!("{key} : nombre entier attendu"))? as i32;
            let pr = &mut cfg.profiles[p];
            if slot == 0 {
                pr.offset_x = n;
            } else {
                pr.offset_y = n;
            }
            changed.push(if slot == 0 {
                "décalage X"
            } else {
                "décalage Y"
            });
        }
    }
    if changed.is_empty() {
        return Err("rien à modifier : donne name, folder, games, offset_x ou offset_y".into());
    }
    let cfg = commit(cfg)?;
    let pr = &cfg.profiles[p];
    Ok(vec![text(format!(
        "Profil n°{p} « {} » modifié ({}). Jeux associés : {}.",
        pr.name,
        changed.join(", "),
        if pr.games.is_empty() {
            "aucun".to_string()
        } else {
            pr.games.join(", ")
        }
    ))])
}

fn set_visible(args: &Value) -> ToolResult {
    let visible = args
        .get("visible")
        .and_then(Value::as_bool)
        .ok_or("visible manquant")?;
    let mut cfg = Config::load();
    cfg.options.visible = visible;
    commit(cfg)?;
    Ok(vec![text(if visible {
        "Réticule affiché."
    } else {
        "Réticule masqué."
    })])
}

fn import_code(args: &Value) -> ToolResult {
    let code = args
        .get("code")
        .and_then(Value::as_str)
        .ok_or("code manquant")?;
    let replace = args
        .get("replace")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut cfg = Config::load();
    let screen_h = crate::win::screen_height(&cfg.options.monitor);
    let (profile, notes) = Profile::from_any_code_with_notes(code, screen_h)?;
    let n = profile.layers.len();
    let msg = if replace {
        cfg.profile_mut().layers = profile.layers;
        format!(
            "{n} calque(s) importé(s) dans le profil « {} ».",
            cfg.profile().name
        )
    } else {
        let mut profile = profile;
        profile.name = cfg.unique_profile_name(&profile.name);
        let name = profile.name.clone();
        cfg.profiles.push(profile);
        cfg.active = cfg.profiles.len() - 1;
        format!("Profil « {name} » créé ({n} calque(s)) et activé.")
    };
    commit(cfg)?;
    let msg = if notes.is_empty() {
        msg
    } else {
        format!("{msg}\nRemarques : {}", notes.join(" "))
    };
    Ok(vec![text(msg)])
}

fn update_options(args: &Value) -> ToolResult {
    let changes = args.get("changes").ok_or("changes manquant")?;
    if !changes.is_object() {
        return Err("changes doit être un objet".into());
    }
    let mut cfg = Config::load();
    let mut v = serde_json::to_value(&cfg.options).map_err(|e| e.to_string())?;
    merge(&mut v, changes, "")?;
    cfg.options = serde_json::from_value(v).map_err(|e| format!("valeur invalide : {e}"))?;
    let cfg = commit(cfg)?;
    let mut v = serde_json::to_value(&cfg.options).map_err(|e| e.to_string())?;
    if let Some(o) = v.as_object_mut() {
        o.remove("hotkeys");
    }
    Ok(vec![text(format!(
        "Options mises à jour :\n{}",
        pretty(&v)
    ))])
}

// --- Rendu ------------------------------------------------------------------

fn render_tool(args: &Value) -> ToolResult {
    let (layers, label) = if let Some(v) = args.get("layers") {
        let layers: Vec<Layer> =
            serde_json::from_value(v.clone()).map_err(|e| format!("layers invalide : {e}"))?;
        (layers, "calques fournis".to_string())
    } else if let Some(name) = args.get("preset").and_then(Value::as_str) {
        let p = find_preset(name)?;
        let label = format!("réticule « {} » de la bibliothèque", p.name);
        (p.layers, label)
    } else {
        let cfg = Config::load();
        let p = resolve_profile(&cfg, args.get("profile"))?;
        let prof = &cfg.profiles[p];
        (prof.layers.clone(), format!("profil « {} »", prof.name))
    };
    let animated = render::has_animation(&layers);
    let frames: Vec<f32> = match args.get("frames").and_then(Value::as_array) {
        Some(a) if !a.is_empty() => a
            .iter()
            .filter_map(Value::as_f64)
            .map(|f| (f as f32).clamp(0.0, 1.0))
            .take(8)
            .collect(),
        _ if animated => vec![0.0, 0.5, 1.0],
        _ => vec![0.0],
    };
    let button = args.get("button").and_then(Value::as_str).unwrap_or("left");
    let keys = Input::all(true).keys;
    let input = match button {
        "right" => Input {
            right: true,
            ..Default::default()
        },
        "key" => Input {
            keys,
            ..Default::default()
        },
        _ => Input {
            left: true,
            keys,
            ..Default::default()
        },
    };
    let zoom = args
        .get("zoom")
        .and_then(Value::as_u64)
        .unwrap_or(6)
        .clamp(1, 16) as u32;
    let bg = args
        .get("background")
        .and_then(Value::as_str)
        .unwrap_or("dark");

    let png = render_strip(&layers, &frames, input, zoom, bg)?;
    let n = render::canvas_size(&layers);
    let steps: Vec<String> = frames
        .iter()
        .map(|f| format!("{:.0} %", f * 100.0))
        .collect();
    let mut info = format!(
        "Rendu du {label} : canevas {n}×{n} px à l'écran, agrandi ×{zoom}. \
Repères rouges : milieu exact de l'écran."
    );
    if frames.len() > 1 {
        info.push_str(&format!(
            " Images de gauche à droite : avancement {} ({} maintenu).",
            steps.join(", "),
            match button {
                "right" => "clic droit",
                "key" => "touches des animations",
                _ => "clic gauche et touches des animations",
            }
        ));
    }
    Ok(vec![image(&png), text(info)])
}

fn bg_color(bg: &str) -> Color {
    match bg {
        "light" => Color::from_rgba8(206, 212, 222, 255),
        _ => Color::from_rgba8(12, 14, 18, 255),
    }
}

fn render_strip(
    layers: &[Layer],
    frames: &[f32],
    input: Input,
    zoom: u32,
    bg: &str,
) -> Result<Vec<u8>, String> {
    let mut cache = ImageCache::default();
    let n = render::canvas_size(layers);
    let cell = n * zoom;
    let pad = 10u32;
    let k = frames.len() as u32;
    let (w, h) = (k * cell + (k + 1) * pad, cell + 2 * pad);
    let mut out = Pixmap::new(w, h).ok_or("image trop grande")?;
    out.fill(Color::from_rgba8(30, 34, 42, 255));
    let mut tick = tiny_skia::Paint::default();
    tick.set_color_rgba8(240, 70, 70, 255);
    let mut sq = tiny_skia::Paint::default();
    sq.set_color_rgba8(150, 156, 168, 255);

    for (j, &p) in frames.iter().enumerate() {
        let x0 = pad + j as u32 * (cell + pad);
        let y0 = pad;
        let r = Rect::from_xywh(x0 as f32, y0 as f32, cell as f32, cell as f32).ok_or("taille")?;
        if bg == "checker" {
            let mut light = tiny_skia::Paint::default();
            light.set_color_rgba8(200, 204, 212, 255);
            out.fill_rect(r, &light, Transform::identity(), None);
            let s = (4 * zoom) as f32;
            let cells = (cell as f32 / s).ceil() as u32;
            for cy in 0..cells {
                for cx in 0..cells {
                    if (cx + cy) % 2 == 0 {
                        continue;
                    }
                    let q =
                        Rect::from_xywh(x0 as f32 + cx as f32 * s, y0 as f32 + cy as f32 * s, s, s)
                            .and_then(|q| q.intersect(&r));
                    if let Some(q) = q {
                        out.fill_rect(q, &sq, Transform::identity(), None);
                    }
                }
            }
        } else {
            let mut paint = tiny_skia::Paint::default();
            paint.set_color(bg_color(bg));
            out.fill_rect(r, &paint, Transform::identity(), None);
        }
        let fx = render::fx_at(layers, input, p);
        let pm = render::render_sized(layers, Some(&fx), &mut cache, n);
        out.draw_pixmap(
            0,
            0,
            pm.as_ref(),
            &PixmapPaint {
                quality: FilterQuality::Nearest,
                ..Default::default()
            },
            Transform::from_translate(x0 as f32, y0 as f32).pre_scale(zoom as f32, zoom as f32),
            None,
        );
        // Repères du milieu exact de l'écran (coin entre les pixels n/2 - 1 et n/2).
        let mid = (n / 2 * zoom) as f32;
        let len = (pad - 3) as f32;
        for q in [
            Rect::from_xywh(x0 as f32 + mid - 1.0, y0 as f32 - len - 1.0, 2.0, len),
            Rect::from_xywh(x0 as f32 + mid - 1.0, (y0 + cell) as f32 + 1.0, 2.0, len),
            Rect::from_xywh(x0 as f32 - len - 1.0, y0 as f32 + mid - 1.0, len, 2.0),
            Rect::from_xywh((x0 + cell) as f32 + 1.0, y0 as f32 + mid - 1.0, len, 2.0),
        ]
        .into_iter()
        .flatten()
        {
            out.fill_rect(q, &tick, Transform::identity(), None);
        }
    }
    out.encode_png().map_err(|e| e.to_string())
}

// --- Capture de l'interface -------------------------------------------------

fn ui_screenshot(args: &Value) -> ToolResult {
    let page = args.get("page").and_then(Value::as_str).unwrap_or("editor");
    if !["editor", "library", "profiles", "position", "options"].contains(&page) {
        return Err(format!("page inconnue : {page}"));
    }
    // 1. Fenêtre de réglages ouverte et non réduite.
    if win::find_settings().is_null() {
        if !win::post_host(win::WM_MIRE_OPEN_SETTINGS, 0) {
            win::spawn_self("--settings");
        }
        let t = Instant::now();
        while win::find_settings().is_null() {
            if t.elapsed() > Duration::from_secs(10) {
                return Err("la fenêtre de réglages ne s'est pas ouverte".into());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        std::thread::sleep(Duration::from_millis(700));
    }
    win::restore_without_focus(win::find_settings());

    // 2. Demande.
    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1);
    let req = UiRequest {
        id,
        page: page.to_string(),
        profile: args
            .get("profile")
            .and_then(Value::as_u64)
            .map(|v| v as usize),
        layer: args
            .get("layer")
            .and_then(Value::as_u64)
            .map(|v| v as usize),
        scroll: args.get("scroll").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        expand_all: args
            .get("expand_all")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        open_add_menu: args
            .get("open_add_menu")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        hover_preset: args
            .get("hover_preset")
            .and_then(Value::as_u64)
            .map(|v| v as usize),
        dialog: args
            .get("dialog")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        wizard_step: args.get("wizard_step").and_then(Value::as_u64).unwrap_or(0) as usize,
        select_layers: args
            .get("select_layers")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_u64)
                    .map(|v| v as usize)
                    .collect()
            })
            .unwrap_or_default(),
        search: args
            .get("search")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
    };
    let _ = std::fs::remove_file(uictl::response_path());
    let json = serde_json::to_vec(&req).map_err(|e| e.to_string())?;
    uictl::write_atomic(&uictl::request_path(), &json).map_err(|e| e.to_string())?;

    // 3. Réponse.
    let t = Instant::now();
    let resp = loop {
        if let Ok(bytes) = std::fs::read(uictl::response_path()) {
            if let Ok(r) = serde_json::from_slice::<UiResponse>(&bytes) {
                if r.id == id || r.id == 0 {
                    break r;
                }
            }
        }
        if t.elapsed() > Duration::from_secs(10) {
            let _ = std::fs::remove_file(uictl::request_path());
            return Err("pas de réponse de la fenêtre de réglages".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    if !resp.ok {
        return Err(format!("capture impossible : {}", resp.error));
    }
    let png = std::fs::read(&resp.png).map_err(|e| e.to_string())?;
    Ok(vec![
        image(&png),
        text(format!(
            "Page « {page} » ({}×{} px){}{}.",
            resp.width,
            resp.height,
            if req.expand_all {
                ", sections dépliées"
            } else {
                ""
            },
            if req.scroll > 0.0 {
                format!(", défilement {} pt", req.scroll)
            } else {
                String::new()
            }
        )),
    ])
}
