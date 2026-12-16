use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver},
};

use quiet_shelf::{
    model::{App, Language, Mode, Rect, Settings, position},
    palette::Palette,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::*, Registry::*, SystemInformation::*, Threading::*},
        UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    w,
};

use crate::{
    locale::{Text, tr},
    paint::{self, Brush, Font},
    screens::{self, Screen},
    shell::{self, Icon, wide},
};

const HOST: *const u16 = w!("QuietShelf.Host");
const PANEL: *const u16 = w!("QuietShelf.Panel");
const MENU: *const u16 = w!("QuietShelf.Menu");
const MANAGER: *const u16 = w!("QuietShelf.Manager");
const ABOUT: *const u16 = w!("QuietShelf.About");
const RAIL: *const u16 = w!("QuietShelf.ScrollRail");
const TRAY: u32 = WM_APP + 1;
const SHOW: u32 = WM_APP + 2;
const ABOUT_SHOW: u32 = WM_APP + 3;
const CATALOG: u32 = WM_APP + 4;
const RAIL_UPDATE: u32 = WM_APP + 5;
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const HOVER: usize = 1;
const LEAVE: usize = 2;
const RETRY: usize = 3;
const ICONS: usize = 4;

thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }

pub struct State {
    pub settings: Settings,
    pub settings_invalid: bool,
    pub palette: Palette,
    pub host: HWND,
    pub instance: HINSTANCE,
    pub panel: Option<Screen>,
    pub menu: Option<Screen>,
    pub manager: Option<Screen>,
    pub about: Option<Screen>,
    pub menu_page: u16,
    pub menu_anchor: Rect,
    pub catalog: Option<Vec<App>>,
    pub catalog_job: Option<Receiver<Vec<App>>>,
    pub filtered: Vec<usize>,
    pub icons: Vec<Option<Icon>>,
    icon_cursor: usize,
    icon: HICON,
    taskbar_message: u32,
    tray_tries: u8,
    hover_armed: bool,
    hover_resume: u64,
    outside_since: Option<u64>,
    activated: bool,
    pub surface: Brush,
    pub raised: Brush,
}

impl State {
    fn new(instance: HINSTANCE, icon: HICON, taskbar_message: u32) -> Self {
        let (settings, settings_invalid) = shell::read_settings();
        let palette = current_palette(&settings);
        Self {
            settings,
            settings_invalid,
            palette,
            host: null_mut(),
            instance,
            panel: None,
            menu: None,
            manager: None,
            about: None,
            menu_page: 0,
            menu_anchor: Rect::default(),
            catalog: None,
            catalog_job: None,
            filtered: Vec::new(),
            icons: Vec::new(),
            icon_cursor: 0,
            icon,
            taskbar_message,
            tray_tries: 0,
            hover_armed: false,
            hover_resume: 0,
            outside_since: None,
            activated: false,
            surface: Brush::new(palette.surface),
            raised: Brush::new(palette.raised),
        }
    }

