//! The shelf's state, layout, drawing and input. Nothing here blocks: icons and the list of installed
//! apps come from worker threads, and anything that moves the window is queued in `fx` for `main.rs`.
use crate::gfx::*;
use crate::glass::{Look, Panel, Rect};
use crate::model::{HOVER_DELAYS, Language, Mode, Pin, Settings};
use crate::shell::{self, Pixels};
use crate::system;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{HDC, InvalidateRect};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer};

pub const T_ANIM: usize = 1;
pub const T_HOVER: usize = 3;

const W: f32 = 376.0;
const M: f32 = 12.0; // outer margin, and the padding inside a card
const GAP: f32 = 8.0;
const TOP: f32 = 60.0; // the first card
const ROW: f32 = 64.0;
const IN: f32 = W - 2.0 * M; // width of a card
const CELL: (f32, f32) = (84.0, 88.0); // one app on the shelf
const LINE: f32 = 44.0; // one app in a list
const LINES: usize = 7;
const BLUE: [Rgba; 2] = [hex(0x5f9be8, 1.0), hex(0x245bac, 1.0)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page { Home, Apps, Settings, About }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Open(usize), Go(Page), Tab(bool), Search, Toggle(usize), Up(usize), Down(usize), Remove(usize), Browse, Refresh,
    Startup, Mode(Mode), Language(Language), Hover(u32), Github, Exit,
}
impl Act {
    /// The list line of this control, and the same control on another line.
    fn line(self) -> Option<(usize, fn(usize) -> Act)> {
        match self { Act::Toggle(i) => Some((i, Act::Toggle)), Act::Up(i) => Some((i, Act::Up)), Act::Down(i) => Some((i, Act::Down)), Act::Remove(i) => Some((i, Act::Remove)), _ => None }
    }
}
pub enum Fx { Hide, Place, Quit, Link(&'static str, &'static str), Launch(Pin, &'static str), Browse(&'static str, &'static str) }
enum Answer { Icon(String, Option<Pixels>), IconsDone, Apps(Vec<Pin>) }

struct Pal { ink: Rgba, ink2: Rgba, line: Rgba, accent: Rgba, sel_a: Rgba, sel_b: Rgba, sel_edge: Rgba, sel_ink: Rgba, hover: Rgba, danger: Rgba, field: Rgba, look: Look, body: f32, solid: Option<u32>, dark: bool }

/// Quiet Copy's colours.
fn palette(mode: Mode) -> Pal {
    if system::high_contrast() {
        use windows::Win32::Graphics::Gdi::*;
        let c = |i| { let v = unsafe { GetSysColor(i) }; (v & 255) << 16 | (v & 0xff00) | v >> 16 & 255 };
        let (bg, fg, hl, ht, hot) = (c(COLOR_WINDOW), c(COLOR_WINDOWTEXT), c(COLOR_HIGHLIGHT), c(COLOR_HIGHLIGHTTEXT), c(COLOR_HOTLIGHT));
        let look = Look { wash: [0.0; 3], wash_top: 1.0, wash_low: 1.0, tint: [0.0; 3], gain: 0.0, rim: 0.0, shadow: 0.0, alpha: 1.0 };
        return Pal { ink: hex(fg, 1.0), ink2: hex(fg, 1.0), line: hex(fg, 1.0), accent: hex(hot, 1.0), sel_a: hex(hl, 1.0), sel_b: hex(hl, 1.0), sel_edge: hex(fg, 1.0), sel_ink: hex(ht, 1.0), hover: hex(fg, 0.2), danger: hex(fg, 1.0), field: hex(bg, 1.0), look, body: 1.0, solid: Some(bg), dark: false };
    }
    let dark = match mode { Mode::System => system::system_dark(), Mode::Light => false, Mode::Dark => true };
    let alpha = if system::theme_flag("EnableTransparency") { 0.86 } else { 1.0 };
    if dark {
        Pal { ink: hex(0xedf4ff, 1.0), ink2: hex(0xb8c8df, 1.0), line: hex(0x89abdf, 0.2), accent: hex(0x9cc3ff, 1.0), sel_a: hex(0x35558a, 1.0), sel_b: hex(0x263f64, 1.0), sel_edge: hex(0x5b7fb5, 1.0), sel_ink: hex(0xe3efff, 1.0), hover: hex(0x9cc3ff, 0.1), danger: hex(0xff9db2, 1.0), field: hex(0x0d1729, 0.55),
            look: Look { wash: [36.0, 20.0, 11.0], wash_top: 0.34, wash_low: 0.72, tint: [58.0, 38.0, 23.0], gain: 0.62, rim: 0.34, shadow: 0.34, alpha }, body: 0.92, solid: None, dark }
    } else {
        Pal { ink: hex(0x172742, 1.0), ink2: hex(0x485a72, 1.0), line: hex(0x9fb6d6, 0.42), accent: hex(0x2056a9, 1.0), sel_a: hex(0xffffff, 1.0), sel_b: hex(0xd8e8ff, 1.0), sel_edge: hex(0xa9c9f5, 1.0), sel_ink: hex(0x1b4a94, 1.0), hover: hex(0x3462c4, 0.08), danger: hex(0xa51f3b, 1.0), field: hex(0xffffff, 0.75),
            look: Look { wash: [255.0, 249.0, 243.0], wash_top: 0.2, wash_low: 0.62, tint: [255.0, 252.0, 249.0], gain: 1.0, rim: 0.95, shadow: 0.17, alpha }, body: 0.93, solid: None, dark }
    }
}

struct Hit { r: Rect, act: Act, name: String }

pub struct App {
    pub hwnd: HWND, pub gfx: Gfx, pub fx: Vec<Fx>, pub preview: bool, pub visible: bool, pub asking: bool, pub page: Page, pub rest: Option<Instant>, pub grab: Option<f32>, pub set: Settings,
    pal: Pal, unread: bool, startup: bool, notice: Option<&'static str>,
    pinned: bool, search: String, apps: Option<Vec<Pin>>, listing: bool, found: Vec<usize>, scroll: f32, goal: f32,
    icons: HashMap<String, Option<Pixels>>, missing: RefCell<Vec<Pin>>, fetching: bool,
    away: Option<Instant>, mouse: (f32, f32), down: Option<Act>, sel: Option<Act>, hits: RefCell<Vec<Hit>>, knob: f32, last: Option<Instant>, size: (f32, f32),
    tx: Sender<Answer>, rx: Receiver<Answer>,
}

impl App {
    pub fn new(hwnd: HWND, preview: bool) -> windows::core::Result<App> {
        let (set, unread) = if preview { (Settings::starter(), false) } else { shell::read_settings() };
        let (tx, rx) = channel();
        Ok(App {
            hwnd, gfx: Gfx::new()?, fx: vec![], preview, visible: false, asking: false, page: Page::Home, rest: None, grab: None, pal: palette(set.mode), set, unread, startup: false, notice: None,
            pinned: false, search: String::new(), apps: None, listing: false, found: vec![], scroll: 0.0, goal: 0.0, icons: HashMap::new(), missing: Default::default(), fetching: false,
            away: None, mouse: (-1.0, -1.0), down: None, sel: None, hits: Default::default(), knob: 0.0, last: None, size: (W, 0.0), tx, rx,
        })
    }
    fn t(&self, s: &'static str) -> &'static str { crate::strings::text(self.set.language, s) }
    pub fn dirty(&self) { if self.visible { unsafe { let _ = InvalidateRect(Some(self.hwnd), None, false); } } }
    pub fn retheme(&mut self) { self.pal = palette(self.set.mode); dress(self.hwnd, self.pal.dark); self.dirty(); }

    // ------------------------------------------------------------ opening, closing, hovering

    pub fn opened(&mut self) {
        (self.visible, self.page, self.rest, self.away, self.sel, self.last) = (true, Page::Home, None, None, None, None);
        self.mouse = (-1.0, -1.0);
        self.notice = self.unread.then_some("Your settings file could not be read, so the starter apps are shown. The next change keeps a copy of it.");
        self.retheme();
    }
    pub fn closed(&mut self) {
        (self.visible, self.rest, self.away, self.down, self.grab, self.apps) = (false, None, None, None, None, None);
        unsafe { let _ = KillTimer(Some(self.hwnd), T_ANIM); }
        let pins = &self.set.pins;
        self.icons.retain(|k, _| pins.iter().any(|p| p.location == *k));
        self.gfx.release();
    }
    /// Some(true) opens the shelf and Some(false) closes it.
    pub fn hover(&mut self, over_icon: bool, over_panel: bool) -> Option<bool> {
        if !self.visible {
            if over_icon { return self.rest.is_some_and(|r| r.elapsed().as_millis() >= self.set.hover_ms as u128).then_some(true); }
            self.rest = None;
            unsafe { let _ = KillTimer(Some(self.hwnd), T_HOVER); }
            return None;
        }
        if self.asking || self.page != Page::Home || over_icon || over_panel { self.away = None; return None; }
        (self.away.get_or_insert_with(Instant::now).elapsed().as_millis() >= 300).then_some(false)
    }
    pub fn go(&mut self, page: Page) {
        (self.page, self.sel, self.notice) = (page, None, None);
        if page == Page::Apps { self.search.clear(); self.show_list(false); if self.apps.is_none() { self.list_apps(); } }
        if page == Page::Settings { self.startup = !self.preview && system::startup(); self.knob = self.startup as u8 as f32; }
        self.fx.push(Fx::Place);
        self.dirty();
    }
    pub fn tell(&mut self, english: &'static str) {
        crate::access::announce(self.hwnd, self.t(english));
        self.notice = Some(english);
        self.fx.push(Fx::Place);
    }

    // ------------------------------------------------------------ worker threads

    fn work(&self, name: &str, job: impl FnOnce(&dyn Fn(Answer)) + Send + 'static) -> bool {
        let (tx, hwnd) = (self.tx.clone(), self.hwnd.0 as usize);
        std::thread::Builder::new().name(name.into()).spawn(move || {
            let _com = shell::Com::new();
            job(&|a| if tx.send(a).is_ok() { unsafe { let _ = PostMessageW(Some(HWND(hwnd as *mut _)), crate::WM_REPLY, WPARAM(0), LPARAM(0)); } });
        }).is_ok()
    }
    fn list_apps(&mut self) {
        if self.listing { return; }
        self.apps = None;
        self.filter();
        let preview = self.preview;
        self.listing = self.work("quiet-shelf-apps", move |send| send(Answer::Apps(if preview { sample() } else { shell::catalog() })));
        if !self.listing { self.apps = Some(vec![]); }
    }
    /// Fetches the icons that the last drawing lacked.
    fn fetch(&mut self) {
        let want = self.missing.take();
        if self.fetching || want.is_empty() { return; }
        let size = (40.0 * self.gfx.s).round() as i32;
        self.fetching = self.work("quiet-shelf-icons", move |send| {
            for p in want { let i = shell::icon(&p, size); send(Answer::Icon(p.location, i)); }
            send(Answer::IconsDone);
        });
    }
    pub fn reply(&mut self) {
        while let Ok(a) = self.rx.try_recv() {
            match a {
                Answer::Icon(k, i) => { self.icons.insert(k, i); }
                Answer::IconsDone => self.fetching = false,
                Answer::Apps(v) => { self.listing = false; if self.visible { self.apps = Some(v); self.filter(); } }
            }
        }
        self.dirty();
    }

    // ------------------------------------------------------------ pins and preferences

    fn change(&mut self, f: impl FnOnce(&mut Settings)) -> bool {
        let mut next = self.set.clone();
        f(&mut next);
        if !self.preview && !shell::save_settings(&next, self.unread) { self.tell("Quiet Shelf could not save this change. Move it to a folder you can write to."); return false; }
        (self.set, self.unread) = (next, false);
        if self.notice.take().is_some() { self.fx.push(Fx::Place); }
        true
    }
    fn pin(&mut self, p: Pin) {
        if self.set.can_pin(&p) { self.change(|s| s.pins.push(p)); } else { self.tell("The app is already on the shelf, or the shelf has reached 32 apps."); }
    }
    pub fn browsed(&mut self, p: Pin) {
        if shell::valid_file(&p) { self.pin(p); } else { self.tell("Choose a program on this PC, or a shortcut to one."); }
        self.dirty();
    }
    fn at(&self, p: &Pin) -> Option<usize> { self.set.pins.iter().position(|q| q.same_target(p)) }
    fn move_pin(&mut self, i: usize, to: usize) {
        if to >= self.set.pins.len() || !self.change(|s| s.pins.swap(i, to)) { return; }
        // The keyboard stays with the app that moved.
        if let Some((_, same)) = self.sel.and_then(Act::line) { self.sel = Some(same(to)); self.reveal(to); }
    }

    // ------------------------------------------------------------ the list

    fn show_list(&mut self, pinned: bool) { self.pinned = pinned; self.filter(); }
    fn filter(&mut self) {
        let want = self.search.to_lowercase();
        self.found = self.apps.iter().flatten().enumerate().filter(|(_, a)| a.name.to_lowercase().contains(want.trim())).map(|(i, _)| i).collect();
        (self.scroll, self.goal) = (0.0, 0.0);
    }
    fn len(&self) -> usize { if self.pinned { self.set.pins.len() } else { self.found.len() } }
    fn entry(&self, i: usize) -> Option<&Pin> { if self.pinned { self.set.pins.get(i) } else { self.apps.as_ref()?.get(*self.found.get(i)?) } }
    fn furthest(&self) -> f32 { (self.len() as f32 - LINES as f32).max(0.0) * LINE }
    fn scroll_to(&mut self, y: f32, now: bool) { self.goal = y.clamp(0.0, self.furthest()); if now { self.scroll = self.goal; } self.dirty(); }
    fn reveal(&mut self, i: usize) { let y = i as f32 * LINE; self.scroll_to(self.goal.clamp(y - (LINES - 1) as f32 * LINE, y), false); }
    pub fn wheel(&mut self, notches: f32) { if self.page == Page::Apps { self.scroll_to(self.goal - notches * 3.0 * LINE, false); } }
    fn list(&self) -> Rect { Rect::new(M + 4.0, self.cards()[1].y + 4.0, IN - 8.0, LINES as f32 * LINE) }
    /// The scroll track and its thumb, when there is something to scroll.
    fn bar(&self) -> Option<(Rect, Rect)> {
        if self.page != Page::Apps || self.furthest() == 0.0 { return None; }
        let l = self.list();
        let track = Rect::new(l.right() - 14.0, l.y + 4.0, 14.0, l.h - 8.0);
        let h = (track.h * LINES as f32 / self.len() as f32).max(36.0);
        Some((track, Rect::new(track.x, track.y + (track.h - h) * self.scroll / self.furthest(), track.w, h)))
    }
    fn drag(&mut self, y: f32) {
        if let (Some(hold), Some((track, thumb))) = (self.grab, self.bar()) { self.scroll_to((y - hold - track.y) / (track.h - thumb.h) * self.furthest(), true); }
    }

    // ------------------------------------------------------------ input

    fn run(&mut self, a: Act) {
        match a {
            Act::Open(i) => if let Some(p) = self.set.pins.get(i).cloned() {
                if self.preview { self.fx.push(Fx::Hide); } else { self.fx.push(Fx::Launch(p, "Windows could not open this app. If it was moved or removed, pin it again.")); }
            },
            Act::Go(p) => self.go(p),
            Act::Tab(p) => self.show_list(p),
            Act::Search => {}
            Act::Toggle(i) => if let Some(p) = self.entry(i).cloned() { match self.at(&p) { Some(k) => { self.change(|s| { s.pins.remove(k); }); } None => self.pin(p) } },
            Act::Up(i) => if i > 0 { self.move_pin(i, i - 1); },
            Act::Down(i) => self.move_pin(i, i + 1),
            Act::Remove(i) => if i < self.set.pins.len() && self.change(|s| { s.pins.remove(i); }) {
                if self.sel.is_some() { self.sel = self.set.pins.len().checked_sub(1).map(|n| Act::Remove(i.min(n))); }
                self.scroll_to(self.goal, false);
            },
            Act::Browse => self.fx.push(Fx::Browse(self.t("Pin an app or shortcut"), self.t("Local programs and shortcuts"))),
            Act::Refresh => self.list_apps(),
            Act::Startup => if self.preview || system::set_startup(!self.startup) { self.startup = !self.startup; } else { self.tell("Windows could not change this setting."); },
            Act::Mode(m) => if self.change(|s| s.mode = m) { self.retheme(); },
            Act::Language(l) => if self.change(|s| s.language = l) { self.fx.push(Fx::Place); },
            Act::Hover(ms) => { self.change(|s| s.hover_ms = ms); }
            Act::Github => self.fx.push(Fx::Link("https://github.com/y-alshafai/quiet-shelf", "Could not open GitHub.")),
            Act::Exit => self.fx.push(Fx::Quit),
        }
        self.dirty();
    }
    fn hit(&self, x: f32, y: f32) -> Option<Act> { self.hits.borrow().iter().rev().find(|h| h.r.has(x, y)).map(|h| h.act) }
    fn on_bar(&self, x: f32, y: f32) -> bool { self.bar().is_some_and(|(t, _)| self.m(t).has(x, y)) }
    pub fn moved(&mut self, x: f32, y: f32) {
        let old = (self.hit(self.mouse.0, self.mouse.1), self.on_bar(self.mouse.0, self.mouse.1));
        self.mouse = (x, y);
        self.drag(y);
        if (self.hit(x, y), self.on_bar(x, y)) != old { self.dirty(); }
    }
    pub fn press(&mut self, x: f32, y: f32) {
        self.sel = None;
        if self.on_bar(x, y) && let Some((_, thumb)) = self.bar() {
            // Beside the thumb, the list jumps there first.
            self.grab = Some(if y >= thumb.y && y < thumb.bottom() { y - thumb.y } else { thumb.h / 2.0 });
            self.drag(y);
        } else { self.down = self.hit(x, y); }
        self.dirty();
    }
    pub fn lift(&mut self, x: f32, y: f32) {
        if self.grab.take().is_none() { let d = self.down.take(); if let Some(a) = self.hit(x, y).filter(|a| d == Some(*a)) { self.run(a); } }
        self.dirty();
    }
    /// Typing on the Manage apps page always searches the installed apps.
    pub fn typed(&mut self, c: char) {
        if self.page != Page::Apps || (self.sel.is_some_and(|s| s != Act::Search) && c == ' ') { return; }
        match c { '\u{8}' => { self.search.pop(); } '\u{7f}' => self.search.clear(), c if c.is_control() || self.search.chars().count() >= 60 => return, c => self.search.push(c) }
        self.sel = None;
        self.show_list(false);
        self.dirty();
    }
    pub fn key(&mut self, k: VIRTUAL_KEY) -> bool {
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let side = |k: VIRTUAL_KEY, rtl: bool| (k == VK_RIGHT) != rtl;
        match k {
            VK_ESCAPE => {
                if self.page == Page::Home { self.fx.push(Fx::Hide); } else if self.page == Page::Apps && !self.search.is_empty() { self.search.clear(); self.filter(); self.dirty(); } else { self.go(self.parent()); }
                return true;
            }
            VK_SPACE if self.page == Page::Apps && self.sel.is_none_or(|s| s == Act::Search) => return false, // a space in the search
            VK_RETURN | VK_SPACE => {
                match (self.sel, self.page) { (Some(a), _) => self.run(a), (None, Page::Home) => self.run(Act::Open(0)), (None, Page::Apps) if self.len() > 0 && !self.pinned => self.run(Act::Toggle(0)), _ => {} }
                return true;
            }
            VK_PRIOR | VK_NEXT | VK_HOME | VK_END if self.page == Page::Apps => {
                let page = LINES as f32 * LINE;
                self.scroll_to(match k { VK_PRIOR => self.goal - page, VK_NEXT => self.goal + page, VK_HOME => 0.0, _ => self.furthest() }, false);
                return true;
            }
            VK_TAB | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => {}
            _ => return false,
        }
        let back = if k == VK_TAB { shift } else if matches!(k, VK_LEFT | VK_RIGHT) { !side(k, self.gfx.rtl) } else { k == VK_UP };
        let vertical = matches!(k, VK_UP | VK_DOWN);
        let target = match self.sel {
            None if self.page == Page::Home && !self.set.pins.is_empty() && !back => Some(Act::Open(0)),
            Some(Act::Open(i)) if vertical => { let c = self.columns(); let n = self.set.pins.len(); if back { Some(i.checked_sub(c).map_or(Act::Go(Page::Settings), Act::Open)) } else { Some(Act::Open(if i / c < (n - 1) / c { (i + c).min(n - 1) } else { i })) } }
            Some(a) if vertical => a.line().and_then(|(i, same)| if back { i.checked_sub(1) } else { Some(i + 1).filter(|i| *i < self.len()) }.map(|i| { self.reveal(i); same(i) })),
            _ => None,
        };
        let act = target.or_else(|| {
            let hits = self.hits.borrow();
            let n = hits.len() as i32;
            let i = match self.sel.and_then(|s| hits.iter().position(|h| h.act == s)) { Some(i) => (i as i32 + if back { -1 } else { 1 }).rem_euclid(n.max(1)), None if back => n - 1, None => 0 };
            hits.get(i as usize).map(|h| h.act)
        });
        self.sel = act;
        if let Some(a) = act { crate::access::announce(self.hwnd, &self.name(a)); }
        self.dirty();
        true
    }
    /// What a screen reader says. Lines that are not drawn yet have no hit area to take it from.
    fn name(&self, a: Act) -> String {
        let of = |p: Option<&Pin>| p.map_or("", |p| p.name.as_str()).to_owned();
        match a {
            Act::Open(i) => of(self.set.pins.get(i)),
            Act::Toggle(i) => { let p = self.entry(i); let on = p.is_some_and(|p| self.at(p).is_some()); format!("{}, {}", of(p), self.t(if on { "On the shelf" } else { "Pin to the shelf" })) }
            Act::Up(i) => format!("{}, {}", of(self.entry(i)), self.t("Move up")),
            Act::Down(i) => format!("{}, {}", of(self.entry(i)), self.t("Move down")),
            Act::Remove(i) => format!("{}, {}", of(self.entry(i)), self.t("Remove")),
            a => self.hits.borrow().iter().find(|h| h.act == a).map_or(String::new(), |h| h.name.clone()),
        }
    }
    fn parent(&self) -> Page { if self.page == Page::About { Page::Settings } else { Page::Home } }

    // ------------------------------------------------------------ layout

    pub fn scale(&mut self, s: f32) { if self.gfx.s != s { self.gfx.release(); self.gfx.s = s; self.icons.clear(); } }
    /// Apps to a row of the shelf.
    fn columns(&self) -> usize { match self.set.pins.len() { 0..=12 => 4, 13..=20 => 5, _ => 6 } }
    /// The width of this page. Only a full shelf is wider than the others.
    fn w(&self) -> f32 { if self.page == Page::Home { W + (self.columns() - 4) as f32 * CELL.0 } else { W } }
    /// The size of this page in layout units.
    pub fn measure(&mut self) -> (f32, f32) {
        self.gfx.rtl = self.set.language == Language::Arabic;
        let h = self.cards().last().map_or(TOP, |r| r.bottom()) + M;
        self.size = (self.w(), h);
        self.size
    }
    fn about(&self) -> [&'static str; 3] {
        ["Quiet Shelf keeps up to 32 favourite apps beside the clock. Rest the pointer on its icon, or click it, then choose an app.",
         "Your pins are saved in one file beside the program. Copy that file to take them to another PC.",
         "Everything stays on this PC. There is no account, telemetry or background service."].map(|s| self.t(s))
    }
    /// The glass cards of this page, top to bottom, 8 apart.
    fn cards(&self) -> Vec<Rect> {
        let mut hs = match self.page {
            Page::Home if self.set.pins.is_empty() => vec![180.0],
            Page::Home => vec![self.set.pins.len().div_ceil(self.columns()) as f32 * CELL.1 + 16.0],
            Page::Apps => vec![104.0, LINES as f32 * LINE + 8.0, 60.0],
            Page::Settings => vec![ROW, 228.0, 60.0],
            Page::About => { let text: f32 = self.about().iter().map(|s| self.para_h(s, IN - 2.0 * M) + 10.0).sum(); vec![116.0, text + 14.0, 128.0, 60.0] }
        };
        let w = self.w() - 2.0 * M;
        if let Some(n) = self.notice { hs.push(self.para_h(self.t(n), w - 54.0) + 24.0); }
        let mut y = TOP;
        hs.iter().map(|h| { let r = Rect::new(M, y, w, *h); y += h + GAP; r }).collect()
    }
    fn para_h(&self, s: &str, w: f32) -> f32 { self.gfx.layout(s, SMALL, w, 400.0, Al::Justify, 0).map_or(0.0, |l| self.gfx.size(&l).1.ceil()) }
    fn para(&self, s: &str, x: f32, y: f32, w: f32) -> f32 {
        let Some(l) = self.gfx.layout(s, SMALL, w, 400.0, Al::Justify, 0) else { return 0.0 };
        let r = self.m(Rect::new(x, y, w, 0.0));
        self.gfx.draw(&l, r.x, r.y, self.pal.ink);
        self.gfx.size(&l).1.ceil()
    }

    // ------------------------------------------------------------ drawing

    /// Arabic mirrors every position; text turns by itself.
    fn m(&self, r: Rect) -> Rect { if self.gfx.rtl { Rect::new(self.w() - r.right(), r.y, r.w, r.h) } else { r } }
    fn on(&self, r: Rect) -> bool { self.m(r).has(self.mouse.0, self.mouse.1) }
    /// Makes an area clickable and shows the keyboard focus on it.
    fn add(&self, r: Rect, q: f32, act: Act, name: impl Into<String>) {
        let r = self.m(r);
        if self.sel == Some(act) { self.gfx.stroke(r.inset(-2.0), q + 2.0, self.pal.accent, 2.0); }
        self.hits.borrow_mut().push(Hit { r, act, name: name.into() });
    }
    fn text(&self, s: &str, r: Rect, f: Font, c: Rgba, al: Al) {
        #[cfg(test)]
        if self.gfx.width(s, f) > r.w + 1.0 { tests::CUT.with_borrow_mut(|v| v.push(format!("{s:?} needs {} of {}", self.gfx.width(s, f), r.w))); }
        self.gfx.text(s, self.m(r), f, c, al);
    }
    fn glyph(&self, g: char, r: Rect, c: Rgba) { self.gfx.icon(g, self.m(r), c); }
    fn pill(&self, r: Rect, q: f32) {
        let r = self.m(r);
        self.gfx.fill(Rect::new(r.x, r.y + 1.5, r.w, r.h), q, [0.1, 0.22, 0.42, 0.13]);
        self.gfx.grad(r, q, self.pal.sel_a, self.pal.sel_b);
        self.gfx.stroke(r, q, self.pal.sel_edge, 1.0);
    }
    fn button(&self, r: Rect, g: char, active: bool, act: Act, name: &str) {
        let hot = self.on(r);
        if active { self.pill(r, 12.0); } else if hot { self.gfx.fill(self.m(r), 12.0, self.pal.hover); }
        self.glyph(g, r, if active || hot { self.pal.accent } else { self.pal.ink2 });
        self.add(r, 12.0, act, name);
    }
    /// A labelled button; `main` is the one blue button of a page.
    fn wide(&self, r: Rect, g: Option<char>, s: &str, main: bool, act: Option<Act>) {
        let (p, b) = (&self.pal, self.m(r));
        let ink = if main && act.is_some() { self.gfx.grad(b, 14.0, BLUE[0], BLUE[1]); [1.0; 4] } else { self.pill(r, 14.0); if act.is_some() { p.sel_ink } else { p.ink2 } };
        if act.is_some() && self.on(r) { self.gfx.fill(b, 14.0, if main { [1.0, 1.0, 1.0, 0.14] } else { p.hover }); }
        let tw = self.gfx.width(s, SMALL_B).min(r.w - 48.0);
        let x = r.x + (r.w - tw - if g.is_some() { 24.0 } else { 0.0 }) / 2.0;
        if let Some(g) = g { self.glyph(g, Rect::new(x, r.y, 16.0, r.h), ink); }
        self.text(s, Rect::new(x + if g.is_some() { 24.0 } else { 0.0 }, r.y, tw + 1.0, r.h), SMALL_B, ink, Al::Left);
        if let Some(a) = act { self.add(r, 14.0, a, s); }
    }
    fn segments<T: PartialEq + Copy>(&self, y: f32, title: &'static str, all: [T; 3], now: T, name: impl Fn(T) -> &'static str, act: impl Fn(T) -> Act) {
        let (p, x, w) = (&self.pal, 2.0 * M, IN - 2.0 * M);
        let title = self.t(title);
        self.text(&if self.gfx.rtl { title.into() } else { title.to_uppercase() }, Rect::new(x + 2.0, y, w, 20.0), CAPS, p.ink2, Al::Left);
        let bar = Rect::new(x, y + 24.0, w, 36.0);
        self.gfx.fill(self.m(bar), 12.0, p.field);
        self.gfx.stroke(self.m(bar), 12.0, p.line, 1.0);
        for (i, v) in all.into_iter().enumerate() {
            let r = Rect::new(x + 3.0 + i as f32 * (w - 6.0) / 3.0, y + 27.0, (w - 6.0) / 3.0, 30.0);
            let s = self.t(name(v));
            if v == now { self.pill(r, 9.0); } else if self.on(r) { self.gfx.fill(self.m(r), 9.0, p.hover); }
            self.text(s, r, SMALL_B, if v == now { p.sel_ink } else { p.ink2 }, Al::Center);
            self.add(r, 9.0, act(v), format!("{title}, {s}"));
        }
    }
    /// Slides from off to on.
    fn switch(&self, r: Rect, k: f32) {
        let (g, p, b) = (&self.gfx, &self.pal, self.m(r));
        let k = k.clamp(0.0, 1.0);
        let a = |c: Rgba, f: f32| [c[0], c[1], c[2], c[3] * f];
        g.fill(b, 14.0, a(p.field, 1.0 - k));
        g.stroke(b, 14.0, a(p.ink2, 1.0 - k), 1.5);
        g.grad(b, 14.0, a(BLUE[0], k), a(BLUE[1], k));
        let d = 18.0 + 4.0 * k;
        let along = 5.0 + k * (r.w - 22.0 - 3.0 - 5.0);
        let x = if g.rtl { b.right() - along - d } else { b.x + along };
        let ink = std::array::from_fn(|i| p.ink2[i] + (1.0 - p.ink2[i]) * k);
        g.fill(Rect::new(x, b.mid() - d / 2.0, d, d), d / 2.0, ink);
    }
    /// A small round button inside a list line.
    fn tool(&self, r: Rect, g: char, live: bool, act: Act) {
        let hot = live && self.on(r);
        if hot { self.pill(r, 10.0); }
        let c = if !live { [self.pal.ink2[0], self.pal.ink2[1], self.pal.ink2[2], 0.35] } else if hot { self.pal.accent } else { self.pal.ink2 };
        self.glyph(g, r, c);
        self.add(r, 10.0, act, self.name(act));
    }
    fn app_icon(&self, p: &Pin, r: Rect) {
        match self.icons.get(&p.location) {
            Some(Some(i)) => self.gfx.image(i, self.m(r)),
            Some(None) => self.glyph('\u{e71d}', r, self.pal.ink2),
            None => self.missing.borrow_mut().push(p.clone()),
        }
    }
    /// Moves the switch and the list towards their goals; the timer runs only while something moves.
    fn animate(&mut self) {
        let dt = self.last.replace(Instant::now()).map_or(0.016, |t| t.elapsed().as_secs_f32()).min(0.05);
        let k = if system::motion() { 1.0 - (-dt * 18.0).exp() } else { 1.0 };
        let mut moving = false;
        for (v, to, near) in [(&mut self.knob, self.startup as u8 as f32, 0.01), (&mut self.scroll, self.goal, 0.5)] {
            *v += (to - *v) * k;
            if (to - *v).abs() < near { *v = to; } else { moving = true; }
        }
        unsafe { if moving { SetTimer(Some(self.hwnd), T_ANIM, 15, None); } else { let _ = KillTimer(Some(self.hwnd), T_ANIM); self.last = None; } }
    }

    pub fn paint(&mut self, dc: HDC) {
        self.animate();
        let cards = self.cards();
        let panels: Vec<Panel> = cards.iter().map(|r| Panel { r: *r, radius: 20.0, body: self.pal.body }).collect();
        let s = self.gfx.s;
        let px = ((self.size.0 * s).round() as usize, (self.size.1 * s).round() as usize);
        if self.gfx.begin(px.0, px.1, &self.pal.look, &panels, self.pal.solid).is_err() { return; }
        self.hits.borrow_mut().clear();
        self.missing.borrow_mut().clear();
        if self.pal.solid.is_some() { for r in &cards { self.gfx.stroke(*r, 20.0, self.pal.line, 1.0); } }
        self.draw_head();
        match self.page {
            Page::Home => self.draw_home(cards[0]),
            Page::Apps => self.draw_apps(&cards),
            Page::Settings => self.draw_settings(&cards),
            Page::About => self.draw_about(&cards),
        }
        if let Some(n) = self.notice {
            let r = cards[cards.len() - 1];
            self.glyph('\u{e7ba}', Rect::new(r.x + 12.0, r.y, 20.0, r.h), self.pal.danger);
            self.para(self.t(n), r.x + 42.0, r.y + 12.0, r.w - 54.0);
        }
        let _ = self.gfx.end(dc);
        self.fetch();
    }
    fn mark(&self, r: Rect) {
        let (r, k) = (self.m(r), r.w / 240.0);
        self.gfx.fill(r, 60.0 * k, hex(0x2f6fdf, 1.0));
        for (x, y) in [(52.0, 52.0), (128.0, 52.0), (52.0, 128.0), (128.0, 128.0)] { self.gfx.fill(Rect::new(r.x + x * k, r.y + y * k, 60.0 * k, 60.0 * k), 18.0 * k, [1.0; 4]); }
    }
    fn draw_head(&self) {
        let title = |s: &str, x: f32, w: f32| self.text(s, Rect::new(x, 14.0, w, 36.0), TITLE, self.pal.ink, Al::Left);
        if self.page == Page::Home {
            let w = self.w();
            self.mark(Rect::new(2.0 * M, 14.0, 36.0, 36.0));
            title("Quiet Shelf", 76.0, 190.0);
            self.button(Rect::new(w - M - 80.0, 14.0, 36.0, 36.0), '\u{e70f}', false, Act::Go(Page::Apps), self.t("Manage apps"));
            self.button(Rect::new(w - M - 36.0, 14.0, 36.0, 36.0), '\u{e713}', false, Act::Go(Page::Settings), self.t("Settings"));
        } else {
            self.button(Rect::new(M, 14.0, 36.0, 36.0), if self.gfx.rtl { '\u{e72a}' } else { '\u{e72b}' }, false, Act::Go(self.parent()), self.t("Back"));
            title(self.t(match self.page { Page::Apps => "Manage apps", Page::About => "About", _ => "Settings" }), 60.0, W - 60.0 - M);
        }
    }
    fn draw_home(&self, c: Rect) {
        if self.set.pins.is_empty() {
            self.glyph('\u{e71d}', Rect::new(c.x, c.y + 28.0, c.w, 28.0), self.pal.accent);
            self.text(self.t("Your shelf is empty"), Rect::new(c.x, c.y + 64.0, c.w, 24.0), BOLD, self.pal.ink, Al::Center);
            self.wide(Rect::new(c.x + 52.0, c.bottom() - 68.0, c.w - 104.0, 44.0), Some('\u{e710}'), self.t("Manage apps"), true, Some(Act::Go(Page::Apps)));
            return;
        }
        let cols = self.columns();
        for (i, p) in self.set.pins.iter().enumerate() {
            let r = Rect::new(c.x + 8.0 + (i % cols) as f32 * CELL.0, c.y + 8.0 + (i / cols) as f32 * CELL.1, CELL.0, CELL.1).inset(2.0);
            let hot = self.on(r);
            if hot { self.pill(r, 14.0); }
            self.app_icon(p, Rect::new(r.x + r.w / 2.0 - 20.0, r.y + 8.0, 40.0, 40.0));
            if let Some(l) = self.gfx.layout(&p.name, SMALL, r.w - 6.0, 32.0, Al::Center, 2) { let b = self.m(r); self.gfx.draw(&l, b.x + 3.0, b.y + 51.0, if hot { self.pal.sel_ink } else { self.pal.ink }); }
            self.add(r, 14.0, Act::Open(i), p.name.as_str());
        }
    }
    fn draw_apps(&self, c: &[Rect]) {
        let (p, x, w) = (&self.pal, 2.0 * M, IN - 2.0 * M);
        let bar = Rect::new(x, c[0].y + M, w, 36.0);
        self.gfx.fill(self.m(bar), 12.0, p.field);
        self.gfx.stroke(self.m(bar), 12.0, p.line, 1.0);
        for (i, v) in [false, true].into_iter().enumerate() {
            let r = Rect::new(x + 3.0 + i as f32 * (w - 6.0) / 2.0, bar.y + 3.0, (w - 6.0) / 2.0, 30.0);
            let s = self.t(if v { "Pinned" } else { "All apps" });
            if v == self.pinned { self.pill(r, 9.0); } else if self.on(r) { self.gfx.fill(self.m(r), 9.0, p.hover); }
            self.text(s, r, SMALL_B, if v == self.pinned { p.sel_ink } else { p.ink2 }, Al::Center);
            self.add(r, 9.0, Act::Tab(v), s);
        }
        let f = Rect::new(x, bar.bottom() + 8.0, w, 36.0);
        if self.pinned {
            self.text(&self.t("{0} of 32 pinned").replace("{0}", &self.set.pins.len().to_string()), f, SMALL, p.ink2, Al::Center);
        } else {
            self.gfx.fill(self.m(f), 12.0, p.field);
            self.gfx.stroke(self.m(f), 12.0, p.accent, 1.5);
            self.glyph('\u{e721}', Rect::new(f.x + 10.0, f.y, 20.0, f.h), p.accent);
            // The end of a long search stays in view.
            let (r, full) = (Rect::new(f.x + 40.0, f.y, f.w - 54.0, f.h), self.gfx.width(&self.search, BODY));
            let (b, off) = (self.m(r), (full + 4.0 - r.w).max(0.0));
            self.gfx.clip(b);
            let wide = r.w + off;
            if let Some(l) = self.gfx.layout(&self.search, BODY, wide, r.h, Al::Left, 1) { self.gfx.draw(&l, if self.gfx.rtl { b.x } else { b.x - off }, b.y, p.ink); }
            let caret = (full - off).max(0.0);
            self.gfx.fill(Rect::new(if self.gfx.rtl { b.right() - caret - 3.0 } else { b.x + caret + 1.0 }, b.mid() - 9.0, 2.0, 18.0), 1.0, p.accent);
            self.gfx.unclip();
            self.add(f, 12.0, Act::Search, format!("{} {}", self.t("Search"), self.search));
        }
        self.draw_list();
        let b = c[2].inset(8.0);
        self.wide(Rect::new(b.x, b.y, b.w - 52.0, b.h), Some('\u{e8e5}'), self.t("Browse…"), false, Some(Act::Browse));
        let r = Rect::new(b.right() - 44.0, b.y, 44.0, 44.0);
        self.pill(r, 14.0);
        if self.on(r) { self.gfx.fill(self.m(r), 14.0, p.hover); }
        self.glyph('\u{e72c}', r, p.sel_ink);
        self.add(r, 14.0, Act::Refresh, self.t("Refresh"));
    }
    fn draw_list(&self) {
        let (p, l) = (&self.pal, self.list());
        if self.len() == 0 {
            let s = match &self.apps { _ if self.pinned => "Your shelf is empty", None => "Loading apps…", Some(v) if v.is_empty() => "Windows did not list any apps.", _ => "No matching apps" };
            self.text(self.t(s), l, BODY, p.ink2, Al::Center);
            return;
        }
        let bar = self.bar();
        let right = l.right() - if bar.is_some() { 16.0 } else { 4.0 };
        let over = self.on(l) && self.grab.is_none();
        self.gfx.clip(self.m(l));
        let first = (self.scroll / LINE) as usize;
        for i in first..self.len().min(first + LINES + 1) {
            let Some(a) = self.entry(i) else { continue };
            let r = Rect::new(l.x, l.y + i as f32 * LINE - self.scroll, right - l.x, LINE);
            // Only what shows can be clicked.
            let seen = Rect::new(r.x, r.y.max(l.y), r.w, r.bottom().min(l.bottom()) - r.y.max(l.y));
            if seen.h < 12.0 { continue; }
            let hot = over && self.on(seen);
            if hot { self.gfx.fill(self.m(r.inset(2.0)), 12.0, p.hover); }
            self.app_icon(a, Rect::new(r.x + 10.0, r.mid() - 14.0, 28.0, 28.0));
            let tools = if self.pinned { 3.0 } else { 1.0 } * 32.0;
            let name = Rect::new(r.x + 50.0, r.y, r.w - 50.0 - tools - 12.0, r.h);
            self.gfx.text(&a.name, self.m(name), BODY, p.ink, Al::Left);
            let tool = |k: f32| Rect::new(r.right() - 6.0 - (3.0 - k) * 32.0, r.mid() - 16.0, 32.0, 32.0);
            if self.pinned {
                self.tool(tool(0.0), '\u{e74a}', i > 0, Act::Up(i));
                self.tool(tool(1.0), '\u{e74b}', i + 1 < self.len(), Act::Down(i));
                self.tool(tool(2.0), '\u{e711}', true, Act::Remove(i));
            } else {
                let (b, on) = (tool(2.0).inset(2.0), self.at(a).is_some());
                if on { self.gfx.grad(self.m(b), 10.0, BLUE[0], BLUE[1]); } else if hot { self.pill(b, 10.0); }
                self.glyph(if on { '\u{e73e}' } else { '\u{e718}' }, b, if on { [1.0; 4] } else if hot { p.accent } else { p.ink2 });
                self.add(seen.inset(2.0), 12.0, Act::Toggle(i), self.name(Act::Toggle(i)));
            }
        }
        self.gfx.unclip();
        if let Some((track, thumb)) = bar {
            let wide = if self.grab.is_some() || self.on(track) { 8.0 } else { 4.0 };
            let c = if self.grab.is_some() { p.accent } else { [p.ink2[0], p.ink2[1], p.ink2[2], 0.55] };
            self.gfx.fill(self.m(Rect::new(thumb.x + (thumb.w - wide) / 2.0, thumb.y, wide, thumb.h)), wide / 2.0, c);
        }
    }
    fn draw_settings(&self, c: &[Rect]) {
        let (p, r) = (&self.pal, Rect::new(M + 4.0, c[0].y, IN - 8.0, ROW));
        let (title, state) = (self.t("Start with Windows"), self.t(if self.startup { "On" } else { "Off" }));
        if self.on(r) { self.gfx.fill(self.m(r.inset(2.0)), 14.0, p.hover); }
        let tile = Rect::new(2.0 * M, r.mid() - 20.0, 40.0, 40.0);
        self.gfx.fill(self.m(tile), 12.0, p.field);
        self.gfx.stroke(self.m(tile), 12.0, p.line, 1.0);
        let on = self.knob;
        if on > 0.0 { let c = |c: Rgba| [c[0], c[1], c[2], on]; self.gfx.grad(self.m(tile), 12.0, c(BLUE[0]), c(BLUE[1])); }
        self.glyph('\u{e7e8}', tile, std::array::from_fn(|i| p.ink2[i] + (1.0 - p.ink2[i]) * on));
        let x = tile.right() + 12.0;
        self.text(title, Rect::new(x, r.mid() - 20.0, 210.0, 21.0), BOLD, p.ink, Al::Left);
        self.text(state, Rect::new(x, r.mid() + 1.0, 210.0, 18.0), SMALL, p.ink2, Al::Left);
        self.switch(Rect::new(W - 2.0 * M - 48.0, r.mid() - 14.0, 48.0, 28.0), on);
        self.add(r.inset(2.0), 14.0, Act::Startup, format!("{title}, {state}"));

        let y = c[1].y + M;
        self.segments(y, "Theme", [Mode::System, Mode::Light, Mode::Dark], self.set.mode, |m| ["System", "Light", "Dark"][m as usize], Act::Mode);
        self.segments(y + 72.0, "Language", [Language::English, Language::French, Language::Arabic], self.set.language, |l| ["English", "Français", "العربية"][l as usize], Act::Language);
        self.segments(y + 144.0, "Open the shelf", HOVER_DELAYS, self.set.hover_ms, |ms| match ms { 0 => "Click only", 220 => "Quick hover", _ => "Longer hover" }, Act::Hover);
        let b = c[2].inset(8.0);
        let w = (b.w - 8.0) / 2.0;
        self.wide(Rect::new(b.x, b.y, w, b.h), Some('\u{e946}'), self.t("About"), false, Some(Act::Go(Page::About)));
        self.wide(Rect::new(b.x + w + 8.0, b.y, w, b.h), Some('\u{e7e8}'), self.t("Exit"), false, Some(Act::Exit));
    }
    fn draw_about(&self, c: &[Rect]) {
        let p = &self.pal;
        self.mark(Rect::new(W / 2.0 - 24.0, c[0].y + 14.0, 48.0, 48.0));
        self.text("Quiet Shelf", Rect::new(c[0].x, c[0].y + 66.0, IN, 24.0), TITLE, p.ink, Al::Center);
        self.text(self.t("Version 1.0"), Rect::new(c[0].x, c[0].y + 90.0, IN, 18.0), SMALL, p.ink2, Al::Center);
        let mut y = c[1].y + M;
        for s in self.about() { y += self.para(s, 2.0 * M, y, IN - 2.0 * M) + 10.0; }
        for (i, (g, s)) in [('\u{e77b}', "Built by Yamen Alshafai"), ('\u{e943}', "Written in Rust"), ('\u{e950}', "100% native ARM64"), ('\u{e8a7}', "Open source, MIT License")].into_iter().enumerate() {
            let r = Rect::new(2.0 * M, c[2].y + 8.0 + i as f32 * 28.0, IN - 2.0 * M, 28.0);
            self.glyph(g, Rect::new(r.x, r.y, 20.0, r.h), p.accent);
            self.text(self.t(s), Rect::new(r.x + 32.0, r.y, r.w - 32.0, r.h), SMALL_B, p.ink, Al::Left);
        }
        self.wide(c[3].inset(8.0), Some('\u{e71b}'), self.t("Quiet Shelf on GitHub"), true, Some(Act::Github));
    }
}

/// Standard Windows apps for the test shelf, so that it never shows what is installed here.
fn sample() -> Vec<Pin> {
    let mut v = Settings::starter().pins;
    for (name, location) in [("Camera", "Microsoft.WindowsCamera_8wekyb3d8bbwe!App"), ("Character Map", r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\charmap.exe"), ("Command Prompt", r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\cmd.exe"),
        ("Control Panel", "Microsoft.Windows.ControlPanel"), ("Media Player", "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), ("Microsoft Edge", "MSEdge"), ("Microsoft Store", "Microsoft.WindowsStore_8wekyb3d8bbwe!App"),
        ("Photos", "Microsoft.Windows.Photos_8wekyb3d8bbwe!App"), ("Settings", "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel"), ("Snipping Tool", "Microsoft.ScreenSketch_8wekyb3d8bbwe!App"),
        ("Sound Recorder", "Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe!App"), ("Task Manager", r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\Taskmgr.exe")] {
        v.push(Pin { name: name.into(), location: location.into(), target: crate::model::Target::Shell });
    }
    v.sort_by_key(|p| p.name.to_lowercase());
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MAX_PINS;
    use windows::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC};
    thread_local! { pub static CUT: RefCell<Vec<String>> = RefCell::default(); }

    fn many(n: usize) -> Vec<Pin> { (0..n).map(|i| Pin { name: format!("App {i:02}"), location: format!("Test.App{i}!App"), target: crate::model::Target::Shell }).collect() }
    fn app() -> App {
        let mut a = App::new(HWND::default(), true).unwrap();
        a.pal.solid = Some(0xffffff); // the glass itself is not measured here
        a.fetching = true; // no icons
        a
    }
    fn draw(a: &mut App) {
        let dc = unsafe { CreateCompatibleDC(None) };
        a.measure();
        a.paint(dc);
        a.scroll = a.goal;
        a.paint(dc);
        unsafe { let _ = DeleteDC(dc); }
    }

    /// Paints every page in every language, for shelves from empty to full: nothing is cut off, everything
    /// clickable is inside the panel, equal things have equal sizes, and Arabic is the exact mirror image.
    #[test]
    fn every_page_fits_and_lines_up() {
        let mut a = app();
        for n in [0, 1, 6, 12, 13, 20, 21, 32] {
            a.set.pins = many(n);
            for (page, pinned) in [(Page::Home, false), (Page::Apps, false), (Page::Apps, true), (Page::Settings, false), (Page::About, false)] {
                for apps in [None, Some(vec![]), Some(many(60))] {
                    let mut plain: Vec<Rect> = vec![];
                    for l in [Language::English, Language::French, Language::Arabic] {
                        for note in [None, Some("Windows could not open this app. If it was moved or removed, pin it again."), Some("Your settings file could not be read, so the starter apps are shown. The next change keeps a copy of it.")] {
                            (a.page, a.pinned, a.apps, a.notice, a.set.language) = (page, pinned, apps.clone(), note, l);
                            a.filter();
                            draw(&mut a);
                            let cut = CUT.take();
                            assert!(cut.is_empty(), "{page:?} {l:?} {n}: {cut:?}");
                            let (w, cards) = (a.w(), a.cards());
                            assert!(cards.windows(2).all(|c| (c[1].y - c[0].bottom() - GAP).abs() < 0.01));
                            assert!(cards.iter().all(|c| c.x == M && c.right() == w - M));
                            assert_eq!(cards.last().unwrap().bottom() + M, a.size.1);
                            let hits: Vec<Rect> = a.hits.borrow().iter().map(|h| h.r).collect();
                            assert!(hits.len() >= 2, "nothing was drawn");
                            for r in &hits { assert!(r.x >= M && r.right() <= w - M && r.y >= M && r.bottom() <= a.size.1 - M, "{page:?} {r:?}"); assert!(r.h >= 30.0 && r.w >= 32.0, "{r:?}"); }
                            assert!(a.hits.borrow().iter().all(|h| !h.name.is_empty()));
                            for (i, h) in a.hits.borrow().iter().enumerate() { for k in &a.hits.borrow()[..i] { assert!(h.r.right() <= k.r.x + 0.01 || k.r.right() <= h.r.x + 0.01 || h.r.bottom() <= k.r.y + 0.01 || k.r.bottom() <= h.r.y + 0.01, "{:?} covers {:?}", h.act, k.act); } }
                            if page != Page::About && note.is_none() {
                                if l == Language::English { plain = hits; } else if l == Language::Arabic {
                                    assert_eq!(plain.len(), hits.len());
                                    for (e, r) in plain.iter().zip(&hits) { assert!((w - e.right() - r.x).abs() < 0.01 && e.y == r.y && e.w == r.w); }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn pinning_moving_and_removing() {
        let mut a = app();
        a.set.pins = many(3);
        (a.page, a.apps) = (Page::Apps, Some(many(60)));
        for c in "app 3".chars() { a.typed(c); }
        assert_eq!(a.len(), 10);
        a.run(Act::Toggle(0)); // App 30
        assert_eq!(a.set.pins.last().unwrap().name, "App 30");
        a.run(Act::Toggle(0));
        assert_eq!(a.set.pins.len(), 3);
        a.run(Act::Tab(true));
        a.sel = Some(Act::Down(0));
        a.run(Act::Down(0));
        assert_eq!((a.set.pins[1].name.as_str(), a.sel), ("App 00", Some(Act::Down(1))));
        a.run(Act::Up(0));
        a.run(Act::Down(2));
        assert_eq!(a.set.pins.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["App 01", "App 00", "App 02"], "the ends stay put");
        a.run(Act::Remove(1));
        assert_eq!(a.set.pins.len(), 2);
        a.set.pins = many(MAX_PINS);
        a.run(Act::Tab(false));
        a.typed('\u{7f}');
        a.run(Act::Toggle(40));
        assert!(a.set.pins.len() == MAX_PINS && a.notice.is_some(), "a full shelf says so");
    }

    #[test]
    fn scrolling_reaches_both_ends() {
        let mut a = app();
        (a.page, a.apps) = (Page::Apps, Some(many(200)));
        a.filter();
        for l in [Language::English, Language::Arabic] {
            a.set.language = l;
            a.scroll_to(0.0, true);
            draw(&mut a);
            let (track, thumb) = a.bar().unwrap();
            let x = a.m(track).x + 5.0;
            a.press(x, thumb.y + 3.0);
            assert!(a.grab.is_some());
            a.moved(-300.0, 5000.0); // a hand that drifts keeps its hold
            assert_eq!(a.scroll, a.furthest());
            draw(&mut a);
            assert!(a.hits.borrow().iter().any(|h| h.act == Act::Toggle(199)));
            a.moved(x, -5000.0);
            assert_eq!(a.scroll, 0.0);
            a.lift(x, 0.0);
            assert!(a.grab.is_none());
        }
        // Down goes from line to line past the visible end.
        a.sel = Some(Act::Toggle(0));
        for _ in 0..20 { a.key(VK_DOWN); }
        assert_eq!(a.sel, Some(Act::Toggle(20)));
        assert_eq!(a.goal, 14.0 * LINE);
    }

    #[test]
    fn arrows_follow_the_grid() {
        let mut a = app();
        a.set.pins = many(6);
        draw(&mut a);
        let mut to = |k| { a.key(k); a.sel };
        assert_eq!(to(VK_DOWN), Some(Act::Open(0)));
        assert_eq!(to(VK_RIGHT), Some(Act::Open(1)));
        assert_eq!(to(VK_DOWN), Some(Act::Open(5)));
        assert_eq!(to(VK_DOWN), Some(Act::Open(5)));
        assert_eq!(to(VK_UP), Some(Act::Open(1)));
        assert_eq!(to(VK_UP), Some(Act::Go(Page::Settings)));
    }
}
