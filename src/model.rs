use std::fmt::Write as _;

pub const MAX_PINS: usize = 32;
pub const HOVER_DELAYS: [u32; 3] = [220, 450, 0];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Family {
    #[default]
    StoneGray,
    NightSky,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    System,
    Light,
    #[default]
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    French,
    Arabic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Shell,
    File,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub name: String,
    pub location: String,
    pub target: Target,
}

impl App {
    pub fn file(&self) -> bool {
        self.target == Target::File || local_path(&self.location)
    }

    pub fn valid_target(&self) -> bool {
        if self.file() {
            local_path(&self.location)
                && (has_extension(&self.location, ".exe") || has_extension(&self.location, ".lnk"))
        } else {
            valid_components(&self.location)
        }
    }

    pub fn same_target(&self, other: &Self) -> bool {
        self.file() == other.file() && self.location.to_lowercase() == other.location.to_lowercase()
    }
}

pub fn has_extension(path: &str, suffix: &str) -> bool {
    path.len() > suffix.len()
        && path
            .get(path.len() - suffix.len()..)
            .is_some_and(|end| end.eq_ignore_ascii_case(suffix))
}

fn valid_components(path: &str) -> bool {
    !path
        .chars()
        .any(|ch| ch.is_control() || matches!(ch, '/' | ':' | '"' | '<' | '>' | '|' | '?' | '*'))
        && path
            .split('\\')
            .all(|part| !part.is_empty() && !part.ends_with(['.', ' ']))
}

pub fn local_path(path: &str) -> bool {
    matches!(path.as_bytes(), [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic())
        && (path.len() == 3 || valid_components(&path[3..]))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub pins: Vec<App>,
    pub family: Family,
    pub mode: Mode,
    pub language: Language,
    pub hover_ms: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            pins: Vec::new(),
            family: Family::default(),
            mode: Mode::default(),
            language: Language::default(),
            hover_ms: 220,
        }
    }
}

impl Settings {
    pub fn starter() -> Self {
        Self {
            pins: [
                ("File Explorer", "Microsoft.Windows.Explorer"),
                ("Notepad", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App"),
                (
                    "Calculator",
                    "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
                ),
                ("Paint", "Microsoft.Paint_8wekyb3d8bbwe!App"),
                ("Clock", "Microsoft.WindowsAlarms_8wekyb3d8bbwe!App"),
                ("Terminal", "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"),
            ]
            .map(|(name, location)| App {
                name: name.into(),
                location: location.into(),
                target: Target::Shell,
            })
            .into(),
            ..Self::default()
        }
    }

    pub fn can_pin(&self, app: &App) -> bool {
        self.pins.len() < MAX_PINS
            && !app.name.is_empty()
            && app.name.encode_utf16().count() <= 512
            && !app.name.chars().any(char::is_control)
            && app.location.encode_utf16().count() <= 32767
            && app.valid_target()
            && !self.pins.iter().any(|pin| pin.same_target(app))
    }

    pub fn serialize(&self) -> String {
        let family = match self.family {
            Family::StoneGray => "stone-gray",
            Family::NightSky => "night-sky",
        };
        let mode = match self.mode {
            Mode::System => "system",
            Mode::Light => "light",
            Mode::Dark => "dark",
        };
        let language = match self.language {
            Language::English => "en",
            Language::French => "fr",
            Language::Arabic => "ar",
        };
        let mut output = format!(
            "QuietShelf 4\n{family} {mode} {} {language}\n",
            self.hover_ms
        );
        for app in &self.pins {
            let target = match app.target {
                Target::Shell => "shell",
                Target::File => "file",
            };
            let _ = writeln!(
                output,
                "{target} {} {}",
                quote(&app.name),
                quote(&app.location)
            );
        }
        output
    }

    pub fn deserialize(input: &str) -> Option<Self> {
        let mut input = input.trim_start_matches('\u{feff}');
        if token(&mut input)? != "QuietShelf" {
            return None;
        }
        let version = token(&mut input)?;
        let mut settings = Self::default();
        if version == "4" {
            settings.family = match token(&mut input)? {
                "stone-gray" => Family::StoneGray,
                "night-sky" => Family::NightSky,
                _ => return None,
            };
        }
        let mode = token(&mut input)?;
        settings.mode = match (version, mode) {
            ("1", "grid" | "orbit") => Mode::Dark,
            ("2" | "3", "greenish-dark") => Mode::Dark,
            ("2" | "3" | "4", "dark") => Mode::Dark,
            ("2" | "3" | "4", "light") => Mode::Light,
            ("2" | "3" | "4", "system") => Mode::System,
            _ => return None,
        };
        settings.hover_ms = token(&mut input)?
            .parse()
            .ok()
            .filter(|v| HOVER_DELAYS.contains(v))?;
        if matches!(version, "3" | "4") {
            settings.language = match token(&mut input)? {
                "en" => Language::English,
                "fr" => Language::French,
                "ar" => Language::Arabic,
                _ => return None,
            };
        }
        while let Some(kind) = token(&mut input) {
            let target = match kind {
                "shell" => Target::Shell,
                "file" => Target::File,
                _ => return None,
            };
            let app = App {
                target,
                name: field(&mut input)?,
                location: field(&mut input)?,
            };
            if !app.valid_target() {
                continue;
            }
            if !settings.can_pin(&app) {
                return None;
            }
            settings.pins.push(app);
        }
        Some(settings)
    }
}

fn token<'a>(input: &mut &'a str) -> Option<&'a str> {
    *input = input.trim_start();
    if input.is_empty() {
        return None;
    }
    let (word, rest) = input.split_at(input.find(char::is_whitespace).unwrap_or(input.len()));
    *input = rest;
    Some(word)
}

