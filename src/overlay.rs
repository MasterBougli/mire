//! Processus principal : fenêtre overlay transparente, icône de notification et raccourcis.
//!
//! L'overlay est une simple fenêtre Windows « layered », toujours au premier plan et
//! traversée par les clics. Il ne touche à aucun autre processus : pas d'injection,
//! pas de hook graphique, pas de lecture mémoire.
//!
//! Les clics de souris arrivent par Raw Input (l'API standard de Windows, sans hook) :
//! l'overlay dort tant que rien ne bouge et ne se réveille que pour un clic ou une
//! animation en cours. Si des touches d'arme ou des animations au clavier sont réglées,
//! le clavier passe aussi par Raw Input, mais seules ces touches-là sont prises en
//! compte (les touches d'arme seulement quand le jeu est au premier plan).

use crate::config::*;
use crate::i18n::{self, t, tf};
use crate::render::{self, Animator, ImageCache, Input, LayerFx};
use crate::update;
use crate::win::*;
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
    RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Intervalle de rafraîchissement pendant une animation.
const TICK: Duration = Duration::from_millis(6);
/// Réveil de fond au repos : réaffirmer le premier plan.
const IDLE: Duration = Duration::from_millis(1000);
/// Réveil de fond au repos en mode « jeu seulement » : suivre la fenêtre active.
const IDLE_GAME_ONLY: Duration = Duration::from_millis(150);
/// Nom du profil à l'écran : affiché, puis effacé en fondu.
const OSD_HOLD: Duration = Duration::from_millis(1100);
const OSD_FADE: Duration = Duration::from_millis(400);
/// Recherche de mise à jour : peu après le lancement, puis à cet intervalle.
const UPDATE_FIRST: Duration = Duration::from_secs(30);
const UPDATE_EVERY: Duration = Duration::from_secs(6 * 3600);
/// Après un échec (pas de réseau au démarrage, par exemple).
const UPDATE_RETRY: Duration = Duration::from_secs(15 * 60);
/// Clic sur la bulle de notification (NIN_BALLOONUSERCLICK).
const NIN_BALLOON_CLICK: u32 = WM_USER + 5;

const BUTTON_FLAGS: u16 = (RI_MOUSE_LEFT_BUTTON_DOWN
    | RI_MOUSE_LEFT_BUTTON_UP
    | RI_MOUSE_RIGHT_BUTTON_DOWN
    | RI_MOUSE_RIGHT_BUTTON_UP) as u16;

/// Drapeau Raw Input d'une touche relâchée.
const RI_KEY_BREAK: u16 = 1;

const HK_TOGGLE: i32 = 1;
const HK_NEXT: i32 = 2;
const HK_PREV: i32 = 3;
const HK_OPEN: i32 = 4;

const ID_OPEN: usize = 1;
const ID_TOGGLE: usize = 2;
const ID_QUIT: usize = 3;
const ID_UPDATE: usize = 4;
const ID_PROFILE: usize = 100;

enum Ev {
    Tray(u32),
    Hotkey(i32),
    /// Boutons de la souris (drapeaux Raw Input).
    Buttons(u16),
    /// Touche surveillée enfoncée (`true`) ou relâchée (code de touche virtuelle).
    Key(u32, bool),
    /// Configuration reçue par WM_COPYDATA (déjà enregistrée si demandé).
    Apply(Box<Config>),
    Reload,
    OpenSettings,
    SuspendHotkeys(bool),
    DisplayChange,
    TaskbarCreated,
    /// La vérification en arrière-plan a trouvé une version plus récente.
    UpdateFound,
    Quit,
}

/// Version plus récente trouvée sur GitHub par la vérification en arrière-plan.
static UPDATE_FOUND: Mutex<Option<String>> = Mutex::new(None);
/// Suit l'option « Vérifier automatiquement les mises à jour ».
static UPDATE_CHECKS: AtomicBool = AtomicBool::new(false);

/// Demande de temps en temps à GitHub s'il existe une version plus récente, tant que
/// Mire tourne. Seul accès au réseau de l'overlay : une simple lecture de la page des
/// versions, rien n'est envoyé. L'installation reste un choix fait dans les réglages.
fn watch_updates(host: HWND) {
    let host = host as usize;
    std::thread::spawn(move || {
        let mut next = Instant::now() + UPDATE_FIRST;
        loop {
            std::thread::sleep(Duration::from_secs(20));
            if Instant::now() < next || !UPDATE_CHECKS.load(Ordering::Relaxed) {
                continue;
            }
            next = Instant::now()
                + match update::newer_release() {
                    Ok(Some(rel)) => {
                        if let Ok(mut found) = UPDATE_FOUND.lock() {
                            *found = Some(rel.version);
                        }
                        unsafe {
                            PostMessageW(host as HWND, WM_MIRE_UPDATE_FOUND, 0, 0);
                        }
                        UPDATE_EVERY
                    }
                    Ok(None) => UPDATE_EVERY,
                    Err(_) => UPDATE_RETRY,
                };
        }
    });
}

thread_local! {
    static EVENTS: RefCell<Vec<Ev>> = const { RefCell::new(Vec::new()) };
}
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
/// Touches surveillées (un bit par code de touche virtuelle) : les autres touches sont
/// ignorées dès leur arrivée.
static WATCHED_KEYS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

fn key_watched(vk: u32) -> bool {
    vk < 256 && WATCHED_KEYS[(vk / 64) as usize].load(Ordering::Relaxed) & (1 << (vk % 64)) != 0
}