    pub fn t(&self, key: Text) -> &'static str {
        tr(self.settings.language, key)
    }
    pub fn rtl(&self) -> bool {
        self.settings.language == Language::Arabic
    }

    pub fn screen(&self, hwnd: HWND) -> Option<&Screen> {
        [&self.panel, &self.menu, &self.manager, &self.about]
            .into_iter()
            .flatten()
            .find(|screen| screen.hwnd == hwnd)
    }

    pub fn warn(&self, owner: HWND, key: Text) {
        message(owner, self.t(key));
    }

    pub fn store(&mut self, next: Settings, owner: HWND) -> bool {
        if !shell::save_settings(&next) {
            self.warn(owner, Text::SaveFailed);
            return false;
        }
        let pins_changed = next.pins != self.settings.pins;
        self.settings = next;
        self.settings_invalid = false;
        self.set_palette();
        if pins_changed {
            self.icons.clear();
            self.icon_cursor = 0;
            if let Some(panel) = &mut self.panel {
                panel.layout_key.0 = 0;
            }
        }
        true
    }

    fn set_palette(&mut self) {
        let palette = current_palette(&self.settings);
        if palette != self.palette {
            self.palette = palette;
            self.surface = Brush::new(palette.surface);
            self.raised = Brush::new(palette.raised);
            for screen in [&self.panel, &self.menu, &self.manager, &self.about]
                .into_iter()
                .flatten()
            {
                redraw(screen.hwnd);
            }
        }
    }

    pub fn window(&self, kind: Kind, title: &str, position: Rect) -> Option<Screen> {
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_CONTROLPARENT,
                kind.class(),
                wide(title).as_ptr(),
                WS_POPUP | WS_CLIPCHILDREN,
                position.x,
                position.y,
                position.w,
                position.h,
                self.host,
                null_mut(),
                self.instance,
                null(),
            )
        };
        if hwnd.is_null() {
            return None;
        }
        Some(Screen::new(hwnd, kind))
    }

    pub fn hide_panel(&mut self) {
        unsafe {
            KillTimer(self.host, LEAVE);
            KillTimer(self.host, ICONS);
            if let Some(panel) = &self.panel {
                ShowWindow(panel.hwnd, SW_HIDE);
            }
            self.hover_resume = GetTickCount64() + 420;
        }
        self.outside_since = None;
    }

    pub fn open_panel(&mut self, active: bool) {
        if self.manager.is_some() || self.about.is_some() {
            return;
        }
        self.close_menu();
        let anchor = self.tray_bounds().unwrap_or_else(pointer_anchor);
        let (monitor, desk, dpi) = monitor(anchor);
        let logical = |n: i32| (n * 96 / dpi as i32 - 12).max(64);
        let grid = quiet_shelf::model::Grid::fit(
            self.settings.pins.len(),
            logical(desk.w),
            logical(desk.h),
        );
        let area = position(
            monitor,
            desk,
            anchor,
            paint::scale(grid.width, dpi),
            paint::scale(grid.height, dpi),
            paint::scale(5, dpi),
        );
        let Some(mut view) = self
            .panel
            .take()
            .or_else(|| self.window(Kind::Panel, "Quiet Shelf", area))
        else {
            return;
        };
        let geometry = (
            grid.width,
            grid.height,
            self.rtl(),
            self.settings.pins.len(),
        );
        if view.dpi != dpi || view.layout_key != geometry {
            view.set_dpi(dpi);
            view.grid_columns = grid.columns;
            view.layout_key = geometry;
            screens::layout_panel(self, &view, &grid);
        }
        self.activated = active;
        self.outside_since = None;
        set_popup(&view, area, true, active);
        let hwnd = view.hwnd;
        self.panel = Some(view);
        unsafe {
            if active {
                SetFocus(GetDlgItem(hwnd, 120));
            } else {
                SetTimer(self.host, LEAVE, 95, None);
            }
            if self.icon_cursor < self.settings.pins.len() {
                SetTimer(self.host, ICONS, 20, None);
            }
        }
        redraw(hwnd);
    }

    fn load_icons(&mut self) {
        unsafe {
            KillTimer(self.host, ICONS);
        }
        let Some(panel) = &self.panel else {
            return;
        };
        if unsafe { IsWindowVisible(panel.hwnd) } == 0 {
            return;
        }
        for _ in 0..3 {
            let Some(pin) = self.settings.pins.get(self.icon_cursor) else {
                break;
            };
            self.icons
                .push(shell::icon(pin, paint::scale(32, panel.dpi)));
            unsafe {
                InvalidateRect(
                    GetDlgItem(panel.hwnd, 120 + self.icon_cursor as i32),
                    null(),
                    0,
                );
            }
            self.icon_cursor += 1;
        }
        if self.icon_cursor < self.settings.pins.len() {
            unsafe {
                SetTimer(self.host, ICONS, 20, None);
            }
        }
    }

    pub fn close_menu(&mut self) {
        if let Some(menu) = self.menu.take() {
            unsafe {
                DestroyWindow(menu.hwnd);
            }
        }
    }

    fn close_dialog(&mut self, hwnd: HWND) {
        if self
            .manager
            .as_ref()
            .is_some_and(|screen| screen.hwnd == hwnd)
        {
            self.manager.take();
            self.filtered.clear();
        }
        if self
            .about
            .as_ref()
            .is_some_and(|screen| screen.hwnd == hwnd)
        {
            self.about.take();
        }
        unsafe {
            DestroyWindow(hwnd);
        }
    }

    fn open_tray_menu(&mut self, point: Rect) {
        self.hide_panel();
        if point.x == -1 && point.y == -1 {
            self.menu_anchor = self.tray_bounds().unwrap_or_else(pointer_anchor);
        } else {
            self.menu_anchor = self
                .tray_bounds()
                .filter(|icon| icon.inset(-28).contains(point.x, point.y))
                .unwrap_or(point);
        }
        screens::open_menu(self, 0);
    }

    pub fn start_catalog(&mut self) {
        if self.catalog_job.is_some() {
            return;
        }
        let hwnd = self.host as usize;
        let (sender, receiver) = mpsc::channel();
        if std::thread::Builder::new()
            .name("Quiet Shelf apps".into())
            .spawn(move || {
                if sender.send(shell::catalog()).is_ok() {
                    unsafe {
                        PostMessageW(hwnd as HWND, CATALOG, 0, 0);
                    }
                }
            })
            .is_ok()
        {
            self.catalog_job = Some(receiver);
        }
    }

    fn finish_catalog(&mut self) {
        if let Some(job) = self.catalog_job.take() {
            self.catalog = job.try_recv().ok();
        }
        screens::refresh_catalog(self);
    }

    fn tray_values(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.host,
            uID: 1,
            ..unsafe { std::mem::zeroed() }
        }
    }

    fn register_tray(&mut self) {
        let mut icon = self.tray_values();
        icon.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        icon.uCallbackMessage = TRAY;
        icon.hIcon = self.icon;
        let name = wide("Quiet Shelf");
        let mut tip = [0; 128];
        tip[..name.len()].copy_from_slice(&name);
        icon.szTip = tip;
        unsafe {
            if Shell_NotifyIconW(NIM_ADD, &icon) != 0 {
                icon.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                Shell_NotifyIconW(NIM_SETVERSION, &icon);
                KillTimer(self.host, RETRY);
            } else {
                self.tray_tries += 1;
                if self.tray_tries < 15 {
                    SetTimer(self.host, RETRY, 1000, None);
                } else {
                    KillTimer(self.host, RETRY);
                }
            }
        }
    }

    fn tray_bounds(&self) -> Option<Rect> {
        let identity = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: self.host,
            uID: 1,
            ..unsafe { std::mem::zeroed() }
        };
        let mut native = RECT::default();
        if unsafe { Shell_NotifyIconGetRect(&identity, &mut native) } < 0 {
            return None;
        }
        let area = paint::rect(native);
        (area.w > 0 && area.h > 0).then_some(area)
    }

    fn pointer_on_tray(&self) -> bool {
        let point = pointer_anchor();
        self.tray_bounds()
            .is_some_and(|box_| box_.contains(point.x, point.y))
    }

    fn tray_event(&mut self, coordinates: WPARAM, event: u32) {
        match event {
            WM_MOUSEMOVE | NIN_POPUPOPEN => {
                if !self.hover_armed
                    && self.settings.hover_ms != 0
                    && self.manager.is_none()
                    && self.about.is_none()
                    && self.menu.is_none()
                    && !self
                        .panel
                        .as_ref()
                        .is_some_and(|panel| unsafe { IsWindowVisible(panel.hwnd) } != 0)
                    && unsafe { GetTickCount64() } >= self.hover_resume
                {
                    self.hover_armed =
                        unsafe { SetTimer(self.host, HOVER, self.settings.hover_ms, None) } != 0;
                }
            }
            NIN_POPUPCLOSE => self.clear_hover(),
            NIN_SELECT | NIN_KEYSELECT | WM_LBUTTONUP => {
                self.clear_hover();
                self.open_panel(true);
            }
            WM_CONTEXTMENU | WM_RBUTTONUP => {
                self.clear_hover();
                let point = Rect::new(
                    coordinates as i16 as i32,
                    (coordinates >> 16) as i16 as i32,
                    1,
                    1,
                );
                self.open_tray_menu(point);
            }
            _ => {}
        }
    }

    fn clear_hover(&mut self) {
        unsafe {
            KillTimer(self.host, HOVER);
        }
        self.hover_armed = false;
    }

    fn timer(&mut self, id: usize) {
        match id {
            HOVER => {
                self.clear_hover();
                if self.menu.is_none() && self.pointer_on_tray() {
                    self.open_panel(false);
                }
            }
            LEAVE if !self.activated => {
                let Some(panel) = &self.panel else {
                    return;
                };
                let point = pointer_anchor();
                let bounds = paint::bounds(panel.hwnd).inset(-paint::scale(9, panel.dpi));
                if bounds.contains(point.x, point.y) || self.pointer_on_tray() {
                    self.outside_since = None;
                } else {
                    let now = unsafe { GetTickCount64() };
                    if now - *self.outside_since.get_or_insert(now) >= 300 {
                        self.hide_panel();
                    }
                }
            }
            ICONS => self.load_icons(),
            RETRY => self.register_tray(),
            _ => {}
        }
    }

    fn shutdown(&mut self) {
        self.close_menu();
        self.hide_panel();
        for window in [self.panel.take(), self.manager.take(), self.about.take()]
            .into_iter()
            .flatten()
        {
            unsafe {
                DestroyWindow(window.hwnd);
            }
        }
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.tray_values());
            PostQuitMessage(0);
        }
    }

    fn dismiss(&mut self, hwnd: HWND) {
        match self.screen(hwnd).map(|view| view.kind) {
            Some(Kind::Panel) => self.hide_panel(),
            Some(Kind::Menu) => self.close_menu(),
            Some(Kind::Manager | Kind::About) => self.close_dialog(hwnd),
            None => {}
        }
    }

    fn command(&mut self, window: HWND, id: u16, event: u16) {
        match self.screen(window).map(|view| view.kind) {
            Some(Kind::Panel) if (120..152).contains(&id) && event == 0 => {
                if let Some(app) = self.settings.pins.get((id - 120) as usize).cloned() {
                    self.hide_panel();
                    if !shell::launch(&app) {
                        self.warn(self.host, Text::LaunchFailed);
                    }
                }
            }
            Some(Kind::Menu) if event == 0 => screens::menu_command(self, id),
            Some(Kind::About) if event == 0 => match id {
                404 => self.close_dialog(window),
                405 if !shell::open_web(window) => self.warn(window, Text::GithubFailed),
                _ => {}
            },
            Some(Kind::Manager) => screens::manager_command(self, id, event),
            _ => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Panel,
    Menu,
    Manager,
    About,
}

impl Kind {
    fn class(self) -> *const u16 {
        match self {
            Self::Panel => PANEL,
            Self::Menu => MENU,
            Self::Manager => MANAGER,
            Self::About => ABOUT,
        }
    }
}

fn current_palette(settings: &Settings) -> Palette {
    let dark = match settings.mode {
        Mode::Dark => true,
        Mode::Light => false,
        Mode::System => {
            let mut value = 0u32;
            let mut size = 4;
            unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                    w!("AppsUseLightTheme"),
                    RRF_RT_REG_DWORD,
                    null_mut(),
                    (&mut value as *mut u32).cast(),
                    &mut size,
                ) == 0
                    && value == 0
            }
        }
    };
    Palette::new(settings.family, dark)
}

