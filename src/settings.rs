//! Fenêtre de réglages (egui) : éditeur de calques, bibliothèque, profils, position, options.
//!
//! Chaque modification est enregistrée dans le fichier de configuration puis signalée à
//! l'overlay, qui se met à jour instantanément : on voit le résultat en jeu en direct.

use crate::config::*;
use crate::i18n::{self, Lang, t, tf};
use crate::presets::{self, Preset};
use crate::render::{self, Animator, ImageCache, Input};
use crate::uictl::{self, UiRequest, UiResponse};
use crate::{backup, changelog, icon, update, valorant, win};
use eframe::egui::{
    self, Align, Align2, Button, Color32, ColorImage, CornerRadius, FontFamily, FontId, Key,
    KeyboardShortcut, Layout, Margin, Modifiers, Pos2, Rect, RichText, Sense, Stroke, StrokeKind,
    TextEdit, TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2,
};
use std::cell::Cell;
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

// ---------------------------------------------------------------------------
// Thème
// ---------------------------------------------------------------------------

const ACCENT: Color32 = Color32::from_rgb(61, 220, 151);
const ACCENT_DIM: Color32 = Color32::from_rgb(30, 92, 68);
const DANGER: Color32 = Color32::from_rgb(240, 96, 96);
const WARN: Color32 = Color32::from_rgb(240, 196, 90);
const BG0: Color32 = Color32::from_rgb(12, 14, 18);
const BG1: Color32 = Color32::from_rgb(18, 21, 27);
const BG2: Color32 = Color32::from_rgb(26, 30, 38);
const BG3: Color32 = Color32::from_rgb(36, 41, 52);
const LINE: Color32 = Color32::from_rgb(40, 45, 57);
const TEXT: Color32 = Color32::from_rgb(222, 226, 233);
const DIM: Color32 = Color32::from_rgb(134, 142, 158);
const UV: Rect = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));

/// Écriture du fichier de configuration au plus une fois par intervalle.
const SAVE_EVERY: Duration = Duration::from_millis(200);
/// Aperçu en direct envoyé à l'overlay (sans écrire sur le disque) pendant un réglage.
const PUSH_EVERY: Duration = Duration::from_millis(30);
/// Nombre d'étapes gardées pour Annuler.
const UNDO_LIMIT: usize = 100;
/// Nouvelle recherche de mise à jour tant que la fenêtre reste ouverte.
const UPDATE_EVERY: Duration = Duration::from_secs(6 * 3600);
/// Pendant une longue séance, une sauvegarde automatique au plus à cet intervalle.
const BACKUP_EVERY: Duration = Duration::from_secs(10 * 60);
/// Réticules proposés par l'assistant du premier lancement.
const WIZARD_PRESETS: [&str; 8] = [
    "Classique + point",
    "Classique",
    "Point",
    "Croix en T",
    "Cercle + point",
    "Chevron",
    "Néon",
    "Recul simulé",
];

fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

fn c32(rgb: Rgb) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let load = |f: &str| std::fs::read(Path::new(&dir).join("Fonts").join(f)).ok();
    let mut add = |key: &str, file: &str| -> bool {
        match load(file) {
            Some(bytes) => {
                fonts
                    .font_data
                    .insert(key.into(), Arc::new(egui::FontData::from_owned(bytes)));
                true
            }
            None => false,
        }
    };
    let has_regular = add("segoe", "segoeui.ttf");
    let has_semibold = add("segoe_sb", "seguisb.ttf");
    let has_symbols = add("segoe_sym", "seguisym.ttf");

    let defaults = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut prop: Vec<String> = Vec::new();
    if has_regular {
        prop.push("segoe".into());
    }
    prop.extend(defaults);
    if has_symbols {
        prop.push("segoe_sym".into());
    }
    let mut strong: Vec<String> = Vec::new();
    if has_semibold {
        strong.push("segoe_sb".into());
    }
    strong.extend(prop.iter().cloned());
    fonts.families.insert(FontFamily::Proportional, prop);
    fonts.families.insert(bold(), strong);
    ctx.set_fonts(fonts);
}

fn setup_theme(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG0;
    v.window_fill = BG1;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.extreme_bg_color = Color32::from_rgb(9, 10, 13);
    v.faint_bg_color = BG2;
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = ACCENT_DIM;
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.slider_trailing_fill = true;
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    let r = CornerRadius::same(6);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = BG1;
    w.noninteractive.weak_bg_fill = BG1;
    w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    w.noninteractive.corner_radius = r;
    w.inactive.bg_fill = BG3;
    w.inactive.weak_bg_fill = BG2;
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    w.inactive.corner_radius = r;
    w.hovered.bg_fill = Color32::from_rgb(52, 59, 74);
    w.hovered.weak_bg_fill = BG3;
    w.hovered.bg_stroke = Stroke::new(1.0, ACCENT_DIM);
    w.hovered.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    w.hovered.corner_radius = r;
    w.active.bg_fill = ACCENT_DIM;
    w.active.weak_bg_fill = ACCENT_DIM;
    w.active.bg_stroke = Stroke::new(1.0, ACCENT);
    w.active.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    w.active.corner_radius = r;
    w.open.bg_fill = BG3;
    w.open.weak_bg_fill = BG3;
    w.open.bg_stroke = Stroke::new(1.0, LINE);
    w.open.fg_stroke = Stroke::new(1.0, TEXT);
    w.open.corner_radius = r;
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.all_styles_mut(|s| {
        use egui::TextStyle;
        s.spacing.item_spacing = vec2(8.0, 7.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.slider_width = 140.0;
        s.spacing.interact_size.y = 24.0;
        s.spacing.combo_width = 180.0;
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(14.0));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(14.0));
        s.text_styles
            .insert(TextStyle::Small, FontId::proportional(12.0));
        s.text_styles
            .insert(TextStyle::Heading, FontId::new(22.0, bold()));
        s.text_styles
            .insert(TextStyle::Monospace, FontId::monospace(12.5));
    });
}

// ---------------------------------------------------------------------------
// Petits widgets
// ---------------------------------------------------------------------------

fn card() -> egui::Frame {
    egui::Frame::NONE
        .fill(BG1)
        .corner_radius(CornerRadius::same(10))
        .stroke(Stroke::new(1.0, LINE))
        .inner_margin(Margin::same(14))
}

fn title(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .family(bold())
            .size(15.5)
            .color(Color32::WHITE),
    );
}

fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(12.5).color(DIM));
}

fn page_header(ui: &mut Ui, heading: &str, subtitle: &str) {
    ui.label(
        RichText::new(heading)
            .family(bold())
            .size(22.0)
            .color(Color32::WHITE),
    );
    ui.label(RichText::new(subtitle).color(DIM));
    ui.add_space(12.0);
}

/// Interrupteur on / off.
fn toggle(ui: &mut Ui, on: &mut bool) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(40.0, 22.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let lerp = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    let bg = Color32::from_rgb(
        lerp(BG3.r(), ACCENT.r()),
        lerp(BG3.g(), ACCENT.g()),
        lerp(BG3.b(), ACCENT.b()),
    );
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(11), bg);
    let x = rect.left() + 11.0 + (rect.width() - 22.0) * t;
    p.circle_filled(pos2(x, rect.center().y), 8.0, Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn grid(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .min_col_width(92.0)
        .spacing([10.0, 8.0])
        .show(ui, add);
}

fn slider(
    ui: &mut Ui,
    label: &str,
    v: &mut f32,
    range: RangeInclusive<f32>,
    step: f64,
    suffix: &str,
) {
    ui.label(label);
    let decimals = if step >= 1.0 { 0 } else { 1 };
    ui.add(
        egui::Slider::new(v, range)
            .step_by(step)
            .fixed_decimals(decimals)
            .suffix(suffix),
    );
    ui.end_row();
}

fn percent(ui: &mut Ui, label: &str, v: &mut f32) {
    ui.label(label);
    let mut pct = (*v * 100.0).round();
    if ui
        .add(
            egui::Slider::new(&mut pct, 0.0..=100.0)
                .step_by(1.0)
                .fixed_decimals(0)
                .suffix(" %"),
        )
        .changed()
    {
        *v = pct / 100.0;
    }
    ui.end_row();
}

fn color_button(ui: &mut Ui, rgb: &mut Rgb) {
    let mut c = c32(*rgb);
    if egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque)
        .changed()
    {
        *rgb = [c.r(), c.g(), c.b()];
    }
    ui.label(
        RichText::new(format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]))
            .monospace()
            .color(DIM),
    );
}

fn swatches(ui: &mut Ui, rgb: &mut Rgb) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for sw in PALETTE.with(|p| p.get()).colors() {
            let (rect, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(4), c32(sw));
            let stroke = if *rgb == sw {
                Stroke::new(2.0, Color32::WHITE)
            } else if resp.hovered() {
                Stroke::new(1.0, DIM)
            } else {
                Stroke::new(1.0, LINE)
            };
            p.rect_stroke(rect, CornerRadius::same(4), stroke, StrokeKind::Outside);
            if resp.clicked() {
                *rgb = sw;
            }
        }
    });
}

fn snap(p: Pos2, ppp: f32) -> Pos2 {
    pos2((p.x * ppp).round() / ppp, (p.y * ppp).round() / ppp)
}

fn gradient(p: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut m = egui::Mesh::default();
    m.colored_vertex(rect.left_top(), top);
    m.colored_vertex(rect.right_top(), top);
    m.colored_vertex(rect.left_bottom(), bottom);
    m.colored_vertex(rect.right_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 3, 2);
    p.add(egui::Shape::mesh(m));
}

fn paint_background(p: &egui::Painter, rect: Rect, bg: u8) {
    match bg {
        1 => {
            p.rect_filled(rect, CornerRadius::ZERO, Color32::from_rgb(214, 219, 226));
        }
        2 => {
            p.rect_filled(rect, CornerRadius::ZERO, Color32::from_rgb(30, 33, 40));
            let s = 14.0;
            let cols = (rect.width() / s).ceil() as i32;
            let rows = (rect.height() / s).ceil() as i32;
            for y in 0..rows {
                for x in 0..cols {
                    if (x + y) % 2 == 0 {
                        let r = Rect::from_min_size(
                            rect.min + vec2(x as f32 * s, y as f32 * s),
                            vec2(s, s),
                        );
                        p.rect_filled(r, CornerRadius::ZERO, Color32::from_rgb(42, 46, 56));
                    }
                }
            }
        }
        3 => {
            let horizon = rect.top() + rect.height() * 0.6;
            gradient(
                p,
                Rect::from_min_max(rect.min, pos2(rect.right(), horizon)),
                Color32::from_rgb(78, 136, 200),
                Color32::from_rgb(196, 218, 234),
            );
            gradient(
                p,
                Rect::from_min_max(pos2(rect.left(), horizon), rect.max),
                Color32::from_rgb(128, 112, 90),
                Color32::from_rgb(74, 63, 52),
            );
        }
        _ => {
            p.rect_filled(rect, CornerRadius::ZERO, Color32::from_rgb(24, 27, 34));
        }
    }
}

fn key_to_vk(key: Key) -> Option<u32> {
    Some(match key {
        Key::ArrowLeft => 0x25,
        Key::ArrowUp => 0x26,
        Key::ArrowRight => 0x27,
        Key::ArrowDown => 0x28,
        Key::Space => 0x20,
        Key::Enter => 0x0D,
        Key::Tab => 0x09,
        Key::Insert => 0x2D,
        Key::Delete => 0x2E,
        Key::Home => 0x24,
        Key::End => 0x23,
        Key::PageUp => 0x21,
        Key::PageDown => 0x22,
        Key::Minus => 0xBD,
        Key::Plus | Key::Equals => 0xBB,
        Key::Comma => 0xBC,
        Key::Period => 0xBE,
        _ => {
            let name = key.name();
            let mut chars = name.chars();
            if let (Some(c), None) = (chars.next(), chars.next()) {
                let c = c.to_ascii_uppercase();
                if c.is_ascii_alphanumeric() {
                    return Some(c as u32);
                }
            }
            let n: u32 = name.strip_prefix('F')?.parse().ok()?;
            if (1..=24).contains(&n) {
                return Some(0x6F + n);
            }
            return None;
        }
    })
}

// ---------------------------------------------------------------------------
// Application
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Editor,
    Library,
    Profiles,
    Position,
    Options,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HotkeyField {
    Toggle,
    Next,
    Prev,
    Open,
}

impl HotkeyField {
    const ALL: [HotkeyField; 4] = [
        HotkeyField::Toggle,
        HotkeyField::Next,
        HotkeyField::Prev,
        HotkeyField::Open,
    ];
    fn label(self) -> &'static str {
        match self {
            HotkeyField::Toggle => t("Afficher / masquer le réticule"),
            HotkeyField::Next => t("Profil suivant"),
            HotkeyField::Prev => t("Profil précédent"),
            HotkeyField::Open => t("Ouvrir les réglages"),
        }
    }
    fn slot(self, h: &mut Hotkeys) -> &mut Option<Hotkey> {
        match self {
            HotkeyField::Toggle => &mut h.toggle,
            HotkeyField::Next => &mut h.next_profile,
            HotkeyField::Prev => &mut h.prev_profile,
            HotkeyField::Open => &mut h.open_settings,
        }
    }
}

/// Où en est la recherche de mise à jour (partagé avec le fil qui interroge GitHub).
#[derive(Clone, Default)]
enum UpdateState {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(update::Release),
    Installing(String),
    Done,
    Failed(String),
}

/// Image de fond de l'aperçu (capture d'écran d'un jeu).
struct BgImage {
    path: String,
    tex: Result<TextureHandle, String>,
    /// Taille d'origine en pixels de l'écran.
    size: Vec2,
}

