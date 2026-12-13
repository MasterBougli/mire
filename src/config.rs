//! Modèle de données : calques, profils, options et persistance JSON.

use base64::Engine;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub type Rgb = [u8; 3];

pub const WHITE: Rgb = [255, 255, 255];
pub const BLACK: Rgb = [0, 0, 0];
pub const GREEN: Rgb = [0, 255, 0];
pub const YELLOW_GREEN: Rgb = [127, 255, 0];
pub const GREEN_YELLOW: Rgb = [223, 255, 0];
pub const YELLOW: Rgb = [255, 255, 0];
pub const CYAN: Rgb = [0, 255, 255];
pub const PINK: Rgb = [255, 0, 255];
pub const RED: Rgb = [255, 40, 40];

/// Couleurs proposées en accès rapide dans l'éditeur.
pub const SWATCHES: [Rgb; 9] = [
    WHITE,
    GREEN,
    YELLOW_GREEN,
    GREEN_YELLOW,
    YELLOW,
    CYAN,
    PINK,
    RED,
    BLACK,
];

// ---------------------------------------------------------------------------
// Calques
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LayerKind {
    #[default]
    Cross,
    Dot,
    Circle,
    Square,
    Image,
}

impl LayerKind {
    pub const ALL: [LayerKind; 5] = [
        LayerKind::Cross,
        LayerKind::Dot,
        LayerKind::Circle,
        LayerKind::Square,
        LayerKind::Image,
    ];
    pub fn label(self) -> &'static str {
        match self {
            LayerKind::Cross => "Croix",
            LayerKind::Dot => "Point",
            LayerKind::Circle => "Cercle",
            LayerKind::Square => "Carré",
            LayerKind::Image => "Image",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Effect {
    #[default]
    None,
    Spread,
    Move,
    Pulse,
    Rotate,
    Blink,
    Rainbow,
    Appear,
    Disappear,
}

impl Effect {
    pub const ALL: [Effect; 9] = [
        Effect::None,
        Effect::Spread,
        Effect::Move,
        Effect::Pulse,
        Effect::Rotate,
        Effect::Blink,
        Effect::Rainbow,
        Effect::Appear,
        Effect::Disappear,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Effect::None => "Aucune",
            Effect::Spread => "Écartement",
            Effect::Move => "Déplacement",
            Effect::Pulse => "Pulsation",
            Effect::Rotate => "Rotation",
            Effect::Blink => "Clignotement",
            Effect::Rainbow => "Arc-en-ciel",
            Effect::Appear => "Apparition",
            Effect::Disappear => "Disparition",
        }
    }
    pub fn help(self) -> &'static str {
        match self {
            Effect::None => "Le calque reste fixe.",
            Effect::Spread => {
                "Les branches (ou le rayon) s'écartent puis reviennent, comme l'imprécision au tir."
            }
            Effect::Move => "Le calque se décale de X / Y pixels puis revient à sa place.",
            Effect::Pulse => "Le calque grossit puis revient à sa taille normale.",
            Effect::Rotate => "Le calque tourne sur lui-même.",
            Effect::Blink => "Le calque clignote.",
            Effect::Rainbow => "La couleur du calque fait le tour du cercle chromatique.",
            Effect::Appear => "Le calque n'est visible que pendant le déclencheur.",
            Effect::Disappear => "Le calque disparaît pendant le déclencheur.",
        }
    }
    /// Effets qui ont besoin d'un déclencheur « maintenu » pour avoir du sens.
    pub fn needs_hold(self) -> bool {
        matches!(self, Effect::Appear | Effect::Disappear)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Trigger {
    Always,
    #[default]
    LeftHeld,
    RightHeld,
    /// Touche du clavier maintenue (champ `key` de l'animation).
    KeyHeld,
}

impl Trigger {
    pub const ALL: [Trigger; 4] = [
        Trigger::Always,
        Trigger::LeftHeld,
        Trigger::RightHeld,
        Trigger::KeyHeld,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Trigger::Always => "En boucle (permanent)",
            Trigger::LeftHeld => "Clic gauche maintenu (tir)",
            Trigger::RightHeld => "Clic droit maintenu (visée)",
            Trigger::KeyHeld => "Touche maintenue (clavier)",
        }
    }
}

/// Touches proposées pour déclencher une animation, avec leur usage habituel en jeu.
pub const ANIM_KEYS: [(u32, &str); 5] = [
    (0x11, "Ctrl (s'accroupir)"),
    (0x20, "Espace (sauter)"),
    (0x10, "Maj (marcher)"),
    (0x12, "Alt"),
    (0x52, "R (recharger)"),
];

/// Forme de la courbe d'animation (comment l'effet monte puis revient).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Curve {
    #[default]
    Smooth,
    Linear,
    Snap,
    Bounce,
}