fn message(owner: HWND, text: &str) {
    unsafe {
        MessageBoxW(
            owner,
            wide(text).as_ptr(),
            w!("Quiet Shelf"),
            MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
        );
    }
}

pub fn redraw(hwnd: HWND) {
    unsafe {
        RedrawWindow(hwnd, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN);
    }
}

pub fn pointer_anchor() -> Rect {
    let mut point = POINT::default();
    unsafe {
        GetCursorPos(&mut point);
    }
    Rect::new(point.x, point.y, 1, 1)
}

pub fn monitor(anchor: Rect) -> (Rect, Rect, u32) {
    unsafe {
        let monitor = MonitorFromRect(&paint::win_rect(anchor), MONITOR_DEFAULTTONEAREST);
        let mut details = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..std::mem::zeroed()
        };
        GetMonitorInfoW(monitor, &mut details);
        let mut dpi = 96;
        let mut y = 96;
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut y);
        (
            paint::rect(details.rcMonitor),
            paint::rect(details.rcWork),
            dpi.max(96),
        )
    }
}

pub fn set_popup(view: &Screen, rect: Rect, topmost: bool, active: bool) {
    unsafe {
        SetWindowPos(
            view.hwnd,
            if topmost { HWND_TOPMOST } else { HWND_TOP },
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );
        paint::shape(view.hwnd, rect, view.dpi);
        ShowWindow(view.hwnd, if active { SW_SHOW } else { SW_SHOWNOACTIVATE });
        if active {
            SetForegroundWindow(view.hwnd);
        }
    }
}