fn load_bg_image(path: &str) -> Result<ColorImage, String> {
    let img = image::open(path).map_err(|e| tf("image illisible ({})", &[&e]))?;
    // Au-delà, la carte graphique peut refuser la texture : on réduit (la taille
    // d'affichage reste celle d'origine).
    let img = if img.width().max(img.height()) > 4096 {
        img.resize(4096, 4096, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}

/// Ouvre une adresse dans le navigateur par défaut.
fn open_url(url: &str) {
    let _ = std::process::Command::new("explorer").arg(url).spawn();
}

struct Thumb {
    tex: TextureHandle,
    /// Taille du canevas (animations comprises).
    size: f32,
    /// Taille du canevas du réticule au repos : sert à choisir l'agrandissement, pour que
    /// toutes les vignettes soient à la même échelle quelle que soit l'animation.
    rest: f32,
}

pub struct App {
    cfg: Config,
    saved: Config,
    last_save: Instant,
    page: Page,
    selected: usize,
    animator: Animator,
    last_frame: Instant,
    /// L'aperçu de l'éditeur bougeait à l'image précédente (sinon il était au repos
    /// et le temps écoulé depuis ne compte pas).
    preview_moving: bool,
    images: ImageCache,
    preview: Option<TextureHandle>,
    logo: TextureHandle,
    presets: Vec<Preset>,
    thumbs: Vec<Thumb>,
    code_input: String,
    toast: Option<(String, bool, Instant)>,
    capture: Option<HotkeyField>,
    monitors: Vec<win::Monitor>,
    file_changed: Arc<AtomicBool>,
    host_ok: bool,
    last_host_check: Instant,
    confirm_delete: bool,
    /// Demande de capture envoyée par le serveur MCP.
    ui_flag: Arc<AtomicBool>,
    ui_job: Option<UiJob>,
    scroll_to: Option<f32>,
    /// Défilement maximal de la zone principale affichée (pour borner `scroll_to`).
    scroll_max: f32,
    open_add_menu: bool,
    /// Dernière configuration envoyée à l'overlay en aperçu.
    pushed: Config,
    last_push: Instant,
    /// Historique pour Annuler / Rétablir.
    undo: Vec<Config>,
    redo: Vec<Config>,
    hist_base: Config,
    hist_time: Instant,
    /// Réticule de la bibliothèque survolé : animé dans sa vignette.
    hover_preset: Option<usize>,
    hover_anim: Animator,
    hover_start: Instant,
    hover_last: Instant,
    hover_tex: Option<TextureHandle>,
    /// Saisie d'un titre de fenêtre pour le mode « jeu seulement ».
    new_title: String,
    /// Saisie d'un jeu associé au profil actif.
    new_game: String,
    /// Touche d'arme en cours de saisie (index dans la liste).
    weapon_capture: Option<usize>,
    update: Arc<Mutex<UpdateState>>,
    last_update_check: Instant,
    /// Images pendant lesquelles un défilement demandé par un clic reste imposé.
    scroll_hold: u8,
    bg: Option<BgImage>,
    /// Autres calques sélectionnés en plus de `selected` (Ctrl + clic, Maj + clic).
    multi: Vec<usize>,
    /// Recherche dans la liste des profils.
    profile_search: String,
    /// Dossiers de profils repliés.
    collapsed_folders: Vec<String>,
    /// Sauvegardes automatiques (relues à la demande).
    backups: Option<Vec<backup::Backup>>,
    last_backup: Instant,
    dialog: Dialog,
    /// La fenêtre du dessus a été ouverte pour une capture du serveur MCP.
    dialog_from_job: bool,
    /// Réticule choisi dans l'assistant.
    wizard_pick: Option<usize>,
    /// Langue appliquée (pour suivre un changement dans les options).
    lang: Lang,
}

/// Capture de la fenêtre demandée par le serveur MCP.
struct UiJob {
    req: UiRequest,
    frames: u32,
    started: Instant,
    done: Arc<AtomicBool>,
}

/// Temps laissé à une fenêtre (nouveautés, assistant) pour finir d'apparaître avant
/// une capture.
const DIALOG_FADE: Duration = Duration::from_millis(400);

thread_local! {
    /// Force l'ouverture de toutes les sections (capture « tout déplié »).
    static FORCE_OPEN: Cell<bool> = const { Cell::new(false) };
    /// Palette des pastilles de couleur (option « Couleurs »).
    static PALETTE: Cell<Palette> = const { Cell::new(Palette::Standard) };
    /// Une touche d'animation est en cours de saisie : les raccourcis de l'éditeur attendent.
    static KEY_CAPTURE: Cell<bool> = const { Cell::new(false) };
}

/// Fenêtre affichée par-dessus les réglages.
#[derive(Clone, PartialEq)]
enum Dialog {
    None,
    /// Nouveautés (après une mise à jour, ou à la demande).
    News {
        entries: Vec<changelog::Entry>,
        after_update: bool,
    },
    /// Assistant de démarrage : étape en cours, et s'il s'agit du tout premier lancement.
    Wizard {
        step: usize,
        first_run: bool,
    },
}

fn modified(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

pub fn run() {
    if !win::single_instance("Local\\MireSettings") {
        win::focus_window(win::find_settings());
        return;
    }
    // La langue d'abord : le titre de la fenêtre en dépend.
    i18n::set(Config::load().options.language);
    let icon = egui::IconData {
        rgba: icon::icon_rgba(64),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(win::settings_title())
            .with_inner_size([1340.0, 860.0])
            .with_min_inner_size([1140.0, 700.0])
            .with_icon(Arc::new(icon)),
        renderer: eframe::Renderer::Glow,
        centered: true,
        ..Default::default()
    };
    let _ = eframe::run_native("Mire", options, Box::new(|cc| Ok(Box::new(App::new(cc)))));
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        setup_theme(&cc.egui_ctx);

        let cfg = Config::load();
        if !Config::path().exists() {
            let _ = cfg.save();
        }
        i18n::set(cfg.options.language);
        PALETTE.with(|p| p.set(cfg.options.palette));
        // L'état d'avant cette séance de réglages est gardé de côté.
        if cfg.options.backups {
            let _ = backup::snapshot(&cfg);
        }
        let dialog = if !cfg.options.onboarded {
            Dialog::Wizard {
                step: 0,
                first_run: true,
            }
        } else if cfg.options.last_seen_version != update::current_version() {
            Dialog::News {
                entries: changelog::since(&cfg.options.last_seen_version),
                after_update: true,
            }
        } else {
            Dialog::None
        };
        let show_update = std::env::args().any(|a| a == "--show-update");

        // Surveille le fichier : l'overlay peut changer le profil actif ou la visibilité.
        // Surveille aussi les demandes de capture du serveur MCP.
        let flag = Arc::new(AtomicBool::new(false));
        let ui_flag = Arc::new(AtomicBool::new(false));
        {
            let flag = flag.clone();
            let ui_flag = ui_flag.clone();
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                let req = uictl::request_path();
                let mut last = modified(&Config::path());
                loop {
                    std::thread::sleep(Duration::from_millis(100));
                    // Recalculé à chaque tour : le fichier peut changer d'emplacement
                    // (mode portable activé ou non dans les options).
                    let m = modified(&Config::path());
                    if m != last {
                        last = m;
                        flag.store(true, Ordering::SeqCst);
                        ctx.request_repaint();
                    }
                    if req.exists() && !ui_flag.load(Ordering::SeqCst) {
                        ui_flag.store(true, Ordering::SeqCst);
                        ctx.request_repaint();
                    }
                }
            });
        }

        let logo_pm = icon::draw_icon(64);
        let logo = cc.egui_ctx.load_texture(
            "logo",
            ColorImage::from_rgba_premultiplied([64, 64], logo_pm.data()),
            TextureOptions::LINEAR,
        );

        let check = cfg.options.check_updates;
        let lang = cfg.options.language;
        let mut app = Self {
            saved: cfg.clone(),
            pushed: cfg.clone(),
            hist_base: cfg.clone(),
            cfg,
            last_save: Instant::now(),
            page: if show_update {
                Page::Options
            } else {
                Page::Editor
            },
            selected: 0,
            animator: Animator::default(),
            last_frame: Instant::now(),
            preview_moving: false,
            images: ImageCache::default(),
            preview: None,
            logo,
            presets: presets::all(),
            thumbs: Vec::new(),
            code_input: String::new(),
            toast: None,
            capture: None,
            monitors: win::monitors(),
            file_changed: flag,
            host_ok: win::host_running(),
            last_host_check: Instant::now(),
            confirm_delete: false,
            ui_flag,
            ui_job: None,
            scroll_to: show_update.then_some(f32::MAX),
            scroll_max: f32::MAX,
            open_add_menu: false,
            last_push: Instant::now(),
            undo: Vec::new(),
            redo: Vec::new(),
            hist_time: Instant::now(),
            hover_preset: None,
            hover_anim: Animator::default(),
            hover_start: Instant::now(),
            hover_last: Instant::now(),
            hover_tex: None,
            new_title: String::new(),
            new_game: String::new(),
            weapon_capture: None,
            update: Arc::new(Mutex::new(UpdateState::Idle)),
            last_update_check: Instant::now(),
            scroll_hold: if show_update { 3 } else { 0 },
            bg: None,
            multi: Vec::new(),
            profile_search: String::new(),
            collapsed_folders: Vec::new(),
            backups: None,
            last_backup: Instant::now(),
            dialog,
            dialog_from_job: false,
            wizard_pick: None,
            lang,
        };
        if check {
            app.check_updates(&cc.egui_ctx);
        }
        app
    }

    // --- Mises à jour -----------------------------------------------------------

    fn update_state(&self) -> UpdateState {
        self.update.lock().map(|s| s.clone()).unwrap_or_default()
    }

    fn set_update(st: &Mutex<UpdateState>, v: UpdateState) {
        if let Ok(mut s) = st.lock() {
            *s = v;
        }
    }

    fn check_updates(&mut self, ctx: &egui::Context) {
        self.last_update_check = Instant::now();
        if matches!(
            self.update_state(),
            UpdateState::Checking | UpdateState::Installing(_) | UpdateState::Done
        ) {
            return;
        }
        let st = self.update.clone();
        Self::set_update(&st, UpdateState::Checking);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = match update::latest() {
                Ok(rel) if update::is_newer(&rel.version, update::current_version()) => {
                    UpdateState::Available(rel)
                }
                Ok(_) => UpdateState::UpToDate,
                Err(e) => UpdateState::Failed(e),
            };
            Self::set_update(&st, r);
            ctx.request_repaint();
        });
    }

    fn install_update(&self, rel: update::Release, ctx: &egui::Context) {
        let st = self.update.clone();
        Self::set_update(&st, UpdateState::Installing(rel.version.clone()));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = std::env::current_exe()
                .map_err(|e| e.to_string())
                .and_then(|exe| {
                    update::install(&rel, &exe)?;
                    // La nouvelle version attend la fermeture de celle-ci avant de démarrer.
                    std::process::Command::new(&exe)
                        .arg("--after-update")
                        .spawn()
                        .map_err(|e| tf("relance impossible ({})", &[&e]))?;
                    Ok(())
                });
            match r {
                Ok(()) => {
                    Self::set_update(&st, UpdateState::Done);
                    win::quit_overlay();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Err(e) => Self::set_update(&st, UpdateState::Failed(e)),
            }
            ctx.request_repaint();
        });
    }

    // --- Image de fond de l'aperçu ---------------------------------------------

    fn pick_bg_image(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title(t("Image de fond de l'aperçu"))
            .add_filter(t("Images"), &["png", "jpg", "jpeg"])
            .pick_file();
        if let Some(path) = picked {
            self.cfg.options.preview_image = path.display().to_string();
            self.cfg.options.preview_bg = 4;
        }
    }

    /// Texture de l'image de fond (chargée au premier usage) et sa taille d'origine.
    fn bg_texture(&mut self, ctx: &egui::Context) -> Option<(Result<TextureHandle, String>, Vec2)> {
        let path = self.cfg.options.preview_image.clone();
        if path.is_empty() {
            return None;
        }
        if self.bg.as_ref().is_none_or(|b| b.path != path) {
            let (tex, size) = match load_bg_image(&path) {
                Ok(img) => {
                    let size = match image::image_dimensions(&path) {
                        Ok((w, h)) => vec2(w as f32, h as f32),
                        Err(_) => vec2(img.width() as f32, img.height() as f32),
                    };
                    (
                        Ok(ctx.load_texture("preview-bg", img, TextureOptions::NEAREST)),
                        size,
                    )
                }
                Err(e) => (Err(e), Vec2::ZERO),
            };
            self.bg = Some(BgImage { path, tex, size });
        }
        self.bg.as_ref().map(|b| (b.tex.clone(), b.size))
    }

    fn notify(&mut self, msg: impl Into<String>, ok: bool) {
        self.toast = Some((msg.into(), ok, Instant::now()));
    }

    fn set_active(&mut self, i: usize) {
        if i < self.cfg.profiles.len() {
            self.cfg.active = i;
            let n = self.cfg.profile().layers.len();
            self.selected = self.selected.min(n.saturating_sub(1));
            self.multi.clear();
            self.animator.reset();
            self.confirm_delete = false;
        }
    }

    // --- Sélection de plusieurs calques ---------------------------------------

    /// Calques sélectionnés (index croissants), le calque principal compris.
    fn selection(&self) -> Vec<usize> {
        let n = self.cfg.profile().layers.len();
        let mut v: Vec<usize> = self.multi.iter().copied().filter(|&i| i < n).collect();
        if self.selected < n && !v.contains(&self.selected) {
            v.push(self.selected);
        }
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Clic sur un calque : seul, avec Ctrl (ajoute ou retire) ou avec Maj (plage).
    fn click_layer(&mut self, i: usize, ctrl: bool, shift: bool) {
        if shift {
            let (a, b) = (self.selected.min(i), self.selected.max(i));
            self.multi = (a..=b).collect();
        } else if ctrl {
            let mut sel = self.selection();
            match sel.iter().position(|&x| x == i) {
                Some(p) if sel.len() > 1 => {
                    sel.remove(p);
                    if self.selected == i {
                        self.selected = *sel.last().unwrap_or(&0);
                    }
                }
                Some(_) => {}
                None => {
                    sel.push(i);
                    self.selected = i;
                }
            }
            self.multi = sel;
        } else {
            self.selected = i;
            self.multi.clear();
        }
    }

    /// Monte ou descend d'un cran tous les calques sélectionnés, en bloc.
    fn move_selection(&mut self, up: bool) {
        let mut sel = self.selection();
        let primary = sel.iter().position(|&i| i == self.selected);
        let layers = &mut self.cfg.profile_mut().layers;
        let n = layers.len();
        let order: Vec<usize> = if up {
            (0..sel.len()).rev().collect()
        } else {
            (0..sel.len()).collect()
        };
        for k in order {
            let i = sel[k];
            let to = if up { i + 1 } else { i.wrapping_sub(1) };
            if to < n && !sel.contains(&to) {
                layers.swap(i, to);
                sel[k] = to;
            }
        }
        if let Some(p) = primary {
            self.selected = sel[p];
        }
        self.multi = if sel.len() > 1 { sel } else { Vec::new() };
        self.animator.reset();
    }

    fn duplicate_selection(&mut self) {
        let sel = self.selection();
        let layers = &mut self.cfg.profile_mut().layers;
        let mut copies = Vec::new();
        // Du haut vers le bas : les index encore à traiter ne bougent pas.
        for &i in sel.iter().rev() {
            let mut copy = layers[i].clone();
            copy.name = tf("{} (copie)", &[&copy.display_name()]);
            layers.insert(i + 1, copy);
            // Chaque copie déjà placée au-dessus est décalée d'un cran par celle-ci.
            for c in copies.iter_mut() {
                *c += 1;
            }
            copies.push(i + 1);
        }
        copies.sort_unstable();
        self.selected = copies.last().copied().unwrap_or(0);
        self.multi = if copies.len() > 1 { copies } else { Vec::new() };
        self.animator.reset();
    }

    fn delete_selection(&mut self) {
        let sel = self.selection();
        let layers = &mut self.cfg.profile_mut().layers;
        for &i in sel.iter().rev() {
            layers.remove(i);
        }
        let first = sel.first().copied().unwrap_or(0);
        self.selected = first.min(layers.len().saturating_sub(1));
        self.multi.clear();
        self.animator.reset();
    }

    /// Raccourcis de l'éditeur : Suppr, Ctrl+D (dupliquer), Ctrl+A (tout sélectionner).
    fn editor_shortcuts(&mut self, ctx: &egui::Context, capturing_key: bool) {
        if self.page != Page::Editor
            || self.dialog != Dialog::None
            || capturing_key
            || ctx.egui_wants_keyboard_input()
            || self.cfg.profile().layers.is_empty()
        {
            return;
        }
        let dup = KeyboardShortcut::new(Modifiers::COMMAND, Key::D);
        let all = KeyboardShortcut::new(Modifiers::COMMAND, Key::A);
        let (del, dup, all) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::Delete),
                i.consume_shortcut(&dup),
                i.consume_shortcut(&all),
            )
        });
        if del {
            self.delete_selection();
        } else if dup {
            self.duplicate_selection();
        } else if all {
            self.multi = (0..self.cfg.profile().layers.len()).collect();
        }
    }

    // --- Synchronisation ----------------------------------------------------

    fn sync_external(&mut self) {
        if !self.file_changed.swap(false, Ordering::SeqCst) {
            return;
        }
        let disk = Config::load();
        if disk == self.saved {
            return;
        }
        if self.cfg == self.saved {
            // Aucune modification locale en attente : on reprend tout le fichier
            // (changement fait par l'overlay ou par le serveur MCP).
            let layers_changed = disk.profile().layers.len() != self.cfg.profile().layers.len();
            if layers_changed || disk.active != self.cfg.active {
                self.multi.clear();
            }
            self.cfg = disk.clone();
            self.pushed = disk.clone();
            self.hist_base = disk.clone();
            self.saved = disk;
            let n = self.cfg.profile().layers.len();
            self.selected = self.selected.min(n.saturating_sub(1));
            if layers_changed {
                self.animator.reset();
            }
            return;
        }
        // Modifications locales en cours : on ne reprend que le profil actif et la visibilité.
        if disk.active < self.cfg.profiles.len() && disk.active != self.cfg.active {
            self.set_active(disk.active);
        }
        self.cfg.options.visible = disk.options.visible;
        self.cfg.options.update_seen = disk.options.update_seen.clone();
        self.saved.active = self.cfg.active;
        self.saved.options.visible = self.cfg.options.visible;
        self.saved.options.update_seen = disk.options.update_seen;
        // Changement venu de l'overlay (raccourci) : pas une étape à annuler.
        self.hist_base.active = self.cfg.active;
        self.hist_base.options.visible = self.cfg.options.visible;
    }

    // --- Captures demandées par le serveur MCP ------------------------------

    fn poll_ui_request(&mut self, ctx: &egui::Context) {
        if self.ui_job.is_none() && self.ui_flag.load(Ordering::SeqCst) {
            let path = uictl::request_path();
            let bytes = std::fs::read(&path);
            let _ = std::fs::remove_file(&path);
            self.ui_flag.store(false, Ordering::SeqCst);
            match bytes.map(|b| serde_json::from_slice::<UiRequest>(&b)) {
                Ok(Ok(req)) => self.start_ui_job(req),
                Ok(Err(e)) => write_ui_response(&UiResponse {
                    error: tf("demande illisible : {}", &[&e]),
                    ..Default::default()
                }),
                Err(_) => {}
            }
        }
        let Some(job) = &mut self.ui_job else {
            FORCE_OPEN.with(|f| f.set(false));
            return;
        };
        FORCE_OPEN.with(|f| f.set(job.req.expand_all));
        ctx.request_repaint();
        if job.frames > 0 {
            // Une fenêtre ouverte pour la capture apparaît en fondu : on attend la fin.
            let fading = self.dialog_from_job && job.started.elapsed() < DIALOG_FADE;
            if job.frames == 1 && fading {
                return;
            }
            // Quelques images pour que la mise en page se stabilise, puis capture.
            job.frames -= 1;
            if job.frames == 0 {
                let done = job.done.clone();
                let id = job.req.id;
                ctx.request_screenshot(move |img| {
                    write_ui_response(&save_capture(id, &img));
                    done.store(true, Ordering::SeqCst);
                });
            }
            return;
        }
        let timed_out = job.started.elapsed() > Duration::from_secs(6);
        if job.done.load(Ordering::SeqCst) || timed_out {
            if timed_out && !job.done.load(Ordering::SeqCst) {
                write_ui_response(&UiResponse {
                    id: job.req.id,
                    error: t("la capture n'a pas abouti (fenêtre réduite ?)").into(),
                    ..Default::default()
                });
            }
            if !job.req.select_layers.is_empty() {
                self.multi.clear();
            }
            if !job.req.search.is_empty() {
                self.profile_search.clear();
            }
            if std::mem::take(&mut self.dialog_from_job) {
                self.dialog = Dialog::None;
                self.wizard_pick = None;
            }
            self.ui_job = None;
            self.scroll_to = None;
            self.open_add_menu = false;
            egui::Popup::close_all(ctx);
            FORCE_OPEN.with(|f| f.set(false));
        }
    }

    fn start_ui_job(&mut self, req: UiRequest) {
        if let Some(p) = req.profile {
            self.set_active(p);
        }
        self.page = match req.page.as_str() {
            "library" => Page::Library,
            "profiles" => Page::Profiles,
            "position" => Page::Position,
            "options" => Page::Options,
            _ => Page::Editor,
        };
        if let Some(l) = req.layer {
            if l < self.cfg.profile().layers.len() {
                self.selected = l;
            }
        }
        self.scroll_to = Some(req.scroll.max(0.0));
        self.open_add_menu = req.open_add_menu;
        self.confirm_delete = false;
        if !req.select_layers.is_empty() {
            let n = self.cfg.profile().layers.len();
            self.multi = req
                .select_layers
                .iter()
                .copied()
                .filter(|&i| i < n)
                .collect();
            if let Some(&top) = self.multi.iter().max() {
                self.selected = top;
            }
        }
        self.profile_search = req.search.clone();
        match req.dialog.as_str() {
            "news" => {
                self.dialog = Dialog::News {
                    entries: changelog::entries(),
                    after_update: false,
                };
                self.dialog_from_job = true;
            }
            "wizard" => {
                self.dialog = Dialog::Wizard {
                    step: req.wizard_step.min(2),
                    first_run: false,
                };
                self.dialog_from_job = true;
            }
            // Ferme la fenêtre du dessus, comme l'aurait fait un clic sur son bouton.
            "none" => self.close_dialog(),
            _ => {}
        }
        self.ui_job = Some(UiJob {
            req,
            frames: 6,
            started: Instant::now(),
            done: Arc::new(AtomicBool::new(false)),
        });
    }

    fn poll_host(&mut self, ctx: &egui::Context) {
        if self.last_host_check.elapsed() >= Duration::from_secs(1) {
            self.host_ok = win::host_running();
            self.last_host_check = Instant::now();
        }
        // Fenêtre laissée ouverte longtemps : on redemande de temps en temps.
        if self.cfg.options.check_updates && self.last_update_check.elapsed() >= UPDATE_EVERY {
            self.check_updates(ctx);
        }
        ctx.request_repaint_after(Duration::from_secs(1));
    }

    /// Applique un changement de langue (options, annulation, autre fenêtre).
    fn apply_language(&mut self, ctx: &egui::Context) {
        if self.cfg.options.language == self.lang {
            return;
        }
        self.lang = self.cfg.options.language;
        i18n::set(self.lang);
        // Les réticules fournis nomment leurs calques dans la langue de l'interface.
        self.presets = presets::all();
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(win::settings_title().into()));
        if let Dialog::News {
            entries,
            after_update,
        } = &mut self.dialog
        {
            *entries = if *after_update {
                changelog::since(&self.cfg.options.last_seen_version)
            } else {
                changelog::entries()
            };
        }
    }

    /// Pendant un réglage, l'overlay reçoit un aperçu en direct par message (sans
    /// toucher au disque) ; le fichier n'est réécrit qu'au plus toutes les 200 ms.
    fn autosave(&mut self, ctx: &egui::Context) {
        if self.cfg == self.saved {
            return;
        }
        if self.cfg != self.pushed && self.last_push.elapsed() >= PUSH_EVERY {
            let mut preview = self.cfg.clone();
            preview.sanitize();
            win::send_config_to_host(&preview, false);
            self.pushed = self.cfg.clone();
            self.last_push = Instant::now();
        }
        if self.last_save.elapsed() >= SAVE_EVERY {
            self.cfg.sanitize();
            match self.cfg.save() {
                Ok(()) => {
                    self.saved = self.cfg.clone();
                    self.pushed = self.cfg.clone();
                    win::post_host(win::WM_MIRE_RELOAD, 0);
                    // Longue séance : une sauvegarde automatique de temps en temps.
                    if self.cfg.options.backups && self.last_backup.elapsed() >= BACKUP_EVERY {
                        self.last_backup = Instant::now();
                        if backup::snapshot(&self.cfg) == Ok(true) {
                            self.backups = None;
                        }
                    }
                }
                Err(e) => self.notify(tf("Enregistrement impossible : {}", &[&e]), false),
            }
            self.last_save = Instant::now();
        } else {
            let wait = SAVE_EVERY.saturating_sub(self.last_save.elapsed());
            ctx.request_repaint_after(wait.min(PUSH_EVERY));
        }
    }

    // --- Annuler / Rétablir ---------------------------------------------------

    /// Enregistre une étape d'historique quand la configuration a changé. Un glissement
    /// de curseur compte pour une seule étape (enregistrée au relâchement), et les
    /// frappes rapprochées dans un champ texte sont regroupées.
    fn track_history(&mut self, ctx: &egui::Context) {
        if same_content(&self.cfg, &self.hist_base) {
            return;
        }
        if ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        let typing = ctx.egui_wants_keyboard_input();
        let merge = typing && self.hist_time.elapsed() < Duration::from_millis(1000);
        if !merge {
            self.undo.push(self.hist_base.clone());
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.hist_base = self.cfg.clone();
        self.hist_time = Instant::now();
    }

    fn restore(&mut self, mut c: Config) {
        // L'affichage de l'aperçu (zoom, fond) et le suivi des versions ne font pas
        // partie de l'historique.
        keep_session_state(&mut c, &self.cfg);
        c.sanitize();
        self.cfg = c;
        self.hist_base = self.cfg.clone();
        self.hist_time = Instant::now() - Duration::from_secs(10);
        let n = self.cfg.profile().layers.len();
        self.selected = self.selected.min(n.saturating_sub(1));
        self.multi.clear();
        self.animator.reset();
        self.confirm_delete = false;
    }

    fn undo(&mut self) {
        self.track_history_now();
        if let Some(prev) = self.undo.pop() {
            self.redo.push(self.cfg.clone());
            self.restore(prev);
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(self.cfg.clone());
            self.restore(next);
        }
    }

    /// Valide tout de suite une modification encore en cours (avant d'annuler).
    fn track_history_now(&mut self) {
        if !same_content(&self.cfg, &self.hist_base) {
            self.undo.push(self.hist_base.clone());
            self.redo.clear();
            self.hist_base = self.cfg.clone();
        }
    }

    fn history_shortcuts(&mut self, ctx: &egui::Context) {
        // Dans un champ texte, Ctrl+Z reste celui du champ.
        if self.capture.is_some() || self.dialog != Dialog::None || ctx.egui_wants_keyboard_input()
        {
            return;
        }
        let redo_a = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        let redo_b = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);
        let undo = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
        let (r, u) = ctx.input_mut(|i| {
            let r = i.consume_shortcut(&redo_a) || i.consume_shortcut(&redo_b);
            (r, !r && i.consume_shortcut(&undo))
        });
        if r {
            self.redo();
        } else if u {
            self.undo();
        }
    }

    // --- Raccourcis ---------------------------------------------------------

    fn begin_capture(&mut self, f: HotkeyField) {
        self.capture = Some(f);
        // L'overlay libère ses raccourcis pour qu'on puisse les saisir ici.
        win::post_host(win::WM_MIRE_SUSPEND_HOTKEYS, 1);
    }

    fn end_capture(&mut self) {
        self.capture = None;
        win::post_host(win::WM_MIRE_SUSPEND_HOTKEYS, 0);
    }

    fn handle_capture(&mut self, ctx: &egui::Context) {
        if let Some(i) = self.weapon_capture {
            for ev in ctx.input(|i| i.events.clone()) {
                if let egui::Event::Key {
                    key, pressed: true, ..
                } = ev
                {
                    if key != Key::Escape {
                        if let (Some(vk), Some(k)) =
                            (key_to_vk(key), self.cfg.options.weapon_keys.get_mut(i))
                        {
                            k.vk = vk;
                        }
                    }
                    self.weapon_capture = None;
                    return;
                }
            }
            return;
        }
        let Some(field) = self.capture else { return };
        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = ev
            {
                if key == Key::Escape {
                    self.end_capture();
                    return;
                }
                if (key == Key::Backspace || key == Key::Delete) && !modifiers.any() {
                    *field.slot(&mut self.cfg.options.hotkeys) = None;
                    self.end_capture();
                    return;
                }
                if let Some(vk) = key_to_vk(key) {
                    *field.slot(&mut self.cfg.options.hotkeys) = Some(Hotkey {
                        ctrl: modifiers.ctrl,
                        alt: modifiers.alt,
                        shift: modifiers.shift,
                        win: false,
                        vk,
                    });
                    self.end_capture();
                    return;
                }
            }
        }
    }

    // --- Actions ------------------------------------------------------------

    fn import_code(&mut self) {
        let screen_h = win::screen_height(&self.cfg.options.monitor);
        match Profile::from_any_code_with_notes(&self.code_input, screen_h) {
            Ok((mut p, notes)) => {
                p.name = self.cfg.unique_profile_name(&p.name);
                let name = p.name.clone();
                let code = self.code_input.trim();
                let mut msg = if code.starts_with("MIRE1:") {
                    tf("Profil « {} » importé.", &[&name])
                } else if crate::cs2::is_code(code) {
                    tf(
                        "Profil « {} » créé depuis le code CS2 (réticule au repos).",
                        &[&name],
                    )
                } else {
                    tf(
                        "Profil « {} » créé depuis le code Valorant (réticule au repos).",
                        &[&name],
                    )
                };
                for n in notes {
                    msg.push(' ');
                    msg.push_str(&n);
                }
                self.cfg.profiles.push(p);
                self.set_active(self.cfg.profiles.len() - 1);
                self.selected = 0;
                self.code_input.clear();
                self.notify(msg, true);
            }
            Err(e) => self.notify(e, false),
        }
    }

    fn export_png(&mut self) {
        let name: String = self
            .cfg
            .profile()
            .name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == ' ' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("{}.png", name.trim()))
            .add_filter(t("Image PNG"), &["png"])
            .save_file()
        else {
            return;
        };
        let pm = render::render(&self.cfg.profile().layers, None, &mut self.images);
        match pm.save_png(&path) {
            Ok(()) => self.notify(t("Image exportée"), true),
            Err(e) => self.notify(tf("Export impossible : {}", &[&e]), false),
        }
    }

    /// Fait jouer l'animation du réticule survolé : clics simulés en boucle
    /// (0,8 s maintenu, 0,8 s relâché).
    fn animate_hovered(&mut self, ctx: &egui::Context) {
        let Some(i) = self.hover_preset else { return };
        let Some(preset) = self.presets.get(i) else {
            return;
        };
        let now = Instant::now();
        let dt = (now - self.hover_last).as_secs_f32();
        self.hover_last = now;
        let t = self.hover_start.elapsed().as_secs_f32() % 1.6;
        let held = t < 0.8;
        let fx = self.hover_anim.update(&preset.layers, Input::all(held), dt);
        let pm = render::render(&preset.layers, Some(&fx), &mut self.images);
        let img = ColorImage::from_rgba_premultiplied(
            [pm.width() as usize, pm.height() as usize],
            pm.data(),
        );
        match &mut self.hover_tex {
            Some(t) => t.set(img, TextureOptions::NEAREST),
            None => {
                self.hover_tex =
                    Some(ctx.load_texture("preset-hover", img, TextureOptions::NEAREST))
            }
        }
        ctx.request_repaint();
    }

    fn ensure_thumbs(&mut self, ctx: &egui::Context) {
        if !self.thumbs.is_empty() {
            return;
        }
        for (i, p) in self.presets.iter().enumerate() {
            let pm = render::render(&p.layers, None, &mut self.images);
            let img = ColorImage::from_rgba_premultiplied(
                [pm.width() as usize, pm.height() as usize],
                pm.data(),
            );
            let tex = ctx.load_texture(format!("preset-{i}"), img, TextureOptions::NEAREST);
            let still: Vec<Layer> = p.layers.iter().map(|l| l.still()).collect();
            self.thumbs.push(Thumb {
                tex,
                size: pm.width() as f32,
                rest: render::canvas_size(&still) as f32,
            });
        }
    }

    // --- Mise en page -------------------------------------------------------

    fn top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            ui.add(egui::Image::new(&self.logo).fit_to_exact_size(vec2(30.0, 30.0)));
            ui.add_space(2.0);
            ui.label(
                RichText::new("MIRE")
                    .family(bold())
                    .size(19.0)
                    .color(Color32::WHITE),
            );
            ui.label(RichText::new(t("Réticule overlay")).color(DIM));
            ui.add_space(14.0);
            if ui
                .add_enabled(!self.undo.is_empty(), Button::new(t("Annuler")))
                .on_hover_text(t("Annuler la dernière modification (Ctrl+Z)"))
                .clicked()
            {
                self.undo();
            }
            if ui
                .add_enabled(!self.redo.is_empty(), Button::new(t("Rétablir")))
                .on_hover_text(t("Rétablir (Ctrl+Y)"))
                .clicked()
            {
                self.redo();
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.host_ok {
                    ui.label(RichText::new(t("● Overlay actif")).color(ACCENT));
                } else {
                    if ui.button(t("Démarrer l'overlay")).clicked() {
                        win::spawn_self("--no-settings");
                        self.last_host_check = Instant::now() - Duration::from_millis(700);
                    }
                    ui.label(RichText::new(t("● Overlay arrêté")).color(DANGER));
                }
                ui.add_space(16.0);
                let mut vis = self.cfg.options.visible;
                if toggle(ui, &mut vis).changed() {
                    self.cfg.options.visible = vis;
                }
                ui.label(t("Réticule affiché"));
                ui.add_space(16.0);

                let active = self.cfg.active;
                let mut chosen = None;
                egui::ComboBox::from_id_salt("profile_combo")
                    .width(180.0)
                    .selected_text(self.cfg.profile().name.clone())
                    .show_ui(ui, |ui| {
                        // Même ordre que la page Profils : dossier par dossier.
                        let mut last = String::new();
                        for i in self.cfg.display_order() {
                            let p = &self.cfg.profiles[i];
                            let folder = p.folder.trim();
                            if folder != last {
                                last = folder.to_string();
                                if !folder.is_empty() {
                                    ui.label(RichText::new(folder).size(11.5).color(DIM));
                                }
                            }
                            if ui.selectable_label(i == active, p.name.as_str()).clicked() {
                                chosen = Some(i);
                            }
                        }
                    });
                if let Some(i) = chosen {
                    self.set_active(i);
                }
                ui.label(RichText::new(t("Profil")).color(DIM));
            });
        });
    }

    fn nav(&mut self, ui: &mut Ui) {
        let pages = [
            (Page::Editor, "✎", t("Éditeur")),
            (Page::Library, "▦", t("Bibliothèque")),
            (Page::Profiles, "☰", t("Profils")),
            (Page::Position, "✥", t("Position")),
            (Page::Options, "⚙", t("Options")),
        ];
        for (page, icon, label) in pages {
            let selected = self.page == page;
            let (rect, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
            let p = ui.painter();
            let fill = if selected {
                BG3
            } else if resp.hovered() {
                BG2
            } else {
                Color32::TRANSPARENT
            };
            p.rect_filled(rect, CornerRadius::same(8), fill);
            if selected {
                p.rect_filled(
                    Rect::from_min_size(pos2(rect.left(), rect.top() + 9.0), vec2(3.0, 20.0)),
                    CornerRadius::same(2),
                    ACCENT,
                );
            }
            p.text(
                pos2(rect.left() + 17.0, rect.center().y),
                Align2::LEFT_CENTER,
                icon,
                FontId::proportional(16.0),
                if selected { ACCENT } else { DIM },
            );
            p.text(
                pos2(rect.left() + 42.0, rect.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(14.5),
                if selected { Color32::WHITE } else { TEXT },
            );
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.page = page;
                self.confirm_delete = false;
            }
            ui.add_space(2.0);
        }

        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.label(
                RichText::new(concat!("Mire ", env!("CARGO_PKG_VERSION")))
                    .size(11.5)
                    .color(DIM),
            );
            if let UpdateState::Available(rel) = self.update_state() {
                if ui
                    .add(
                        Button::new(
                            RichText::new(tf("⬆ Version {} disponible", &[&rel.version]))
                                .size(11.5)
                                .color(ACCENT),
                        )
                        .frame(false),
                    )
                    .on_hover_text(t("Voir dans Options › Mises à jour"))
                    .clicked()
                {
                    self.page = Page::Options;
                    self.scroll_to = Some(f32::MAX);
                    self.scroll_hold = 3;
                }
            }
            if let Some(h) = self.cfg.options.hotkeys.toggle {
                ui.label(
                    RichText::new(tf("{} : afficher / masquer", &[&h.label()]))
                        .size(11.5)
                        .color(DIM),
                );
            }
        });
    }

    // --- Éditeur ------------------------------------------------------------

    fn editor(&mut self, ui: &mut Ui) {
        egui::Panel::left("layers_panel")
            .exact_size(256.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(card().outer_margin(Margin {
                left: 0,
                right: 12,
                top: 0,
                bottom: 0,
            }))
            .show(ui, |ui| self.layers_panel(ui));
        egui::Panel::right("props_panel")
            .exact_size(372.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(card().outer_margin(Margin {
                left: 12,
                right: 0,
                top: 0,
                bottom: 0,
            }))
            .show(ui, |ui| self.props_panel(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.preview_panel(ui));
    }

    fn layers_panel(&mut self, ui: &mut Ui) {
        let mut add: Option<LayerKind> = None;
        ui.horizontal(|ui| {
            title(ui, t("Calques"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let menu = ui.menu_button(RichText::new(t("+ Ajouter")).color(ACCENT), |ui| {
                    for k in LayerKind::ALL {
                        if ui.button(k.label()).clicked() {
                            add = Some(k);
                            ui.close();
                        }
                    }
                });
                if self.open_add_menu {
                    let id = egui::Popup::default_response_id(&menu.response);
                    if !egui::Popup::is_id_open(ui.ctx(), id) {
                        egui::Popup::open_id(ui.ctx(), id);
                    }
                }
            });
        });
        if let Some(k) = add {
            let layers = &mut self.cfg.profile_mut().layers;
            layers.push(Layer::new(k));
            self.selected = layers.len() - 1;
            self.multi.clear();
        }
        hint(
            ui,
            t(
                "Le calque du haut est dessiné par-dessus les autres. Glisse une rangée pour la déplacer. \
             Ctrl + clic ou Maj + clic : plusieurs calques à la fois.",
            ),
        );
        ui.add_space(4.0);

        let n = self.cfg.profile().layers.len();
        let chosen = self.selection();
        let mut select = None;
        let mut toggle_vis = None;
        // Glisser-déposer : (calque déplacé, place visée dans la liste affichée).
        let mut moved: Option<(usize, usize)> = None;
        let list_h = (ui.available_height() - 46.0).max(80.0);
        egui::ScrollArea::vertical()
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if n == 0 {
                    hint(ui, t("Aucun calque. Ajoute-en un avec « + Ajouter »."));
                }
                // La liste est affichée à l'envers : rangée 0 = calque du dessus.
                for (row, i) in (0..n).rev().enumerate() {
                    let l = &self.cfg.profile().layers[i];
                    let (resp, eye) = layer_row(ui, i, l, chosen.contains(&i));
                    if eye {
                        toggle_vis = Some(i);
                    } else if resp.clicked() {
                        let m = ui.input(|i| i.modifiers);
                        select = Some((i, m.command || m.ctrl, m.shift));
                    }
                    if resp.drag_started() {
                        resp.dnd_set_drag_payload(i);
                    }
                    if resp.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    }
                    // Ligne d'insertion au-dessus ou en dessous de la rangée survolée.
                    let above = ui
                        .ctx()
                        .pointer_hover_pos()
                        .is_some_and(|p| p.y < resp.rect.center().y);
                    if resp.dnd_hover_payload::<usize>().is_some() {
                        let y = if above {
                            resp.rect.top() - 2.0
                        } else {
                            resp.rect.bottom() + 1.5
                        };
                        ui.painter()
                            .hline(resp.rect.x_range(), y, Stroke::new(2.0, ACCENT));
                    }
                    if let Some(src) = resp.dnd_release_payload::<usize>() {
                        moved = Some((*src, if above { row } else { row + 1 }));
                    }
                    ui.add_space(3.0);
                }
            });
        if let Some(i) = toggle_vis {
            // L'œil d'un calque sélectionné parmi plusieurs les affiche ou les masque tous.
            let on = !self.cfg.profile().layers[i].visible;
            let targets = if chosen.len() > 1 && chosen.contains(&i) {
                chosen.clone()
            } else {
                vec![i]
            };
            for t in targets {
                self.cfg.profile_mut().layers[t].visible = on;
            }
        }
        if let Some((i, ctrl, shift)) = select {
            self.click_layer(i, ctrl, shift);
        }
        if let Some((src, gap)) = moved {
            if let Some(dst) = reorder(&mut self.cfg.profile_mut().layers, src, gap) {
                self.selected = dst;
                self.multi.clear();
                self.animator.reset();
            }
        }

        ui.add_space(6.0);
        let sel = self.selection();
        let has = !sel.is_empty();
        let top = sel.last().copied().unwrap_or(0);
        let bottom = sel.first().copied().unwrap_or(0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(has && top + 1 < n, Button::new("⬆"))
                .on_hover_text(t("Monter (vers le dessus)"))
                .clicked()
            {
                self.move_selection(true);
            }
            if ui
                .add_enabled(has && bottom > 0, Button::new("⬇"))
                .on_hover_text(t("Descendre (vers le dessous)"))
                .clicked()
            {
                self.move_selection(false);
            }
            if ui
                .add_enabled(has, Button::new(t("⧉ Dupliquer")))
                .on_hover_text(t("Dupliquer (Ctrl+D)"))
                .clicked()
            {
                self.duplicate_selection();
            }
            if ui
                .add_enabled(has, Button::new(RichText::new("🗑").color(DANGER)))
                .on_hover_text(t("Supprimer (Suppr)"))
                .clicked()
            {
                self.delete_selection();
            }
        });
    }

    fn props_panel(&mut self, ui: &mut Ui) {
        let n = self.cfg.profile().layers.len();
        if self.selected >= n {
            title(ui, t("Propriétés"));
            hint(ui, t("Sélectionne ou ajoute un calque pour le modifier."));
            return;
        }
        let chosen = self.selection();
        if chosen.len() > 1 {
            let sc_out = scroll_area(self.scroll_to.map(|y| y.min(self.scroll_max)))
                .show(ui, |ui| self.multi_props(ui, &chosen));
            self.scroll_max = (sc_out.content_size.y - sc_out.inner_rect.height()).max(0.0);
            return;
        }
        let sel = self.selected;
        let mut notice: Option<(String, bool)> = None;
        let mut split = false;
        let sc_out = scroll_area(self.scroll_to.map(|y| y.min(self.scroll_max))).show(ui, |ui| {
            let l = &mut self.cfg.profile_mut().layers[sel];
            layer_props(ui, l, &mut notice, &mut split);
        });
        self.scroll_max = (sc_out.content_size.y - sc_out.inner_rect.height()).max(0.0);
        if split {
            let layers = &mut self.cfg.profile_mut().layers;
            let parts = layers[sel].split_arms();
            let n = parts.len();
            layers.splice(sel..=sel, parts);
            // La branche du haut, en tête de liste.
            self.selected = sel + n - 1;
            self.multi.clear();
            self.animator.reset();
            notice = Some((
                tf(
                    "Croix séparée en {} calques : glisse-les pour changer l'ordre",
                    &[&n],
                ),
                true,
            ));
        }
        if let Some((m, ok)) = notice {
            self.notify(m, ok);
        }
    }

    /// Réglages communs à plusieurs calques sélectionnés.
    fn multi_props(&mut self, ui: &mut Ui, chosen: &[usize]) {
        title(ui, &tf("{} calques sélectionnés", &[&chosen.len()]));
        hint(
            ui,
            t(
                "Ces réglages s'appliquent à tous les calques sélectionnés. Clique sur un seul calque pour le régler en détail.",
            ),
        );
        ui.add_space(6.0);
        let layers = &mut self.cfg.profile_mut().layers;
        let first = layers[chosen[0]].clone();
        let shapes: Vec<usize> = chosen
            .iter()
            .copied()
            .filter(|&i| layers[i].kind != LayerKind::Image)
            .collect();

        section(ui, t("Couleur et opacité"), true, |ui| {
            let mut color = first.color;
            let mut opacity = first.opacity;
            grid(ui, "multi_color", |ui| {
                ui.label(t("Couleur"));
                ui.horizontal(|ui| color_button(ui, &mut color));
                ui.end_row();
                ui.label("");
                swatches(ui, &mut color);
                ui.end_row();
                percent(ui, t("Opacité"), &mut opacity);
            });
            if color != first.color {
                for &i in &shapes {
                    layers[i].color = color;
                    // Une croix multicolore reprend aussi cette couleur sur ses branches.
                    if let Some(arms) = layers[i].arm_colors.as_mut() {
                        *arms = [color; 4];
                    }
                }
            }
            if opacity != first.opacity {
                for &i in chosen {
                    layers[i].opacity = opacity;
                }
            }
        });

        section(ui, t("Contour et halo"), true, |ui| {
            ui.horizontal(|ui| {
                ui.label(t("Contour"));
                if ui.button(t("Avec")).clicked() {
                    shapes.iter().for_each(|&i| layers[i].outline = true);
                }
                if ui.button(t("Sans")).clicked() {
                    shapes.iter().for_each(|&i| layers[i].outline = false);
                }
            });
            ui.horizontal(|ui| {
                ui.label(t("Halo lumineux"));
                if ui.button(t("Avec")).clicked() {
                    shapes.iter().for_each(|&i| layers[i].glow = true);
                }
                if ui.button(t("Sans")).clicked() {
                    shapes.iter().for_each(|&i| layers[i].glow = false);
                }
            });
        });

        section(ui, t("Position"), true, |ui| {
            let (mut dx, mut dy) = (0.0f32, 0.0f32);
            ui.horizontal(|ui| {
                egui::Grid::new("multi_nudge")
                    .spacing([4.0, 4.0])
                    .show(ui, |ui| {
                        let b = |t: &str| Button::new(t).min_size(vec2(30.0, 26.0));
                        ui.label("");
                        if ui.add(b("▲")).clicked() {
                            dy = -1.0;
                        }
                        ui.label("");
                        ui.end_row();
                        if ui.add(b("◀")).clicked() {
                            dx = -1.0;
                        }
                        ui.label("");
                        if ui.add(b("▶")).clicked() {
                            dx = 1.0;
                        }
                        ui.end_row();
                        ui.label("");
                        if ui.add(b("▼")).clicked() {
                            dy = 1.0;
                        }
                        ui.label("");
                        ui.end_row();
                    });
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    hint(ui, t("Déplace tous les calques sélectionnés d'un pixel."));
                    if ui.button(t("Recentrer")).clicked() {
                        for &i in chosen {
                            layers[i].offset_x = 0.0;
                            layers[i].offset_y = 0.0;
                        }
                    }
                });
            });
            if dx != 0.0 || dy != 0.0 {
                for &i in chosen {
                    layers[i].offset_x += dx;
                    layers[i].offset_y += dy;
                }
            }
        });

        section(ui, t("Affichage"), true, |ui| {
            ui.horizontal(|ui| {
                if ui.button(t("Afficher")).clicked() {
                    chosen.iter().for_each(|&i| layers[i].visible = true);
                }
                if ui.button(t("Masquer")).clicked() {
                    chosen.iter().for_each(|&i| layers[i].visible = false);
                }
            });
        });
        ui.add_space(6.0);
        hint(
            ui,
            t(
                "Les boutons sous la liste montent, descendent, dupliquent ou suppriment toute la sélection.",
            ),
        );
    }

    fn preview_panel(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            title(ui, t("Aperçu"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let zoom = &mut self.cfg.options.preview_zoom;
                if ui.add_enabled(*zoom < 10.0, Button::new("+")).clicked() {
                    *zoom = (zoom.round() + 1.0).min(10.0);
                }
                ui.label(RichText::new(format!("{:.0}×", zoom.round())).monospace());
                if ui.add_enabled(*zoom > 1.0, Button::new("−")).clicked() {
                    *zoom = (zoom.round() - 1.0).max(1.0);
                }
                ui.label(RichText::new(t("Zoom")).color(DIM));
            });
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("Fond")).color(DIM));
            for (i, name) in [t("Sombre"), t("Clair"), t("Damier"), t("Décor")]
                .iter()
                .enumerate()
            {
                let on = self.cfg.options.preview_bg == i as u8;
                if ui.selectable_label(on, *name).clicked() {
                    self.cfg.options.preview_bg = i as u8;
                }
            }
            let on = self.cfg.options.preview_bg == 4;
            let label = if self.cfg.options.preview_image.is_empty() || on {
                t("Image…")
            } else {
                t("Image")
            };
            if ui
                .selectable_label(on, label)
                .on_hover_text(t(
                    "Une capture d'écran de ton jeu derrière le réticule, à la même échelle",
                ))
                .clicked()
            {
                if on || self.cfg.options.preview_image.is_empty() {
                    self.pick_bg_image();
                } else {
                    self.cfg.options.preview_bg = 4;
                }
            }
        });
        ui.add_space(4.0);

        let size = vec2(
            ui.available_width(),
            (ui.available_height() - 34.0).max(160.0),
        );
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let bg = self.cfg.options.preview_bg;
        let painter = ui.painter_at(rect);
        paint_background(&painter, rect, bg);
        let bg_image = if bg == 4 { self.bg_texture(&ctx) } else { None };
        let offset = {
            let p = self.cfg.profile();
            vec2(p.offset_x as f32, p.offset_y as f32)
        };
        // Le milieu de la capture est le milieu de l'écran, là où le jeu met son réticule.
        let paint_image = |painter: &egui::Painter, area: Rect, scale: f32| match &bg_image {
            Some((Ok(tex), size)) => {
                let r = Rect::from_center_size(area.center() - offset * scale, *size * scale);
                painter.image(tex.id(), r, UV, Color32::WHITE);
            }
            Some((Err(e), _)) => {
                painter.text(
                    area.center_top() + vec2(0.0, 16.0),
                    Align2::CENTER_TOP,
                    e,
                    FontId::proportional(12.0),
                    WARN,
                );
            }
            None => {}
        };
        let ppp0 = ctx.pixels_per_point();
        let zoom0 = self.cfg.options.preview_zoom.round().max(1.0);
        paint_image(&painter, rect, zoom0 / ppp0);

        // Clic gauche / droit maintenu sur l'aperçu = déclencheurs des animations.
        let (pd, sd) = ctx.input(|i| (i.pointer.primary_down(), i.pointer.secondary_down()));
        let over = resp.hovered() || resp.is_pointer_button_down_on();
        let mut input = Input {
            left: pd && over,
            right: sd && over,
            ..Default::default()
        };
        // Touches des animations : prises en compte quand cette fenêtre est active.
        if ctx.input(|i| i.focused) {
            for vk in render::trigger_keys(&self.cfg.profiles[self.cfg.active].layers) {
                input.set_key(vk, win::key_down(vk as u16));
            }
        }
        let now = Instant::now();
        let dt = if self.preview_moving {
            (now - self.last_frame).as_secs_f32().min(0.1)
        } else {
            0.0
        };
        self.last_frame = now;

        let layers = &self.cfg.profiles[self.cfg.active].layers;
        let fx = self.animator.update(layers, input, dt);
        // On ne redessine en continu que si quelque chose bouge : un réticule animé au
        // clic mais au repos ne coûte rien.
        self.preview_moving =
            self.animator.busy(layers) || input.left || input.right || input.keys != [0; 4];
        let pm = render::render(layers, Some(&fx), &mut self.images);
        let (w, h) = (pm.width() as f32, pm.height() as f32);
        let img = ColorImage::from_rgba_premultiplied(
            [pm.width() as usize, pm.height() as usize],
            pm.data(),
        );
        let tex = match &mut self.preview {
            Some(t) => {
                t.set(img, TextureOptions::NEAREST);
                t.clone()
            }
            None => {
                let t = ctx.load_texture("preview", img, TextureOptions::NEAREST);
                self.preview = Some(t.clone());
                t
            }
        };

        let ppp = ctx.pixels_per_point();
        let zoom = self.cfg.options.preview_zoom.round().max(1.0);
        let sz = vec2(w, h) * zoom / ppp;
        let min = snap(rect.center() - sz / 2.0, ppp);
        painter.image(tex.id(), Rect::from_min_size(min, sz), UV, Color32::WHITE);

        // Encart à la taille réelle (1 pixel du réticule = 1 pixel de l'écran).
        let inset =
            Rect::from_min_size(rect.right_bottom() - vec2(132.0, 132.0), vec2(120.0, 120.0));
        let ip = ui.painter_at(inset);
        paint_background(&ip, inset, bg);
        paint_image(&ip, inset, 1.0 / ppp);
        let s1 = vec2(w, h) / ppp;
        let m1 = snap(inset.center() - s1 / 2.0, ppp);
        ip.image(tex.id(), Rect::from_min_size(m1, s1), UV, Color32::WHITE);
        ip.rect_stroke(
            inset,
            CornerRadius::same(6),
            Stroke::new(1.0, LINE),
            StrokeKind::Inside,
        );
        let label_col = match bg {
            1 => BG3,
            3 | 4 => Color32::WHITE,
            _ => DIM,
        };
        if bg >= 3 {
            // Ombre pour rester lisible sur une capture d'écran.
            ip.text(
                inset.left_top() + vec2(8.0, 6.0),
                Align2::LEFT_TOP,
                t("Taille réelle"),
                FontId::proportional(11.0),
                Color32::BLACK,
            );
        }
        ip.text(
            inset.left_top() + vec2(7.0, 5.0),
            Align2::LEFT_TOP,
            t("Taille réelle"),
            FontId::proportional(11.0),
            label_col,
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0, LINE),
            StrokeKind::Inside,
        );

        if self.preview_moving {
            ctx.request_repaint();
        }

        ui.add_space(6.0);
        let how = if render::trigger_keys(&self.cfg.profiles[self.cfg.active].layers)
            .next()
            .is_some()
        {
            t("Clic sur l'aperçu ou touche choisie : teste les animations.")
        } else {
            t("Clic gauche / droit maintenu sur l'aperçu : teste les animations.")
        };
        hint(
            ui,
            &tf("{}  ·  {}×{} px", &[&how, &pm.width(), &pm.height()]),
        );
    }

    // --- Bibliothèque ---------------------------------------------------------

    fn library(&mut self, ui: &mut Ui) {
        page_header(
            ui,
            t("Bibliothèque"),
            t(
                "« Appliquer » remplace les calques du profil actif. « + Profil » crée un nouveau profil avec ce réticule.",
            ),
        );
        card().show(ui, |ui| {
            ui.horizontal(|ui| {
                title(ui, t("Code de partage"));
                ui.add(
                    TextEdit::singleline(&mut self.code_input)
                        .hint_text(t("Code Mire (MIRE1:…), Valorant (0;P;…) ou CS2 (CS…)"))
                        .desired_width(420.0),
                );
                if ui.button(t("Importer comme nouveau profil")).clicked() {
                    self.import_code();
                }
            });
        });
        ui.add_space(12.0);

        self.ensure_thumbs(ui.ctx());
        self.animate_hovered(ui.ctx());
        let mut action: Option<(usize, bool)> = None;
        let mut hovered: Option<usize> = None;
        let sc_out = scroll_area(self.scroll_to.map(|y| y.min(self.scroll_max))).show(ui, |ui| {
                // Autant de colonnes que possible, cartes élargies pour remplir la ligne.
                let gap = 12.0;
                let avail = ui.available_width() - 2.0;
                let cols = ((avail + gap) / (178.0 + gap)).floor().max(1.0);
                let card_w = ((avail - gap * (cols - 1.0)) / cols).floor().max(178.0);
                // Une rubrique par groupe (Statiques, Animés, Recul), dans l'ordre de la liste.
                let mut groups: Vec<&'static str> = Vec::new();
                for p in &self.presets {
                    if !groups.contains(&p.group) {
                        groups.push(p.group);
                    }
                }
                for (gi, g) in groups.iter().enumerate() {
                    if gi > 0 {
                        ui.add_space(18.0);
                    }
                    title(ui, t(g));
                    if *g == "Recul" {
                        hint(
                            ui,
                            t("Le centre, la barre du haut ou celle du bas bougent tant que le clic gauche est maintenu. \
                             Effet visuel piloté par la souris : il ne suit pas le recul réel du jeu."),
                        );
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(gap, gap);
                        for i in 0..self.presets.len() {
                            if self.presets[i].group != *g {
                                continue;
                            }
                            // Vignette animée pour le réticule survolé.
                            let thumb = &self.thumbs[i];
                            let tex = match (&self.hover_tex, self.hover_preset) {
                                (Some(t), Some(h)) if h == i => t,
                                _ => &thumb.tex,
                            };
                            let (act, hov) = preset_card(
                                ui,
                                &self.presets[i],
                                tex,
                                (thumb.size, thumb.rest),
                                card_w,
                            );
                            if let Some(new_profile) = act {
                                action = Some((i, new_profile));
                            }
                            if hov {
                                hovered = Some(i);
                            }
                        }
                    });
                }
            });
        self.scroll_max = (sc_out.content_size.y - sc_out.inner_rect.height()).max(0.0);
        let forced = self.ui_job.as_ref().and_then(|j| j.req.hover_preset);
        let hovered = forced
            .or(hovered)
            .filter(|&i| i < self.presets.len() && self.presets[i].animated());
        if hovered != self.hover_preset {
            self.hover_preset = hovered;
            self.hover_anim.reset();
            self.hover_start = Instant::now();
            self.hover_last = Instant::now();
            self.hover_tex = None;
        }

        if let Some((i, new_profile)) = action {
            let preset = &self.presets[i];
            let layers = preset.layers.clone();
            let name = self.cfg.unique_profile_name(t(preset.name));
            if new_profile {
                self.cfg.profiles.push(Profile {
                    name: name.clone(),
                    layers,
                    ..Default::default()
                });
                self.set_active(self.cfg.profiles.len() - 1);
                self.notify(tf("Nouveau profil « {} » créé", &[&name]), true);
            } else {
                self.cfg.profile_mut().layers = layers;
                self.selected = 0;
                self.animator.reset();
                let profile = self.cfg.profile().name.clone();
                let preset_name = t(self.presets[i].name);
                self.notify(
                    tf(
                        "« {} » appliqué au profil « {} »",
                        &[&preset_name, &profile],
                    ),
                    true,
                );
            }
        }
    }

    // --- Profils --------------------------------------------------------------

    fn profiles(&mut self, ui: &mut Ui) {
        page_header(
            ui,
            t("Profils"),
            t(
                "Un profil regroupe un réticule et sa position. Passe de l'un à l'autre avec les raccourcis, ou laisse Mire choisir selon le jeu ouvert.",
            ),
        );
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(340.0);
                card().show(ui, |ui| self.profile_list(ui));
            });
            ui.add_space(12.0);
            ui.vertical(|ui| {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.profile_details(ui);
                });
            });
        });
    }

    fn profile_list(&mut self, ui: &mut Ui) {
        title(ui, t("Mes profils"));
        ui.add_space(2.0);
        ui.add(
            TextEdit::singleline(&mut self.profile_search)
                .hint_text(t("Rechercher un profil, un dossier ou un jeu…"))
                .desired_width(f32::INFINITY),
        );
        ui.add_space(4.0);
        let order = self.cfg.display_order();
        let searching = !self.profile_search.trim().is_empty();
        let mut select = None;
        let mut toggle_folder: Option<String> = None;
        let mut shown = 0;
        let list_h = (ui.available_height() - 150.0).max(140.0);
        egui::ScrollArea::vertical()
            .id_salt("profile_list")
            .max_height(list_h)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let mut last_folder = String::new();
                for &i in &order {
                    if !self.cfg.profile_matches(i, &self.profile_search) {
                        continue;
                    }
                    let p = &self.cfg.profiles[i];
                    let folder = p.folder.trim().to_string();
                    // Une recherche montre aussi le contenu des dossiers repliés.
                    let collapsed = !searching && self.collapsed_folders.contains(&folder);
                    if folder != last_folder {
                        last_folder = folder.clone();
                        if !folder.is_empty() {
                            // Pendant une recherche : seulement les profils trouvés.
                            let count = (0..self.cfg.profiles.len())
                                .filter(|&j| {
                                    self.cfg.profiles[j].folder.trim() == folder
                                        && self.cfg.profile_matches(j, &self.profile_search)
                                })
                                .count();
                            if folder_row(ui, &folder, count, collapsed) {
                                toggle_folder = Some(folder.clone());
                            }
                        }
                    }
                    if collapsed && !folder.is_empty() {
                        continue;
                    }
                    shown += 1;
                    let active = i == self.cfg.active;
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
                    // Les profils d'un dossier sont décalés sous son nom.
                    let rect = if folder.is_empty() {
                        rect
                    } else {
                        Rect::from_min_max(rect.min + vec2(14.0, 0.0), rect.max)
                    };
                    let painter = ui.painter();
                    let fill = if active {
                        BG3
                    } else if resp.hovered() {
                        BG2
                    } else {
                        Color32::from_rgb(22, 25, 32)
                    };
                    painter.rect_filled(rect, CornerRadius::same(8), fill);
                    if active {
                        painter.rect_stroke(
                            rect,
                            CornerRadius::same(8),
                            Stroke::new(1.0, ACCENT_DIM),
                            StrokeKind::Inside,
                        );
                    }
                    painter.text(
                        pos2(rect.left() + 14.0, rect.center().y - 8.0),
                        Align2::LEFT_CENTER,
                        &p.name,
                        FontId::new(14.5, bold()),
                        Color32::WHITE,
                    );
                    let animated = render::has_animation(&p.layers);
                    painter.text(
                        pos2(rect.left() + 14.0, rect.center().y + 10.0),
                        Align2::LEFT_CENTER,
                        tf(
                            "{} calque(s){}",
                            &[&p.layers.len(), &if animated { t(" · animé") } else { "" }],
                        ),
                        FontId::proportional(12.0),
                        DIM,
                    );
                    if active {
                        painter.text(
                            pos2(rect.right() - 14.0, rect.center().y),
                            Align2::RIGHT_CENTER,
                            t("ACTIF"),
                            FontId::new(11.5, bold()),
                            ACCENT,
                        );
                    }
                    if resp.clicked() {
                        select = Some(i);
                    }
                    ui.add_space(3.0);
                }
            });
        if shown == 0 && searching {
            hint(ui, t("Aucun profil ne correspond à la recherche."));
        }
        if let Some(f) = toggle_folder {
            match self.collapsed_folders.iter().position(|c| *c == f) {
                Some(p) => {
                    self.collapsed_folders.remove(p);
                }
                None => self.collapsed_folders.push(f),
            }
        }
        if let Some(i) = select {
            self.set_active(i);
        }

        ui.add_space(8.0);
        let n = self.cfg.profiles.len();
        let a = self.cfg.active;
        // Monter / descendre : parmi les profils du même dossier.
        let folder = self.cfg.profile().folder.trim().to_string();
        let same = |c: &Config, j: usize| c.profiles[j].folder.trim() == folder;
        let above = (0..a).rev().find(|&j| same(&self.cfg, j));
        let below = (a + 1..n).find(|&j| same(&self.cfg, j));
        ui.horizontal_wrapped(|ui| {
            if ui.button(t("+ Nouveau")).clicked() {
                let name = self.cfg.unique_profile_name(&tf("Profil {}", &[&(n + 1)]));
                self.cfg.profiles.push(Profile {
                    name,
                    folder: folder.clone(),
                    ..Default::default()
                });
                self.set_active(n);
            }
            if ui.button(t("⧉ Dupliquer")).clicked() {
                let mut copy = self.cfg.profile().clone();
                copy.name = self
                    .cfg
                    .unique_profile_name(&tf("{} (copie)", &[&copy.name]));
                self.cfg.profiles.insert(a + 1, copy);
                self.set_active(a + 1);
            }
            if ui
                .add_enabled(above.is_some(), Button::new("⬆"))
                .on_hover_text(t("Monter"))
                .clicked()
            {
                if let Some(j) = above {
                    self.cfg.profiles.swap(a, j);
                    self.cfg.active = j;
                }
            }
            if ui
                .add_enabled(below.is_some(), Button::new("⬇"))
                .on_hover_text(t("Descendre"))
                .clicked()
            {
                if let Some(j) = below {
                    self.cfg.profiles.swap(a, j);
                    self.cfg.active = j;
                }
            }
            if ui
                .add_enabled(
                    n > 1,
                    Button::new(RichText::new(t("🗑 Supprimer")).color(DANGER)),
                )
                .clicked()
            {
                self.confirm_delete = true;
            }
        });
        if self.confirm_delete && n > 1 {
            ui.add_space(6.0);
            let name = self.cfg.profile().name.clone();
            ui.label(RichText::new(tf("Supprimer « {} » ?", &[&name])).color(WARN));
            ui.horizontal(|ui| {
                if ui
                    .button(RichText::new(t("Oui, supprimer")).color(DANGER))
                    .clicked()
                {
                    self.cfg.profiles.remove(a);
                    self.set_active(a.min(self.cfg.profiles.len() - 1));
                    self.animator.reset();
                    self.notify(tf("Profil « {} » supprimé", &[&name]), true);
                }
                if ui.button(t("Annuler")).clicked() {
                    self.confirm_delete = false;
                }
            });
        }
    }

    fn profile_details(&mut self, ui: &mut Ui) {
        title(ui, t("Profil actif"));
        ui.add_space(4.0);
        let old_name = self.cfg.profile().name.clone();
        let folders = self.cfg.folders();
        let p = self.cfg.profile_mut();
        grid(ui, "profile_details", |ui| {
            ui.label(t("Nom"));
            ui.add(TextEdit::singleline(&mut p.name).desired_width(260.0));
            ui.end_row();
            ui.label(t("Dossier"));
            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut p.folder)
                        .hint_text(t("Aucun dossier"))
                        .desired_width(150.0),
                )
                .on_hover_text(t("Tape un nom pour créer un dossier"));
                egui::ComboBox::from_id_salt("profile_folder")
                    .selected_text(t("Choisir…"))
                    .width(100.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(p.folder.trim().is_empty(), t("Aucun dossier"))
                            .clicked()
                        {
                            p.folder.clear();
                        }
                        for f in &folders {
                            if ui.selectable_label(p.folder.trim() == f, f).clicked() {
                                p.folder = f.clone();
                            }
                        }
                    });
            });
            ui.end_row();
            ui.label(t("Calques"));
            ui.label(p.layers.len().to_string());
            ui.end_row();
            ui.label(t("Décalage"));
            ui.label(tf("{} px, {} px", &[&p.offset_x, &p.offset_y]));
            ui.end_row();
        });
        let new_name = self.cfg.profile().name.clone();
        if new_name != old_name {
            // La visée et les touches d'arme désignent les profils par leur nom.
            self.cfg.rename_profile_refs(&old_name, &new_name);
        }

        ui.add_space(14.0);
        title(ui, t("Jeux associés"));
        hint(
            ui,
            t(
                "Quand une de ces fenêtres passe au premier plan, Mire active ce profil tout seul. \
             Exemple : VALORANT pour ce profil, Counter-Strike 2 pour un autre.",
            ),
        );
        ui.add_space(2.0);
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for (i, g) in self.cfg.profile().games.iter().enumerate() {
                if ui
                    .button(format!("{g}  ✕"))
                    .on_hover_text(t("Retirer"))
                    .clicked()
                {
                    remove = Some(i);
                }
            }
            if self.cfg.profile().games.is_empty() {
                ui.label(
                    RichText::new(t("Aucun : ce profil ne s'active pas tout seul.")).color(DIM),
                );
            }
        });
        if let Some(i) = remove {
            self.cfg.profile_mut().games.remove(i);
        }
        let mut add = None;
        ui.horizontal(|ui| {
            let edit = ui.add(
                TextEdit::singleline(&mut self.new_game)
                    .hint_text(t("ex. VALORANT"))
                    .desired_width(200.0),
            );
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.button(t("Ajouter")).clicked() || enter {
                add = Some(self.new_game.trim().to_string());
                self.new_game.clear();
            }
            egui::ComboBox::from_id_salt("profile_game_window")
                .selected_text(t("Choisir une fenêtre ouverte…"))
                .width(240.0)
                .show_ui(ui, |ui| {
                    for t in win::open_window_titles() {
                        if ui.selectable_label(false, &t).clicked() {
                            add = Some(t);
                        }
                    }
                });
        });
        if let Some(t) = add.filter(|t| !t.is_empty()) {
            let games = &mut self.cfg.profile_mut().games;
            if !games.contains(&t) {
                games.push(t);
            }
        }

        ui.add_space(14.0);
        title(ui, t("Partager"));
        hint(
            ui,
            t("Le code contient tout le profil : calques, couleurs, animations et image."),
        );
        let code = self.cfg.profile().to_code();
        ui.horizontal(|ui| {
            if ui.button(t("Copier le code")).clicked() {
                ui.ctx().copy_text(code.clone());
                self.notify(t("Code copié dans le presse-papiers"), true);
            }
            if ui
                .button(t("Copier en code Valorant"))
                .on_hover_text(
                    t("À coller dans Valorant : Paramètres › Réticule › Importer le profil"),
                )
                .clicked()
            {
                match valorant::export(self.cfg.profile()) {
                    Ok((code, notes)) => {
                        ui.ctx().copy_text(code);
                        let mut msg = String::from(t("Code Valorant copié."));
                        for n in notes {
                            msg.push(' ');
                            msg.push_str(&n);
                        }
                        self.notify(msg, true);
                    }
                    Err(e) => self.notify(tf("Pas exportable vers Valorant : {}", &[&e]), false),
                }
            }
            if ui
                .button(t("Copier en code CS2"))
                .on_hover_text(
                    t("À coller dans CS2, dans les réglages du réticule (bouton de partage et d'import)"),
                )
                .clicked()
            {
                let screen_h = win::screen_height(&self.cfg.options.monitor);
                match crate::cs2::export(self.cfg.profile(), screen_h) {
                    Ok((code, notes)) => {
                        ui.ctx().copy_text(code);
                        let mut msg = String::from(t("Code CS2 copié."));
                        for n in notes {
                            msg.push(' ');
                            msg.push_str(&n);
                        }
                        self.notify(msg, true);
                    }
                    Err(e) => self.notify(tf("Pas exportable vers CS2 : {}", &[&e]), false),
                }
            }
            if ui.button(t("Exporter en PNG…")).clicked() {
                self.export_png();
            }
        });
        let mut shown: String = code.chars().take(400).collect();
        if code.len() > 400 {
            shown.push('…');
        }
        ui.add(
            TextEdit::multiline(&mut shown.as_str())
                .font(egui::TextStyle::Monospace)
                .desired_rows(4)
                .desired_width(f32::INFINITY),
        );

        ui.add_space(14.0);
        title(ui, t("Importer un code"));
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.code_input)
                    .hint_text(t("Code Mire, Valorant (0;P;…) ou CS2 (CS…)"))
                    .desired_width(300.0),
            );
            if ui.button(t("Importer")).clicked() {
                self.import_code();
            }
        });
    }

    // --- Position -------------------------------------------------------------

    fn position(&mut self, ui: &mut Ui) {
        page_header(
            ui,
            t("Position"),
            t(
                "Le réticule est centré sur l'écran choisi. Tu peux le décaler au pixel près pour le profil actif.",
            ),
        );
        let monitor = win::monitor_for(&self.cfg.options.monitor);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, t("Écran"));
            ui.add_space(4.0);
            let label = |i: usize, m: &win::Monitor| {
                tf(
                    "Écran {} — {}×{}{}",
                    &[
                        &(i + 1),
                        &m.width(),
                        &m.height(),
                        &if m.primary { t(" (principal)") } else { "" },
                    ],
                )
            };
            let current = if self.cfg.options.monitor.is_empty() {
                t("Écran principal (automatique)").to_string()
            } else {
                self.monitors
                    .iter()
                    .enumerate()
                    .find(|(_, m)| m.device == self.cfg.options.monitor)
                    .map(|(i, m)| label(i, m))
                    .unwrap_or_else(|| t("Écran introuvable (principal utilisé)").into())
            };
            ui.horizontal(|ui| {
                let mut chosen: Option<String> = None;
                egui::ComboBox::from_id_salt("monitor")
                    .width(320.0)
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(
                                self.cfg.options.monitor.is_empty(),
                                t("Écran principal (automatique)"),
                            )
                            .clicked()
                        {
                            chosen = Some(String::new());
                        }
                        for (i, m) in self.monitors.iter().enumerate() {
                            if ui
                                .selectable_label(self.cfg.options.monitor == m.device, label(i, m))
                                .clicked()
                            {
                                chosen = Some(m.device.clone());
                            }
                        }
                    });
                if let Some(c) = chosen {
                    self.cfg.options.monitor = c;
                }
                if ui.button(t("Actualiser")).clicked() {
                    self.monitors = win::monitors();
                }
            });
        });
        ui.add_space(12.0);

        let name = self.cfg.profile().name.clone();
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, &tf("Décalage du profil « {} »", &[&name]));
            ui.add_space(6.0);
            let p = self.cfg.profile_mut();
            ui.horizontal(|ui| {
                egui::Grid::new("nudge").spacing([4.0, 4.0]).show(ui, |ui| {
                    let b = |t: &str| Button::new(t).min_size(vec2(34.0, 30.0));
                    ui.label("");
                    if ui.add(b("▲")).clicked() {
                        p.offset_y -= 1;
                    }
                    ui.label("");
                    ui.end_row();
                    if ui.add(b("◀")).clicked() {
                        p.offset_x -= 1;
                    }
                    if ui.add(b("●")).on_hover_text(t("Recentrer")).clicked() {
                        p.offset_x = 0;
                        p.offset_y = 0;
                    }
                    if ui.add(b("▶")).clicked() {
                        p.offset_x += 1;
                    }
                    ui.end_row();
                    ui.label("");
                    if ui.add(b("▼")).clicked() {
                        p.offset_y += 1;
                    }
                    ui.label("");
                    ui.end_row();
                });
                ui.add_space(24.0);
                ui.vertical(|ui| {
                    grid(ui, "offsets", |ui| {
                        ui.label(t("Horizontal (X)"));
                        ui.add(
                            egui::DragValue::new(&mut p.offset_x)
                                .range(-4000..=4000)
                                .speed(0.25)
                                .suffix(" px"),
                        );
                        ui.end_row();
                        ui.label(t("Vertical (Y)"));
                        ui.add(
                            egui::DragValue::new(&mut p.offset_y)
                                .range(-4000..=4000)
                                .speed(0.25)
                                .suffix(" px"),
                        );
                        ui.end_row();
                    });
                    hint(ui, t("Positif : vers la droite / vers le bas. ● recentre."));
                });
            });
        });
        ui.add_space(12.0);

        let (cx, cy) = monitor.center();
        let p = self.cfg.profile();
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, t("Bon à savoir"));
            ui.add_space(4.0);
            let (x, y) = (cx + p.offset_x, cy + p.offset_y);
            ui.label(tf("• Le centre du réticule est le milieu exact de l'écran ({}×{}) : entre les pixels {} et {} \
                 horizontalement, {} et {} verticalement.", &[&monitor.width(), &monitor.height(), &(x - 1), &x, &(y - 1), &y]));
            ui.label(tf("• Un trait d'épaisseur impaire (1, 3 px…) ne peut pas être coupé en deux : il occupe la \
                 colonne {} / la ligne {}. Les épaisseurs paires tombent pile au milieu.", &[&x, &y]));
            ui.label(t("• Mets ton jeu en « Plein écran fenêtré » (ou fenêtré sans bordure). En plein écran exclusif, Windows n'affiche aucune fenêtre par-dessus le jeu."));
            ui.label(t("• Si le réticule du jeu et celui de Mire ne se superposent pas exactement, décale d'un pixel."));
        });
    }

    // --- Options --------------------------------------------------------------

    fn options(&mut self, ui: &mut Ui) {
        page_header(
            ui,
            t("Options"),
            t("Comportement du réticule, raccourcis clavier et démarrage."),
        );
        let sc_out = scroll_area(self.scroll_to.map(|y| y.min(self.scroll_max))).show(ui, |ui| {
                self.language_card(ui);
                ui.add_space(12.0);

                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    title(ui, t("Visée (clic droit)"));
                    hint(ui, t("Masque le réticule pendant que tu vises, ou affiche un autre profil (par exemple un réticule plus fin pour la lunette)."));
                    ui.add_space(4.0);
                    for m in AdsMode::ALL {
                        ui.radio_value(&mut self.cfg.options.ads_mode, m, m.label());
                    }
                    if self.cfg.options.ads_mode == AdsMode::Swap {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(t("Profil affiché en visant"));
                            let current = self.cfg.options.ads_profile.clone();
                            egui::ComboBox::from_id_salt("ads_profile")
                                .selected_text(if current.is_empty() { t("Choisir…") } else { current.as_str() })
                                .width(240.0)
                                .show_ui(ui, |ui| {
                                    for p in &self.cfg.profiles {
                                        ui.selectable_value(&mut self.cfg.options.ads_profile, p.name.clone(), &p.name);
                                    }
                                });
                        });
                        if self.cfg.profile_index(&self.cfg.options.ads_profile).is_none() {
                            ui.label(RichText::new(t("Choisis le profil à afficher pendant la visée (crée-le d'abord dans Profils).")).color(WARN));
                        }
                    }
                });
                ui.add_space(12.0);

                self.weapon_card(ui);
                ui.add_space(12.0);

                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    title(ui, t("Nom du profil à l'écran"));
                    ui.checkbox(
                        &mut self.cfg.options.show_profile_name,
                        t("Afficher le nom du profil sous le réticule quand il change"),
                    );
                    hint(
                        ui,
                        t("Raccourci, touche d'arme, jeu associé ou menu de l'icône : le nom s'affiche \
                         une seconde puis s'efface, pour savoir quel réticule est actif."),
                    );
                });
                ui.add_space(12.0);

                self.game_only_card(ui);
                ui.add_space(12.0);

                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    title(ui, t("Raccourcis clavier"));
                    hint(ui, t("Ils fonctionnent aussi en jeu. Choisis des combinaisons que tes jeux n'utilisent pas. Échap annule la saisie, Suppr efface."));
                    ui.add_space(6.0);
                    let mut start: Option<HotkeyField> = None;
                    let mut stop = false;
                    let mut clear: Option<HotkeyField> = None;
                    egui::Grid::new("hotkeys")
                        .num_columns(3)
                        .spacing([12.0, 8.0])
                        .min_col_width(220.0)
                        .show(ui, |ui| {
                            for f in HotkeyField::ALL {
                                ui.label(f.label());
                                let capturing = self.capture == Some(f);
                                let current = *f.slot(&mut self.cfg.options.hotkeys);
                                let text = if capturing {
                                    RichText::new(t("Appuie sur une combinaison…")).color(ACCENT)
                                } else {
                                    RichText::new(
                                        current.map(|h| h.label()).unwrap_or_else(|| t("Aucun").into()),
                                    )
                                };
                                if ui
                                    .add(Button::new(text).min_size(vec2(230.0, 28.0)))
                                    .clicked()
                                {
                                    if capturing {
                                        stop = true;
                                    } else {
                                        start = Some(f);
                                    }
                                }
                                if ui
                                    .add_enabled(current.is_some(), Button::new("✕"))
                                    .on_hover_text(t("Supprimer ce raccourci"))
                                    .clicked()
                                {
                                    clear = Some(f);
                                }
                                ui.end_row();
                            }
                        });
                    if let Some(f) = clear {
                        *f.slot(&mut self.cfg.options.hotkeys) = None;
                    }
                    if stop {
                        self.end_capture();
                    }
                    if let Some(f) = start {
                        self.begin_capture(f);
                    }
                    if ui.button(t("Rétablir les raccourcis par défaut")).clicked() {
                        self.cfg.options.hotkeys = Hotkeys::default();
                    }
                });
                ui.add_space(12.0);

                self.palette_card(ui);
                ui.add_space(12.0);

                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    title(ui, t("Démarrage"));
                    ui.add_space(4.0);
                    ui.checkbox(
                        &mut self.cfg.options.start_with_windows,
                        t("Lancer Mire au démarrage de Windows"),
                    );
                    ui.checkbox(
                        &mut self.cfg.options.start_minimized,
                        t("Démarrer réduit (sans ouvrir cette fenêtre, seulement l'icône près de l'horloge)"),
                    );
                });
                ui.add_space(12.0);

                self.backups_card(ui);
                ui.add_space(12.0);

                self.config_file_card(ui);
                ui.add_space(12.0);

                self.update_card(ui);
                ui.add_space(12.0);

                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    title(ui, t("À propos de Mire"));
                    ui.add_space(4.0);
                    ui.label(t("Mire dessine une fenêtre transparente par-dessus l'écran, traversée par les clics. Il ne lit pas la mémoire des jeux, ne s'injecte dans aucun processus et ne modifie aucun fichier de jeu."));
                    ui.label(RichText::new(t("Les règles de chaque jeu restent les tiennes : vérifie que les overlays de réticule y sont autorisés avant de jouer en compétitif.")).color(WARN));
                    ui.add_space(4.0);
                    if ui.button(t("Revoir l'assistant de démarrage")).clicked() {
                        self.wizard_pick = None;
                        self.dialog = Dialog::Wizard {
                            step: 0,
                            first_run: false,
                        };
                    }
                });
            });
        self.scroll_max = (sc_out.content_size.y - sc_out.inner_rect.height()).max(0.0);
    }

    fn game_only_card(&mut self, ui: &mut Ui) {
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, t("Fenêtres de jeu"));
            hint(
                ui,
                t("Morceaux du titre qui reconnaissent ton jeu. Mire lit seulement le titre de la \
                 fenêtre active, rien dans le jeu. Les jeux associés aux profils comptent aussi."),
            );
            ui.add_space(4.0);
            let o = &mut self.cfg.options;
            {
                ui.add_space(2.0);
                let mut remove = None;
                ui.horizontal_wrapped(|ui| {
                    for (i, g) in o.game_titles.iter().enumerate() {
                        if ui
                            .button(format!("{g}  ✕"))
                            .on_hover_text(t("Retirer"))
                            .clicked()
                        {
                            remove = Some(i);
                        }
                    }
                    if o.game_titles.is_empty() {
                        ui.label(RichText::new(t("Aucune fenêtre de jeu.")).color(WARN));
                    }
                });
                if let Some(i) = remove {
                    o.game_titles.remove(i);
                }
                ui.horizontal(|ui| {
                    let edit = ui.add(
                        TextEdit::singleline(&mut self.new_title)
                            .hint_text(t("ex. VALORANT"))
                            .desired_width(220.0),
                    );
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if ui.button(t("Ajouter")).clicked() || enter {
                        let t = self.new_title.trim().to_string();
                        if !t.is_empty() && !o.game_titles.contains(&t) {
                            o.game_titles.push(t);
                        }
                        self.new_title.clear();
                    }
                    let mut picked = None;
                    egui::ComboBox::from_id_salt("open_windows")
                        .selected_text(t("Choisir une fenêtre ouverte…"))
                        .width(260.0)
                        .show_ui(ui, |ui| {
                            for t in win::open_window_titles() {
                                if ui.selectable_label(false, &t).clicked() {
                                    picked = Some(t);
                                }
                            }
                        });
                    if let Some(t) = picked {
                        if !o.game_titles.contains(&t) {
                            o.game_titles.push(t);
                        }
                    }
                });
                ui.add_space(6.0);
                ui.checkbox(
                    &mut o.game_only,
                    t("N'afficher le réticule que lorsque le jeu est au premier plan"),
                );
                hint(
                    ui,
                    t("Le réticule disparaît sur le bureau ou une autre fenêtre (Alt+Tab). Il reste \
                     visible au-dessus de cette fenêtre de réglages, pour voir tes changements."),
                );
            }
        });
    }

    fn weapon_card(&mut self, ui: &mut Ui) {
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, t("Réticule par arme"));
            hint(
                ui,
                t("Appuyer sur une touche d'arme en jeu active le profil choisi, par exemple 1 pour le \
                 fusil et 2 pour le pistolet. Mire ne regarde que ces touches, et seulement quand la \
                 fenêtre du jeu est au premier plan."),
            );
            ui.add_space(4.0);
            ui.checkbox(
                &mut self.cfg.options.weapon_keys_on,
                t("Changer de profil avec les touches d'arme"),
            );
            let names: Vec<String> = self.cfg.profiles.iter().map(|p| p.name.clone()).collect();
            let capture = self.weapon_capture;
            let mut remove = None;
            let mut start = None;
            ui.add_enabled_ui(self.cfg.options.weapon_keys_on, |ui| {
                ui.add_space(4.0);
                egui::Grid::new("weapon_keys")
                    .num_columns(4)
                    .spacing([10.0, 8.0])
                    .show(ui, |ui| {
                        for (i, k) in self.cfg.options.weapon_keys.iter_mut().enumerate() {
                            let text = if capture == Some(i) {
                                RichText::new(t("Appuie sur une touche…")).color(ACCENT)
                            } else {
                                RichText::new(tf("Touche {}", &[&vk_name(k.vk)]))
                            };
                            if ui
                                .add(Button::new(text).min_size(vec2(180.0, 28.0)))
                                .on_hover_text(t("Clique puis appuie sur la touche (Échap annule)"))
                                .clicked()
                            {
                                start = Some(i);
                            }
                            ui.label(RichText::new("→").color(DIM));
                            let shown = if k.profile.is_empty() {
                                t("Choisir un profil…").to_string()
                            } else {
                                k.profile.clone()
                            };
                            egui::ComboBox::from_id_salt(("weapon_profile", i))
                                .selected_text(shown)
                                .width(220.0)
                                .show_ui(ui, |ui| {
                                    for n in &names {
                                        ui.selectable_value(&mut k.profile, n.clone(), n);
                                    }
                                });
                            if ui.button("✕").on_hover_text(t("Retirer")).clicked() {
                                remove = Some(i);
                            }
                            ui.end_row();
                        }
                    });
                if ui.button(t("+ Ajouter une touche")).clicked() {
                    let used: Vec<u32> = self.cfg.options.weapon_keys.iter().map(|k| k.vk).collect();
                    let vk = (0x31..=0x39).find(|v| !used.contains(v)).unwrap_or(0x31);
                    let profile = self.cfg.profile().name.clone();
                    self.cfg.options.weapon_keys.push(WeaponKey { vk, profile });
                }
                let o = &self.cfg.options;
                let no_game = o.game_titles.iter().all(|t| t.trim().is_empty())
                    && self.cfg.profiles.iter().all(|p| p.games.is_empty());
                if no_game {
                    ui.label(
                        RichText::new(t("Indique d'abord ton jeu dans « Fenêtres de jeu » ci-dessous, sinon les touches ne font rien."))
                            .color(WARN),
                    );
                }
                for k in &o.weapon_keys {
                    if !k.profile.is_empty() && self.cfg.profile_index(&k.profile).is_none() {
                        ui.label(
                            RichText::new(tf("Le profil « {} » n'existe plus.", &[&k.profile])).color(WARN),
                        );
                    }
                }
                hint(
                    ui,
                    t("Mire ne sait pas quelle arme tu tiens vraiment : changer d'arme à la molette, \
                     ramasser une arme ou tomber à court de munitions n'est pas suivi."),
                );
            });
            if let Some(i) = remove {
                self.cfg.options.weapon_keys.remove(i);
                self.weapon_capture = None;
            }
            if let Some(i) = start {
                self.weapon_capture = if capture == Some(i) { None } else { Some(i) };
            }
        });
    }

    fn update_card(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, t("Mises à jour"));
            hint(
                ui,
                t("Mire demande à GitHub s'il existe une nouvelle version : au lancement, puis toutes \
                 les 6 heures tant qu'il tourne. S'il en trouve une, il te prévient près de \
                 l'horloge. C'est son seul accès à Internet, et il n'envoie rien te concernant."),
            );
            ui.add_space(4.0);
            ui.checkbox(
                &mut self.cfg.options.check_updates,
                t("Vérifier automatiquement les mises à jour"),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(tf("Version installée : {}", &[&update::current_version()]));
                if ui.button(t("Quoi de neuf ?")).clicked() {
                    self.dialog = Dialog::News {
                        entries: changelog::entries(),
                        after_update: false,
                    };
                }
            });
            let releases = format!("https://github.com/{}/releases", update::REPO);
            match self.update_state() {
                UpdateState::Idle => {
                    if ui.button(t("Vérifier maintenant")).clicked() {
                        self.check_updates(&ctx);
                    }
                }
                UpdateState::Checking => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(t("Recherche d'une nouvelle version…"));
                    });
                }
                UpdateState::UpToDate => {
                    ui.label(RichText::new(t("✓ Mire est à jour.")).color(ACCENT));
                    if ui.button(t("Vérifier à nouveau")).clicked() {
                        self.check_updates(&ctx);
                    }
                }
                UpdateState::Available(rel) => {
                    ui.label(
                        RichText::new(tf("Version {} disponible", &[&rel.version]))
                            .color(ACCENT)
                            .strong(),
                    );
                    // Nouveautés annoncées sur la page de la version.
                    for item in changelog::from_release_notes(&rel.notes, i18n::english()) {
                        ui.label(format!("•  {item}"));
                    }
                    ui.horizontal(|ui| {
                        if ui.button(t("Installer et relancer Mire")).clicked() {
                            self.install_update(rel.clone(), &ctx);
                        }
                        if ui.button(t("Voir les nouveautés")).clicked() {
                            open_url(if rel.page.is_empty() { &releases } else { &rel.page });
                        }
                    });
                    hint(
                        ui,
                        t("Le fichier est vérifié avant de remplacer mire.exe. Tes réglages sont gardés."),
                    );
                }
                UpdateState::Installing(v) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tf("Installation de la version {}…", &[&v]));
                    });
                }
                UpdateState::Done => {
                    ui.label(t("Mise à jour installée, Mire redémarre…"));
                }
                UpdateState::Failed(e) => {
                    ui.label(RichText::new(tf("Vérification impossible : {}", &[&e])).color(WARN));
                    ui.horizontal(|ui| {
                        if ui.button(t("Réessayer")).clicked() {
                            self.check_updates(&ctx);
                        }
                        if ui.button(t("Ouvrir la page des versions")).clicked() {
                            open_url(&releases);
                        }
                    });
                }
            }
        });
    }

    fn config_file_card(&mut self, ui: &mut Ui) {
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, t("Fichier de configuration"));
            ui.add_space(4.0);
            let path = Config::path();
            let portable = Config::is_portable();
            ui.label(RichText::new(path.display().to_string()).monospace().color(DIM));
            hint(
                ui,
                if portable {
                    t("Mode portable : la configuration est à côté de mire.exe (pratique sur une clé USB).")
                } else {
                    t("Dossier de l'utilisateur (%APPDATA%\\Mire) : fonctionne même si Mire est installé dans « Program Files ».")
                },
            );
            let mut switch = None;
            ui.horizontal(|ui| {
                if ui.button(t("Ouvrir le dossier")).clicked() {
                    let _ = std::process::Command::new("explorer")
                        .arg(format!("/select,{}", path.display()))
                        .spawn();
                }
                let label = if portable {
                    t("Ranger dans le dossier de l'utilisateur")
                } else {
                    t("Passer en mode portable")
                };
                if ui.button(label).clicked() {
                    switch = Some(!portable);
                }
            });
            if let Some(to_portable) = switch {
                self.cfg.sanitize();
                match self.cfg.set_portable(to_portable) {
                    Ok(()) => {
                        self.saved = self.cfg.clone();
                        self.pushed = self.cfg.clone();
                        win::post_host(win::WM_MIRE_RELOAD, 0);
                        self.notify(t("Configuration déplacée"), true);
                    }
                    Err(e) => self.notify(tf("Déplacement impossible : {}", &[&e]), false),
                }
            }
        });
    }

    // --- Cartes d'options ajoutées en 1.4 ---------------------------------------

    fn language_card(&mut self, ui: &mut Ui) {
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Dans les deux langues : celui qui ne lit pas la langue affichée le trouve.
            title(ui, "Langue / Language");
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                for l in Lang::ALL {
                    ui.radio_value(&mut self.cfg.options.language, l, l.label());
                }
            });
        });
    }

    fn palette_card(&mut self, ui: &mut Ui) {
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, t("Couleurs"));
            hint(
                ui,
                t("Les pastilles de couleur proposées dans l'éditeur. Les palettes pour daltoniens \
                 évitent les couleurs que l'on confond."),
            );
            ui.add_space(4.0);
            for p in Palette::ALL {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.cfg.options.palette, p, p.label());
                    ui.add_space(6.0);
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for c in p.colors() {
                        let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        ui.painter().rect_filled(rect, CornerRadius::same(3), c32(c));
                        ui.painter().rect_stroke(
                            rect,
                            CornerRadius::same(3),
                            Stroke::new(1.0, LINE),
                            StrokeKind::Outside,
                        );
                    }
                });
            }
            hint(ui, self.cfg.options.palette.help());
        });
    }

    fn backups_card(&mut self, ui: &mut Ui) {
        let mut restore: Option<backup::Backup> = None;
        let mut save_now = false;
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, t("Sauvegardes"));
            hint(
                ui,
                &tf(
                    "Mire garde les {} dernières versions de ta configuration. Si tu casses un profil \
                     ou supprimes le mauvais, reviens en arrière ici.",
                    &[&backup::KEEP],
                ),
            );
            ui.add_space(4.0);
            ui.checkbox(
                &mut self.cfg.options.backups,
                t("Sauvegarder automatiquement à chaque séance de réglages"),
            );
            ui.horizontal(|ui| {
                if ui.button(t("Sauvegarder maintenant")).clicked() {
                    save_now = true;
                }
                if ui.button(t("Ouvrir le dossier des sauvegardes")).clicked() {
                    let dir = backup::dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::process::Command::new("explorer").arg(dir).spawn();
                }
            });
            ui.add_space(4.0);
            let list = self.backups.get_or_insert_with(backup::list);
            if list.is_empty() {
                hint(ui, t("Aucune sauvegarde pour l'instant."));
            }
            egui::Grid::new("backups")
                .num_columns(3)
                .spacing([18.0, 6.0])
                .show(ui, |ui| {
                    for b in list.iter() {
                        ui.label(b.label());
                        ui.label(
                            RichText::new(tf(
                                "{} profil(s), {} calque(s)",
                                &[&b.profiles, &b.layers],
                            ))
                            .color(DIM),
                        );
                        if ui
                            .button(t("Restaurer"))
                            .on_hover_text(
                                t("Reprend les profils et les options de cette sauvegarde. L'état actuel est sauvegardé d'abord."),
                            )
                            .clicked()
                        {
                            restore = Some(b.clone());
                        }
                        ui.end_row();
                    }
                });
        });
        if save_now {
            match backup::snapshot(&self.cfg) {
                Ok(true) => self.notify(t("Sauvegarde créée"), true),
                Ok(false) => self.notify(t("Rien de nouveau depuis la dernière sauvegarde"), true),
                Err(e) => self.notify(tf("Sauvegarde impossible : {}", &[&e]), false),
            }
            self.backups = None;
        }
        if let Some(b) = restore {
            self.restore_backup(&b);
        }
    }

    fn restore_backup(&mut self, b: &backup::Backup) {
        let Some(mut c) = backup::load(&b.path) else {
            self.notify(t("Sauvegarde illisible"), false);
            return;
        };
        // L'état actuel n'est jamais perdu : il devient lui-même une sauvegarde.
        let _ = backup::snapshot(&self.cfg);
        keep_session_state(&mut c, &self.cfg);
        c.options.language = self.cfg.options.language;
        self.track_history_now();
        self.cfg = c;
        self.selected = 0;
        self.multi.clear();
        self.animator.reset();
        self.confirm_delete = false;
        self.backups = None;
        self.notify(
            tf(
                "Sauvegarde du {} restaurée. « Annuler » revient en arrière.",
                &[&b.label()],
            ),
            true,
        );
    }

    // --- Fenêtres : nouveautés et assistant de démarrage -------------------------

    /// Ferme la fenêtre du dessus en retenant qu'elle a été vue.
    fn close_dialog(&mut self) {
        match self.dialog {
            Dialog::News { .. } => {
                self.cfg.options.last_seen_version = update::current_version().into();
            }
            Dialog::Wizard { .. } => {
                self.cfg.options.onboarded = true;
                self.cfg.options.last_seen_version = update::current_version().into();
            }
            Dialog::None => {}
        }
        self.dialog = Dialog::None;
        self.dialog_from_job = false;
        self.wizard_pick = None;
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        match self.dialog {
            Dialog::None => {}
            Dialog::News { .. } => self.news_dialog(ctx),
            Dialog::Wizard { .. } => self.wizard_dialog(ctx),
        }
    }

    fn news_dialog(&mut self, ctx: &egui::Context) {
        let Dialog::News {
            entries,
            after_update,
        } = self.dialog.clone()
        else {
            return;
        };
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique("news")).show(ctx, |ui| {
            ui.set_width(560.0);
            let heading = if after_update {
                tf("Mire {} est installé", &[&update::current_version()])
            } else {
                t("Quoi de neuf").to_string()
            };
            ui.label(
                RichText::new(heading)
                    .family(bold())
                    .size(21.0)
                    .color(Color32::WHITE),
            );
            ui.label(RichText::new(t("Voici ce qui a changé.")).color(DIM));
            ui.add_space(8.0);
            egui::ScrollArea::vertical()
                .max_height(430.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for e in &entries {
                        title(ui, &tf("Version {}", &[&e.version]));
                        for item in &e.items {
                            ui.label(format!("•  {item}"));
                        }
                        ui.add_space(8.0);
                    }
                    if entries.is_empty() {
                        hint(ui, t("Rien de nouveau à signaler."));
                    }
                });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add(Button::new(RichText::new(t("C'est parti")).color(ACCENT)))
                    .clicked()
                {
                    close = true;
                }
                if ui.button(t("Toutes les versions sur GitHub")).clicked() {
                    open_url(&format!("https://github.com/{}/releases", update::REPO));
                }
            });
        });
        if close || modal.should_close() {
            self.close_dialog();
        }
    }

    fn wizard_dialog(&mut self, ctx: &egui::Context) {
        let Dialog::Wizard { step, first_run } = self.dialog else {
            return;
        };
        self.ensure_thumbs(ctx);
        const STEPS: usize = 3;
        let mut go: Option<usize> = None;
        let mut finish = false;
        let mut pick: Option<usize> = None;
        let modal = egui::Modal::new(egui::Id::unique("wizard")).show(ctx, |ui| {
            ui.set_width(660.0);
            ui.horizontal(|ui| {
                ui.add(egui::Image::new(&self.logo).fit_to_exact_size(vec2(30.0, 30.0)));
                ui.label(
                    RichText::new(t("Bienvenue dans Mire"))
                        .family(bold())
                        .size(21.0)
                        .color(Color32::WHITE),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // La langue se choisit dès la première fenêtre.
                    for l in [Lang::En, Lang::Fr] {
                        let on = i18n::english() == (l == Lang::En);
                        if ui.selectable_label(on, l.label()).clicked() {
                            self.cfg.options.language = l;
                        }
                    }
                });
            });
            ui.label(RichText::new(tf("Étape {} sur {}", &[&(step + 1), &STEPS])).color(DIM));
            ui.add_space(8.0);
            ui.allocate_ui(vec2(660.0, 340.0), |ui| {
                ui.set_min_size(vec2(660.0, 340.0));
                match step {
                    0 => self.wizard_crosshair(ui, &mut pick),
                    1 => self.wizard_game(ui),
                    _ => self.wizard_shortcuts(ui),
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .button(t("Passer"))
                    .on_hover_text(t("Fermer l'assistant : tout reste réglable ensuite"))
                    .clicked()
                {
                    finish = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let last = step + 1 == STEPS;
                    let label = if last { t("Terminer") } else { t("Suivant") };
                    if ui
                        .add(Button::new(RichText::new(label).color(ACCENT)))
                        .clicked()
                    {
                        if last {
                            finish = true;
                        } else {
                            go = Some(step + 1);
                        }
                    }
                    if ui
                        .add_enabled(step > 0, Button::new(t("Précédent")))
                        .clicked()
                    {
                        go = Some(step.saturating_sub(1));
                    }
                });
            });
        });
        if let Some(i) = pick {
            self.wizard_pick = Some(i);
            if first_run {
                // Premier lancement : le réticule choisi s'affiche tout de suite à l'écran.
                self.cfg.profile_mut().layers = self.presets[i].layers.clone();
                self.selected = 0;
                self.multi.clear();
                self.animator.reset();
            }
        }
        if let Some(s) = go {
            self.dialog = Dialog::Wizard { step: s, first_run };
        }
        if finish || modal.should_close() {
            if let (false, Some(i)) = (first_run, self.wizard_pick) {
                // Assistant relancé depuis les options : le choix devient un nouveau profil,
                // sans toucher aux profils existants.
                let name = self.cfg.unique_profile_name(t(self.presets[i].name));
                self.cfg.profiles.push(Profile {
                    name,
                    layers: self.presets[i].layers.clone(),
                    ..Default::default()
                });
                self.set_active(self.cfg.profiles.len() - 1);
            }
            self.close_dialog();
        }
    }

    fn wizard_crosshair(&mut self, ui: &mut Ui, pick: &mut Option<usize>) {
        title(ui, t("Choisis ton réticule"));
        hint(
            ui,
            t(
                "Tu pourras tout changer ensuite dans l'éditeur, ou en prendre un autre dans la bibliothèque.",
            ),
        );
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
            for name in WIZARD_PRESETS {
                let Some(i) = self.presets.iter().position(|p| p.name == name) else {
                    continue;
                };
                let Some(thumb) = self.thumbs.get(i) else {
                    continue;
                };
                let (rect, resp) = ui.allocate_exact_size(vec2(152.0, 128.0), Sense::click());
                let on = self.wizard_pick == Some(i);
                let p = ui.painter();
                p.rect_filled(rect, CornerRadius::same(8), BG1);
                let stroke = if on {
                    Stroke::new(2.0, ACCENT)
                } else if resp.hovered() {
                    Stroke::new(1.0, ACCENT_DIM)
                } else {
                    Stroke::new(1.0, LINE)
                };
                p.rect_stroke(rect, CornerRadius::same(8), stroke, StrokeKind::Inside);
                let ppp = ui.ctx().pixels_per_point();
                let zoom = if thumb.rest * 3.0 <= 84.0 * ppp {
                    3.0
                } else {
                    2.0
                };
                let sz = Vec2::splat(thumb.size * zoom / ppp);
                let area = Rect::from_min_size(rect.min, vec2(rect.width(), 98.0));
                let min = snap(area.center() - sz / 2.0, ppp);
                ui.painter_at(area.shrink(2.0)).image(
                    thumb.tex.id(),
                    Rect::from_min_size(min, sz),
                    UV,
                    Color32::WHITE,
                );
                let font = FontId::proportional(13.0);
                let label = fit_text(ui, t(name), &font, rect.width() - 14.0);
                ui.painter().text(
                    pos2(rect.center().x, rect.bottom() - 15.0),
                    Align2::CENTER_CENTER,
                    label,
                    font,
                    if on { Color32::WHITE } else { TEXT },
                );
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    *pick = Some(i);
                }
            }
        });
    }

    fn wizard_game(&mut self, ui: &mut Ui) {
        title(ui, t("Ton jeu"));
        hint(
            ui,
            t(
                "Mire reconnaît ton jeu au titre de sa fenêtre : il ne lit rien dans le jeu lui-même. \
             Il peut alors n'afficher le réticule que pendant que tu joues.",
            ),
        );
        ui.add_space(6.0);
        let o = &mut self.cfg.options;
        ui.horizontal_wrapped(|ui| {
            for game in ["VALORANT", "Counter-Strike 2"] {
                let at = o.game_titles.iter().position(|g| g == game);
                if ui.selectable_label(at.is_some(), game).clicked() {
                    match at {
                        Some(i) => {
                            o.game_titles.remove(i);
                        }
                        None => o.game_titles.push(game.to_string()),
                    }
                }
            }
            let mut picked = None;
            egui::ComboBox::from_id_salt("wizard_windows")
                .selected_text(t("Un autre jeu : choisir sa fenêtre…"))
                .width(260.0)
                .show_ui(ui, |ui| {
                    for w in win::open_window_titles() {
                        if ui.selectable_label(false, &w).clicked() {
                            picked = Some(w);
                        }
                    }
                });
            if let Some(w) = picked {
                if !o.game_titles.contains(&w) {
                    o.game_titles.push(w);
                }
            }
        });
        ui.add_space(4.0);
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(t("Jeux reconnus :")).color(DIM));
            for (i, w) in o.game_titles.iter().enumerate() {
                if ui
                    .button(format!("{w}  ✕"))
                    .on_hover_text(t("Retirer"))
                    .clicked()
                {
                    remove = Some(i);
                }
            }
            if o.game_titles.is_empty() {
                ui.label(RichText::new(t("aucun")).color(DIM));
            }
        });
        if let Some(i) = remove {
            o.game_titles.remove(i);
        }
        ui.add_space(8.0);
        ui.checkbox(
            &mut o.game_only,
            t("N'afficher le réticule que lorsque le jeu est au premier plan"),
        );
        ui.add_space(8.0);
        ui.label(
            RichText::new(
                t("Mets ton jeu en « Plein écran fenêtré » : en plein écran exclusif, Windows n'affiche rien par-dessus le jeu."),
            )
            .color(WARN),
        );
        ui.label(
            RichText::new(
                t("Vérifie que les overlays de réticule sont autorisés dans ton jeu avant de jouer en compétitif."),
            )
            .color(DIM),
        );
    }

    fn wizard_shortcuts(&mut self, ui: &mut Ui) {
        title(ui, t("Les raccourcis"));
        hint(
            ui,
            t(
                "Ils fonctionnent aussi en jeu. Tu peux les changer dans Options › Raccourcis clavier.",
            ),
        );
        ui.add_space(6.0);
        egui::Grid::new("wizard_hotkeys")
            .num_columns(2)
            .spacing([24.0, 8.0])
            .show(ui, |ui| {
                for f in HotkeyField::ALL {
                    ui.label(f.label());
                    let key = *f.slot(&mut self.cfg.options.hotkeys);
                    ui.label(
                        RichText::new(key.map(|h| h.label()).unwrap_or_else(|| t("Aucun").into()))
                            .monospace()
                            .color(ACCENT),
                    );
                    ui.end_row();
                }
            });
        ui.add_space(10.0);
        ui.checkbox(
            &mut self.cfg.options.start_with_windows,
            t("Lancer Mire au démarrage de Windows"),
        );
        ui.add_space(6.0);
        hint(
            ui,
            t(
                "Mire reste près de l'horloge : un clic sur son icône rouvre cette fenêtre, un clic droit ouvre son menu.",
            ),
        );
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some((msg, ok, t)) = &self.toast else {
            return;
        };
        if t.elapsed() > Duration::from_millis(2600) {
            self.toast = None;
            return;
        }
        let border = if *ok { ACCENT_DIM } else { DANGER };
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -26.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(BG3)
                    .stroke(Stroke::new(1.0, border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.label(RichText::new(msg.as_str()).color(TEXT));
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(200));
    }
}