impl Curve {
    pub const ALL: [Curve; 4] = [Curve::Smooth, Curve::Linear, Curve::Snap, Curve::Bounce];
    pub fn label(self) -> &'static str {
        match self {
            Curve::Smooth => "Douce",
            Curve::Linear => "Linéaire",
            Curve::Snap => "Coup sec",
            Curve::Bounce => "Rebond",
        }
    }
    pub fn help(self) -> &'static str {
        match self {
            Curve::Smooth => "Démarre et s'arrête en douceur.",
            Curve::Linear => "Vitesse constante.",
            Curve::Snap => "Part très vite puis ralentit, comme un coup de recul.",
            Curve::Bounce => "Dépasse légèrement la cible puis revient, comme un ressort.",
        }
    }
    /// Valeur maximale atteinte par la courbe (le rebond dépasse 1).
    pub fn max_value(self) -> f32 {
        if self == Curve::Bounce { 1.1 } else { 1.0 }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Animation {
    pub effect: Effect,
    pub trigger: Trigger,
    /// Écartement : pixels. Pulsation : pourcentage. Rotation : degrés / seconde.
    pub amount: f32,
    pub move_x: f32,
    pub move_y: f32,
    /// Montée (déclencheur maintenu) ou aller (boucle), en ms. Période pour clignotement / arc-en-ciel.
    pub duration_ms: f32,
    /// Retour (déclencheur relâché) ou retour de boucle, en ms.
    pub return_ms: f32,
    /// Écartement réglé branche par branche (calques « Croix » uniquement).
    pub per_arm: bool,
    /// Écart ajouté à chaque branche à pleine intensité : haut, droite, bas, gauche (px).
    pub arm_gap: [f32; 4],
    /// Longueur ajoutée à chaque branche à pleine intensité : haut, droite, bas, gauche (px).
    pub arm_length: [f32; 4],
    /// Déplacement horizontal de chaque branche à pleine intensité (px, + = vers la droite).
    pub arm_dx: [f32; 4],
    /// Déplacement vertical de chaque branche à pleine intensité (px, + = vers le bas).
    pub arm_dy: [f32; 4],
    pub curve: Curve,
    /// Temps pendant lequel le bouton doit rester enfoncé avant que l'effet démarre (ms).
    pub delay_ms: f32,
    /// Touche du déclencheur « touche maintenue » (code de touche virtuelle Windows).
    pub key: u32,
}

impl Default for Animation {
    fn default() -> Self {
        Self {
            effect: Effect::None,
            trigger: Trigger::LeftHeld,
            amount: 6.0,
            move_x: 0.0,
            move_y: 12.0,
            duration_ms: 150.0,
            return_ms: 250.0,
            per_arm: false,
            arm_gap: [6.0; 4],
            arm_length: [0.0; 4],
            arm_dx: [0.0; 4],
            arm_dy: [0.0; 4],
            curve: Curve::Smooth,
            delay_ms: 0.0,
            key: 0x11,
        }
    }
}

/// Noms des branches, dans l'ordre utilisé partout : haut, droite, bas, gauche.
pub const ARM_NAMES: [&str; 4] = ["Haut", "Droite", "Bas", "Gauche"];

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub kind: LayerKind,
    pub color: Rgb,
    /// Couleur propre à chaque branche d'une croix (haut, droite, bas, gauche).
    /// Absente : toutes les branches prennent `color`.
    pub arm_colors: Option<[Rgb; 4]>,
    pub opacity: f32,
    /// Épaisseur des branches (croix) ou du trait (cercle / carré).
    pub thickness: f32,
    /// Longueur des branches (croix).
    pub length: f32,
    /// Écart entre le centre et le début des branches (croix).
    pub gap: f32,
    /// Branches affichées : haut, droite, bas, gauche.
    pub arms: [bool; 4],
    /// Taille du point ou côté du carré.
    pub size: f32,
    pub radius: f32,
    pub filled: bool,
    pub round: bool,
    /// Échelle de l'image en pourcentage.
    pub image_scale: f32,
    /// Image PNG encodée en base64 (intégrée pour que les profils restent portables).
    pub image_png: String,
    pub image_w: u32,
    pub image_h: u32,
    pub outline: bool,
    pub outline_thickness: f32,
    pub outline_color: Rgb,
    pub outline_opacity: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub rotation: f32,
    pub antialias: bool,
    pub anim: Animation,
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            name: String::new(),
            visible: true,
            kind: LayerKind::Cross,
            color: WHITE,
            arm_colors: None,
            opacity: 1.0,
            thickness: 2.0,
            length: 6.0,
            gap: 4.0,
            arms: [true; 4],
            size: 4.0,
            radius: 10.0,
            filled: false,
            round: false,
            image_scale: 100.0,
            image_png: String::new(),
            image_w: 0,
            image_h: 0,
            outline: true,
            outline_thickness: 1.0,
            outline_color: BLACK,
            outline_opacity: 0.6,
            offset_x: 0.0,
            offset_y: 0.0,
            rotation: 0.0,
            antialias: false,
            anim: Animation::default(),
        }
    }
}