fn register(instance: HINSTANCE, icon: HICON, class: *const u16, procedure: WNDPROC) -> bool {
    let kind = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: procedure,
        hInstance: instance,
        lpszClassName: class,
        hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
        hIcon: icon,
        hIconSm: icon,
        ..unsafe { std::mem::zeroed() }
    };
    unsafe { RegisterClassExW(&kind) != 0 }
}

unsafe extern "system" fn host_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handled = STATE.with(|slot| {
        let mut slot = slot.try_borrow_mut().ok()?;
        let state = slot.as_mut()?;
        match message {
            TRAY => state.tray_event(wparam, lparam as u16 as u32),
            WM_TIMER => state.timer(wparam),
            SHOW => state.open_panel(true),
            ABOUT_SHOW => screens::open_about(state),
            CATALOG => state.finish_catalog(),
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => state.set_palette(),
            WM_CLOSE => {
                state.shutdown();
                unsafe {
                    DestroyWindow(hwnd);
                }
            }
            WM_DESTROY => unsafe {
                PostQuitMessage(0);
            },
            msg if msg == state.taskbar_message && msg != 0 => {
                state.tray_tries = 0;
                state.register_tray();
            }
            _ => return None,
        }
        Some(0)
    });
    handled.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, message, wparam, lparam) })
}