// ---------------------------------------------------------------------------
// Rangées et cartes
// ---------------------------------------------------------------------------

/// Déplace le calque `src` vers la place `gap` de la liste affichée (à l'envers : place 0 =
/// tout en haut). Renvoie le nouvel index du calque, ou `None` s'il ne bouge pas.
fn reorder(layers: &mut Vec<Layer>, src: usize, gap: usize) -> Option<usize> {
    let n = layers.len();
    if src >= n || gap > n {
        return None;
    }
    let from_row = n - 1 - src;
    let to_row = if gap > from_row { gap - 1 } else { gap };
    if to_row == from_row {
        return None;
    }
    let dst = n - 1 - to_row;
    let l = layers.remove(src);
    layers.insert(dst, l);
    Some(dst)
}

/// Reprend de `from` ce qui ne fait pas partie de l'historique ni d'une sauvegarde :
/// l'affichage de l'aperçu (zoom, fond) et le suivi des versions.
fn keep_session_state(c: &mut Config, from: &Config) {
    let (o, f) = (&mut c.options, &from.options);
    o.preview_bg = f.preview_bg;
    o.preview_zoom = f.preview_zoom;
    o.last_seen_version = f.last_seen_version.clone();
    o.onboarded = f.onboarded;
    o.update_seen = f.update_seen.clone();
}

