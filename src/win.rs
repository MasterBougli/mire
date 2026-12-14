//! Petites fonctions Win32 partagées par l'overlay et les réglages.

use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::{CreateMutexW, OpenMutexW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const HOST_CLASS: &str = "MireHostWindow";
pub const OVERLAY_CLASS: &str = "MireOverlayWindow";
pub const SETTINGS_TITLE: &str = "Mire — Réglages";
/// Titre de la fenêtre de réglages quand l'interface est en anglais.
pub const SETTINGS_TITLE_EN: &str = "Mire — Settings";
/// Une mise à jour a été trouvée par la vérification en arrière-plan de l'overlay.
pub const WM_MIRE_UPDATE_FOUND: u32 = WM_APP + 13;

/// Titre de la fenêtre de réglages dans la langue de l'interface.
pub fn settings_title() -> &'static str {
    if crate::i18n::english() {
        SETTINGS_TITLE_EN
    } else {
        SETTINGS_TITLE
    }
}

/// Ce titre est-il celui de la fenêtre de réglages (dans une langue ou l'autre) ?
pub fn is_settings_title(title: &str) -> bool {
    title == SETTINGS_TITLE || title == SETTINGS_TITLE_EN
}

pub const WM_MIRE_TRAY: u32 = WM_APP + 1;
pub const WM_MIRE_RELOAD: u32 = WM_APP + 10;
pub const WM_MIRE_OPEN_SETTINGS: u32 = WM_APP + 11;
pub const WM_MIRE_SUSPEND_HOTKEYS: u32 = WM_APP + 12;

/// WM_COPYDATA : configuration complète à enregistrer puis appliquer.
pub const COPYDATA_SAVE: usize = 0x4D49_5245;
/// WM_COPYDATA : configuration à appliquer tout de suite, sans l'enregistrer (aperçu en direct).
pub const COPYDATA_PREVIEW: usize = 0x4D49_5250;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Crée un mutex nommé. Renvoie `false` si une autre instance le possède déjà.
pub fn single_instance(name: &str) -> bool {
    let w = wide(name);
    unsafe {
        let h = CreateMutexW(null(), 0, w.as_ptr());
        // Le handle est volontairement conservé jusqu'à la fin du processus.
        !(h.is_null() || GetLastError() == ERROR_ALREADY_EXISTS)
    }
}

pub fn find_host() -> HWND {
    let class = wide(HOST_CLASS);
    unsafe { FindWindowW(class.as_ptr(), null()) }
}

/// Attend (10 s au plus) que l'instance précédente (overlay et réglages) soit fermée.
pub fn wait_for_previous_instance() {
    const SYNCHRONIZE: u32 = 0x0010_0000;
    let names = [wide("Local\\MireOverlay"), wide("Local\\MireSettings")];
    let exists = |name: &Vec<u16>| unsafe {
        let mutex = OpenMutexW(SYNCHRONIZE, 0, name.as_ptr());
        if mutex.is_null() {
            false
        } else {
            CloseHandle(mutex);
            true
        }
    };
    for _ in 0..100 {
        if !host_running() && !names.iter().any(exists) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Demande à l'overlay de se fermer (il ferme aussi les réglages).
pub fn quit_overlay() -> bool {
    post_host(WM_CLOSE, 0)
}

pub fn host_running() -> bool {
    !find_host().is_null()
}

pub fn post_host(msg: u32, wparam: usize) -> bool {
    let h = find_host();
    if h.is_null() {
        return false;
    }
    unsafe { PostMessageW(h, msg, wparam, 0) != 0 }
}

/// Envoie une configuration à l'overlay (qui l'enregistre si `save`, puis l'applique).
/// Renvoie `false` si l'overlay ne tourne pas ou l'a refusée.
///
/// Passer par l'overlay garantit qu'un seul processus écrit le fichier, dans son propre
/// contexte : un programme lancé depuis une application empaquetée (comme le serveur
/// MCP lancé par l'app Claude) voit une copie privée de %APPDATA%, pas le vrai dossier.
pub fn send_config_to_host(cfg: &crate::config::Config, save: bool) -> bool {
    let h = find_host();
    if h.is_null() {
        return false;
    }
    let Ok(json) = serde_json::to_vec(cfg) else {
        return false;
    };
    let cds = COPYDATASTRUCT {
        dwData: if save {
            COPYDATA_SAVE
        } else {
            COPYDATA_PREVIEW
        },
        cbData: json.len() as u32,
        lpData: json.as_ptr() as *mut core::ffi::c_void,
    };
    let mut result: usize = 0;
    let sent = unsafe {
        SendMessageTimeoutW(
            h,
            WM_COPYDATA,
            0,
            &cds as *const COPYDATASTRUCT as LPARAM,
            SMTO_ABORTIFHUNG,
            2000,
            &mut result,
        )
    };
    sent != 0 && result == 1
}

/// Titre d'une fenêtre (lu par Windows, sans rien demander à l'application).
pub fn window_title(hwnd: HWND) -> String {
    if hwnd.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 256];
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn foreground_window() -> HWND {
    unsafe { GetForegroundWindow() }
}

/// Vrai si le titre contient l'un des morceaux donnés (sans tenir compte des majuscules).
pub fn title_matches(title: &str, patterns: &[String]) -> bool {
    let t = title.to_lowercase();
    patterns
        .iter()
        .map(|p| p.trim().to_lowercase())
        .any(|p| !p.is_empty() && t.contains(&p))
}

unsafe extern "system" fn titles_cb(hwnd: HWND, data: LPARAM) -> BOOL {
    let list = unsafe { &mut *(data as *mut Vec<String>) };
    let visible = unsafe { IsWindowVisible(hwnd) } != 0;
    let owned = !unsafe { GetWindow(hwnd, GW_OWNER) }.is_null();
    if visible && !owned {
        let t = window_title(hwnd);
        if !t.trim().is_empty() && !list.contains(&t) {
            list.push(t);
        }
    }
    1
}

/// Titres des fenêtres ouvertes, pour choisir le jeu dans les options.
pub fn open_window_titles() -> Vec<String> {
    let mut list: Vec<String> = Vec::new();
    unsafe {
        EnumWindows(Some(titles_cb), &mut list as *mut Vec<String> as LPARAM);
    }
    list.retain(|t| !is_settings_title(t) && t != "Mire" && t != "Mire Overlay");
    list.sort_by_key(|t| t.to_lowercase());
    list
}

pub fn find_settings() -> HWND {
    // La fenêtre peut être dans l'autre langue que ce processus (langue changée depuis).
    for title in [SETTINGS_TITLE, SETTINGS_TITLE_EN] {
        let title = wide(title);
        let h = unsafe { FindWindowW(null(), title.as_ptr()) };
        if !h.is_null() {
            return h;
        }
    }
    null_mut()
}

pub fn focus_window(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        SetForegroundWindow(hwnd);
    }
}

pub fn close_settings() {
    let h = find_settings();
    if !h.is_null() {
        unsafe {
            PostMessageW(h, WM_CLOSE, 0, 0);
        }
    }
}

pub fn spawn_self(arg: &str) {
    spawn_self_with(&[arg]);
}

pub fn spawn_self_with(args: &[&str]) {
    use std::process::Stdio;
    if let Ok(exe) = std::env::current_exe() {
        // Sans hériter des entrées / sorties (le serveur MCP utilise les siennes).
        let _ = std::process::Command::new(exe)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

/// Rétablit une fenêtre réduite sans lui donner le focus.
pub fn restore_without_focus(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }
}

pub fn key_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

// ---------------------------------------------------------------------------
// Écrans
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub device: String,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub primary: bool,
}

impl Monitor {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
    /// Pixel central de l'écran (coordonnées physiques).
    pub fn center(&self) -> (i32, i32) {
        (self.left + self.width() / 2, self.top + self.height() / 2)
    }
}

unsafe extern "system" fn monitor_cb(hmon: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    let list = unsafe { &mut *(data as *mut Vec<Monitor>) };
    let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if unsafe { GetMonitorInfoW(hmon, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO) } != 0 {
        let len = info
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.szDevice.len());
        let r = info.monitorInfo.rcMonitor;
        list.push(Monitor {
            device: String::from_utf16_lossy(&info.szDevice[..len]),
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        });
    }
    1
}

