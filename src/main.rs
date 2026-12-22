//! Quiet Shelf: an app launcher beside the clock, in one small native process.
//! `--show` opens the shelf at once. `--preview` opens a test shelf with standard Windows apps
//! that opens nothing and leaves the tray, the startup entry and the saved pins alone.
#![cfg_attr(not(test), windows_subsystem = "windows")]
mod access;
mod gfx;
mod glass;
mod model;
mod shell;
mod strings;
mod system;
mod ui;

use std::cell::RefCell;
use ui::{App, Fx, Page};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, SetProcessWorkingSetSize, TerminateProcess};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const WM_TRAY: u32 = WM_APP + 1;
pub const WM_REPLY: u32 = WM_APP + 2;
const WM_SHOW: u32 = WM_APP + 3;
const KEY_SELECT: u32 = NIN_SELECT | 1;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static TASKBAR: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}
fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> { APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f)) }

fn main() {
    if let Err(x) = start() { say(&x.message()); }
}
fn say(text: &str) {
    let t = shell::wide(text);
    unsafe { MessageBoxW(None, PCWSTR(t.as_ptr()), w!("Quiet Shelf"), MB_OK | MB_ICONERROR); }
}

fn start() -> windows::core::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let preview = args.iter().any(|a| a == "--preview");
    let class = if preview { w!("QuietShelfPreview") } else { w!("QuietShelf") };
    unsafe {
        if !preview && FindWindowW(w!("QuietShelf.Host"), None).is_ok() {
            say("An older Quiet Shelf is running. Exit it from its icon by the clock, then open this one again.");
            return Ok(());
        }
        let _one = CreateMutexW(None, false, if preview { w!(r"Local\QuietShelf.Preview") } else { w!(r"Local\QuietShelf.Tray") })?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(h) = FindWindowW(class, None) {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                let _ = PostMessageW(Some(h), WM_SHOW, WPARAM(0), LPARAM(0));
            }
            return Ok(());
        }
        let _com = shell::Com::new();
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class, hIcon: LoadIconW(Some(inst), PCWSTR(1 as _)).unwrap_or_default(), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, class, w!("Quiet Shelf"), WS_POPUP | WS_THICKFRAME, 0, 0, 10, 10, None, None, Some(inst), None)?;
        let app = App::new(hwnd, preview)?;
        APP.with(|a| *a.borrow_mut() = Some(app));
        TASKBAR.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        if !preview { tray(hwnd, NIM_ADD); }
        if preview { open(hwnd, false); } else if args.iter().any(|a| a == "--show") { open(hwnd, true); } else { trim(); }

        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        if !preview { let _ = tray(hwnd, NIM_DELETE).recv_timeout(std::time::Duration::from_secs(1)); }
        // The normal way out unloads whatever the shell loaded for its icons, which can hang for many
        // seconds. Every change is already on disk, so the process ends at once.
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    Ok(())
}
/// Hands unused memory back to Windows.
fn trim() { unsafe { let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX); } }

/// Windows waits for the taskbar in this call, so it runs on its own thread: a busy Explorer must not freeze the shelf.
fn tray(hwnd: HWND, what: NOTIFY_ICON_MESSAGE) -> std::sync::mpsc::Receiver<()> {
    static ORDER: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let (hwnd, (tx, rx)) = (hwnd.0 as isize, std::sync::mpsc::channel());
    std::thread::spawn(move || unsafe {
        let _turn = ORDER.lock();
        let hwnd = HWND(hwnd as *mut _);
        let inst = GetModuleHandleW(None).unwrap_or_default();
        let mut n = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: WM_TRAY, ..Default::default() };
        let s = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(hwnd).max(96));
        n.hIcon = LoadImageW(Some(inst.into()), PCWSTR(1 as _), IMAGE_ICON, s, s, LR_SHARED).map(|h| HICON(h.0)).unwrap_or_default();
        let put = |to: &mut [u16], s: &str| { let k = to.len() - 1; for (a, b) in to.iter_mut().zip(s.encode_utf16().take(k).chain([0])) { *a = b; } };
        put(&mut n.szTip, "Quiet Shelf");
        // At sign-in the taskbar may start later than this program, so adding is tried for a while.
        for _ in 0..if what == NIM_ADD { 30 } else { 1 } {
            if Shell_NotifyIconW(what, &n).as_bool() {
                if what == NIM_ADD { n.Anonymous.uVersion = NOTIFYICON_VERSION_4; let _ = Shell_NotifyIconW(NIM_SETVERSION, &n); }
                break;
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        let _ = tx.send(());
    });
    rx
}
fn icon_rect(hwnd: HWND) -> Option<RECT> {
    let id = NOTIFYICONIDENTIFIER { cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: hwnd, uID: 1, ..Default::default() };
    unsafe { Shell_NotifyIconGetRect(&id).ok() }
}
fn cursor() -> POINT { let mut p = POINT::default(); unsafe { let _ = GetCursorPos(&mut p); } p }
fn inside(r: &RECT, p: POINT) -> bool { p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom }

/// Puts the panel beside its icon, whole, on the screen that shows the icon.
fn place(hwnd: HWND) {
    let Some((visible, preview)) = with(|a| (a.visible, a.preview)) else { return };
    unsafe {
        let mut now = RECT::default();
        let _ = GetWindowRect(hwnd, &mut now);
        let anchor = if preview { RECT::default() } else { icon_rect(hwnd).unwrap_or_else(|| { let p = cursor(); RECT { left: p.x, right: p.x, top: p.y, bottom: p.y } }) };
        let mon = MonitorFromPoint(POINT { x: anchor.left, y: anchor.top }, MONITOR_DEFAULTTONEAREST);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut i);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let (a, k) = (i.rcWork, dx as f32 / 96.0);
        // On a very small screen the whole panel shrinks a little, so nothing needs to scroll.
        let Some((w, h, s)) = with(|x| { let (w, h) = x.measure(); let s = k.min((a.bottom - a.top) as f32 / (h + 16.0)); x.scale(s); ((w * s).round() as i32, (h * s).round() as i32, s) }) else { return };
        let gap = (8.0 * s) as i32;
        let (x, y) = if preview && visible { (now.left, now.top) } else {
            let y = if anchor.top - h - gap >= a.top { anchor.top - h - gap } else { anchor.bottom + gap };
            ((anchor.left + anchor.right - w) / 2, y)
        };
        let (x, y) = if preview { (x, y) } else { (x.clamp(a.left + gap, (a.right - w - gap).max(a.left + gap)), y.clamp(a.top + gap, (a.bottom - h - gap).max(a.top + gap))) };
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_FRAMECHANGED);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}
fn open(hwnd: HWND, focus: bool) {
    if with(|a| a.visible) == Some(false) { with(|a| a.opened()); place(hwnd); }
    unsafe {
        let _ = ShowWindow(hwnd, if focus { SW_SHOW } else { SW_SHOWNOACTIVATE });
        if focus { let _ = SetForegroundWindow(hwnd); let _ = SetFocus(Some(hwnd)); }
        else if with(|a| a.preview) == Some(false) { SetTimer(Some(hwnd), ui::T_HOVER, 50, None); }
    }
}
fn hide(hwnd: HWND) {
    if with(|a| a.visible) != Some(true) { return; }
    unsafe { let _ = ShowWindow(hwnd, SW_HIDE); let _ = KillTimer(Some(hwnd), ui::T_HOVER); }
    with(|a| a.closed());
    trim();
}
/// Opens after a short rest on the icon, and closes a little after the pointer leaves both.
fn hover(hwnd: HWND) {
    let p = cursor();
    let over = icon_rect(hwnd).is_some_and(|r| inside(&r, p));
    let mut r = RECT::default();
    unsafe { let _ = GetWindowRect(hwnd, &mut r); }
    match with(|a| a.hover(over, inside(&r, p))) {
        Some(Some(true)) => open(hwnd, false),
        Some(Some(false)) => hide(hwnd),
        _ => {}
    }
}

fn effect(hwnd: HWND, f: Fx) {
    match f {
        Fx::Hide => hide(hwnd),
        Fx::Place => place(hwnd),
        Fx::Quit => { hide(hwnd); unsafe { PostQuitMessage(0); } }
        Fx::Link(url, failed) => {
            hide(hwnd);
            if !shell::open_link(hwnd.0, url) { open(hwnd, true); with(|a| a.tell(failed)); }
        }
        Fx::Launch(pin, failed) => {
            hide(hwnd);
            if !shell::launch(&pin) { open(hwnd, true); with(|a| a.tell(failed)); }
        }
        Fx::Browse(title, kinds) => {
            with(|a| a.asking = true); // the panel stays while the file window has the focus
            let picked = shell::pick(hwnd.0, title, kinds);
            with(|a| { a.asking = false; if let Some(p) = picked { a.browsed(p); } });
        }
    }
}

extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let r = handle(hwnd, msg, wp, lp);
    // Effects may call back into this procedure, so they run with nothing borrowed.
    while let Some(f) = with(|a| if a.fx.is_empty() { None } else { Some(a.fx.remove(0)) }).flatten() { effect(hwnd, f); }
    r.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wp, lp) })
}

fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    const DONE: Option<LRESULT> = Some(LRESULT(0));
    let at = || { let s = with(|a| a.gfx.s).unwrap_or(1.0); ((lp.0 & 0xffff) as i16 as f32 / s, (lp.0 >> 16 & 0xffff) as i16 as f32 / s) };
    unsafe {
        match msg {
            WM_TRAY => {
                match lp.0 as u32 & 0xffff {
                    NIN_SELECT | KEY_SELECT | WM_LBUTTONUP => open(hwnd, true),
                    WM_CONTEXTMENU => { open(hwnd, true); with(|a| a.go(Page::Settings)); }
                    WM_MOUSEMOVE | NIN_POPUPOPEN if with(|a| !a.visible && a.rest.is_none() && a.set.hover_ms != 0) == Some(true) && icon_rect(hwnd).is_some_and(|r| inside(&r, cursor())) => {
                        with(|a| a.rest = Some(std::time::Instant::now()));
                        SetTimer(Some(hwnd), ui::T_HOVER, 50, None);
                    }
                    _ => {}
                }
                DONE
            }
            WM_SHOW => { open(hwnd, true); DONE }
            WM_REPLY => { with(App::reply); DONE }
            WM_TIMER => {
                match wp.0 {
                    ui::T_ANIM => { let _ = InvalidateRect(Some(hwnd), None, false); }
                    ui::T_HOVER => hover(hwnd),
                    _ => {}
                }
                DONE
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                with(|a| if a.visible { a.paint(dc) });
                let _ = EndPaint(hwnd, &ps);
                DONE
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            // The whole window is client area. Windows still shadows and rounds it.
            WM_NCCALCSIZE if wp.0 != 0 => DONE,
            // Keeps the acrylic alive while the panel shows without the focus.
            WM_NCACTIVATE => Some(DefWindowProcW(hwnd, msg, WPARAM(1), LPARAM(-1))),
            WM_NCHITTEST => Some(LRESULT(HTCLIENT as isize)),
            WM_DPICHANGED => { place(hwnd); DONE }
            WM_ACTIVATE => {
                if wp.0 & 0xffff == WA_INACTIVE as usize && with(|a| a.visible && !a.preview && !a.asking) == Some(true) { hide(hwnd); }
                None // Windows then gives the panel the keyboard
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED => { with(|a| if a.visible { a.retheme() }); None }
            WM_MOUSEMOVE => {
                let (x, y) = at();
                with(|a| { if wp.0 & 1 == 0 { a.grab = None; } a.moved(x, y); });
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 });
                DONE
            }
            WM_MOUSELEAVE => { with(|a| if a.grab.is_none() { a.moved(-1.0, -1.0) }); DONE }
            WM_MOUSEWHEEL => { with(|a| a.wheel((wp.0 >> 16) as i16 as f32 / 120.0)); DONE }
            WM_LBUTTONDOWN => { let (x, y) = at(); if with(|a| { a.press(x, y); a.grab.is_some() }) == Some(true) { SetCapture(hwnd); } DONE }
            WM_LBUTTONUP => { let (x, y) = at(); let _ = ReleaseCapture(); with(|a| a.lift(x, y)); DONE }
            WM_KEYDOWN => { if with(|a| a.key(VIRTUAL_KEY(wp.0 as u16))) == Some(true) { DONE } else { None } }
            WM_CHAR => { if let Some(c) = char::from_u32(wp.0 as u32) { with(|a| a.typed(c)); } DONE }
            WM_GETOBJECT if lp.0 as i32 == windows::Win32::UI::Accessibility::UiaRootObjectId => Some(access::provider(hwnd, wp, lp)),
            WM_CLOSE => { effect(hwnd, Fx::Quit); DONE }
            m if m != 0 && m == TASKBAR.get() => { if with(|a| a.preview) == Some(false) { tray(hwnd, NIM_ADD); } DONE }
            _ => None,
        }
    }
}