fn field(input: &mut &str) -> Option<String> {
    *input = input.trim_start();
    let Some(quoted) = input.strip_prefix('"') else {
        return token(input).map(str::to_owned);
    };
    let mut value = String::new();
    let mut escaped = false;
    for (offset, ch) in quoted.char_indices() {
        if escaped {
            value.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            *input = &quoted[offset + 1..];
            return Some(value);
        } else {
            value.push(ch);
        }
    }
    None
}

fn quote(value: &str) -> String {
    let mut text = String::from("\"");
    for ch in value.chars() {
        if ch == '"' || ch == '\\' {
            text.push('\\');
        }
        text.push(ch);
    }
    text.push('"');
    text
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(self) -> i32 {
        self.y + self.h
    }
    pub fn inset(self, padding: i32) -> Self {
        Self::new(
            self.x + padding,
            self.y + padding,
            (self.w - 2 * padding).max(0),
            (self.h - 2 * padding).max(0),
        )
    }
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn mirrored(self, width: i32, rtl: bool) -> Self {
        if rtl {
            Self::new(width - self.right(), self.y, self.w, self.h)
        } else {
            self
        }
    }
}

#[derive(Debug)]
pub struct Grid {
    pub width: i32,
    pub height: i32,
    pub columns: i32,
    pub tile_w: i32,
    pub tile_h: i32,
    padding: i32,
    gap: i32,
    count: i32,
}

impl Grid {
    pub fn fit(count: usize, work_w: i32, work_h: i32) -> Self {
        let count = count.min(MAX_PINS) as i32;
        let (padding, gap) = (12.min(work_w / 8).min(work_h / 8), 4);
        let desired = match count {
            0..=4 => count.max(1),
            5..=10 => (count + 1) / 2,
            11..=18 => 6,
            _ => 8,
        };
        let available = (work_w - 2 * padding).max(1);
        let columns = desired.min(((available + gap) / 44).max(1));
        let rows = ((count + columns - 1) / columns).max(1);
        let tile_w = ((available - (columns - 1) * gap) / columns).clamp(1, 68);
        let tile_h = ((work_h - 2 * padding - (rows - 1) * gap) / rows).clamp(1, 56);
        let width = (columns * tile_w + (columns - 1) * gap + 2 * padding)
            .max(230)
            .min(work_w);
        let height = (2 * padding + rows * tile_h + (rows - 1) * gap).min(work_h);
        Self {
            width,
            height,
            columns,
            tile_w,
            tile_h,
            padding,
            gap,
            count,
        }
    }