impl Layer {
    pub fn new(kind: LayerKind) -> Self {
        let mut l = Layer {
            kind,
            name: kind.label().to_string(),
            ..Default::default()
        };
        match kind {
            LayerKind::Cross => {}
            LayerKind::Dot => l.size = 4.0,
            LayerKind::Circle => {
                l.radius = 10.0;
                l.thickness = 1.5;
                l.antialias = true;
            }
            LayerKind::Square => {
                l.size = 14.0;
                l.thickness = 1.0;
            }
            LayerKind::Image => {
                l.outline = false;
                l.antialias = true;
            }
        }
        l
    }

    /// Couleur d'une branche de croix (ou du calque entier pour les autres formes).
    pub fn arm_color(&self, arm: usize) -> Rgb {
        match self.arm_colors {
            Some(c) if self.kind == LayerKind::Cross => c[arm.min(3)],
            _ => self.color,
        }
    }

    /// Le calque avec une seule couleur, si ses branches visibles ont toutes la même
    /// (pour les jeux qui n'ont qu'une couleur de réticule). `None` sinon.
    pub fn with_single_color(&self) -> Option<Layer> {
        let mut l = self.clone();
        if self.kind == LayerKind::Cross && self.arm_colors.is_some() {
            let mut colors = (0..4).filter(|&i| self.arms[i]).map(|i| self.arm_color(i));
            if let Some(c) = colors.next() {
                if colors.any(|o| o != c) {
                    return None;
                }
                l.color = c;
            }
        }
        l.arm_colors = None;
        Some(l)
    }

    /// Sépare une croix en un calque par branche visible, pour régler chacune à part
    /// (couleur, contour, animation, ordre). Renvoyés du calque du bas à celui du haut :
    /// la branche du haut est dessinée par-dessus, comme elle apparaît en tête de liste.
    pub fn split_arms(&self) -> Vec<Layer> {
        if self.kind != LayerKind::Cross {
            return vec![self.clone()];
        }
        let base = self.display_name();
        (0..4)
            .rev()
            .filter(|&i| self.arms[i])
            .map(|i| {
                let mut l = self.clone();
                l.name = format!("{base} · {}", ARM_NAMES[i].to_lowercase());
                l.color = self.arm_color(i);
                l.arm_colors = None;
                l.arms = [false; 4];
                l.arms[i] = true;
                l
            })
            .collect()
    }