fn push(ev: Ev) {
    EVENTS.with(|e| e.borrow_mut().push(ev));
}

unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MIRE_TRAY => push(Ev::Tray((lp as u32) & 0xFFFF)),
        WM_HOTKEY => push(Ev::Hotkey(wp as i32)),
        WM_INPUT => {
            match unsafe { raw_event(lp) } {
                Some(Raw::Mouse(flags)) if flags & BUTTON_FLAGS != 0 => push(Ev::Buttons(flags)),
                Some(Raw::Key(vk, down)) if key_watched(vk) => push(Ev::Key(vk, down)),
                _ => {}
            }
            return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
        }
        WM_COPYDATA => return unsafe { receive_config(lp) } as LRESULT,
        WM_MIRE_RELOAD => push(Ev::Reload),
        WM_MIRE_OPEN_SETTINGS => push(Ev::OpenSettings),
        WM_MIRE_SUSPEND_HOTKEYS => push(Ev::SuspendHotkeys(wp != 0)),
        WM_MIRE_UPDATE_FOUND => push(Ev::UpdateFound),
        WM_DISPLAYCHANGE => push(Ev::DisplayChange),
        WM_CLOSE => push(Ev::Quit),
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => push(Ev::TaskbarCreated),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    0
}

enum Raw {
    /// Drapeaux de boutons de la souris.
    Mouse(u16),
    /// Touche enfoncée (`true`) ou relâchée (code de touche virtuelle).
    Key(u32, bool),
}