    pub fn tile(&self, index: usize, rtl: bool) -> Rect {
        let i = index as i32;
        let row = i / self.columns;
        let occupied = self.columns.min(self.count - row * self.columns);
        let row_width = occupied * self.tile_w + (occupied - 1) * self.gap;
        Rect::new(
            (self.width - row_width) / 2 + i % self.columns * (self.tile_w + self.gap),
            self.padding + row * (self.tile_h + self.gap),
            self.tile_w,
            self.tile_h,
        )
        .mirrored(self.width, rtl)
    }
}

pub fn position(screen: Rect, work: Rect, icon: Rect, width: i32, height: i32, gap: i32) -> Rect {
    let (x, y) = (icon.x + icon.w / 2, icon.y + icon.h / 2);
    let mut left = x - width / 2;
    let mut top = work.bottom().min(icon.y) - height - gap;
    if work.y > screen.y && y < work.y {
        top = work.y.max(icon.bottom()) + gap;
    } else if work.x > screen.x && x < work.x {
        left = work.x.max(icon.right()) + gap;
        top = y - height / 2;
    } else if work.right() < screen.right() && x >= work.right() {
        left = work.right().min(icon.x) - width - gap;
        top = y - height / 2;
    } else if top < work.y && icon.bottom() + height + gap <= work.bottom() {
        top = icon.bottom() + gap;
    }
    Rect::new(
        left.clamp(work.x + gap, (work.right() - width - gap).max(work.x + gap)),
        top.clamp(
            work.y + gap,
            (work.bottom() - height - gap).max(work.y + gap),
        ),
        width,
        height,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrate_and_round_trip() {
        let old = "QuietShelf 3\nlight 450 ar\nshell \"حاسبة\" \"Local.Calculator!App\"\nfile \"Local App\" \"C:\\\\Test\\\\App.lnk\"\n";
        let mut settings = Settings::deserialize(old).unwrap();
        assert_eq!(
            (settings.family, settings.mode, settings.language),
            (Family::StoneGray, Mode::Light, Language::Arabic)
        );
        assert_eq!(settings.pins.len(), 2);
        settings.family = Family::NightSky;
        assert_eq!(Settings::deserialize(&settings.serialize()), Some(settings));
        assert!(Settings::deserialize("QuietShelf 1\norbit 220\n").is_some());
        assert!(Settings::deserialize("QuietShelf 2\ngreenish-dark 0\n").is_some());
    }

    #[test]
    fn external_paths_are_excluded() {
        for path in [
            r"\\server\app.exe",
            r"C:\a\..\app.exe",
            r"C:\app.exe:payload",
            "https://example.com",
            "file:test",
        ] {
            assert!(
                !App {
                    name: "Invalid".into(),
                    location: path.into(),
                    target: Target::Shell
                }
                .valid_target()
            );
        }
        assert!(local_path(r"E:\Mon dossier\App.EXE"));
    }

    #[test]
    fn grid_stays_on_screen_and_mirrors() {
        for count in 1..=MAX_PINS {
            for width in [240, 450, 1080] {
                let grid = Grid::fit(count, width, 420);
                for index in 0..count {
                    let tile = grid.tile(index, false);
                    assert!(
                        tile.x >= 0 && tile.right() <= grid.width && tile.bottom() <= grid.height
                    );
                    assert_eq!(grid.tile(index, true).right(), grid.width - tile.x);
                }
            }
        }
        let result = position(
            Rect::new(-1200, 0, 1200, 800),
            Rect::new(-1200, 0, 1200, 760),
            Rect::new(-60, 760, 20, 40),
            500,
            300,
            6,
        );
        assert!(result.x >= -1200 && result.right() <= 0 && result.bottom() < 760);
    }
}