unsafe extern "system" fn screen_proc(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = STATE.with(|slot| {
        let mut slot = slot.try_borrow_mut().ok()?;
        let app = slot.as_mut()?;
        let kind = app.screen(hwnd)?.kind;
        match message {
            WM_ERASEBKGND => return Some(1),
            WM_MOUSEACTIVATE if kind == Kind::Panel && !app.activated => {
                return Some(MA_NOACTIVATE as isize);
            }
            WM_ACTIVATE
                if wp as u16 == WA_INACTIVE as u16
                    && (kind == Kind::Menu || kind == Kind::Panel && app.activated) =>
            unsafe {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            },
            WM_CLOSE => app.dismiss(hwnd),
            WM_COMMAND => app.command(hwnd, wp as u16, (wp >> 16) as u16),
            WM_PAINT => unsafe {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                screens::paint_surface(app, hwnd, dc);
                EndPaint(hwnd, &ps);
            },
            WM_PRINTCLIENT => screens::paint_surface(app, hwnd, wp as HDC),
            WM_DRAWITEM => {
                let data = unsafe { (lp as *const DRAWITEMSTRUCT).as_ref()? };
                screens::paint_item(app, hwnd, data);
                return Some(1);
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC => unsafe {
                SetTextColor(wp as HDC, paint::color(app.palette.ink));
                let is_edit_or_list = message != WM_CTLCOLORSTATIC;
                SetBkColor(
                    wp as HDC,
                    paint::color(if is_edit_or_list {
                        app.palette.raised
                    } else {
                        app.palette.surface
                    }),
                );
                return Some(if is_edit_or_list {
                    app.raised.0
                } else {
                    app.surface.0
                } as isize);
            },
            WM_DPICHANGED => {
                let wanted = unsafe { (lp as *const RECT).as_ref()? };
                screens::resize_dpi(app, hwnd, kind, wp as u16 as u32, paint::rect(*wanted));
            }
            RAIL_UPDATE => screens::invalidate_rails(hwnd),
            _ => return None,
        }
        Some(0)
    });
    handled.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, message, wp, lp) })
}

unsafe extern "system" fn rail_proc(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    screens::scroll_rail(hwnd, message, wp, lp)
        .unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, message, wp, lp) })
}

fn supported_windows() -> bool {
    let mut expected = OSVERSIONINFOEXW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOEXW>() as u32,
        dwMajorVersion: 10,
        dwMinorVersion: 0,
        dwBuildNumber: 22000,
        wProductType: 1,
        ..unsafe { std::mem::zeroed() }
    };
    unsafe {
        let mut mask = VerSetConditionMask(0, VER_MAJORVERSION, 3);
        mask = VerSetConditionMask(mask, VER_MINORVERSION, 3);
        mask = VerSetConditionMask(mask, VER_BUILDNUMBER, 3);
        mask = VerSetConditionMask(mask, VER_PRODUCT_TYPE, 1);
        VerifyVersionInfoW(
            &mut expected,
            VER_MAJORVERSION | VER_MINORVERSION | VER_BUILDNUMBER | VER_PRODUCT_TYPE,
            mask,
        ) != 0
    }
}