type BOOL = windows_sys::core::BOOL;

pub fn monitors() -> Vec<Monitor> {
    let mut list: Vec<Monitor> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(monitor_cb),
            &mut list as *mut Vec<Monitor> as LPARAM,
        );
    }
    if list.is_empty() {
        list.push(Monitor {
            device: String::new(),
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
            primary: true,
        });
    }
    list
}

/// Écran choisi dans les options, ou l'écran principal.
/// Hauteur en pixels réels de l'écran choisi (l'écran principal si `device` est vide),
/// quel que soit le réglage d'échelle de Windows.
pub fn screen_height(device: &str) -> u32 {
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
    };
    unsafe {
        let old = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let h = monitor_for(device).height();
        if !old.is_null() {
            SetThreadDpiAwarenessContext(old);
        }
        h.max(240) as u32
    }
}

pub fn monitor_for(device: &str) -> Monitor {
    let list = monitors();
    if !device.is_empty() {
        if let Some(m) = list.iter().find(|m| m.device == device) {
            return m.clone();
        }
    }
    list.iter()
        .find(|m| m.primary)
        .cloned()
        .unwrap_or_else(|| list[0].clone())
}

// ---------------------------------------------------------------------------
// Lancement avec Windows (clé Run de l'utilisateur courant)
// ---------------------------------------------------------------------------

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Mire";

fn autostart_command() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(format!("\"{}\" --autostart", exe.display()))
}

fn read_run_value() -> Option<String> {
    let key = wide(RUN_KEY);
    let name = wide(RUN_VALUE);
    unsafe {
        let mut hkey: HKEY = null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        ) != 0
        {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let mut size = (buf.len() * 2) as u32;
        let mut kind: REG_VALUE_TYPE = 0;
        let res = RegQueryValueExW(
            hkey,
            name.as_ptr(),
            null(),
            &mut kind,
            buf.as_mut_ptr() as *mut u8,
            &mut size,
        );
        RegCloseKey(hkey);
        if res != 0 {
            return None;
        }
        let len = (size as usize / 2).min(buf.len());
        let s = String::from_utf16_lossy(&buf[..len]);
        Some(s.trim_end_matches('\0').to_string())
    }
}

/// Met la clé Run en accord avec l'option (sans écrire si c'est déjà le cas).
pub fn sync_autostart(enable: bool) {
    let wanted = if enable { autostart_command() } else { None };
    if read_run_value() == wanted {
        return;
    }
    let key = wide(RUN_KEY);
    let name = wide(RUN_VALUE);
    unsafe {
        let mut hkey: HKEY = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, KEY_SET_VALUE, &mut hkey) != 0 {
            return;
        }
        match wanted {
            Some(cmd) => {
                let data = wide(&cmd);
                RegSetValueExW(
                    hkey,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr() as *const u8,
                    (data.len() * 2) as u32,
                );
            }
            None => {
                RegDeleteValueW(hkey, name.as_ptr());
            }
        }
        RegCloseKey(hkey);
    }
}