/// Contenu utile d'un message WM_INPUT.
unsafe fn raw_event(lp: LPARAM) -> Option<Raw> {
    let mut ri: RAWINPUT = unsafe { std::mem::zeroed() };
    let mut size = std::mem::size_of::<RAWINPUT>() as u32;
    let n = unsafe {
        GetRawInputData(
            lp as HRAWINPUT,
            RID_INPUT,
            &mut ri as *mut RAWINPUT as *mut c_void,
            &mut size,
            std::mem::size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if n == u32::MAX {
        return None;
    }
    match ri.header.dwType {
        RIM_TYPEMOUSE => Some(Raw::Mouse(unsafe {
            ri.data.mouse.Anonymous.Anonymous.usButtonFlags
        })),
        RIM_TYPEKEYBOARD => {
            let kb = unsafe { ri.data.keyboard };
            Some(Raw::Key(kb.VKey as u32, kb.Flags & RI_KEY_BREAK == 0))
        }
        _ => None,
    }
}

/// Surveille les touches données (liste vide : plus de clavier du tout).
fn watch_keys(host: HWND, keys: &[u32]) {
    for w in &WATCHED_KEYS {
        w.store(0, Ordering::Relaxed);
    }
    for &vk in keys.iter().filter(|&&vk| vk < 256) {
        WATCHED_KEYS[(vk / 64) as usize].fetch_or(1 << (vk % 64), Ordering::Relaxed);
    }
    let rid = RAWINPUTDEVICE {
        usUsagePage: 0x01, // générique
        usUsage: 0x06,     // clavier
        dwFlags: if keys.is_empty() {
            RIDEV_REMOVE
        } else {
            RIDEV_INPUTSINK
        },
        hwndTarget: if keys.is_empty() { null_mut() } else { host },
    };
    unsafe {
        RegisterRawInputDevices(&rid, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32);
    }
}

/// Configuration envoyée par les réglages ou le serveur MCP. L'enregistrement se fait
/// ici, avant de répondre, pour que l'expéditeur relise ensuite un fichier à jour.
unsafe fn receive_config(lp: LPARAM) -> bool {
    let cds = unsafe { &*(lp as *const COPYDATASTRUCT) };
    let save = cds.dwData == COPYDATA_SAVE;
    if !save && cds.dwData != COPYDATA_PREVIEW {
        return false;
    }
    if cds.lpData.is_null() || cds.cbData == 0 {
        return false;
    }
    let bytes = unsafe { std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize) };
    let Ok(mut cfg) = serde_json::from_slice::<Config>(bytes) else {
        return false;
    };
    cfg.sanitize();
    if save {
        // Un outil (le serveur MCP) remplace la configuration : l'ancienne est gardée.
        crate::backup::before_external_change();
        if cfg.save().is_err() {
            return false;
        }
    }
    push(Ev::Apply(Box::new(cfg)));
    true
}

unsafe extern "system" fn overlay_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Bitmap 32 bits partagée avec UpdateLayeredWindow.
struct Dib {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    w: u32,
    h: u32,
}

impl Dib {
    fn new(w: u32, h: u32) -> Option<Dib> {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w as i32;
            bmi.bmiHeader.biHeight = -(h as i32);
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;
            let mut bits: *mut c_void = null_mut();
            let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp);
            Some(Dib {
                dc,
                bmp,
                old,
                bits: bits as *mut u8,
                w,
                h,
            })
        }
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

/// Crée une icône Windows à partir de l'icône dessinée en code.
fn make_icon(size: u32) -> HICON {
    let pm = crate::icon::draw_icon(size);
    unsafe {
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = size as i32;
        bmi.bmiHeader.biHeight = -(size as i32);
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let screen = GetDC(null_mut());
        let mut bits: *mut c_void = null_mut();
        let color = CreateDIBSection(screen, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        ReleaseDC(null_mut(), screen);
        if color.is_null() || bits.is_null() {
            return null_mut();
        }
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (size * size * 4) as usize);
        for (d, px) in dst.chunks_exact_mut(4).zip(pm.pixels()) {
            let c = px.demultiply();
            d.copy_from_slice(&[c.blue(), c.green(), c.red(), c.alpha()]);
        }
        let mask = CreateBitmap(size as i32, size as i32, 1, 1, null());
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(mask);
        DeleteObject(color);
        icon
    }
}

struct Overlay {
    host: HWND,
    wnd: HWND,
    cfg: Config,
    animator: Animator,
    images: ImageCache,
    last_fx: Vec<LayerFx>,
    monitor: Monitor,
    shown: bool,
    dirty: bool,
    ads_toggled: bool,
    prev_right: bool,
    hotkeys_suspended: bool,
    /// Raw Input actif : les clics arrivent par messages, plus besoin d'interroger la souris.
    raw_input: bool,
    /// État des boutons d'après Raw Input.
    buttons: Input,
    /// Appuis du clic droit depuis la dernière image (bascule de visée).
    right_presses: u32,
    /// GetAsyncKeyState a vu le bouton enfoncé depuis l'appui (filet de sécurité).
    async_seen: [bool; 2],
    /// La dernière attente était une mise en veille : rien n'a bougé entre-temps.
    was_idle: bool,
    /// Le jeu (ou les réglages de Mire) est au premier plan.
    game_focus: bool,
    last_fg_check: Instant,
    /// Titre de la fenêtre au premier plan au dernier contrôle.
    last_title: String,
    /// Profil dessiné : le profil actif, ou celui de la visée pendant le clic droit.
    shown_profile: usize,
    /// Touches actuellement surveillées (armes et animations).
    watched: Vec<u32>,
    /// GetAsyncKeyState a vu ces touches enfoncées depuis l'appui (filet de sécurité).
    keys_async_seen: [u64; 4],
    /// Nom du profil à afficher et instant du changement.
    osd: Option<(String, Instant)>,
    /// Étiquette dessinée pour ce nom (calculée une fois).
    osd_label: Option<Pixmap>,
    /// Opacité de l'étiquette dans la dernière image présentée.
    osd_drawn: Option<f32>,
    last_tick: Instant,
    last_topmost: Instant,
    tray_icon: HICON,
    dib: Option<Dib>,
    /// Version plus récente disponible (info-bulle et menu de l'icône).
    update: Option<String>,
    /// Version à annoncer par une bulle, et dernier essai : jamais pendant une partie.
    pending_balloon: Option<(String, Instant)>,
}

impl Overlay {
    fn register_hotkeys(&self) {
        unsafe {
            for id in [HK_TOGGLE, HK_NEXT, HK_PREV, HK_OPEN] {
                UnregisterHotKey(self.host, id);
            }
            if self.hotkeys_suspended {
                return;
            }
            let hk = &self.cfg.options.hotkeys;
            for (id, key) in [
                (HK_TOGGLE, hk.toggle),
                (HK_NEXT, hk.next_profile),
                (HK_PREV, hk.prev_profile),
                (HK_OPEN, hk.open_settings),
            ] {
                let Some(key) = key else { continue };
                let mut mods = MOD_NOREPEAT;
                if key.ctrl {
                    mods |= MOD_CONTROL;
                }
                if key.alt {
                    mods |= MOD_ALT;
                }
                if key.shift {
                    mods |= MOD_SHIFT;
                }
                if key.win {
                    mods |= MOD_WIN;
                }
                RegisterHotKey(self.host, id, mods, key.vk);
            }
        }
    }

    fn tray(&self, action: NOTIFY_ICON_MESSAGE) {
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.host;
            nid.uID = 1;
            nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
            nid.uCallbackMessage = WM_MIRE_TRAY;
            nid.hIcon = self.tray_icon;
            let mut tip = format!("Mire — {}", self.cfg.profile().name);
            if !self.cfg.options.visible {
                tip.push_str(t(" (masqué)"));
            }
            if let Some(v) = &self.update {
                tip.push_str(&tf(" · mise à jour {} disponible", &[v]));
            }
            let w: Vec<u16> = tip.encode_utf16().take(nid.szTip.len() - 1).collect();
            nid.szTip[..w.len()].copy_from_slice(&w);
            Shell_NotifyIconW(action, &nid);
        }
    }

    /// Bulle de notification près de l'horloge.
    fn balloon(&self, title: &str, text: &str) {
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.host;
            nid.uID = 1;
            nid.uFlags = NIF_INFO;
            nid.dwInfoFlags = NIIF_USER;
            nid.hBalloonIcon = self.tray_icon;
            let w: Vec<u16> = title
                .encode_utf16()
                .take(nid.szInfoTitle.len() - 1)
                .collect();
            nid.szInfoTitle[..w.len()].copy_from_slice(&w);
            let w: Vec<u16> = text.encode_utf16().take(nid.szInfo.len() - 1).collect();
            nid.szInfo[..w.len()].copy_from_slice(&w);
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    /// Une version plus récente vient d'être trouvée : info-bulle et menu tout de suite,
    /// bulle une seule fois par version.
    fn on_update_found(&mut self) {
        let Some(version) = UPDATE_FOUND.lock().ok().and_then(|v| v.clone()) else {
            return;
        };
        if !self.cfg.options.check_updates {
            return;
        }
        if self.cfg.options.update_seen != version {
            let now = Instant::now();
            let asap = now.checked_sub(Duration::from_secs(10)).unwrap_or(now);
            self.pending_balloon = Some((version.clone(), asap));
        }
        self.update = Some(version);
        self.tray(NIM_MODIFY);
    }

    /// Annonce la mise à jour dès que le jeu n'est plus au premier plan (jamais en
    /// pleine partie). Seul le titre de la fenêtre active est lu.
    fn announce_update(&mut self, now: Instant) {
        let Some((version, last)) = self.pending_balloon.clone() else {
            return;
        };
        if now.duration_since(last) < Duration::from_secs(2) {
            return;
        }
        if self.cfg.is_game_window(&window_title(foreground_window())) {
            self.pending_balloon = Some((version, now));
            return;
        }
        self.pending_balloon = None;
        self.balloon(
            &tf("Mire {} est disponible", &[&version]),
            t("Clique ici pour voir les nouveautés et l'installer."),
        );
        // Retenu dans le fichier (sans écraser le reste) : une seule annonce par version.
        let mut disk = Config::load();
        disk.options.update_seen = version.clone();
        let _ = disk.save();
        self.cfg.options.update_seen = version;
    }

    fn present(&mut self, pm: &Pixmap) {
        let (w, h) = (pm.width(), pm.height());
        if self.dib.as_ref().is_none_or(|d| d.w != w || d.h != h) {
            self.dib = None;
            self.dib = Dib::new(w, h);
        }
        let Some(dib) = &self.dib else { return };
        unsafe {
            let dst = std::slice::from_raw_parts_mut(dib.bits, (w * h * 4) as usize);
            // tiny-skia : RGBA prémultiplié → GDI : BGRA prémultiplié.
            for (d, s) in dst.chunks_exact_mut(4).zip(pm.data().chunks_exact(4)) {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = s[3];
            }
            let (cx, cy) = self.monitor.center();
            let p = self
                .cfg
                .profiles
                .get(self.shown_profile)
                .unwrap_or(self.cfg.profile());
            let pos = POINT {
                x: cx + p.offset_x - (w / 2) as i32,
                y: cy + p.offset_y - (h / 2) as i32,
            };
            let size = SIZE {
                cx: w as i32,
                cy: h as i32,
            };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(
                self.wnd,
                null_mut(),
                &pos,
                &size,
                dib.dc,
                &src,
                0,
                &blend,
                ULW_ALPHA,
            );
        }
    }

    fn bring_to_top(&mut self) {
        unsafe {
            SetWindowPos(
                self.wnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
        self.last_topmost = Instant::now();
    }

    fn shown_layers(&self) -> &[Layer] {
        &self
            .cfg
            .profiles
            .get(self.shown_profile)
            .unwrap_or(self.cfg.profile())
            .layers
    }

    /// Sans Raw Input : faut-il interroger la souris / animer à haute fréquence ?
    fn needs_fast_tick(&self) -> bool {
        let o = &self.cfg.options;
        (o.visible && render::has_animation(self.shown_layers())) || o.ads_mode != AdsMode::Off
    }

    /// Des profils s'activent selon le jeu au premier plan.
    fn auto_profiles(&self) -> bool {
        self.cfg.profiles.iter().any(|p| !p.games.is_empty())
    }

    /// Quand se réveiller ensuite : à la prochaine image, ou plus tard si tout est au repos.
    fn next_wait(&self) -> Option<Duration> {
        let animating = if self.raw_input {
            self.shown && self.animator.busy(self.shown_layers())
        } else {
            self.needs_fast_tick()
        };
        if animating {
            None
        } else {
            let idle = if self.cfg.options.game_only || self.auto_profiles() {
                IDLE_GAME_ONLY
            } else {
                IDLE
            };
            Some(self.osd_wait().map_or(idle, |o| o.min(idle)))
        }
    }

    /// Prochaine étape du nom de profil affiché : fin de l'affichage fixe, puis chaque
    /// image du fondu.
    fn osd_wait(&self) -> Option<Duration> {
        let (_, t0) = self.osd.as_ref()?;
        let e = t0.elapsed();
        Some(if e < OSD_HOLD {
            OSD_HOLD - e
        } else {
            Duration::from_millis(16)
        })
    }

    /// Opacité actuelle du nom de profil (`None` une fois effacé), arrondie pour ne
    /// redessiner qu'à chaque palier visible.
    fn osd_alpha(&mut self, now: Instant) -> Option<f32> {
        let (_, t0) = self.osd.as_ref()?;
        let e = now.saturating_duration_since(*t0);
        if e >= OSD_HOLD + OSD_FADE {
            self.osd = None;
            self.osd_label = None;
            return None;
        }
        let a = if e < OSD_HOLD {
            1.0
        } else {
            1.0 - (e - OSD_HOLD).as_secs_f32() / OSD_FADE.as_secs_f32()
        };
        Some((a * 24.0).round() / 24.0)
    }

    /// Affiche brièvement le nom du profil qui vient d'être activé.
    fn announce_profile(&mut self) {
        if self.cfg.options.show_profile_name {
            self.osd = Some((self.cfg.profile().name.clone(), Instant::now()));
            self.osd_label = None;
            self.dirty = true;
        }
    }

    /// Ajoute le nom du profil sous le réticule.
    fn with_osd(&mut self, cross: Pixmap, alpha: f32) -> Pixmap {
        let scale = (self.monitor.height() as f32 / 1080.0).clamp(1.0, 2.5);
        if self.osd_label.is_none() {
            let Some((name, _)) = &self.osd else {
                return cross;
            };
            self.osd_label = crate::text::label(name, (15.0 * scale).round());
        }
        let Some(label) = &self.osd_label else {
            return cross;
        };
        let below = cross.height() / 2 + (8.0 * scale) as u32;
        crate::text::with_label(&cross, label, alpha, below).unwrap_or(cross)
    }

    /// Touches à surveiller : touches d'arme (si la fonction est active) et touches qui
    /// déclenchent une animation dans un profil. Aucune : le clavier n'est pas écouté.
    fn update_key_watch(&mut self) {
        let o = &self.cfg.options;
        let mut keys: Vec<u32> = if o.weapon_keys_on {
            o.weapon_keys
                .iter()
                .filter(|k| k.vk != 0 && !k.profile.is_empty())
                .map(|k| k.vk)
                .collect()
        } else {
            Vec::new()
        };
        for p in &self.cfg.profiles {
            keys.extend(render::trigger_keys(&p.layers).filter(|&vk| vk != 0));
        }
        keys.sort_unstable();
        keys.dedup();
        if keys != self.watched {
            watch_keys(self.host, &keys);
            // Les touches qui ne sont plus surveillées ne comptent plus comme enfoncées.
            for vk in 0..256 {
                if !keys.contains(&vk) {
                    self.buttons.set_key(vk, false);
                }
            }
            self.watched = keys;
        }
    }

    fn on_key(&mut self, vk: u32, down: bool) {
        let was = self.buttons.key(vk);
        self.buttons.set_key(vk, down);
        if vk < 256 {
            self.keys_async_seen[(vk / 64) as usize] &= !(1 << (vk % 64));
        }
        // La répétition automatique d'une touche tenue n'est pas un nouvel appui.
        if down && !was {
            self.on_weapon_key(vk);
        }
    }

    /// Touche d'arme : active le profil associé, seulement si le jeu est au premier plan.
    fn on_weapon_key(&mut self, vk: u32) {
        let o = &self.cfg.options;
        if !o.weapon_keys_on {
            return;
        }
        let Some(k) = o.weapon_keys.iter().find(|k| k.vk == vk) else {
            return;
        };
        let Some(i) = self.cfg.profile_index(&k.profile) else {
            return;
        };
        if !self.cfg.is_game_window(&window_title(foreground_window())) {
            return;
        }
        self.select_profile(i);
    }

    fn on_buttons(&mut self, flags: u16) {
        let f = flags as u32;
        if f & RI_MOUSE_LEFT_BUTTON_DOWN != 0 {
            self.buttons.left = true;
            self.async_seen[0] = false;
        }
        if f & RI_MOUSE_LEFT_BUTTON_UP != 0 {
            self.buttons.left = false;
        }
        if f & RI_MOUSE_RIGHT_BUTTON_DOWN != 0 {
            self.buttons.right = true;
            self.async_seen[1] = false;
            self.right_presses += 1;
        }
        if f & RI_MOUSE_RIGHT_BUTTON_UP != 0 {
            self.buttons.right = false;
        }
    }

    fn read_input(&mut self) -> Input {
        if !self.raw_input {
            return if self.needs_fast_tick() {
                let mut input = Input {
                    left: key_down(VK_LBUTTON),
                    right: key_down(VK_RBUTTON),
                    ..Default::default()
                };
                for &vk in &self.watched {
                    input.set_key(vk, key_down(vk as u16));
                }
                input
            } else {
                Input::default()
            };
        }
        // Filet de sécurité si Windows a perdu un relâchement (bureau sécurisé, UAC…).
        // On ne s'y fie que si GetAsyncKeyState a bien vu le bouton enfoncé : il ne
        // voit rien quand une fenêtre lancée en administrateur est au premier plan.
        for (i, vk) in [VK_LBUTTON, VK_RBUTTON].into_iter().enumerate() {
            let held = if i == 0 {
                &mut self.buttons.left
            } else {
                &mut self.buttons.right
            };
            if *held {
                if key_down(vk) {
                    self.async_seen[i] = true;
                } else if self.async_seen[i] {
                    *held = false;
                    self.async_seen[i] = false;
                }
            }
        }
        // Même filet de sécurité pour les touches des animations.
        for &vk in &self.watched {
            if vk >= 256 || !self.buttons.key(vk) {
                continue;
            }
            let (word, bit) = ((vk / 64) as usize, 1u64 << (vk % 64));
            if key_down(vk as u16) {
                self.keys_async_seen[word] |= bit;
            } else if self.keys_async_seen[word] & bit != 0 {
                self.buttons.set_key(vk, false);
                self.keys_async_seen[word] &= !bit;
            }
        }
        self.buttons
    }

    /// Suit la fenêtre au premier plan : active le profil associé à un jeu quand on y
    /// passe, et indique si le réticule doit s'afficher en mode « jeu seulement ».
    /// Seul le titre de la fenêtre active est lu, rien dans le jeu lui-même.
    fn follow_foreground(&mut self, now: Instant) -> bool {
        if !self.cfg.options.game_only && !self.auto_profiles() {
            return true;
        }
        if now.duration_since(self.last_fg_check) >= Duration::from_millis(100) {
            self.last_fg_check = now;
            let title = window_title(foreground_window());
            if title != self.last_title {
                // Seulement au changement de fenêtre : un choix manuel fait ensuite reste.
                if let Some(i) = self.cfg.profile_for_window(&title) {
                    self.select_profile(i);
                }
                self.last_title = title;
            }
            self.game_focus =
                is_settings_title(&self.last_title) || self.cfg.is_game_window(&self.last_title);
        }
        !self.cfg.options.game_only || self.game_focus
    }

    fn tick(&mut self) {
        let now = Instant::now();
        // Après une mise en veille, rien n'a évolué : pas de saut dans les animations.
        let dt = if self.was_idle {
            0.0
        } else {
            (now - self.last_tick).as_secs_f32()
        };
        self.last_tick = now;

        let in_game = self.follow_foreground(now);
        self.announce_update(now);
        let input = self.read_input();
        let presses = if self.raw_input {
            std::mem::take(&mut self.right_presses)
        } else {
            (input.right && !self.prev_right) as u32
        };
        let ads_hidden = match self.cfg.options.ads_mode {
            AdsMode::Off => false,
            AdsMode::Hold => input.right,
            AdsMode::Toggle => {
                if presses % 2 == 1 {
                    self.ads_toggled = !self.ads_toggled;
                }
                self.ads_toggled
            }
            AdsMode::Swap => false,
        };
        self.prev_right = input.right;

        // Visée avec un autre profil : on dessine ce profil tant que le clic droit est tenu.
        let swap = match self.cfg.options.ads_mode {
            AdsMode::Swap if input.right => self.cfg.profile_index(&self.cfg.options.ads_profile),
            _ => None,
        };
        let shown = swap.unwrap_or(self.cfg.active);
        if shown != self.shown_profile {
            self.shown_profile = shown;
            self.animator.reset();
            self.dirty = true;
        }

        let show = self.cfg.options.visible && !ads_hidden && in_game;
        let osd = self.osd_alpha(now);
        if show {
            let layers = &self.cfg.profiles[self.shown_profile].layers;
            let fx = self.animator.update(layers, input, dt);
            if self.dirty || fx != self.last_fx || osd != self.osd_drawn {
                let mut pm = render::render(layers, Some(&fx), &mut self.images);
                if let Some(a) = osd.filter(|&a| a > 0.0) {
                    pm = self.with_osd(pm, a);
                }
                self.present(&pm);
                self.last_fx = fx;
                self.osd_drawn = osd;
                self.dirty = false;
            }
            if !self.shown {
                unsafe {
                    ShowWindow(self.wnd, SW_SHOWNOACTIVATE);
                }
                self.shown = true;
                self.bring_to_top();
            }
        } else if self.shown {
            unsafe {
                ShowWindow(self.wnd, SW_HIDE);
            }
            self.shown = false;
        }

        // Certains jeux en plein écran fenêtré repassent au-dessus : on réaffirme le premier plan.
        if self.shown && now - self.last_topmost > Duration::from_secs(1) {
            self.bring_to_top();
        }
    }

    fn apply(&mut self, mut new: Config) {
        new.sanitize();
        if new == self.cfg {
            return;
        }
        let hotkeys_changed = new.options.hotkeys != self.cfg.options.hotkeys;
        let profile_changed = new.active != self.cfg.active
            || new.profile().layers.len() != self.cfg.profile().layers.len();
        let autostart_changed =
            new.options.start_with_windows != self.cfg.options.start_with_windows;
        let monitor_changed = new.options.monitor != self.cfg.options.monitor;
        i18n::set(new.options.language);
        UPDATE_CHECKS.store(new.options.check_updates, Ordering::Relaxed);
        if !new.options.check_updates {
            self.update = None;
            self.pending_balloon = None;
        }
        let games = |c: &Config| -> Vec<Vec<String>> {
            c.profiles.iter().map(|p| p.games.clone()).collect()
        };
        let game_changed = new.options.game_only != self.cfg.options.game_only
            || new.options.game_titles != self.cfg.options.game_titles
            || games(&new) != games(&self.cfg);
        self.cfg = new;
        // Recalculé à la prochaine image (profil supprimé, visée changée…).
        self.shown_profile = usize::MAX;
        if game_changed {
            self.last_fg_check = Instant::now() - Duration::from_secs(1);
        }
        self.update_key_watch();
        if hotkeys_changed {
            self.register_hotkeys();
        }
        if profile_changed {
            self.animator.reset();
        }
        if autostart_changed {
            sync_autostart(self.cfg.options.start_with_windows);
        }
        if monitor_changed {
            self.monitor = monitor_for(&self.cfg.options.monitor);
        }
        if self.cfg.options.ads_mode != AdsMode::Toggle {
            self.ads_toggled = false;
        }
        self.dirty = true;
        self.tray(NIM_MODIFY);
    }

    /// Enregistre un changement fait depuis l'overlay (raccourci, menu).
    fn commit(&mut self) {
        // Lecture-modification-écriture : on ne touche qu'au profil actif et à la
        // visibilité, sans écraser ce que les réglages ou le MCP viennent d'écrire.
        let mut disk = Config::load();
        if self.cfg.active < disk.profiles.len() {
            disk.active = self.cfg.active;
        }
        disk.options.visible = self.cfg.options.visible;
        let _ = disk.save();
        self.apply(disk);
        self.dirty = true;
        self.tray(NIM_MODIFY);
    }

    fn toggle_visible(&mut self) {
        self.cfg.options.visible = !self.cfg.options.visible;
        self.ads_toggled = false;
        self.commit();
    }

    fn select_profile(&mut self, i: usize) {
        if i < self.cfg.profiles.len() && i != self.cfg.active {
            self.cfg.active = i;
            self.animator.reset();
            self.commit();
            self.announce_profile();
        }
    }

    /// Profil suivant ou précédent, dans l'ordre affiché (dossier par dossier).
    fn cycle_profile(&mut self, delta: i32) {
        let order = self.cfg.display_order();
        let n = order.len() as i32;
        if n == 0 {
            return;
        }
        let at = order
            .iter()
            .position(|&i| i == self.cfg.active)
            .unwrap_or(0) as i32;
        self.select_profile(order[(at + delta).rem_euclid(n) as usize]);
    }

    /// Affiche le menu de l'icône de notification. Renvoie `false` pour quitter.
    fn show_menu(&mut self) -> bool {
        let cmd = unsafe {
            let menu = CreatePopupMenu();
            let sub = CreatePopupMenu();
            let add = |m: HMENU, flags: MENU_ITEM_FLAGS, id: usize, text: &str| {
                let w = wide(text);
                AppendMenuW(m, flags, id, w.as_ptr());
            };
            if let Some(v) = &self.update {
                let label = tf("Mise à jour {} disponible…", &[v]);
                add(menu, MF_STRING, ID_UPDATE, &label);
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
            add(menu, MF_STRING, ID_OPEN, t("Ouvrir les réglages"));
            let checked = if self.cfg.options.visible {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            };
            add(
                menu,
                MF_STRING | checked,
                ID_TOGGLE,
                t("Afficher le réticule"),
            );
            // Même ordre que la page Profils ; le dossier est rappelé devant le nom.
            for i in self.cfg.display_order() {
                let p = &self.cfg.profiles[i];
                let checked = if i == self.cfg.active {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
                let folder = p.folder.trim();
                let label = if folder.is_empty() {
                    p.name.clone()
                } else {
                    format!("{folder} › {}", p.name)
                };
                // « & » soulignerait la lettre suivante dans un menu Windows.
                let label = label.replace('&', "&&");
                add(sub, MF_STRING | checked, ID_PROFILE + i, &label);
            }
            add(menu, MF_POPUP, sub as usize, t("Profil"));
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            add(menu, MF_STRING, ID_QUIT, t("Quitter Mire"));
            SetMenuDefaultItem(menu, ID_OPEN as u32, 0);

            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            SetForegroundWindow(self.host);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.host,
                null(),
            );
            PostMessageW(self.host, WM_NULL, 0, 0);
            DestroyMenu(menu);
            cmd as usize
        };
        match cmd {
            ID_OPEN => open_settings(),
            ID_UPDATE => open_update_page(),
            ID_TOGGLE => self.toggle_visible(),
            ID_QUIT => return false,
            i if i >= ID_PROFILE => self.select_profile(i - ID_PROFILE),
            _ => {}
        }
        true
    }

    /// Traite un événement. Renvoie `false` pour quitter.
    fn handle(&mut self, ev: Ev) -> bool {
        match ev {
            Ev::Tray(m) => match m {
                WM_LBUTTONUP => open_settings(),
                WM_RBUTTONUP | WM_CONTEXTMENU => return self.show_menu(),
                NIN_BALLOON_CLICK => open_update_page(),
                _ => {}
            },
            Ev::Hotkey(HK_TOGGLE) => self.toggle_visible(),
            Ev::Hotkey(HK_NEXT) => self.cycle_profile(1),
            Ev::Hotkey(HK_PREV) => self.cycle_profile(-1),
            Ev::Hotkey(HK_OPEN) => open_settings(),
            Ev::Hotkey(_) => {}
            Ev::Buttons(flags) => self.on_buttons(flags),
            Ev::Key(vk, down) => self.on_key(vk, down),
            Ev::Apply(cfg) => self.apply(*cfg),
            Ev::Reload => self.apply(Config::load()),
            Ev::OpenSettings => open_settings(),
            Ev::SuspendHotkeys(s) => {
                self.hotkeys_suspended = s;
                self.register_hotkeys();
            }
            Ev::DisplayChange => {
                self.monitor = monitor_for(&self.cfg.options.monitor);
                self.dirty = true;
            }
            Ev::TaskbarCreated => self.tray(NIM_ADD),
            Ev::UpdateFound => self.on_update_found(),
            Ev::Quit => return false,
        }
        true
    }
}

fn open_settings() {
    let h = find_settings();
    if h.is_null() {
        spawn_self("--settings");
    } else {
        focus_window(h);
    }
}

/// Ouvre les réglages sur la carte « Mises à jour » (nouveautés et bouton d'installation).
fn open_update_page() {
    let h = find_settings();
    if h.is_null() {
        spawn_self_with(&["--settings", "--show-update"]);
    } else {
        // Déjà ouverts : leur barre du haut signale aussi la mise à jour.
        focus_window(h);
    }
}

fn register_class(name: &str, proc_: WNDPROC, hinst: HINSTANCE, icon: HICON) -> Vec<u16> {
    let class = wide(name);
    unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: proc_,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: icon,
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
            hIconSm: icon,
        };
        RegisterClassExW(&wc);
    }
    class
}

pub fn run(open_settings_window: bool) {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    if !single_instance("Local\\MireOverlay") {
        // Déjà lancé : on ouvre simplement les réglages de l'instance existante.
        if open_settings_window {
            post_host(WM_MIRE_OPEN_SETTINGS, 0);
        }
        return;
    }

    // Reste d'une mise à jour : l'ancien exécutable, renommé pendant le remplacement.
    crate::update::cleanup_old();

    let cfg = Config::load();
    if !Config::path().exists() {
        let _ = cfg.save();
    }
    i18n::set(cfg.options.language);
    UPDATE_CHECKS.store(cfg.options.check_updates, Ordering::Relaxed);

    unsafe {
        let hinst = GetModuleHandleW(null());
        let small = GetSystemMetrics(SM_CXSMICON).max(16) as u32;
        let tray_icon = make_icon(small);
        let host_class = register_class(HOST_CLASS, Some(host_proc), hinst, tray_icon);
        let overlay_class = register_class(OVERLAY_CLASS, Some(overlay_proc), hinst, null_mut());
        TASKBAR_CREATED.store(
            RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            Ordering::Relaxed,
        );

        let title = wide("Mire");
        let host = CreateWindowExW(
            0,
            host_class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        let overlay_title = wide("Mire Overlay");
        let wnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            overlay_class.as_ptr(),
            overlay_title.as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if host.is_null() || wnd.is_null() {
            return;
        }

        // Clics de souris par Raw Input, même quand une autre fenêtre (le jeu) est active.
        let rid = RAWINPUTDEVICE {
            usUsagePage: 0x01, // pointage générique
            usUsage: 0x02,     // souris
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: host,
        };
        let raw_input =
            RegisterRawInputDevices(&rid, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32) != 0;

        sync_autostart(cfg.options.start_with_windows);
        let start_minimized = cfg.options.start_minimized;
        let monitor = monitor_for(&cfg.options.monitor);
        let mut app = Overlay {
            host,
            wnd,
            cfg,
            animator: Animator::default(),
            images: ImageCache::default(),
            last_fx: Vec::new(),
            monitor,
            shown: false,
            dirty: true,
            ads_toggled: false,
            prev_right: false,
            hotkeys_suspended: false,
            raw_input,
            buttons: Input::default(),
            right_presses: 0,
            async_seen: [false; 2],
            was_idle: false,
            game_focus: true,
            last_fg_check: Instant::now() - Duration::from_secs(1),
            last_title: String::new(),
            shown_profile: usize::MAX,
            watched: Vec::new(),
            keys_async_seen: [0; 4],
            osd: None,
            osd_label: None,
            osd_drawn: None,
            last_tick: Instant::now(),
            last_topmost: Instant::now(),
            tray_icon,
            dib: None,
            update: None,
            pending_balloon: None,
        };
        app.register_hotkeys();
        app.update_key_watch();
        app.tray(NIM_ADD);
        app.tick();
        watch_updates(host);

        if open_settings_window && !start_minimized {
            spawn_self("--settings");
        }

        // Minuteur haute résolution pour un suivi fluide de la souris et des animations.
        let mut timer = CreateWaitableTimerExW(
            null(),
            null(),
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS,
        );
        if timer.is_null() {
            timer = CreateWaitableTimerExW(null(), null(), 0, TIMER_ALL_ACCESS);
        }

        // Prochain réveil : image suivante (minuteur) ou fin de la mise en veille.
        enum Wait {
            Frame,
            Until(Instant, bool),
        }
        let mut wait = Wait::Until(Instant::now(), false);
        let mut timer_fired = false;
        let mut msg: MSG = std::mem::zeroed();
        'main: loop {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    break 'main;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let events = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));
            let had_events = !events.is_empty();
            for ev in events {
                if !app.handle(ev) {
                    break 'main;
                }
            }

            // Un mouvement de souris réveille le fil sans rien changer : on ne recalcule
            // que pour un événement utile ou à l'échéance prévue.
            let now = Instant::now();
            let due = match wait {
                Wait::Frame => timer_fired,
                Wait::Until(t, _) => now >= t,
            };
            if had_events || due {
                app.was_idle = matches!(wait, Wait::Until(_, true));
                app.tick();
                wait = match app.next_wait() {
                    None if !timer.is_null() => {
                        let rel: i64 = -(TICK.as_nanos() as i64 / 100);
                        SetWaitableTimer(timer, &rel, 0, None, null(), 0);
                        Wait::Frame
                    }
                    None => Wait::Until(now + TICK, false),
                    Some(d) => Wait::Until(now + d, true),
                };
            }

            timer_fired = false;
            match wait {
                Wait::Frame => {
                    let r = MsgWaitForMultipleObjects(1, &timer, 0, INFINITE, QS_ALLINPUT);
                    timer_fired = r == WAIT_OBJECT_0;
                }
                Wait::Until(t, _) => {
                    let left = t.saturating_duration_since(Instant::now());
                    let ms = (left.as_micros().div_ceil(1000) as u32).max(1);
                    MsgWaitForMultipleObjects(0, null(), 0, ms, QS_ALLINPUT);
                }
            }
        }

        app.tray(NIM_DELETE);
        if app.raw_input {
            let rid = RAWINPUTDEVICE {
                usUsagePage: 0x01,
                usUsage: 0x02,
                dwFlags: RIDEV_REMOVE,
                hwndTarget: null_mut(),
            };
            RegisterRawInputDevices(&rid, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32);
        }
        if !app.watched.is_empty() {
            watch_keys(host, &[]);
        }
        for id in [HK_TOGGLE, HK_NEXT, HK_PREV, HK_OPEN] {
            UnregisterHotKey(host, id);
        }
        close_settings();
        if !timer.is_null() {
            CloseHandle(timer);
        }
        drop(app);
        DestroyWindow(wnd);
        DestroyWindow(host);
        DestroyIcon(tray_icon);
    }
}