/// Contenu identique, sans compter l'affichage de l'aperçu ni le suivi des versions.
fn same_content(a: &Config, b: &Config) -> bool {
    if a.profiles != b.profiles || a.active != b.active {
        return false;
    }
    let mut b = b.clone();
    keep_session_state(&mut b, a);
    a.options == b.options
}

/// Dessine une rangée de calque (cliquable et déplaçable). Renvoie (rangée, clic sur l'œil).
fn layer_row(ui: &mut Ui, i: usize, l: &Layer, selected: bool) -> (egui::Response, bool) {
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click_and_drag());
    let eye_rect =
        Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(26.0, 26.0));
    let eye = ui
        .interact(eye_rect, ui.scope_id().with(("eye", i)), Sense::click())
        .on_hover_text(if l.visible {
            t("Masquer")
        } else {
            t("Afficher")
        });
    let p = ui.painter();
    let fill = if selected {
        BG3
    } else if resp.hovered() {
        BG2
    } else {
        Color32::from_rgb(22, 25, 32)
    };
    p.rect_filled(rect, CornerRadius::same(7), fill);
    if selected {
        p.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0, ACCENT_DIM),
            StrokeKind::Inside,
        );
    }
    let c = eye_rect.center();
    if l.visible {
        p.circle_filled(c, 5.0, ACCENT);
    } else {
        p.circle_stroke(c, 5.0, Stroke::new(1.5, DIM));
    }
    let sw = Rect::from_center_size(pos2(rect.left() + 42.0, rect.center().y), vec2(12.0, 12.0));
    if l.kind == LayerKind::Cross && l.arm_colors.is_some() {
        // Haut, droite, bas, gauche : un quart de la pastille chacun.
        let (c, h) = (sw.center(), sw.width() / 2.0);
        for (i, (a, b)) in [
            (pos2(c.x - h, c.y - h), pos2(c.x + h, c.y - h)),
            (pos2(c.x + h, c.y - h), pos2(c.x + h, c.y + h)),
            (pos2(c.x + h, c.y + h), pos2(c.x - h, c.y + h)),
            (pos2(c.x - h, c.y + h), pos2(c.x - h, c.y - h)),
        ]
        .into_iter()
        .enumerate()
        {
            p.add(egui::Shape::convex_polygon(
                vec![c, a, b],
                c32(l.arm_color(i)),
                Stroke::NONE,
            ));
        }
    } else {
        p.rect_filled(sw, CornerRadius::same(3), c32(l.color));
    }
    p.rect_stroke(
        sw,
        CornerRadius::same(3),
        Stroke::new(1.0, LINE),
        StrokeKind::Outside,
    );
    let text_col = if l.visible { TEXT } else { DIM };
    p.text(
        pos2(rect.left() + 58.0, rect.center().y - 8.0),
        Align2::LEFT_CENTER,
        l.display_name(),
        FontId::proportional(14.0),
        text_col,
    );
    let mut sub = l.kind.label().to_string();
    let effects: Vec<&str> = l.active_anims().map(|a| a.effect.label()).collect();
    if !effects.is_empty() {
        sub.push_str(" · ");
        sub.push_str(&effects.join(" + "));
    }
    let sub = fit_text(ui, &sub, &FontId::proportional(11.5), rect.width() - 82.0);
    let p = ui.painter();
    p.text(
        pos2(rect.left() + 58.0, rect.center().y + 9.5),
        Align2::LEFT_CENTER,
        sub,
        FontId::proportional(11.5),
        DIM,
    );
    if l.is_animated() {
        p.circle_filled(pos2(rect.right() - 14.0, rect.center().y), 3.5, ACCENT);
    }
    let eye = eye.clicked();
    (resp, eye)
}

