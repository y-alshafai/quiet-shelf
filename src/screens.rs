use std::{path::Path, ptr::null};

use quiet_shelf::{
    model::{App, Family, Grid, HOVER_DELAYS, Language, MAX_PINS, Mode, Rect, Target, position},
    palette::Palette,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{
            Controls::{Dialogs::*, *},
            Input::KeyboardAndMouse::*,
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
    w,
};

use crate::{
    locale::Text,
    native::{self, Fonts, Kind, State, monitor, redraw, set_popup, update_rails},
    paint::{self, scale},
    shell::{self, Setup, wide, wide_string},
};

const HOT: *const u16 = w!("QuietShelf.Hot");
const DRAG: *const u16 = w!("QuietShelf.Drag");
const INSTALLED: i32 = 201;
const PINNED: i32 = 202;
const SEARCH: i32 = 200;
const RAIL_INSTALLED: i32 = 240;
const RAIL_PINNED: i32 = 241;
const SS_OWNERDRAW: u32 = 0x0d;
const LIST_ROW: i32 = 28;

pub struct Screen {
    pub hwnd: HWND,
    pub kind: Kind,
    pub dpi: u32,
    pub fonts: Fonts,
    pub grid_columns: i32,
    pub layout_key: (i32, i32, bool, usize),
}

impl Screen {
    pub fn new(hwnd: HWND, kind: Kind) -> Self {
        let dpi = paint::dpi(hwnd);
        Self {
            hwnd,
            kind,
            dpi,
            fonts: Fonts::new(dpi),
            grid_columns: 1,
            layout_key: (0, 0, false, 0),
        }
    }

    pub fn set_dpi(&mut self, dpi: u32) {
        if self.dpi != dpi {
            self.dpi = dpi;
            self.fonts = Fonts::new(dpi);
        }
    }

    fn child(&self, id: i32) -> HWND {
        unsafe { GetDlgItem(self.hwnd, id) }
    }

    fn add(
        &self,
        id: i32,
        class: *const u16,
        label: &str,
        style: u32,
        extra: u32,
        area: Rect,
    ) -> HWND {
        let area = paint::pixels(area, self.dpi);
        let existing = self.child(id);
        unsafe {
            let child = if existing.is_null() {
                CreateWindowExW(
                    extra,
                    class,
                    wide(label).as_ptr(),
                    WS_CHILD | WS_VISIBLE | style,
                    area.x,
                    area.y,
                    area.w,
                    area.h,
                    self.hwnd,
                    id as usize as HMENU,
                    GetWindowLongPtrW(self.hwnd, GWLP_HINSTANCE) as HINSTANCE,
                    null(),
                )
            } else {
                if !label.is_empty() {
                    SetWindowTextW(existing, wide(label).as_ptr());
                }
                MoveWindow(existing, area.x, area.y, area.w, area.h, 1);
                existing
            };
            SendMessageW(child, WM_SETFONT, self.fonts.normal.0 as usize, 0);
            child
        }
    }

    fn button(&self, id: i32, label: &str, area: Rect) -> HWND {
        let button = self.add(
            id,
            w!("BUTTON"),
            label,
            WS_TABSTOP | BS_OWNERDRAW as u32,
            0,
            area,
        );
        unsafe {
            SetWindowSubclass(button, Some(button_proc), 1, 0);
        }
        button
    }

    fn label(&self, id: i32, label: &str, area: Rect) {
        self.add(id, w!("STATIC"), label, SS_OWNERDRAW, 0, area);
    }
}

fn window_text(hwnd: HWND) -> String {
    let length = unsafe { GetWindowTextLengthW(hwnd) }.clamp(0, 2048);
    let mut buffer = vec![0; length as usize + 1];
    unsafe {
        GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
    }
    wide_string(&buffer)
}

unsafe extern "system" fn button_proc(
    hwnd: HWND,
    message: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        match message {
            WM_MOUSEMOVE if GetPropW(hwnd, HOT).is_null() => {
                SetPropW(hwnd, HOT, 1usize as HANDLE);
                let mut tracking = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tracking);
                InvalidateRect(hwnd, null(), 0);
            }
            WM_MOUSELEAVE | WM_NCDESTROY => {
                RemovePropW(hwnd, HOT);
                InvalidateRect(hwnd, null(), 0);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, message, wp, lp)
    }
}

pub fn layout_panel(app: &State, view: &Screen, grid: &Grid) {
    for (index, pin) in app.settings.pins.iter().enumerate() {
        view.button(120 + index as i32, &pin.name, grid.tile(index, app.rtl()));
    }
    for index in app.settings.pins.len()..MAX_PINS {
        let child = view.child(120 + index as i32);
        if !child.is_null() {
            unsafe {
                DestroyWindow(child);
            }
        }
    }
}