    pub fn display_name(&self) -> String {
        if self.name.trim().is_empty() {
            self.kind.label().to_string()
        } else {
            self.name.clone()
        }
    }
}

// ---------------------------------------------------------------------------
// Profils
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub layers: Vec<Layer>,
    /// Décalage du réticule par rapport au centre de l'écran (pixels physiques).
    pub offset_x: i32,
    pub offset_y: i32,
    /// Jeux associés (morceaux de titre de fenêtre) : le profil s'active tout seul
    /// quand l'une de ces fenêtres passe au premier plan.
    pub games: Vec<String>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: "Défaut".into(),
            layers: crate::presets::default_layers(),
            offset_x: 0,
            offset_y: 0,
            games: Vec::new(),
        }
    }
}

const SHARE_PREFIX: &str = "MIRE1:";

impl Profile {
    /// Code Mire, Valorant ou CS2. `screen_h` : hauteur de l'écran, pour convertir les
    /// tailles des codes CS2. Renvoie aussi des remarques sur la conversion.
    pub fn from_any_code_with_notes(
        code: &str,
        screen_h: u32,
    ) -> Result<(Profile, Vec<String>), String> {
        let trimmed = code.trim();
        if trimmed.is_empty() {
            return Err("Colle d'abord un code.".into());
        }
        if trimmed.starts_with(SHARE_PREFIX) {
            return Profile::from_code(trimmed)
                .map(|p| (p, Vec::new()))
                .ok_or_else(|| "Code Mire invalide ou incomplet.".to_string());
        }
        if crate::cs2::is_code(trimmed) {
            return crate::cs2::import(trimmed, screen_h);
        }
        crate::valorant::parse(trimmed).map(|p| (p, Vec::new()))
    }

    /// Code de partage : le profil complet encodé en base64.
    pub fn to_code(&self) -> String {
        let json = serde_json::to_vec(self).unwrap_or_default();
        format!(
            "{SHARE_PREFIX}{}",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json)
        )
    }

    pub fn from_code(code: &str) -> Option<Profile> {
        let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        let body = code.strip_prefix(SHARE_PREFIX)?;
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(body)
            .ok()?;
        let mut p: Profile = serde_json::from_slice(&bytes).ok()?;
        if p.name.trim().is_empty() {
            p.name = "Profil importé".into();
        }
        Some(p)
    }
}

// ---------------------------------------------------------------------------
// Options
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AdsMode {
    #[default]
    Off,
    Hold,
    Toggle,
    /// Afficher un autre profil tant que le clic droit est maintenu.
    Swap,
}

impl AdsMode {
    pub const ALL: [AdsMode; 4] = [AdsMode::Off, AdsMode::Hold, AdsMode::Toggle, AdsMode::Swap];
    pub fn label(self) -> &'static str {
        match self {
            AdsMode::Off => "Désactivé",
            AdsMode::Hold => "Masquer tant que le clic droit est maintenu",
            AdsMode::Toggle => "Masquer / afficher à chaque clic droit",
            AdsMode::Swap => "Afficher un autre profil tant que le clic droit est maintenu",
        }
    }
}

/// Une touche d'arme (1, 2, 3…) et le profil qu'elle active.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct WeaponKey {
    pub vk: u32,
    /// Nom du profil activé.
    pub profile: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub vk: u32,
}

impl Hotkey {
    pub const fn ctrl_alt(vk: u32) -> Self {
        Self {
            ctrl: true,
            alt: true,
            shift: false,
            win: false,
            vk,
        }
    }