/// En-tête d'un dossier de profils : nom, nombre de profils, replié ou non.
/// Renvoie `true` s'il vient d'être cliqué.
fn folder_row(ui: &mut Ui, name: &str, count: usize, collapsed: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(6), BG2);
    }
    p.text(
        pos2(rect.left() + 6.0, rect.center().y),
        Align2::LEFT_CENTER,
        if collapsed { "▶" } else { "▼" },
        FontId::proportional(10.0),
        DIM,
    );
    p.text(
        pos2(rect.left() + 24.0, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        FontId::new(13.5, bold()),
        TEXT,
    );
    p.text(
        pos2(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        count.to_string(),
        FontId::proportional(11.5),
        DIM,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Raccourcit un texte avec « … » pour qu'il tienne dans `max_w` points.
fn fit_text(ui: &Ui, text: &str, font: &FontId, max_w: f32) -> String {
    let width = |t: &str| {
        ui.fonts_mut(|f| {
            f.layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
    };
    if width(text) <= max_w {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let t: String = chars.iter().collect::<String>().trim_end().to_string() + "…";
        if width(&t) <= max_w {
            return t;
        }
    }
    "…".into()
}

/// Carte d'un réticule de la bibliothèque. Renvoie l'action (Some(false) pour
/// « Appliquer », Some(true) pour « + Profil ») et si la carte est survolée.
fn preset_card(
    ui: &mut Ui,
    preset: &Preset,
    tex: &TextureHandle,
    (px, rest): (f32, f32),
    w: f32,
) -> (Option<bool>, bool) {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 210.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(10), BG1);
    p.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0, if resp.hovered() { ACCENT_DIM } else { LINE }),
        StrokeKind::Inside,
    );
    let thumb_rect = Rect::from_min_size(rect.min + vec2(10.0, 10.0), vec2(w - 20.0, 120.0));
    p.rect_filled(
        thumb_rect,
        CornerRadius::same(8),
        Color32::from_rgb(24, 27, 34),
    );

    let ppp = ui.ctx().pixels_per_point();
    let fit = 108.0 * ppp;
    // Agrandissement choisi sur le réticule au repos ; l'animation peut déborder,
    // elle est coupée au bord de la vignette.
    let zoom = if rest * 3.0 <= fit {
        3.0
    } else if rest * 2.0 <= fit {
        2.0
    } else if rest <= fit {
        1.0
    } else {
        fit / rest
    };
    let sz = Vec2::splat(px * zoom / ppp);
    let min = snap(thumb_rect.center() - sz / 2.0, ppp);
    ui.painter_at(thumb_rect)
        .image(tex.id(), Rect::from_min_size(min, sz), UV, Color32::WHITE);

    let p = ui.painter();
    let font = FontId::new(14.5, bold());
    let full_name = t(preset.name);
    let name = fit_text(ui, full_name, &font, w - 24.0);
    let resp_name = p.text(
        pos2(rect.left() + 12.0, thumb_rect.bottom() + 17.0),
        Align2::LEFT_CENTER,
        &name,
        font,
        Color32::WHITE,
    );
    if name != full_name {
        ui.interact(resp_name, ui.scope_id().with(preset.name), Sense::hover())
            .on_hover_text(full_name);
    }
    if preset.animated() {
        let badge =
            Rect::from_min_size(thumb_rect.right_top() + vec2(-58.0, 6.0), vec2(52.0, 18.0));
        p.rect_filled(badge, CornerRadius::same(9), ACCENT_DIM);
        p.text(
            badge.center(),
            Align2::CENTER_CENTER,
            t("ANIMÉ"),
            FontId::new(10.5, bold()),
            ACCENT,
        );
    }

    let inner = w - 26.0;
    let w1 = (inner * 0.53).round();
    let b1 = Rect::from_min_size(
        pos2(rect.left() + 10.0, rect.bottom() - 40.0),
        vec2(w1, 30.0),
    );
    let b2 = Rect::from_min_size(
        pos2(rect.left() + 16.0 + w1, rect.bottom() - 40.0),
        vec2(inner - w1, 30.0),
    );
    // Sous-zone dédiée : placer les boutons ne doit pas déplacer le curseur de la grille.
    let mut card_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt(preset.name));
    let mut out = None;
    if card_ui.put(b1, Button::new(t("Appliquer"))).clicked() {
        out = Some(false);
    }
    if card_ui
        .put(b2, Button::new(t("+ Profil")))
        .on_hover_text(t("Créer un nouveau profil avec ce réticule"))
        .clicked()
    {
        out = Some(true);
    }
    (out, resp.hovered() || resp.contains_pointer())
}

// ---------------------------------------------------------------------------
// Propriétés d'un calque
// ---------------------------------------------------------------------------

/// Zone défilante principale d'une page (défilement imposé pendant une capture MCP).
fn scroll_area(scroll_to: Option<f32>) -> egui::ScrollArea {
    let sa = egui::ScrollArea::vertical().auto_shrink([false, false]);
    match scroll_to {
        Some(y) => sa.vertical_scroll_offset(y),
        None => sa,
    }
}

fn write_ui_response(r: &UiResponse) {
    if let Ok(json) = serde_json::to_vec(r) {
        let _ = uictl::write_atomic(&uictl::response_path(), &json);
    }
}

fn save_capture(id: u64, img: &ColorImage) -> UiResponse {
    let [w, h] = img.resolution();
    let mut data = Vec::with_capacity(w * h * 4);
    for c in img.pixels() {
        data.extend_from_slice(&c.to_array());
    }
    let path = uictl::capture_path();
    let saved = tiny_skia::IntSize::from_wh(w as u32, h as u32)
        .and_then(|s| tiny_skia::Pixmap::from_vec(data, s))
        .ok_or_else(|| t("image vide").to_string())
        .and_then(|pm| pm.save_png(&path).map_err(|e| e.to_string()));
    match saved {
        Ok(()) => UiResponse {
            id,
            ok: true,
            png: path.to_string_lossy().into_owned(),
            width: w as u32,
            height: h as u32,
            ..Default::default()
        },
        Err(e) => UiResponse {
            id,
            error: e,
            ..Default::default()
        },
    }
}

fn section(ui: &mut Ui, title_text: &str, open: bool, add: impl FnOnce(&mut Ui)) {
    ui.add_space(4.0);
    egui::CollapsingHeader::new(
        RichText::new(title_text)
            .family(bold())
            .size(14.5)
            .color(Color32::WHITE),
    )
    .default_open(open)
    .open(FORCE_OPEN.with(|f| f.get()).then_some(true))
    .show(ui, |ui| {
        ui.add_space(2.0);
        add(ui);
        ui.add_space(4.0);
    });
}

fn layer_props(ui: &mut Ui, l: &mut Layer, notice: &mut Option<(String, bool)>, split: &mut bool) {
    title(ui, t("Propriétés du calque"));
    ui.add_space(4.0);
    grid(ui, "general", |ui| {
        ui.label(t("Nom"));
        ui.add(TextEdit::singleline(&mut l.name).desired_width(200.0));
        ui.end_row();
        ui.label(t("Type"));
        let before = l.kind;
        egui::ComboBox::from_id_salt("kind")
            .selected_text(l.kind.label())
            .width(200.0)
            .show_ui(ui, |ui| {
                for k in LayerKind::ALL {
                    ui.selectable_value(&mut l.kind, k, k.label());
                }
            });
        if l.kind != before {
            // Réglages propres au nouveau type (ex. : un cercle est lissé par défaut).
            let d = Layer::new(l.kind);
            l.antialias = d.antialias;
            if l.kind == LayerKind::Image {
                l.outline = false;
            }
            let ring = |k: LayerKind| matches!(k, LayerKind::Circle | LayerKind::Arc);
            if ring(l.kind) && !ring(before) && l.radius < 2.0 {
                l.radius = d.radius;
            }
            if l.kind.is_polygon() {
                // Triangle, losange, chevron : on part de leurs dimensions habituelles.
                l.size = d.size;
                l.length = d.length;
                l.thickness = d.thickness;
                if l.kind == LayerKind::Chevron {
                    l.gap = d.gap;
                }
            }
            // Un calque qui portait le nom de sa forme prend celui de la nouvelle.
            if l.name == before.label() {
                l.name = l.kind.label().to_string();
            }
        }
        ui.end_row();
    });

    section(ui, t("Forme"), true, |ui| shape_props(ui, l, notice));
    section(ui, t("Couleur et opacité"), true, |ui| {
        color_props(ui, l, split)
    });
    section(ui, t("Contour"), true, |ui| outline_props(ui, l));
    section(ui, t("Halo lumineux"), false, |ui| glow_props(ui, l));
    section(ui, t("Position et rotation"), false, |ui| {
        transform_props(ui, l)
    });
    section(ui, t("Animation"), true, |ui| anims_props(ui, l));
}

fn glow_props(ui: &mut Ui, l: &mut Layer) {
    if l.kind == LayerKind::Image {
        hint(ui, t("Pas de halo pour les images."));
        return;
    }
    ui.checkbox(&mut l.glow, t("Afficher un halo lumineux"));
    ui.add_enabled_ui(l.glow, |ui| {
        grid(ui, "glow", |ui| {
            slider(ui, t("Taille"), &mut l.glow_size, 1.0..=24.0, 0.5, " px");
            percent(ui, t("Intensité"), &mut l.glow_opacity);
            ui.label(t("Couleur"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut l.glow_custom, false, t("Celle du calque"));
                ui.radio_value(&mut l.glow_custom, true, t("Une autre"));
            });
            ui.end_row();
            if l.glow_custom {
                ui.label("");
                ui.horizontal(|ui| color_button(ui, &mut l.glow_color));
                ui.end_row();
                ui.label("");
                swatches(ui, &mut l.glow_color);
                ui.end_row();
            }
        });
    });
    hint(
        ui,
        t(
            "Une lueur douce autour de la forme, pour un effet néon bien visible sur les décors chargés.",
        ),
    );
}