const MENU_WIDTH: i32 = 258;
const MENU_PAD: i32 = 9;
const MENU_ROW: i32 = 32;

fn menu_rows(app: &State, page: u16) -> Vec<(i32, &'static str)> {
    use Text::*;
    let t = |message| app.t(message);
    match page {
        313 => vec![
            (323, t(StoneGray)),
            (324, t(NightSky)),
            (320, t(System)),
            (321, t(Light)),
            (322, t(Dark)),
        ],
        316 => vec![
            (330, t(QuickHover)),
            (331, t(LongerHover)),
            (332, t(ClickOnly)),
        ],
        317 => vec![(340, "English"), (341, "Français"), (342, "العربية")],
        _ => vec![
            (310, t(OpenShelf)),
            (311, t(Manage)),
            (312, t(Startup)),
            (313, t(Appearance)),
            (317, t(Language)),
            (316, t(PanelOptions)),
            (315, t(About)),
            (314, t(Exit)),
        ],
    }
}

pub fn open_menu(app: &mut State, page: u16) {
    use Text::*;
    let title = match page {
        313 => app.t(Appearance),
        316 => app.t(PanelOptions),
        317 => app.t(Language),
        _ => "Quiet Shelf menu",
    };
    let rows = menu_rows(app, page);
    let (screen, work, dpi) = monitor(app.menu_anchor);
    let area = position(
        screen,
        work,
        app.menu_anchor,
        scale(MENU_WIDTH, dpi),
        scale(2 * MENU_PAD + rows.len() as i32 * MENU_ROW, dpi),
        scale(5, dpi),
    );
    let Some(mut view) = app
        .menu
        .take()
        .or_else(|| app.window(Kind::Menu, title, area))
    else {
        return;
    };
    view.set_dpi(dpi);
    for id in 310..343 {
        let child = view.child(id);
        if !child.is_null() {
            unsafe {
                DestroyWindow(child);
            }
        }
    }
    unsafe {
        SetWindowTextW(view.hwnd, wide(title).as_ptr());
    }
    for (row, &(id, label)) in rows.iter().enumerate() {
        view.button(
            id,
            label,
            Rect::new(
                MENU_PAD,
                MENU_PAD + row as i32 * MENU_ROW,
                MENU_WIDTH - 2 * MENU_PAD,
                MENU_ROW,
            ),
        );
    }
    let focus = view.child(rows[0].0);
    let hwnd = view.hwnd;
    set_popup(&view, area, true, true);
    app.menu_page = page;
    app.menu = Some(view);
    unsafe {
        SetFocus(focus);
        SendMessageW(
            hwnd,
            WM_CHANGEUISTATE,
            UIS_SET as usize | ((UISF_HIDEFOCUS as usize) << 16),
            0,
        );
    }
    redraw(hwnd);
}

pub fn menu_command(app: &mut State, id: u16) {
    let owner = app.menu.as_ref().map(|view| view.hwnd).unwrap_or(app.host);
    if matches!(id, 313 | 316 | 317) {
        open_menu(app, id);
        return;
    }
    let mut next = app.settings.clone();
    match id {
        320 => next.mode = Mode::System,
        321 => next.mode = Mode::Light,
        322 => next.mode = Mode::Dark,
        323 => next.family = Family::StoneGray,
        324 => next.family = Family::NightSky,
        330..=332 => next.hover_ms = HOVER_DELAYS[(id - 330) as usize],
        340 => next.language = Language::English,
        341 => next.language = Language::French,
        342 => next.language = Language::Arabic,
        _ => {}
    }
    if next != app.settings && !app.store(next, owner) {
        return;
    }
    app.close_menu();
    match id {
        310 => app.open_panel(true),
        311 => open_manager(app),
        312 => match shell::open_startup(app.host) {
            Setup::Portable => app.warn(app.host, Text::StartupSetup),
            Setup::Failed => app.warn(app.host, Text::StartupFailed),
            Setup::Opened => {}
        },
        314 => unsafe {
            PostMessageW(app.host, WM_CLOSE, 0, 0);
        },
        315 => open_about(app),
        _ => {}
    }
}

fn centered(width: i32, height: i32) -> Rect {
    let (_, desk, dpi) = monitor(native::pointer_anchor());
    let (width, height) = (
        scale(width, dpi).min(desk.w - 8),
        scale(height, dpi).min(desk.h - 8),
    );
    Rect::new(
        desk.x + (desk.w - width) / 2,
        desk.y + (desk.h - height) / 2,
        width,
        height,
    )
}