    pub fn label(&self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s.push_str("Ctrl + ");
        }
        if self.alt {
            s.push_str("Alt + ");
        }
        if self.shift {
            s.push_str("Maj + ");
        }
        if self.win {
            s.push_str("Win + ");
        }
        s.push_str(&vk_name(self.vk));
        s
    }
}

pub fn vk_name(vk: u32) -> String {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk).unwrap_or('?').to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x60..=0x69 => format!("Pavé {}", vk - 0x60),
        0x25 => "←".into(),
        0x26 => "↑".into(),
        0x27 => "→".into(),
        0x28 => "↓".into(),
        0x20 => "Espace".into(),
        0x10 => "Maj".into(),
        0x11 => "Ctrl".into(),
        0x12 => "Alt".into(),
        0x14 => "Verr. maj".into(),
        0x0D => "Entrée".into(),
        0x09 => "Tab".into(),
        0x2D => "Inser".into(),
        0x2E => "Suppr".into(),
        0x24 => "Début".into(),
        0x23 => "Fin".into(),
        0x21 => "Page préc.".into(),
        0x22 => "Page suiv.".into(),
        0x6A => "Pavé *".into(),
        0x6B => "Pavé +".into(),
        0x6D => "Pavé -".into(),
        0x6E => "Pavé .".into(),
        0x6F => "Pavé /".into(),
        0xBB => "+".into(),
        0xBC => ",".into(),
        0xBD => "-".into(),
        0xBE => ".".into(),
        _ => format!("Touche 0x{vk:02X}"),
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Hotkeys {
    pub toggle: Option<Hotkey>,
    pub next_profile: Option<Hotkey>,
    pub prev_profile: Option<Hotkey>,
    pub open_settings: Option<Hotkey>,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            toggle: Some(Hotkey::ctrl_alt(0x48)),        // Ctrl + Alt + H
            next_profile: Some(Hotkey::ctrl_alt(0x27)),  // Ctrl + Alt + →
            prev_profile: Some(Hotkey::ctrl_alt(0x25)),  // Ctrl + Alt + ←
            open_settings: Some(Hotkey::ctrl_alt(0x4F)), // Ctrl + Alt + O
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Options {
    pub visible: bool,
    /// Nom système de l'écran (ex. \\.\DISPLAY1). Vide = écran principal.
    pub monitor: String,
    pub ads_mode: AdsMode,
    pub hotkeys: Hotkeys,
    pub start_with_windows: bool,
    pub start_minimized: bool,
    pub preview_bg: u8,
    pub preview_zoom: f32,
    /// N'afficher le réticule que lorsque le jeu est au premier plan.
    pub game_only: bool,
    /// Morceaux de titre de fenêtre qui identifient le jeu (sans tenir compte des majuscules).
    pub game_titles: Vec<String>,
    /// Profil affiché pendant la visée (mode `AdsMode::Swap`), par son nom.
    pub ads_profile: String,
    /// Changer de profil avec les touches d'arme, quand le jeu est au premier plan.
    pub weapon_keys_on: bool,
    pub weapon_keys: Vec<WeaponKey>,
    /// Demander à GitHub s'il existe une nouvelle version à l'ouverture des réglages.
    pub check_updates: bool,
    /// Afficher brièvement le nom du profil à l'écran quand il change.
    pub show_profile_name: bool,
    /// Image de fond de l'aperçu (capture d'écran d'un jeu), fond n° 4.
    pub preview_image: String,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            visible: true,
            monitor: String::new(),
            ads_mode: AdsMode::Off,
            hotkeys: Hotkeys::default(),
            start_with_windows: false,
            start_minimized: false,
            preview_bg: 0,
            preview_zoom: 4.0,
            game_only: false,
            game_titles: vec!["VALORANT".into()],
            ads_profile: String::new(),
            weapon_keys_on: false,
            weapon_keys: Vec::new(),
            check_updates: true,
            show_profile_name: true,
            preview_image: String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Configuration complète
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Config {
    pub profiles: Vec<Profile>,
    pub active: usize,
    pub options: Options,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            profiles: vec![Profile::default()],
            active: 0,
            options: Options::default(),
        }
    }
}