/// Toutes les animations du calque : elles jouent en même temps, chacune avec son déclencheur.
fn anims_props(ui: &mut Ui, l: &mut Layer) {
    let n = l.anim_count();
    let is_cross = l.kind == LayerKind::Cross;
    let arms_on = l.arms;
    let mut remove = None;
    for i in 0..n {
        if n > 1 {
            if i > 0 {
                ui.add_space(4.0);
                ui.separator();
            }
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tf("Animation {}", &[&(i + 1)]))
                        .family(bold())
                        .color(Color32::WHITE),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .small_button("✕")
                        .on_hover_text(t("Retirer cette animation"))
                        .clicked()
                    {
                        remove = Some(i);
                    }
                });
            });
        }
        if let Some(a) = l.anim_mut(i) {
            ui.push_id(("anim", i), |ui| anim_props(ui, is_cross, arms_on, a));
        }
    }
    if let Some(i) = remove {
        l.remove_anim(i);
    }
    let last_is_set = l.anims().last().is_some_and(|a| a.effect != Effect::None);
    if last_is_set && l.anim_count() < MAX_ANIMS {
        ui.add_space(6.0);
        if ui
            .button(t("+ Ajouter une animation"))
            .on_hover_text(
                t("Plusieurs animations jouent en même temps sur ce calque, chacune avec son déclencheur"),
            )
            .clicked()
        {
            l.extra_anims.push(Animation::default());
        }
    }
}