pub fn open_about(app: &mut State) {
    app.hide_panel();
    app.close_menu();
    if let Some(view) = &app.about {
        unsafe {
            SetForegroundWindow(view.hwnd);
        }
        return;
    }
    let area = centered(472, 239);
    let Some(view) = app.window(Kind::About, app.t(Text::AboutTitle), area) else {
        return;
    };
    layout_about(app, &view, area);
    let hwnd = view.hwnd;
    let close = view.child(404);
    app.about = Some(view);
    set_popup(app.about.as_ref().unwrap(), area, false, true);
    unsafe {
        SetFocus(close);
        SendMessageW(
            hwnd,
            WM_CHANGEUISTATE,
            UIS_SET as usize | ((UISF_HIDEFOCUS as usize) << 16),
            0,
        );
    }
    redraw(hwnd);
}

fn layout_about(app: &State, view: &Screen, area: Rect) {
    let width = area.w * 96 / view.dpi as i32;
    let item = |r: Rect| r.mirrored(width, app.rtl());
    view.label(400, "Quiet Shelf", item(Rect::new(22, 16, width - 86, 34)));
    view.label(
        401,
        app.t(Text::AboutCredit),
        item(Rect::new(23, 53, width - 46, 22)),
    );
    view.label(
        402,
        app.t(Text::AboutIntro),
        item(Rect::new(23, 85, width - 46, 48)),
    );
    view.label(
        403,
        app.t(Text::AboutHelp),
        item(Rect::new(23, 139, width - 46, 48)),
    );
    view.button(
        404,
        app.t(Text::Close),
        item(Rect::new(width - 49, 18, 30, 30)),
    );
    view.button(
        405,
        "GitHub · y-alshafai",
        item(Rect::new(23, 194, 157, 30)),
    );
}

fn open_manager(app: &mut State) {
    app.hide_panel();
    if let Some(view) = &app.manager {
        unsafe {
            SetForegroundWindow(view.hwnd);
        }
        return;
    }
    let area = centered(656, 434);
    let Some(view) = app.window(Kind::Manager, app.t(Text::Manage), area) else {
        return;
    };
    let hwnd = view.hwnd;
    layout_manager(app, &view, area);
    app.manager = Some(view);
    if app.catalog.is_none() {
        app.start_catalog();
    }
    refresh_catalog(app);
    refresh_pins(app, 0);
    set_popup(app.manager.as_ref().unwrap(), area, false, true);
    unsafe {
        SetFocus(GetDlgItem(hwnd, SEARCH));
    }
    redraw(hwnd);
}

fn layout_manager(app: &State, view: &Screen, area: Rect) {
    let width = area.w * 96 / view.dpi as i32;
    let height = area.h * 96 / view.dpi as i32;
    let (margin, gap, rail_width) = (18, 14, 14);
    let column = ((width - 2 * margin - gap) / 2).max(64);
    let second = margin + column + gap;
    let rtl = app.rtl();
    let item = |r: Rect| r.mirrored(width, rtl);
    let t = |key| app.t(key);
    view.label(
        210,
        t(Text::Manage),
        item(Rect::new(margin, 13, width - 86, 36)),
    );
    view.button(
        211,
        t(Text::Close),
        item(Rect::new(width - margin - 30, 15, 30, 30)),
    );
    let edit = view.add(
        SEARCH,
        w!("EDIT"),
        "",
        WS_TABSTOP | ES_AUTOHSCROLL as u32 | if rtl { ES_RIGHT as u32 } else { 0 },
        if rtl { WS_EX_RTLREADING } else { 0 },
        item(Rect::new(margin + 8, 63, width - 2 * margin - 16, 23)),
    );
    unsafe {
        SendMessageW(
            edit,
            EM_SETCUEBANNER,
            0,
            wide(t(Text::Search)).as_ptr() as isize,
        );
        SetWindowSubclass(edit, Some(edit_proc), 1, 0);
    }
    view.label(
        212,
        t(Text::Installed),
        item(Rect::new(margin, 102, column, 24)),
    );
    view.label(
        213,
        t(Text::Pinned),
        item(Rect::new(second, 102, column, 24)),
    );
    let list_height = ((height - 210) / LIST_ROW).max(1) * LIST_ROW;
    for (id, x, rail) in [
        (INSTALLED, margin, RAIL_INSTALLED),
        (PINNED, second, RAIL_PINNED),
    ] {
        let list = view.add(
            id,
            w!("LISTBOX"),
            "",
            WS_TABSTOP
                | LBS_NOTIFY as u32
                | LBS_OWNERDRAWFIXED as u32
                | LBS_HASSTRINGS as u32
                | LBS_NOINTEGRALHEIGHT as u32
                | LBS_WANTKEYBOARDINPUT as u32,
            if rtl { WS_EX_RTLREADING } else { 0 },
            item(Rect::new(x, 132, column - rail_width, list_height)),
        );
        let scrollbar = view.add(
            rail,
            w!("QuietShelf.ScrollRail"),
            "",
            0,
            0,
            item(Rect::new(
                x + column - rail_width,
                132,
                rail_width,
                list_height,
            )),
        );
        unsafe {
            SendMessageW(
                list,
                LB_SETITEMHEIGHT,
                0,
                scale(LIST_ROW, view.dpi) as isize,
            );
            SetWindowSubclass(list, Some(list_proc), 1, rail as usize);
            SetWindowLongPtrW(scrollbar, GWLP_USERDATA, list as _);
        }
    }
    let footer = 143 + list_height;
    let button = |id, key, x, w| view.button(id, t(key), item(Rect::new(x, footer, w, 32)));
    let third = ((column - 12) / 3).max(20);
    button(203, Text::PinSelected, margin, third);
    button(204, Text::Browse, margin + third + 6, third);
    button(209, Text::Refresh, margin + 2 * (third + 6), third);
    button(206, Text::MoveUp, second, third);
    button(207, Text::MoveDown, second + third + 6, third);
    button(205, Text::Remove, second + 2 * (third + 6), third);
    view.label(
        214,
        if app.settings_invalid {
            t(Text::SettingsMissing)
        } else {
            ""
        },
        item(Rect::new(margin, footer + 36, width - 2 * margin, 21)),
    );
}

unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    message: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        let result = DefSubclassProc(hwnd, message, wp, lp);
        if matches!(message, WM_SETFOCUS | WM_KILLFOCUS) {
            InvalidateRect(hwnd, null(), 1);
        }
        if matches!(message, WM_PAINT | WM_PRINTCLIENT)
            && GetWindowTextLengthW(hwnd) == 0
            && let Some((font, palette, hint, rtl)) = native::search_style(GetParent(hwnd))
        {
            let dc = if message == WM_PAINT {
                GetDC(hwnd)
            } else {
                wp as HDC
            };
            if !dc.is_null() {
                let area = paint::client(hwnd);
                if GetFocus() != hwnd {
                    paint::fill(dc, area, palette.raised);
                }
                let label = Rect::new(1, area.y, area.w - 2, area.h);
                let align = if rtl {
                    DT_RIGHT | DT_RTLREADING
                } else {
                    DT_LEFT
                };
                paint::text(
                    dc,
                    label,
                    hint,
                    font,
                    palette.muted(),
                    DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | align,
                );
                if message == WM_PAINT {
                    ReleaseDC(hwnd, dc);
                }
            }
        }
        result
    }
}

fn text_at(hwnd: HWND, index: usize) -> String {
    let length = unsafe { SendMessageW(hwnd, LB_GETTEXTLEN, index, 0) };
    if !(0..=32767).contains(&length) {
        return String::new();
    }
    let mut result = vec![0; length as usize + 1];
    unsafe {
        SendMessageW(hwnd, LB_GETTEXT, index, result.as_mut_ptr() as isize);
    }
    wide_string(&result)
}

fn list_message(hwnd: HWND, message: u32) -> i32 {
    unsafe { SendMessageW(hwnd, message, 0, 0) as i32 }
}

fn select(list: HWND, index: i32) {
    unsafe {
        SendMessageW(list, LB_SETCURSEL, index as usize, 0);
    }
}

fn fill_list<'a>(list: HWND, items: impl Iterator<Item = &'a str>, selected: i32) {
    unsafe {
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for item in items {
            SendMessageW(list, LB_ADDSTRING, 0, wide(item).as_ptr() as isize);
        }
        let size = list_message(list, LB_GETCOUNT);
        if size > 0 {
            select(list, selected.clamp(0, size - 1));
        }
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        InvalidateRect(list, null(), 1);
    }
}

pub fn refresh_catalog(app: &mut State) {
    let Some(view) = &app.manager else {
        return;
    };
    let query = window_text(view.child(SEARCH)).trim().to_lowercase();
    app.filtered.clear();
    let apps = app.catalog.as_deref().unwrap_or(&[]);
    app.filtered.extend(
        apps.iter()
            .enumerate()
            .filter(|(_, app)| query.is_empty() || app.name.to_lowercase().contains(&query))
            .map(|(index, _)| index),
    );
    fill_list(
        view.child(INSTALLED),
        app.filtered.iter().map(|i| apps[*i].name.as_str()),
        0,
    );
    let title = if app.catalog_job.is_some() {
        Text::CatalogueLoading
    } else if apps.is_empty() {
        Text::CatalogueUnavailable
    } else if app.filtered.is_empty() {
        Text::NoMatches
    } else {
        Text::Installed
    };
    unsafe {
        SetWindowTextW(view.child(212), wide(app.t(title)).as_ptr());
        InvalidateRect(view.child(212), null(), 0);
    }
    update_buttons(app);
    invalidate_rails(view.hwnd);
}

