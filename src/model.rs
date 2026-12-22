use std::fmt::Write as _;

pub const MAX_PINS: usize = 32;
pub const HOVER_DELAYS: [u32; 3] = [220, 450, 0];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    System,
    Light,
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
pub struct Pin {
    pub name: String,
    pub location: String,
    pub target: Target,
}

impl Pin {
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
    pub pins: Vec<Pin>,
    pub mode: Mode,
    pub language: Language,
    pub hover_ms: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            pins: Vec::new(),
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
            .map(|(name, location)| Pin {
                name: name.into(),
                location: location.into(),
                target: Target::Shell,
            })
            .into(),
            ..Self::default()
        }
    }

    pub fn can_pin(&self, app: &Pin) -> bool {
        self.pins.len() < MAX_PINS
            && !app.name.is_empty()
            && app.name.encode_utf16().count() <= 512
            && !app.name.chars().any(char::is_control)
            && app.location.encode_utf16().count() <= 32767
            && app.valid_target()
            && !self.pins.iter().any(|pin| pin.same_target(app))
    }

    pub fn serialize(&self) -> String {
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
            "QuietShelf 4\nstone-gray {mode} {} {language}\n",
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
            // The colour family of version 0.2. There is one look now, but older versions still expect the word.
            if !matches!(token(&mut input)?, "stone-gray" | "night-sky") {
                return None;
            }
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
            let app = Pin {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrate_and_round_trip() {
        let old = "QuietShelf 3\nlight 450 ar\nshell \"حاسبة\" \"Local.Calculator!App\"\nfile \"Local App\" \"C:\\\\Test\\\\App.lnk\"\n";
        let mut settings = Settings::deserialize(old).unwrap();
        assert_eq!(
            (settings.mode, settings.language),
            (Mode::Light, Language::Arabic)
        );
        assert_eq!(settings.pins.len(), 2);
        settings.hover_ms = 0;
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
                !Pin {
                    name: "Invalid".into(),
                    location: path.into(),
                    target: Target::Shell
                }
                .valid_target()
            );
        }
        assert!(local_path(r"E:\Mon dossier\App.EXE"));
    }
}