fn shape_props(ui: &mut Ui, l: &mut Layer, notice: &mut Option<(String, bool)>) {
    match l.kind {
        LayerKind::Cross => {
            grid(ui, "shape", |ui| {
                slider(ui, t("Longueur"), &mut l.length, 0.0..=80.0, 0.5, " px");
                slider(ui, t("Épaisseur"), &mut l.thickness, 0.5..=20.0, 0.5, " px");
                slider(ui, t("Écart"), &mut l.gap, -10.0..=60.0, 0.5, " px");
                ui.label(t("Branches"));
                ui.horizontal(|ui| {
                    for (i, (sym, tip)) in [
                        ("↑", t("Haut")),
                        ("→", t("Droite")),
                        ("↓", t("Bas")),
                        ("←", t("Gauche")),
                    ]
                    .iter()
                    .enumerate()
                    {
                        ui.toggle_value(&mut l.arms[i], *sym).on_hover_text(*tip);
                    }
                });
                ui.end_row();
            });
            hint(
                ui,
                t("Désactive la branche du haut pour une croix en T, tourne de 45° pour un X."),
            );
        }
        LayerKind::Dot => grid(ui, "shape", |ui| {
            slider(ui, t("Taille"), &mut l.size, 1.0..=40.0, 0.5, " px");
            ui.label(t("Forme"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut l.round, false, t("Carré"));
                ui.radio_value(&mut l.round, true, t("Rond"));
            });
            ui.end_row();
        }),
        LayerKind::Circle => grid(ui, "shape", |ui| {
            slider(ui, t("Rayon"), &mut l.radius, 1.0..=150.0, 0.5, " px");
            slider(ui, t("Épaisseur"), &mut l.thickness, 0.5..=20.0, 0.5, " px");
            ui.label(t("Remplissage"));
            ui.checkbox(&mut l.filled, t("Disque plein"));
            ui.end_row();
        }),
        LayerKind::Square => grid(ui, "shape", |ui| {
            slider(ui, t("Côté"), &mut l.size, 1.0..=150.0, 0.5, " px");
            slider(ui, t("Épaisseur"), &mut l.thickness, 0.5..=20.0, 0.5, " px");
            ui.label(t("Remplissage"));
            ui.checkbox(&mut l.filled, t("Carré plein"));
            ui.end_row();
        }),
        LayerKind::Triangle => {
            grid(ui, "shape", |ui| {
                slider(ui, t("Taille"), &mut l.size, 2.0..=150.0, 0.5, " px");
                slider(ui, t("Épaisseur"), &mut l.thickness, 0.5..=20.0, 0.5, " px");
                ui.label(t("Remplissage"));
                ui.checkbox(&mut l.filled, t("Triangle plein"));
                ui.end_row();
            });
            hint(
                ui,
                t(
                    "La pointe est en haut : tourne le calque (Position et rotation) pour l'orienter.",
                ),
            );
        }
        LayerKind::Diamond => grid(ui, "shape", |ui| {
            slider(ui, t("Largeur"), &mut l.size, 2.0..=150.0, 0.5, " px");
            slider(ui, t("Hauteur"), &mut l.length, 2.0..=150.0, 0.5, " px");
            slider(ui, t("Épaisseur"), &mut l.thickness, 0.5..=20.0, 0.5, " px");
            ui.label(t("Remplissage"));
            ui.checkbox(&mut l.filled, t("Losange plein"));
            ui.end_row();
        }),
        LayerKind::Chevron => {
            grid(ui, "shape", |ui| {
                slider(ui, t("Largeur"), &mut l.size, 2.0..=150.0, 0.5, " px");
                slider(ui, t("Hauteur"), &mut l.length, 1.0..=80.0, 0.5, " px");
                slider(ui, t("Épaisseur"), &mut l.thickness, 0.5..=20.0, 0.5, " px");
                slider(ui, t("Écart"), &mut l.gap, -30.0..=80.0, 0.5, " px");
            });
            hint(
                ui,
                t(
                    "La pointe du chevron est à « Écart » pixels sous le centre. Tourne le calque de 180° pour un « V ».",
                ),
            );
        }
        LayerKind::Arc => {
            grid(ui, "shape", |ui| {
                slider(ui, t("Rayon"), &mut l.radius, 1.0..=150.0, 0.5, " px");
                slider(ui, t("Épaisseur"), &mut l.thickness, 0.5..=20.0, 0.5, " px");
                ui.label(t("Nombre d'arcs"));
                ui.add(egui::Slider::new(&mut l.segments, 1..=12));
                ui.end_row();
                slider(ui, t("Étendue"), &mut l.arc_span, 5.0..=360.0, 1.0, "°");
            });
            hint(
                ui,
                t(
                    "Les arcs sont répartis autour du centre, le premier en haut. Tourne le calque de 45° pour les placer dans les coins.",
                ),
            );
        }
        LayerKind::Image => {
            if l.image_png.is_empty() {
                hint(
                    ui,
                    t(
                        "Aucune image. Choisis un PNG avec transparence (256 px max, il sera réduit si besoin).",
                    ),
                );
            } else {
                hint(ui, &tf("Image : {}×{} px", &[&l.image_w, &l.image_h]));
            }
            if ui.button(t("Choisir une image PNG…")).clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(t("Image PNG"), &["png"])
                    .pick_file()
                {
                    let res = std::fs::read(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|b| render::import_png(&b));
                    match res {
                        Ok((b64, w, h)) => {
                            l.image_png = b64;
                            l.image_w = w;
                            l.image_h = h;
                            *notice = Some((t("Image importée").into(), true));
                        }
                        Err(e) => *notice = Some((e, false)),
                    }
                }
            }
            grid(ui, "shape", |ui| {
                slider(ui, t("Échelle"), &mut l.image_scale, 5.0..=400.0, 1.0, " %");
            });
        }
    }
}