fn refresh_pins(app: &State, selection: i32) {
    let Some(view) = &app.manager else {
        return;
    };
    fill_list(
        view.child(PINNED),
        app.settings.pins.iter().map(|app| app.name.as_str()),
        selection,
    );
    let counter = app
        .t(Text::PinCount)
        .replace("%d", &app.settings.pins.len().to_string());
    let header = format!("{} · {counter}", app.t(Text::Pinned));
    unsafe {
        SetWindowTextW(view.child(213), wide(&header).as_ptr());
        InvalidateRect(view.child(213), null(), 0);
    }
    update_buttons(app);
    invalidate_rails(view.hwnd);
}

fn selected_app(app: &State, view: &Screen) -> Option<App> {
    let selected = list_message(view.child(INSTALLED), LB_GETCURSEL);
    let index = *app.filtered.get(usize::try_from(selected).ok()?)?;
    app.catalog.as_ref()?.get(index).cloned()
}

fn update_buttons(app: &State) {
    let Some(view) = &app.manager else {
        return;
    };
    let index = list_message(view.child(PINNED), LB_GETCURSEL);
    let count = app.settings.pins.len() as i32;
    for (id, enabled) in [
        (
            203,
            selected_app(app, view).is_some_and(|pin| app.settings.can_pin(&pin)),
        ),
        (204, count < MAX_PINS as i32),
        (209, app.catalog_job.is_none()),
        (205, index >= 0),
        (206, index > 0),
        (207, index >= 0 && index < count - 1),
    ] {
        unsafe {
            EnableWindow(view.child(id), enabled as i32);
        }
    }
}

fn browse(app: &State, owner: HWND) -> Option<App> {
    let mut path = vec![0u16; 32768];
    let filter = wide(&format!("{}\0*.exe;*.lnk\0\0", app.t(Text::LocalApps)));
    let title = wide(app.t(Text::BrowseTitle));
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrFilter: filter.as_ptr(),
        lpstrTitle: title.as_ptr(),
        Flags: OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_NODEREFERENCELINKS,
        ..unsafe { std::mem::zeroed() }
    };
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return None;
    }
    let location = wide_string(&path);
    let name = Path::new(&location).file_stem()?.to_str()?.to_owned();
    let target = App {
        name,
        location,
        target: Target::File,
    };
    if shell::valid_file(&target) {
        Some(target)
    } else {
        app.warn(owner, Text::LocalOnly);
        None
    }
}