const CONFIG_FILE: &str = "mire_config.json";

impl Config {
    /// Fichier de configuration à côté de l'exécutable (mode portable).
    pub fn portable_path() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."))
            .join(CONFIG_FILE)
    }

    /// Fichier de configuration dans le dossier de l'utilisateur (%APPDATA%\Mire).
    pub fn user_path() -> Option<PathBuf> {
        let appdata = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(appdata).join("Mire").join(CONFIG_FILE))
    }

    /// Emplacement utilisé : le fichier à côté de l'exécutable s'il existe (mode
    /// portable), sinon %APPDATA%\Mire, qui reste accessible en écriture même quand
    /// Mire est installé dans « Program Files ».
    pub fn path() -> PathBuf {
        let portable = Self::portable_path();
        if portable.exists() {
            return portable;
        }
        Self::user_path().unwrap_or(portable)
    }

    pub fn is_portable() -> bool {
        Self::portable_path().exists()
    }

    /// Déplace la configuration entre le dossier de l'exécutable et %APPDATA%\Mire.
    pub fn set_portable(&self, portable: bool) -> Result<(), String> {
        if portable == Self::is_portable() {
            return Ok(());
        }
        let user = Self::user_path().ok_or("dossier %APPDATA% introuvable")?;
        if portable {
            let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
            std::fs::write(Self::portable_path(), json)
                .map_err(|e| format!("le dossier de Mire n'est pas modifiable ({e})"))
        } else {
            if let Some(dir) = user.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
            std::fs::write(&user, json).map_err(|e| e.to_string())?;
            std::fs::remove_file(Self::portable_path()).map_err(|e| e.to_string())
        }
    }

    pub fn load() -> Config {
        // Le fichier peut être en cours de remplacement par l'autre processus : on réessaie.
        for _ in 0..5 {
            match std::fs::read(Self::path()) {
                Ok(bytes) => {
                    if let Ok(mut cfg) = serde_json::from_slice::<Config>(&bytes) {
                        cfg.sanitize();
                        return cfg;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Config::default(),
                Err(_) => {}
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        Config::default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(&tmp, json)?;
        let mut last = Ok(());
        for _ in 0..5 {
            last = std::fs::rename(&tmp, &path);
            if last.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        last
    }

    pub fn sanitize(&mut self) {
        if self.profiles.is_empty() {
            self.profiles.push(Profile::default());
        }
        if self.active >= self.profiles.len() {
            self.active = 0;
        }
    }

    /// Nom libre pour un nouveau profil : « Nom », sinon « Nom (2) », « Nom (3) »…
    /// (les touches d'arme et la visée désignent les profils par leur nom).
    pub fn unique_profile_name(&self, base: &str) -> String {
        let base = base.trim();
        if self.profile_index(base).is_none() {
            return base.to_string();
        }
        (2..)
            .map(|i| format!("{base} ({i})"))
            .find(|n| self.profile_index(n).is_none())
            .unwrap_or_else(|| base.to_string())
    }

    pub fn profile_index(&self, name: &str) -> Option<usize> {
        self.profiles.iter().position(|p| p.name == name)
    }

    /// Profil associé à une fenêtre, d'après les jeux de chaque profil.
    pub fn profile_for_window(&self, title: &str) -> Option<usize> {
        if title.is_empty() {
            return None;
        }
        self.profiles
            .iter()
            .position(|p| crate::win::title_matches(title, &p.games))
    }

    /// La fenêtre est-elle celle d'un jeu (fenêtres de jeu des options ou jeux des profils) ?
    pub fn is_game_window(&self, title: &str) -> bool {
        !title.is_empty()
            && (crate::win::title_matches(title, &self.options.game_titles)
                || self.profile_for_window(title).is_some())
    }

    /// Suit le renommage d'un profil dans les options qui le désignent par son nom.
    pub fn rename_profile_refs(&mut self, old: &str, new: &str) {
        let o = &mut self.options;
        if o.ads_profile == old {
            o.ads_profile = new.to_string();
        }
        for k in &mut o.weapon_keys {
            if k.profile == old {
                k.profile = new.to_string();
            }
        }
    }

    pub fn profile(&self) -> &Profile {
        &self.profiles[self.active.min(self.profiles.len() - 1)]
    }

    pub fn profile_mut(&mut self) -> &mut Profile {
        let i = self.active.min(self.profiles.len() - 1);
        &mut self.profiles[i]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        let mut c = Config::default();
        c.options.game_titles = vec!["VALORANT".into()];
        c.profiles.push(Profile {
            name: "CS".into(),
            games: vec!["Counter-Strike".into()],
            ..Default::default()
        });
        c
    }

    #[test]
    fn windows_are_matched_to_games_and_profiles() {
        let c = cfg();
        assert_eq!(c.profile_for_window("Counter-Strike 2"), Some(1));
        assert_eq!(c.profile_for_window("VALORANT  "), None);
        assert_eq!(c.profile_for_window(""), None);
        assert!(c.is_game_window("VALORANT  "));
        assert!(c.is_game_window("counter-strike 2"));
        assert!(!c.is_game_window("Discord"));
        assert!(!c.is_game_window(""));
    }

    #[test]
    fn arm_colors_reduce_to_one_color_when_they_agree() {
        let mut l = Layer::new(LayerKind::Cross);
        l.color = WHITE;
        l.arm_colors = Some([RED, CYAN, CYAN, CYAN]);
        assert!(l.with_single_color().is_none());
        // La branche rouge est cachée : le réticule n'a plus qu'une couleur.
        l.arms = [false, true, true, true];
        let one = l.with_single_color().unwrap();
        assert_eq!((one.color, one.arm_colors), (CYAN, None));
        let p = Profile {
            layers: vec![l.clone()],
            ..Default::default()
        };
        // (Valorant n'a pas de croix en T : CS2 sert de témoin.)
        assert!(crate::cs2::export(&p, 1080).is_ok());
        l.arms = [true; 4];
        let p = Profile {
            layers: vec![l],
            ..Default::default()
        };
        let err = crate::valorant::export(&p).unwrap_err();
        assert!(err.contains("couleurs différentes"), "{err}");
        assert!(
            crate::cs2::export(&p, 1080)
                .unwrap_err()
                .contains("couleurs différentes")
        );
    }

    #[test]
    fn new_profiles_get_free_names() {
        let mut c = cfg();
        assert_eq!(c.unique_profile_name("Nouveau"), "Nouveau");
        assert_eq!(c.unique_profile_name("CS"), "CS (2)");
        c.profiles.push(Profile {
            name: "CS (2)".into(),
            ..Default::default()
        });
        assert_eq!(c.unique_profile_name("CS"), "CS (3)");
    }

    #[test]
    fn renaming_a_profile_keeps_its_references() {
        let mut c = cfg();
        c.options.ads_profile = "CS".into();
        c.options.weapon_keys = vec![
            WeaponKey {
                vk: 0x31,
                profile: "CS".into(),
            },
            WeaponKey {
                vk: 0x32,
                profile: "Défaut".into(),
            },
        ];
        c.rename_profile_refs("CS", "Counter");
        assert_eq!(c.options.ads_profile, "Counter");
        assert_eq!(c.options.weapon_keys[0].profile, "Counter");
        assert_eq!(c.options.weapon_keys[1].profile, "Défaut");
    }

    #[test]
    fn old_config_files_still_load() {
        // Fichier de la version 1.1 : sans les nouveaux champs.
        let old =
            r#"{"profiles":[{"name":"A","layers":[]}],"active":0,"options":{"ads_mode":"Hold"}}"#;
        let c: Config = serde_json::from_str(old).unwrap();
        assert!(c.profiles[0].games.is_empty());
        assert!(c.options.check_updates);
        assert!(!c.options.weapon_keys_on);
        assert_eq!(c.options.ads_mode, AdsMode::Hold);
    }
}