fn color_props(ui: &mut Ui, l: &mut Layer, split: &mut bool) {
    if l.kind == LayerKind::Image {
        grid(ui, "color", |ui| percent(ui, t("Opacité"), &mut l.opacity));
        return;
    }
    let cross = l.kind == LayerKind::Cross;
    let arms = l.arms.iter().filter(|&&a| a).count();
    // Une seule branche (ex. après « Séparer ») : une seule couleur suffit.
    if cross && (arms >= 2 || l.arm_colors.is_some()) {
        let mut per_arm = l.arm_colors.is_some();
        if ui
            .checkbox(&mut per_arm, t("Une couleur par branche"))
            .changed()
        {
            l.arm_colors = per_arm.then_some([l.color; 4]);
        }
    }
    grid(ui, "color", |ui| {
        match (cross, l.arm_colors.as_mut()) {
            (true, Some(colors)) => {
                ui.label(t("Toutes"));
                // Pastille cochée seulement si les 4 branches ont déjà cette couleur.
                const MIXED: Rgb = [1, 2, 3];
                let same = colors.iter().all(|c| *c == colors[0]);
                let mut all = if same { colors[0] } else { MIXED };
                swatches(ui, &mut all);
                if all != MIXED && !(same && all == colors[0]) {
                    *colors = [all; 4];
                }
                ui.end_row();
                for (i, sym) in ["↑", "→", "↓", "←"].iter().enumerate() {
                    ui.label(format!("{sym} {}", t(ARM_NAMES[i])));
                    ui.add_enabled_ui(l.arms[i], |ui| {
                        ui.horizontal(|ui| color_button(ui, &mut colors[i]));
                    });
                    ui.end_row();
                }
            }
            _ => {
                ui.label(t("Couleur"));
                ui.horizontal(|ui| color_button(ui, &mut l.color));
                ui.end_row();
                ui.label("");
                swatches(ui, &mut l.color);
                ui.end_row();
            }
        }
        percent(ui, t("Opacité"), &mut l.opacity);
    });
    if cross && arms >= 2 {
        ui.add_space(4.0);
        if ui.button(t("✂ Séparer les branches en calques")).clicked() {
            *split = true;
        }
        hint(
            ui,
            t(
                "Chaque branche devient un calque, avec sa couleur, son contour et son animation. \
Glisse-les dans la liste pour choisir laquelle passe par-dessus les autres.",
            ),
        );
    }
}

fn outline_props(ui: &mut Ui, l: &mut Layer) {
    if l.kind == LayerKind::Image {
        hint(ui, t("Pas de contour pour les images."));
        return;
    }
    ui.checkbox(&mut l.outline, t("Afficher un contour"));
    ui.add_enabled_ui(l.outline, |ui| {
        grid(ui, "outline", |ui| {
            slider(
                ui,
                t("Épaisseur"),
                &mut l.outline_thickness,
                0.5..=6.0,
                0.5,
                " px",
            );
            ui.label(t("Couleur"));
            ui.horizontal(|ui| color_button(ui, &mut l.outline_color));
            ui.end_row();
            percent(ui, t("Opacité"), &mut l.outline_opacity);
        });
    });
}

fn transform_props(ui: &mut Ui, l: &mut Layer) {
    grid(ui, "transform", |ui| {
        slider(
            ui,
            t("Décalage X"),
            &mut l.offset_x,
            -200.0..=200.0,
            0.5,
            " px",
        );
        slider(
            ui,
            t("Décalage Y"),
            &mut l.offset_y,
            -200.0..=200.0,
            0.5,
            " px",
        );
        slider(ui, t("Rotation"), &mut l.rotation, -180.0..=180.0, 1.0, "°");
        ui.label(t("Lissage"));
        ui.checkbox(&mut l.antialias, t("Bords adoucis"));
        ui.end_row();
    });
    hint(
        ui,
        t("Sans lissage, les traits restent nets au pixel près (idéal pour les croix)."),
    );
}

/// Choix de la touche d'une animation : touches courantes en jeu, ou n'importe quelle
/// autre touche saisie au clavier.
fn key_picker(ui: &mut Ui, vk: &mut u32) {
    // Propre à chaque animation : un calque peut en avoir plusieurs.
    let id = ui.make_persistent_id("anim_key_capture");
    let capturing = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    if capturing {
        KEY_CAPTURE.with(|k| k.set(true));
        let mut done = false;
        for ev in ui.ctx().input(|i| i.events.clone()) {
            if let egui::Event::Key {
                key, pressed: true, ..
            } = ev
            {
                if key != Key::Escape {
                    if let Some(v) = key_to_vk(key) {
                        *vk = v;
                    }
                }
                done = true;
                break;
            }
        }
        if done {
            ui.ctx().data_mut(|d| d.insert_temp(id, false));
        } else {
            ui.label(RichText::new(t("Appuie sur une touche… (Échap annule)")).color(ACCENT));
            return;
        }
    }
    let shown = ANIM_KEYS
        .iter()
        .find(|(k, _)| k == vk)
        .map(|(_, n)| t(n).to_string())
        .unwrap_or_else(|| vk_name(*vk));
    egui::ComboBox::from_id_salt("anim_key")
        .selected_text(shown)
        .width(200.0)
        .show_ui(ui, |ui| {
            for (k, n) in ANIM_KEYS {
                ui.selectable_value(vk, k, t(n));
            }
            if ui.selectable_label(false, t("Autre touche…")).clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(id, true));
            }
        });
}

fn anim_props(ui: &mut Ui, is_cross: bool, arms_on: [bool; 4], a: &mut Animation) {
    grid(ui, "anim", |ui| {
        ui.label(t("Effet"));
        egui::ComboBox::from_id_salt("effect")
            .selected_text(a.effect.label())
            .width(200.0)
            .show_ui(ui, |ui| {
                for e in Effect::ALL {
                    ui.selectable_value(&mut a.effect, e, e.label());
                }
            });
        ui.end_row();
        if a.effect != Effect::None {
            ui.label(t("Déclencheur"));
            egui::ComboBox::from_id_salt("trigger")
                .selected_text(a.trigger.label())
                .width(200.0)
                .show_ui(ui, |ui| {
                    for t in Trigger::ALL {
                        ui.selectable_value(&mut a.trigger, t, t.label());
                    }
                });
            ui.end_row();
            if a.trigger == Trigger::KeyHeld {
                ui.label(t("Touche"));
                key_picker(ui, &mut a.key);
                ui.end_row();
            }
        }
    });
    hint(ui, a.effect.help());
    if a.effect != Effect::None && a.trigger == Trigger::KeyHeld {
        hint(
            ui,
            t(
                "L'effet joue tant que la touche est enfoncée. Mire ne regarde que cette touche. \
             Pour tester dans l'aperçu, maintiens-la pendant que cette fenêtre est active.",
            ),
        );
    }
    if a.effect == Effect::None {
        return;
    }
    if a.effect.needs_hold() && a.trigger == Trigger::Always {
        ui.label(
            RichText::new(t(
                "Choisis un déclencheur maintenu (clic ou touche) pour cet effet.",
            ))
            .size(12.5)
            .color(WARN),
        );
    }
    let always = a.trigger == Trigger::Always;
    ui.add_space(4.0);

    // Écartement branche par branche (croix uniquement).
    let per_arm = a.effect == Effect::Spread && is_cross && a.per_arm;
    if a.effect == Effect::Spread && is_cross {
        let was = a.per_arm;
        ui.checkbox(&mut a.per_arm, t("Régler chaque branche séparément"));
        if a.per_arm && !was && a.arm_gap == [6.0; 4] && a.arm_length == [0.0; 4] {
            a.arm_gap = [a.amount; 4];
        }
        if a.per_arm {
            egui::Grid::new("arm_anim")
                .num_columns(5)
                .min_col_width(46.0)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label("");
                    for (head, tip) in [
                        (
                            t("Écart"),
                            t("Écart ajouté (la branche s'éloigne du centre)"),
                        ),
                        (t("Long."), t("Longueur ajoutée")),
                        (
                            "→ X",
                            t("Déplacement horizontal (négatif = vers la gauche)"),
                        ),
                        ("↓ Y", t("Déplacement vertical (négatif = vers le haut)")),
                    ] {
                        ui.label(RichText::new(head).color(DIM)).on_hover_text(tip);
                    }
                    ui.end_row();
                    for i in 0..4 {
                        let name = format!("{} {}", ["↑", "→", "↓", "←"][i], t(ARM_NAMES[i]));
                        let col = if arms_on[i] { TEXT } else { DIM };
                        ui.label(RichText::new(name).color(col));
                        for v in [
                            &mut a.arm_gap[i],
                            &mut a.arm_length[i],
                            &mut a.arm_dx[i],
                            &mut a.arm_dy[i],
                        ] {
                            ui.add(
                                egui::DragValue::new(v)
                                    .range(-80.0..=80.0)
                                    .speed(0.25)
                                    .fixed_decimals(1),
                            );
                        }
                        ui.end_row();
                    }
                });
            let mut model = false;
            let mut diagonal = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(t("Modèles")).color(DIM));
                if ui.small_button(t("Uniforme")).clicked() {
                    model = true;
                    a.arm_gap = [6.0; 4];
                    a.arm_length = [0.0; 4];
                }
                if ui
                    .small_button(t("Barre haute"))
                    .on_hover_text(t("Seule la branche du haut monte"))
                    .clicked()
                {
                    model = true;
                    a.arm_gap = [10.0, 0.0, 0.0, 0.0];
                    a.arm_length = [0.0; 4];
                }
                if ui
                    .small_button(t("Haut + bas"))
                    .on_hover_text(t("La barre du haut monte, celle du bas descend"))
                    .clicked()
                {
                    model = true;
                    a.arm_gap = [10.0, 0.0, 7.0, 0.0];
                    a.arm_length = [0.0; 4];
                }
                if ui
                    .small_button(t("Colonne"))
                    .on_hover_text(t("Les barres du haut et du bas montent ensemble"))
                    .clicked()
                {
                    model = true;
                    a.arm_gap = [9.0, 0.0, -9.0, 0.0];
                    a.arm_length = [0.0; 4];
                }
                if ui.small_button(t("Recul vertical")).clicked() {
                    model = true;
                    a.arm_gap = [12.0, 3.0, 0.0, 3.0];
                    a.arm_length = [4.0, 0.0, 0.0, 0.0];
                }
                if ui.small_button(t("Horizontal")).clicked() {
                    model = true;
                    a.arm_gap = [0.0, 8.0, 0.0, 8.0];
                    a.arm_length = [0.0; 4];
                }
                if ui
                    .small_button(t("Haut en biais"))
                    .on_hover_text(t("La barre du haut monte en dérivant vers la droite"))
                    .clicked()
                {
                    model = true;
                    a.arm_gap = [9.0, 0.0, 0.0, 0.0];
                    a.arm_length = [0.0; 4];
                    diagonal = true;
                }
            });
            if model {
                // Un modèle remplace tout le mouvement des branches.
                a.arm_dx = [0.0; 4];
                a.arm_dy = [0.0; 4];
                if diagonal {
                    a.arm_dx[0] = 4.0;
                }
            }
            hint(
                ui,
                t(
                    "Valeurs en pixels, atteintes à pleine intensité. Glisse sur une valeur ou double-clique pour la saisir.",
                ),
            );
            ui.add_space(4.0);
        }
    }

    grid(ui, "anim_params", |ui| {
        match a.effect {
            Effect::Spread if per_arm => {}
            Effect::Spread => slider(ui, t("Écartement"), &mut a.amount, -20.0..=60.0, 0.5, " px"),
            Effect::Move => {
                slider(ui, t("Vers X"), &mut a.move_x, -150.0..=150.0, 0.5, " px");
                slider(ui, t("Vers Y"), &mut a.move_y, -150.0..=150.0, 0.5, " px");
            }
            Effect::Pulse => slider(ui, t("Amplitude"), &mut a.amount, -90.0..=300.0, 1.0, " %"),
            Effect::Rotate => slider(
                ui,
                t("Vitesse"),
                &mut a.amount,
                -1080.0..=1080.0,
                5.0,
                " °/s",
            ),
            Effect::Blink => slider(
                ui,
                t("Période"),
                &mut a.duration_ms,
                60.0..=3000.0,
                10.0,
                " ms",
            ),
            Effect::Rainbow => slider(
                ui,
                t("Durée du cycle"),
                &mut a.duration_ms,
                200.0..=20000.0,
                50.0,
                " ms",
            ),
            Effect::Color => {
                ui.label(t("Couleur visée"));
                ui.horizontal(|ui| color_button(ui, &mut a.color));
                ui.end_row();
                ui.label("");
                swatches(ui, &mut a.color);
                ui.end_row();
            }
            Effect::Appear | Effect::Disappear | Effect::None => {}
        }
        let timed = !matches!(a.effect, Effect::Blink | Effect::Rainbow)
            && !(always && a.effect == Effect::Rotate);
        if timed {
            let (l1, l2) = if always {
                (t("Aller"), t("Retour"))
            } else {
                (t("Montée"), t("Retour"))
            };
            slider(ui, l1, &mut a.duration_ms, 0.0..=3000.0, 10.0, " ms");
            slider(ui, l2, &mut a.return_ms, 0.0..=3000.0, 10.0, " ms");
            ui.label(t("Courbe"));
            egui::ComboBox::from_id_salt("curve")
                .selected_text(a.curve.label())
                .width(200.0)
                .show_ui(ui, |ui| {
                    for c in Curve::ALL {
                        ui.selectable_value(&mut a.curve, c, c.label())
                            .on_hover_text(c.help());
                    }
                });
            ui.end_row();
        }
        if !always {
            slider(ui, t("Délai"), &mut a.delay_ms, 0.0..=1000.0, 10.0, " ms");
        }
    });
    let curve_help = a.curve.help();
    if !always {
        hint(
            ui,
            &tf(
                "Montée : temps pour atteindre l'effet complet en maintenant le clic. Retour : temps pour revenir une fois relâché. \
                 Courbe : {} Délai : le clic doit rester enfoncé ce temps avant que l'effet démarre, un tir isolé ne déclenche rien.",
                &[&curve_help.to_lowercase()],
            ),
        );
    } else {
        hint(ui, &tf("Courbe : {}", &[&curve_help.to_lowercase()]));
    }
}

// ---------------------------------------------------------------------------
// Boucle egui
// ---------------------------------------------------------------------------

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.sync_external();
        self.apply_language(&ctx);
        PALETTE.with(|p| p.set(self.cfg.options.palette));
        self.poll_host(&ctx);
        self.poll_ui_request(&ctx);
        self.handle_capture(&ctx);
        self.history_shortcuts(&ctx);
        let capturing_key = KEY_CAPTURE.with(|k| k.replace(false));
        self.editor_shortcuts(&ctx, capturing_key);

        egui::Panel::top("top")
            .exact_size(58.0)
            .frame(
                egui::Frame::NONE
                    .fill(BG1)
                    .inner_margin(Margin::symmetric(18, 0)),
            )
            .show(ui, |ui| self.top_bar(ui));
        egui::Panel::left("nav")
            .exact_size(200.0)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(BG1)
                    .inner_margin(Margin::symmetric(12, 14)),
            )
            .show(ui, |ui| self.nav(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG0).inner_margin(Margin::same(18)))
            .show(ui, |ui| match self.page {
                Page::Editor => self.editor(ui),
                Page::Library => self.library(ui),
                Page::Profiles => self.profiles(ui),
                Page::Position => self.position(ui),
                Page::Options => self.options(ui),
            });

        // Un défilement demandé par un clic (« voir la mise à jour ») ne reste imposé que
        // quelques images : ensuite la molette reprend la main.
        if self.ui_job.is_none() && self.scroll_to.is_some() {
            if self.scroll_hold == 0 {
                self.scroll_to = None;
            } else {
                self.scroll_hold -= 1;
                ctx.request_repaint();
            }
        }

        self.dialogs(&ctx);
        self.toast_ui(&ctx);
        self.track_history(&ctx);
        self.autosave(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.capture.is_some() {
            win::post_host(win::WM_MIRE_SUSPEND_HOTKEYS, 0);
        }
        if self.cfg != self.saved {
            self.cfg.sanitize();
            if self.cfg.save().is_ok() {
                win::post_host(win::WM_MIRE_RELOAD, 0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[Layer]) -> String {
        v.iter().map(|l| l.name.as_str()).collect()
    }

    #[test]
    fn reorder_follows_the_displayed_list() {
        // Index 0 = calque du bas ; la liste affiche C, B, A de haut en bas.
        let base: Vec<Layer> = ["A", "B", "C"]
            .iter()
            .map(|n| Layer {
                name: n.to_string(),
                ..Default::default()
            })
            .collect();
        let mut v = base.clone();
        assert_eq!(reorder(&mut v, 2, 3), Some(0)); // C tout en bas
        assert_eq!(names(&v), "CAB");
        let mut v = base.clone();
        assert_eq!(reorder(&mut v, 0, 0), Some(2)); // A tout en haut
        assert_eq!(names(&v), "BCA");
        let mut v = base.clone();
        assert_eq!(reorder(&mut v, 0, 1), Some(1)); // A entre C et B
        assert_eq!(names(&v), "BAC");
        let mut v = base.clone();
        assert_eq!(reorder(&mut v, 1, 1), None); // déposé sur place
        assert_eq!(reorder(&mut v, 1, 2), None);
        assert_eq!(reorder(&mut v, 5, 0), None);
        assert_eq!(names(&v), "ABC");
    }

    #[test]
    fn preview_settings_are_not_undo_steps() {
        let a = Config::default();
        let mut b = a.clone();
        b.options.preview_zoom = 9.0;
        b.options.preview_bg = 2;
        assert!(same_content(&a, &b));
        b.options.game_only = true;
        assert!(!same_content(&a, &b));
    }
}