pub fn manager_command(app: &mut State, id: u16, event: u16) {
    let Some(view) = &app.manager else {
        return;
    };
    let hwnd = view.hwnd;
    if id == SEARCH as u16 && event == EN_CHANGE as u16 {
        refresh_catalog(app);
        return;
    }
    if matches!(id, 201 | 202) && event == LBN_SELCHANGE as u16 {
        update_buttons(app);
        return;
    }
    let double_click = id == 201 && event == LBN_DBLCLK as u16;
    if event != 0 && !double_click {
        return;
    }
    let mut updated = app.settings.clone();
    let mut selection = list_message(view.child(PINNED), LB_GETCURSEL);
    match if double_click { 203 } else { id } {
        203 | 204 => {
            let target = if id == 204 {
                browse(app, hwnd)
            } else {
                selected_app(app, view)
            };
            let Some(pin) = target else {
                return;
            };
            if !updated.can_pin(&pin) {
                app.warn(hwnd, Text::Duplicate);
                return;
            }
            updated.pins.push(pin);
            selection = updated.pins.len() as i32 - 1;
        }
        205 if selection >= 0 => {
            updated.pins.remove(selection as usize);
        }
        206 | 207 if selection >= 0 => {
            let to = selection + if id == 206 { -1 } else { 1 };
            if !(0..updated.pins.len() as i32).contains(&to) {
                return;
            }
            updated.pins.swap(selection as usize, to as usize);
            selection = to;
        }
        209 => {
            app.start_catalog();
            refresh_catalog(app);
            return;
        }
        211 => {
            unsafe {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            return;
        }
        _ => return,
    }
    if app.store(updated, hwnd) {
        refresh_pins(app, selection);
    }
}

pub fn resize_dpi(app: &mut State, hwnd: HWND, kind: Kind, dpi: u32, area: Rect) {
    match kind {
        Kind::Panel | Kind::Menu => {}
        Kind::About => {
            if let Some(mut view) = app.about.take() {
                view.set_dpi(dpi);
                layout_about(app, &view, area);
                app.about = Some(view);
            }
        }
        Kind::Manager => {
            if let Some(mut view) = app.manager.take() {
                view.set_dpi(dpi);
                layout_manager(app, &view, area);
                app.manager = Some(view);
            }
        }
    }
    if matches!(kind, Kind::About | Kind::Manager)
        && let Some(view) = app.screen(hwnd)
    {
        set_popup(view, area, false, false);
        redraw(hwnd);
    }
}

pub fn paint_surface(app: &State, hwnd: HWND, dc: HDC) {
    let Some(view) = app.screen(hwnd) else {
        return;
    };
    let area = paint::client(hwnd);
    let p = app.palette;
    paint::surface(dc, area, view.dpi, p);
    if view.kind == Kind::Panel && app.settings.pins.is_empty() {
        paint::text(
            dc,
            area.inset(scale(12, view.dpi)),
            app.t(Text::EmptyShelf),
            view.fonts.normal.0,
            p.muted(),
            DT_CENTER | DT_WORDBREAK,
        );
    }
    if view.kind == Kind::Manager {
        let left = scale(18, view.dpi);
        paint::rounded(
            dc,
            Rect::new(
                left,
                scale(54, view.dpi),
                area.w - 2 * left,
                scale(40, view.dpi),
            ),
            scale(14, view.dpi),
            p.raised,
            p.edge(),
        );
    }
}

fn edge_label(area: Rect, dpi: u32, rtl: bool) -> (Rect, u32) {
    (
        Rect::new(
            area.x + scale(9, dpi),
            area.y,
            area.w - scale(18, dpi),
            area.h,
        ),
        if rtl {
            DT_RIGHT | DT_RTLREADING
        } else {
            DT_LEFT
        },
    )
}

fn checkmark(dc: HDC, area: Rect, dpi: u32, ink: u32) {
    let x = area.x + area.w / 2;
    let y = area.y + area.h / 2;
    let step = scale(3, dpi);
    paint::line(dc, x - 2 * step, y, x - step, y + step, ink);
    paint::line(dc, x - step, y + step, x + 2 * step, y - step, ink);
}

pub fn paint_item(app: &State, hwnd: HWND, data: &DRAWITEMSTRUCT) {
    let Some(view) = app.screen(hwnd) else {
        return;
    };
    let p = app.palette;
    let dpi = view.dpi;
    let (dc, id, area) = (data.hDC, data.CtlID as i32, paint::rect(data.rcItem));
    let rtl = app.rtl();
    let hot = unsafe { !GetPropW(data.hwndItem, HOT).is_null() };
    let focused = data.itemState & ODS_FOCUS != 0 && data.itemState & ODS_NOFOCUSRECT == 0;
    let selected = data.itemState & ODS_SELECTED != 0;
    let disabled = data.itemState & ODS_DISABLED != 0;
    let highlight = hot || selected || focused;
    let fill = |area, color| paint::fill(dc, area, color);
    let rounded =
        |area, background, edge| paint::rounded(dc, area, scale(13, dpi), background, edge);
    let label = |area, label, font, ink, flags| paint::text(dc, area, label, font, ink, flags);
    let center = DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS;
    fill(area, p.surface);
    match (view.kind, id) {
        (Kind::Panel, 120..=151) => {
            let index = (id - 120) as usize;
            let Some(pin) = app.settings.pins.get(index) else {
                return;
            };
            if highlight {
                rounded(
                    area.inset(1),
                    p.container,
                    if focused { p.primary } else { p.container },
                );
            }
            let size = scale(26, dpi)
                .min((area.w - scale(7, dpi)).max(1))
                .min((area.h - scale(19, dpi)).max(1));
            let icon_area = Rect::new((area.w - size) / 2, scale(4, dpi), size, size);
            paint::app_icon(
                dc,
                app.icons.get(index).and_then(Option::as_ref),
                icon_area,
                dpi,
                p,
            );
            let top = icon_area.bottom() + scale(3, dpi);
            label(
                Rect::new(
                    scale(3, dpi),
                    top,
                    area.w - scale(6, dpi),
                    (area.h - top - scale(2, dpi)).max(0),
                ),
                &pin.name,
                view.fonts.small.0,
                if highlight { p.on_container } else { p.ink },
                center | paint::reading_order(&pin.name),
            );
        }
        (Kind::Menu, _) => {
            let current = match id {
                323 => app.settings.family == Family::StoneGray,
                324 => app.settings.family == Family::NightSky,
                320 => app.settings.mode == Mode::System,
                321 => app.settings.mode == Mode::Light,
                322 => app.settings.mode == Mode::Dark,
                330..=332 => app.settings.hover_ms == HOVER_DELAYS[(id - 330) as usize],
                340..=342 => (id - 340) as usize == app.settings.language as usize,
                _ => false,
            };
            if highlight || current {
                rounded(
                    area.inset(1),
                    p.container,
                    if focused { p.primary } else { p.container },
                );
            }
            let (mut text, align) = edge_label(area, dpi, rtl);
            let trail =
                Rect::new(area.w - scale(31, dpi), 0, scale(23, dpi), area.h).mirrored(area.w, rtl);
            if current {
                checkmark(dc, trail, dpi, p.on_container);
            }
            if matches!(id, 313 | 316 | 317) {
                label(
                    trail,
                    if rtl { "‹" } else { "›" },
                    view.fonts.label.0,
                    p.muted(),
                    center,
                );
            }
            text.w -= scale(24, dpi);
            if rtl {
                text.x += scale(24, dpi);
            }
            label(
                text,
                &window_text(data.hwndItem),
                view.fonts.normal.0,
                if highlight || current {
                    p.on_container
                } else {
                    p.ink
                },
                DT_SINGLELINE | DT_VCENTER | align | DT_END_ELLIPSIS,
            );
        }
        (Kind::Manager, INSTALLED | PINNED) => {
            fill(area, p.raised);
            if data.itemID == u32::MAX {
                return;
            }
            if selected {
                rounded(
                    Rect::new(area.x + 3, area.y + 1, area.w - 6, area.h - 2),
                    p.container,
                    if focused { p.primary } else { p.container },
                );
            }
            let (text, align) = edge_label(area, dpi, rtl);
            let app_name = text_at(data.hwndItem, data.itemID as usize);
            label(
                text,
                &app_name,
                view.fonts.normal.0,
                if selected { p.on_container } else { p.ink },
                DT_SINGLELINE
                    | DT_VCENTER
                    | DT_END_ELLIPSIS
                    | (align & !DT_RTLREADING)
                    | paint::reading_order(&app_name),
            );
        }
        (Kind::About, 402 | 403) => paint::paragraph(
            dc,
            area,
            &window_text(data.hwndItem),
            view.fonts.normal.0,
            p.ink,
            rtl,
        ),
        (Kind::About, 400 | 401) | (Kind::Manager, 210 | 212..=214) => {
            let heading = matches!(id, 400 | 210);
            let font = if heading {
                view.fonts.heading.0
            } else {
                view.fonts.label.0
            };
            let ink = if heading { p.ink } else { p.muted() };
            label(
                area,
                &window_text(data.hwndItem),
                font,
                ink,
                DT_SINGLELINE
                    | DT_VCENTER
                    | DT_END_ELLIPSIS
                    | if rtl {
                        DT_RIGHT | DT_RTLREADING
                    } else {
                        DT_LEFT
                    },
            );
        }
        (_, 404 | 211) => {
            if highlight {
                rounded(
                    area.inset(1),
                    p.container,
                    if focused { p.primary } else { p.container },
                );
            }
            let (x, y, arm) = (area.w / 2, area.h / 2, scale(4, dpi));
            paint::line(dc, x - arm, y - arm, x + arm + 1, y + arm + 1, p.ink);
            paint::line(dc, x - arm, y + arm, x + arm + 1, y - arm - 1, p.ink);
        }
        _ => {
            let background = if highlight || id == 405 || id == 203 && !disabled {
                p.container
            } else {
                p.raised
            };
            let ink = if disabled {
                p.muted()
            } else if background == p.container {
                p.on_container
            } else {
                p.ink
            };
            rounded(
                area.inset(1),
                background,
                if focused { p.primary } else { p.edge() },
            );
            label(
                area.inset(scale(4, dpi)),
                &window_text(data.hwndItem),
                view.fonts.small.0,
                ink,
                center | if rtl { DT_RTLREADING } else { 0 },
            );
        }
    }
}

pub fn key_event(event: &MSG) -> bool {
    if event.message != WM_KEYDOWN {
        return false;
    }
    let Some((window, kind, rtl, columns)) = native::focused_screen() else {
        return false;
    };
    let key = event.wParam as u16;
    unsafe {
        if key == VK_ESCAPE {
            PostMessageW(window, WM_CLOSE, 0, 0);
            return true;
        }
        if kind == Kind::Panel {
            let start = GetDlgCtrlID(GetFocus());
            let step = match key {
                VK_LEFT => {
                    if rtl {
                        1
                    } else {
                        -1
                    }
                }
                VK_RIGHT => {
                    if rtl {
                        -1
                    } else {
                        1
                    }
                }
                VK_UP => -columns,
                VK_DOWN => columns,
                _ => 0,
            };
            let next = GetDlgItem(window, start + step);
            if step != 0 && !next.is_null() {
                SetFocus(next);
                return true;
            }
        }
        if kind == Kind::Menu && matches!(key, VK_UP | VK_DOWN) {
            let next = GetNextDlgTabItem(window, GetFocus(), (key == VK_UP) as i32);
            if !next.is_null() {
                SetFocus(next);
                return true;
            }
        }
        if key == VK_RETURN
            && (kind != Kind::Manager || !matches!(GetDlgCtrlID(GetFocus()), 200..=202))
        {
            let control = GetFocus();
            if IsChild(window, control) != 0 {
                SendMessageW(control, BM_CLICK, 0, 0);
                return true;
            }
        }
        key == VK_TAB && IsDialogMessageW(window, event) != 0
    }
}

fn list_limits(list: HWND) -> (i32, i32, i32) {
    let height = list_message(list, LB_GETITEMHEIGHT).max(1);
    let visible = (paint::client(list).h / height).max(1);
    let count = list_message(list, LB_GETCOUNT).max(0);
    (
        (count - visible).max(0),
        visible,
        list_message(list, LB_GETTOPINDEX).max(0),
    )
}

fn set_top(list: HWND, top: i32) {
    let (max, _, _) = list_limits(list);
    unsafe {
        SendMessageW(list, LB_SETTOPINDEX, top.clamp(0, max) as usize, 0);
    }
}

unsafe extern "system" fn list_proc(
    hwnd: HWND,
    message: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    rail: usize,
) -> LRESULT {
    unsafe {
        if message == WM_MOUSEWHEEL {
            let (_, _, top) = list_limits(hwnd);
            let delta = (wp >> 16) as i16 as i32;
            set_top(hwnd, top - 3 * delta / WHEEL_DELTA as i32);
            return 0;
        }
        let result = DefSubclassProc(hwnd, message, wp, lp);
        if matches!(
            message,
            LB_SETTOPINDEX | LB_SETCURSEL | WM_KEYDOWN | WM_LBUTTONDOWN | WM_VSCROLL
        ) {
            InvalidateRect(GetDlgItem(GetParent(hwnd), rail as i32), null(), 0);
        }
        result
    }
}

pub fn invalidate_rails(parent: HWND) {
    unsafe {
        InvalidateRect(GetDlgItem(parent, RAIL_INSTALLED), null(), 0);
        InvalidateRect(GetDlgItem(parent, RAIL_PINNED), null(), 0);
    }
}

fn scrollbar(hwnd: HWND, list: HWND) -> (Rect, Rect, i32) {
    let area = paint::client(hwnd);
    let (max, rows, top) = list_limits(list);
    let height = (area.h - 10).max(1);
    let track = Rect::new((area.w - 4) / 2, 5, 4, height);
    let thumb_h = ((rows * height) / (max + rows)).clamp(15.min(height), height);
    let thumb_top = track.y
        + if max > 0 {
            (height - thumb_h) * top / max
        } else {
            0
        };
    (track, Rect::new(track.x, thumb_top, track.w, thumb_h), max)
}

pub fn scroll_rail(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    unsafe {
        let list = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as HWND;
        if list.is_null() {
            return None;
        }
        match message {
            WM_ERASEBKGND => return Some(1),
            WM_PAINT => {
                let p =
                    native::rail_palette().unwrap_or_else(|| Palette::new(Family::StoneGray, true));
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                let (track, thumb, max) = scrollbar(hwnd, list);
                paint::fill(dc, paint::client(hwnd), p.raised);
                if max > 0 {
                    paint::rounded(dc, track, 4, p.edge(), p.edge());
                    paint::rounded(dc, thumb, 4, p.outline, p.outline);
                }
                EndPaint(hwnd, &ps);
            }
            WM_MOUSEWHEEL => {
                SendMessageW(list, WM_MOUSEWHEEL, wp, lp);
            }
            WM_LBUTTONDOWN | WM_MOUSEMOVE
                if message == WM_LBUTTONDOWN || !GetPropW(hwnd, DRAG).is_null() =>
            {
                let (track, thumb, max) = scrollbar(hwnd, list);
                if max == 0 {
                    return Some(0);
                }
                let y = (lp >> 16) as i16 as i32;
                if message == WM_LBUTTONDOWN {
                    let offset = if (thumb.y..thumb.bottom()).contains(&y) {
                        y - thumb.y
                    } else {
                        thumb.h / 2
                    };
                    SetPropW(hwnd, DRAG, (offset + 1) as usize as HANDLE);
                    SetCapture(hwnd);
                }
                let offset = GetPropW(hwnd, DRAG) as usize as i32 - 1;
                set_top(
                    list,
                    (y - track.y - offset) * max / (track.h - thumb.h).max(1),
                );
                update_rails(GetParent(hwnd));
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED | WM_NCDESTROY => {
                RemovePropW(hwnd, DRAG);
                if message == WM_LBUTTONUP {
                    ReleaseCapture();
                }
                if message == WM_NCDESTROY {
                    return None;
                }
            }
            _ => return None,
        }
        Some(0)
    }
}