pub fn run() -> u8 {
    if !supported_windows() {
        message(null_mut(), "Quiet Shelf requires Windows 11.");
        return 1;
    }
    unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
    let mut arguments = std::env::args_os().skip(1);
    let requested = arguments.next().filter(|_| arguments.next().is_none());
    let option = requested
        .as_ref()
        .and_then(|argument| argument.to_str())
        .unwrap_or_default();
    unsafe {
        let lock = CreateMutexW(null(), 0, w!("Local\\QuietShelf.Demo"));
        if lock.is_null() {
            return 1;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let previous = FindWindowW(HOST, null());
            if !previous.is_null() && option != "--startup" {
                let mut process = 0;
                GetWindowThreadProcessId(previous, &mut process);
                AllowSetForegroundWindow(process);
                PostMessageW(
                    previous,
                    if option == "--about" {
                        ABOUT_SHOW
                    } else {
                        SHOW
                    },
                    0,
                    0,
                );
            }
            CloseHandle(lock);
            return 0;
        }
        let Some(_com) = shell::Com::new() else {
            CloseHandle(lock);
            return 1;
        };
        let controls = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_WIN95_CLASSES,
        };
        InitCommonControlsEx(&controls);
        let instance = GetModuleHandleW(null());
        let mut icon = LoadIconW(instance, 101usize as *const u16);
        if icon.is_null() {
            icon = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        if !register(instance, icon, HOST, Some(host_proc))
            || !register(instance, icon, RAIL, Some(rail_proc))
            || [PANEL, MENU, MANAGER, ABOUT]
                .into_iter()
                .any(|class| !register(instance, icon, class, Some(screen_proc)))
        {
            CloseHandle(lock);
            return 1;
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            HOST,
            w!("Quiet Shelf tray"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            CloseHandle(lock);
            return 1;
        }
        STATE.with(|slot| {
            let mut state =
                State::new(instance, icon, RegisterWindowMessageW(w!("TaskbarCreated")));
            state.host = hwnd;
            state.register_tray();
            if option == "--about" {
                screens::open_about(&mut state);
            } else if option == "--show" {
                state.open_panel(true);
            }
            *slot.borrow_mut() = Some(state);
        });
        let mut event = MSG::default();
        while GetMessageW(&mut event, null_mut(), 0, 0) > 0 {
            if !screens::key_event(&event) {
                TranslateMessage(&event);
                DispatchMessageW(&event);
            }
        }
        STATE.with(|slot| {
            slot.borrow_mut().take();
        });
        CloseHandle(lock);
    }
    0
}

pub fn focused_screen() -> Option<(HWND, Kind, bool, i32)> {
    STATE.with(|slot| {
        let slot = slot.try_borrow().ok()?;
        let state = slot.as_ref()?;
        let focused = unsafe { GetFocus() };
        if focused.is_null() {
            return None;
        }
        let hwnd = unsafe { GetAncestor(focused, GA_ROOT) };
        let view = state.screen(hwnd)?;
        Some((view.hwnd, view.kind, state.rtl(), view.grid_columns))
    })
}

pub fn rail_palette() -> Option<Palette> {
    STATE.with(|slot| {
        slot.try_borrow()
            .ok()
            .and_then(|state| state.as_ref().map(|app| app.palette))
    })
}

pub fn search_style(parent: HWND) -> Option<(HFONT, Palette, &'static str, bool)> {
    STATE.with(|slot| {
        let slot = slot.try_borrow().ok()?;
        let app = slot.as_ref()?;
        let view = app.screen(parent)?;
        Some((
            view.fonts.normal.0,
            app.palette,
            app.t(Text::Search),
            app.rtl(),
        ))
    })
}

pub fn update_rails(parent: HWND) {
    unsafe {
        PostMessageW(parent, RAIL_UPDATE, 0, 0);
    }
}

pub struct Fonts {
    pub normal: Font,
    pub small: Font,
    pub heading: Font,
    pub label: Font,
}

impl Fonts {
    pub fn new(dpi: u32) -> Self {
        Self {
            normal: Font::new(dpi, 13, 400),
            small: Font::new(dpi, 11, 400),
            heading: Font::new(dpi, 22, 600),
            label: Font::new(dpi, 13, 600),
        }
    }
}
