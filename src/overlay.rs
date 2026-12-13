//! Processus principal : fenêtre overlay transparente, icône de notification et raccourcis.
//!
//! L'overlay est une simple fenêtre Windows « layered », toujours au premier plan et
//! traversée par les clics. Il ne touche à aucun autre processus : pas d'injection,
//! pas de hook graphique, pas de lecture mémoire.

use crate::config::*;
use crate::render::{self, Animator, ImageCache, Input, LayerFx};
use crate::win::*;
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Intervalle de rafraîchissement quand une animation ou la souris doit être suivie.
const TICK: Duration = Duration::from_millis(6);

const HK_TOGGLE: i32 = 1;
const HK_NEXT: i32 = 2;
const HK_PREV: i32 = 3;
const HK_OPEN: i32 = 4;

const ID_OPEN: usize = 1;
const ID_TOGGLE: usize = 2;
const ID_QUIT: usize = 3;
const ID_PROFILE: usize = 100;

enum Ev {
    Tray(u32),
    Hotkey(i32),
    Reload,
    OpenSettings,
    SuspendHotkeys(bool),
    DisplayChange,
    TaskbarCreated,
    Quit,
}

thread_local! {
    static EVENTS: RefCell<Vec<Ev>> = const { RefCell::new(Vec::new()) };
}
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

fn push(ev: Ev) {
    EVENTS.with(|e| e.borrow_mut().push(ev));
}

unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MIRE_TRAY => push(Ev::Tray((lp as u32) & 0xFFFF)),
        WM_HOTKEY => push(Ev::Hotkey(wp as i32)),
        WM_MIRE_RELOAD => push(Ev::Reload),
        WM_MIRE_OPEN_SETTINGS => push(Ev::OpenSettings),
        WM_MIRE_SUSPEND_HOTKEYS => push(Ev::SuspendHotkeys(wp != 0)),
        WM_DISPLAYCHANGE => push(Ev::DisplayChange),
        WM_CLOSE => push(Ev::Quit),
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => push(Ev::TaskbarCreated),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    0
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
    last_tick: Instant,
    last_topmost: Instant,
    tray_icon: HICON,
    dib: Option<Dib>,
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
                tip.push_str(" (masqué)");
            }
            let w: Vec<u16> = tip.encode_utf16().take(nid.szTip.len() - 1).collect();
            nid.szTip[..w.len()].copy_from_slice(&w);
            Shell_NotifyIconW(action, &nid);
        }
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
            let p = self.cfg.profile();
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

    /// Faut-il suivre la souris / animer à haute fréquence ?
    fn needs_fast_tick(&self) -> bool {
        let o = &self.cfg.options;
        (o.visible && render::has_animation(&self.cfg.profile().layers))
            || o.ads_mode != AdsMode::Off
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32();
        self.last_tick = now;

        let fast = self.needs_fast_tick();
        let input = if fast {
            Input {
                left: key_down(VK_LBUTTON),
                right: key_down(VK_RBUTTON),
            }
        } else {
            Input::default()
        };

        let ads_hidden = match self.cfg.options.ads_mode {
            AdsMode::Off => false,
            AdsMode::Hold => input.right,
            AdsMode::Toggle => {
                if input.right && !self.prev_right {
                    self.ads_toggled = !self.ads_toggled;
                }
                self.ads_toggled
            }
        };
        self.prev_right = input.right;

        let show = self.cfg.options.visible && !ads_hidden;
        if show {
            let layers = &self.cfg.profiles[self.cfg.active].layers;
            let fx = self.animator.update(layers, input, dt);
            if self.dirty || fx != self.last_fx {
                let pm = render::render(layers, Some(&fx), &mut self.images);
                self.present(&pm);
                self.last_fx = fx;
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
        self.cfg = new;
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
        }
    }

    fn cycle_profile(&mut self, delta: i32) {
        let n = self.cfg.profiles.len() as i32;
        let i = (self.cfg.active as i32 + delta).rem_euclid(n) as usize;
        self.select_profile(i);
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
            add(menu, MF_STRING, ID_OPEN, "Ouvrir les réglages");
            let checked = if self.cfg.options.visible {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            };
            add(menu, MF_STRING | checked, ID_TOGGLE, "Afficher le réticule");
            for (i, p) in self.cfg.profiles.iter().enumerate() {
                let checked = if i == self.cfg.active {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
                add(sub, MF_STRING | checked, ID_PROFILE + i, &p.name);
            }
            add(menu, MF_POPUP, sub as usize, "Profil");
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            add(menu, MF_STRING, ID_QUIT, "Quitter Mire");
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
                _ => {}
            },
            Ev::Hotkey(HK_TOGGLE) => self.toggle_visible(),
            Ev::Hotkey(HK_NEXT) => self.cycle_profile(1),
            Ev::Hotkey(HK_PREV) => self.cycle_profile(-1),
            Ev::Hotkey(HK_OPEN) => open_settings(),
            Ev::Hotkey(_) => {}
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

    let cfg = Config::load();
    if !Config::path().exists() {
        let _ = cfg.save();
    }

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
            last_tick: Instant::now(),
            last_topmost: Instant::now(),
            tray_icon,
            dib: None,
        };
        app.register_hotkeys();
        app.tray(NIM_ADD);
        app.tick();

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
            for ev in events {
                if !app.handle(ev) {
                    break 'main;
                }
            }
            app.tick();

            if app.needs_fast_tick() && !timer.is_null() {
                let due: i64 = -(TICK.as_nanos() as i64 / 100);
                SetWaitableTimer(timer, &due, 0, None, null(), 0);
                MsgWaitForMultipleObjects(1, &timer, 0, INFINITE, QS_ALLINPUT);
            } else {
                MsgWaitForMultipleObjects(0, null(), 0, 1000, QS_ALLINPUT);
            }
        }

        app.tray(NIM_DELETE);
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
