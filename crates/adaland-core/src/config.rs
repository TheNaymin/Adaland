//! Settings file: a flat TOML subset, parsed by hand. A bad key never stops the rest.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    ThinLine,
    Floating,
    Notch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpandOn {
    Hover,
    Click,
    DoubleClick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Animation {
    Smooth,
    Lively,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitorChoice {
    Primary,
    /// The monitor the pointer is on.
    Pointer,
    /// 1-9, counted left to right.
    Number(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeFlash {
    Keys,
    Always,
    Off,
}

/// How long the store keeps a record that is not pinned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    Hour,
    Day,
    Week,
    Month,
    Forever,
}

impl Keep {
    /// `None`: no end.
    pub fn ms(self) -> Option<u64> {
        const HOUR: u64 = 3_600_000;
        match self {
            Self::Hour => Some(HOUR),
            Self::Day => Some(24 * HOUR),
            Self::Week => Some(7 * 24 * HOUR),
            Self::Month => Some(30 * 24 * HOUR),
            Self::Forever => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Storage {
    Encrypted,
    /// Also encrypted on the disk, but the key is only in memory.
    Memory,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub mode: Mode,
    pub expand: ExpandOn,
    pub open_delay_ms: u32,
    pub close_delay_ms: u32,
    pub thin_line_height: u32,
    pub hot_zone_height: u32,
    pub animation: Animation,
    pub theme: Theme,
    /// `None` means the system accent color.
    pub accent: Option<[u8; 3]>,
    pub media_flash: bool,
    pub mute_repeat_sources: bool,
    pub hide_in_fullscreen: bool,
    pub position: Position,
    pub monitor: MonitorChoice,
    pub volume_flash: VolumeFlash,
    pub replace_volume_osd: bool,
    pub power_flash: bool,
    pub brightness_flash: bool,
    pub headphone_flash: bool,
    /// Other programs can show a line with `adaland --notify`.
    pub external_messages: bool,
    pub usb_drives: bool,
    pub timer_minutes: u32,
    pub timer_sound: bool,
    pub pomodoro_minutes: u32,
    pub pomodoro_break_minutes: u32,
    pub hotkey: String,
    /// Mutes the microphone. Empty: Adaland does not look at the microphone.
    pub mic_hotkey: String,
    pub autostart: bool,
    pub clipboard: bool,
    pub clipboard_keep: Keep,
    pub clipboard_storage: Storage,
    pub clipboard_max_items: u32,
    /// Program names. Copies from them are not stored.
    pub clipboard_exclude: Vec<String>,
    pub shelf: bool,
    pub shelf_keep: Keep,
    pub shelf_storage: Storage,
    /// Needs `shelf` too.
    pub shelf_downloads: bool,
    pub quick_launch: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            mode: Mode::ThinLine,
            expand: ExpandOn::Hover,
            open_delay_ms: 40,
            close_delay_ms: 40,
            thin_line_height: 2,
            hot_zone_height: 4,
            animation: Animation::Smooth,
            theme: Theme::System,
            accent: None,
            media_flash: true,
            mute_repeat_sources: true,
            hide_in_fullscreen: true,
            position: Position::Top,
            monitor: MonitorChoice::Primary,
            volume_flash: VolumeFlash::Keys,
            replace_volume_osd: false,
            power_flash: true,
            brightness_flash: true,
            headphone_flash: true,
            external_messages: false,
            usb_drives: false,
            timer_minutes: 5,
            timer_sound: true,
            pomodoro_minutes: 25,
            pomodoro_break_minutes: 5,
            hotkey: "Alt+H".to_string(),
            mic_hotkey: String::new(),
            autostart: false,
            clipboard: false,
            clipboard_keep: Keep::Day,
            clipboard_storage: Storage::Encrypted,
            clipboard_max_items: 100,
            clipboard_exclude: Vec::new(),
            shelf: true,
            shelf_keep: Keep::Week,
            shelf_storage: Storage::Encrypted,
            shelf_downloads: false,
            quick_launch: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// 1-based line of the key.
    pub line: usize,
    pub message: String,
}

pub const MAX_QUICK_LAUNCH: usize = 3;

pub const DEFAULT_TEXT: &str = r##"# Adaland settings. Lines starting with # are comments.
# A wrong value is reported and only that key keeps its default.

# Island style: "thin-line", "floating" or "notch".
mode = "thin-line"

# What opens the island: "hover", "click" or "double-click".
expand = "hover"

# Delay before the island opens or closes, in ms (0-2000).
open_delay_ms = 40
close_delay_ms = 40

# Height of the closed thin line, in px (2-12).
thin_line_height = 2

# Height of the screen-edge zone that reacts to the mouse, in px (2-12).
hot_zone_height = 4

# Animation: "smooth", "lively" or "off".
animation = "smooth"

# Theme: "system", "dark" or "light".
theme = "system"

# Accent color: "system" or "#RRGGBB".
accent = "system"

# Flash the island when a new track starts.
media_flash = true

# Stay silent for browsers and for the source that notified last.
mute_repeat_sources = true

# Hide the island over full-screen apps.
hide_in_fullscreen = true

# Screen edge: "top", "bottom", "left" or "right". "bottom" sits above the taskbar.
position = "top"

# Monitor: "primary", "pointer" (the monitor you work on) or a number 1-9 (counted left to right).
monitor = "primary"

# Volume display: "keys" shows it only after a volume key or the wheel.
# Use "always" if your keyboard's volume keys do not show it. "off" never shows it.
volume_flash = "keys"

# Adaland takes the volume keys and the Windows volume display stays away.
replace_volume_osd = false

# Flash the island on power plug / unplug and low battery.
power_flash = true

# Flash the island when the screen brightness changes.
brightness_flash = true

# Flash the island when headphones connect or disconnect.
headphone_flash = true

# Let your scripts show a line on the island: adaland.exe --notify "Build done"
# Every program that runs in your session can use this.
external_messages = false

# Tell when a USB drive is ready. A click on the message opens it. The tray menu
# gets an entry that ejects it.
usb_drives = false

# Default timer length in minutes (1-180), and a sound when it ends.
timer_minutes = 5
timer_sound = true

# Pomodoro button of the timer: minutes of work (1-180) and of a break (1-60).
# After four times work the break is three times as long.
pomodoro_minutes = 25
pomodoro_break_minutes = 5

# Global hotkey, e.g. "Alt+H" or "Ctrl+Shift+F5". Empty string turns it off.
hotkey = "Alt+H"

# Hotkey that mutes the microphone in every program, e.g. "Ctrl+Alt+M". Empty: off.
mic_hotkey = ""

# Start with Windows.
autostart = false

# Clipboard history: text, links and pictures. Everything on the disk is encrypted.
clipboard = false

# How long a copy stays: "1h", "24h", "7d" or "30d". Pinned copies stay.
clipboard_keep = "24h"

# "encrypted", or "memory": the history is gone when Adaland ends.
clipboard_storage = "encrypted"

# Most copies in the history (10-500).
clipboard_max_items = 100

# Programs whose copies are never stored, e.g. ['keepass.exe'].
clipboard_exclude = []

# Shelf: drop files, text, links or pictures on the island and drag them out later.
shelf = true

# How long a dropped item stays: "1h", "24h", "7d", "30d" or "forever".
shelf_keep = "7d"
shelf_storage = "encrypted"

# Put finished downloads of your browser on the shelf. Watches only your Downloads folder.
shelf_downloads = false

# Quick launch: up to 3 paths.
# Write Windows paths in single quotes. Double quotes treat \ as an escape character.
# Example: quick_launch = ['C:\Windows\notepad.exe', 'C:\Windows\System32\calc.exe']
quick_launch = []
"##;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Windows virtual key code.
    pub key: u16,
}

/// Parses "Alt+H", "Ctrl+Shift+F5". Needs at least one modifier. Empty text gives `None`.
pub fn parse_hotkey(text: &str) -> Option<Hotkey> {
    let parts: Vec<String> = text.split('+').map(|p| p.trim().to_lowercase()).collect();
    let (key_part, mods) = parts.split_last()?;
    let mut hk = Hotkey { ctrl: false, alt: false, shift: false, win: false, key: 0 };
    for m in mods {
        match m.as_str() {
            "ctrl" | "control" => hk.ctrl = true,
            "alt" => hk.alt = true,
            "shift" => hk.shift = true,
            "win" | "windows" => hk.win = true,
            _ => return None,
        }
    }
    if !(hk.ctrl || hk.alt || hk.shift || hk.win) {
        return None;
    }
    let chars: Vec<char> = key_part.chars().collect();
    hk.key = match chars.as_slice() {
        [c @ 'a'..='z'] => c.to_ascii_uppercase() as u16,
        [c @ '0'..='9'] => *c as u16,
        ['f', rest @ ..] if !rest.is_empty() && rest.iter().all(char::is_ascii_digit) && rest[0] != '0' => {
            let n: u16 = rest.iter().collect::<String>().parse().ok()?;
            if !(1..=24).contains(&n) {
                return None;
            }
            0x70 + n - 1
        }
        _ => return None,
    };
    Some(hk)
}

pub(crate) enum Value {
    Bool(bool),
    Int(i64),
    Str(String),
    Array(Vec<String>),
}

pub(crate) struct Scanner {
    pub c: Vec<char>,
    pub pos: usize,
    pub line: usize,
}

impl Scanner {
    pub fn new(text: &str) -> Self {
        Self { c: text.chars().collect(), pos: 0, line: 1 }
    }

    pub fn peek(&self) -> Option<char> {
        self.c.get(self.pos).copied()
    }

    pub fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        if ch == '\n' {
            self.line += 1;
        }
        Some(ch)
    }

    /// Stops before the line break.
    pub fn skip_line(&mut self) {
        while !matches!(self.peek(), None | Some('\n')) {
            self.bump();
        }
    }

    pub fn skip_spaces(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.bump();
        }
    }

    /// Skips white space, line breaks and comments.
    pub fn skip_blank(&mut self) {
        loop {
            match self.peek() {
                Some(ch) if ch.is_whitespace() => {
                    self.bump();
                }
                Some('#') => self.skip_line(),
                _ => return,
            }
        }
    }

    /// Reads `key =` and stops at the value.
    pub fn key(&mut self) -> Option<String> {
        let start = self.pos;
        while !matches!(self.peek(), None | Some('=' | '\n' | '#')) {
            self.bump();
        }
        let key: String = self.c[start..self.pos].iter().collect();
        if self.peek() != Some('=') {
            return None;
        }
        self.bump();
        self.skip_spaces();
        Some(key.trim().to_string())
    }

    fn hex(&mut self, digits: usize) -> Result<char, String> {
        let mut n: u32 = 0;
        for _ in 0..digits {
            let d = self.bump().and_then(|c| c.to_digit(16)).ok_or("bad unicode escape")?;
            n = n * 16 + d;
        }
        char::from_u32(n).ok_or_else(|| "bad unicode escape".to_string())
    }

    fn basic_string(&mut self) -> Result<String, String> {
        self.bump();
        let mut out = String::new();
        loop {
            match self.peek() {
                None | Some('\n') => return Err("unterminated string".into()),
                Some('"') => {
                    self.bump();
                    return Ok(out);
                }
                Some('\\') => {
                    self.bump();
                    let esc = self.bump().ok_or("unterminated string")?;
                    out.push(match esc {
                        '\\' => '\\',
                        '"' => '"',
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        'u' => self.hex(4)?,
                        'U' => self.hex(8)?,
                        other => return Err(format!("unknown escape `\\{other}`")),
                    });
                }
                Some(ch) => {
                    self.bump();
                    out.push(ch);
                }
            }
        }
    }

    fn literal_string(&mut self) -> Result<String, String> {
        self.bump();
        let mut out = String::new();
        loop {
            match self.peek() {
                None | Some('\n') => return Err("unterminated string".into()),
                Some('\'') => {
                    self.bump();
                    return Ok(out);
                }
                Some(ch) => {
                    self.bump();
                    out.push(ch);
                }
            }
        }
    }

    fn string(&mut self) -> Result<String, String> {
        if self.peek() == Some('"') { self.basic_string() } else { self.literal_string() }
    }

    fn array(&mut self) -> Result<Vec<String>, String> {
        self.bump();
        let mut items = Vec::new();
        loop {
            self.skip_blank();
            match self.peek() {
                None => return Err("unterminated array".into()),
                Some(']') => {
                    self.bump();
                    return Ok(items);
                }
                Some('"' | '\'') => match self.string() {
                    Ok(s) => items.push(s),
                    // An unterminated string stops at the line end; do not eat the keys below it.
                    Err(e) if matches!(self.peek(), None | Some('\n')) => return Err(e),
                    Err(e) => return self.recover(e),
                },
                Some(_) => return self.recover("array items must be strings".into()),
            }
            self.skip_blank();
            match self.peek() {
                Some(',') => {
                    self.bump();
                }
                Some(']') => {}
                None => return Err("unterminated array".into()),
                Some(_) => return self.recover("expected `,` or `]` in array".into()),
            }
        }
    }

    /// Skips to the closing `]` so the rest of the array is not read as keys.
    fn recover<T>(&mut self, msg: String) -> Result<T, String> {
        while let Some(ch) = self.bump() {
            if ch == ']' {
                break;
            }
        }
        Err(msg)
    }

    pub fn value(&mut self) -> Result<Value, String> {
        match self.peek() {
            None | Some('\n' | '\r' | '#') => Err("missing value".into()),
            Some('"' | '\'') => self.string().map(Value::Str),
            Some('[') => self.array().map(Value::Array),
            Some(_) => {
                let mut tok = String::new();
                while let Some(ch) = self.peek() {
                    if ch.is_whitespace() || matches!(ch, '#' | ',' | ']') {
                        break;
                    }
                    tok.push(ch);
                    self.bump();
                }
                bare(&tok)
            }
        }
    }
}

fn bare(tok: &str) -> Result<Value, String> {
    match tok {
        "true" => return Ok(Value::Bool(true)),
        "false" => return Ok(Value::Bool(false)),
        _ => {}
    }
    let (neg, digits) = match tok.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, tok.strip_prefix('+').unwrap_or(tok)),
    };
    if digits.starts_with(|c: char| c.is_ascii_digit()) && digits.chars().all(|c| c.is_ascii_digit() || c == '_') {
        let mut n: i64 = 0;
        for d in digits.chars().filter_map(|c| c.to_digit(10)) {
            n = n.saturating_mul(10).saturating_add(d as i64);
        }
        return Ok(Value::Int(if neg { -n } else { n }));
    }
    Err(format!("invalid value `{tok}`"))
}

fn string_of(v: &Value) -> Result<&str, String> {
    match v {
        Value::Str(s) => Ok(s),
        _ => Err("expected a string".into()),
    }
}

fn bool_of(v: &Value) -> Result<bool, String> {
    match v {
        Value::Bool(b) => Ok(*b),
        _ => Err("expected true or false".into()),
    }
}

fn int_of(v: &Value, min: u32, max: u32, notes: &mut Vec<String>) -> Result<u32, String> {
    match v {
        Value::Int(n) => {
            let c = (*n).clamp(min as i64, max as i64);
            if c != *n {
                notes.push(format!("{n} is out of range {min}-{max}, using {c}"));
            }
            Ok(c as u32)
        }
        _ => Err("expected an integer".into()),
    }
}

fn choice<T: Copy>(v: &Value, options: &[(&str, T)]) -> Result<T, String> {
    let s = string_of(v)?;
    match options.iter().find(|(name, _)| *name == s) {
        Some((_, val)) => Ok(*val),
        None => {
            let names: Vec<String> = options.iter().map(|(n, _)| format!("`{n}`")).collect();
            Err(format!("invalid value `{s}`, expected {}", names.join(", ")))
        }
    }
}

const KEEP: [(&str, Keep); 5] =
    [("1h", Keep::Hour), ("24h", Keep::Day), ("7d", Keep::Week), ("30d", Keep::Month), ("forever", Keep::Forever)];

fn storage_of(v: &Value) -> Result<Storage, String> {
    choice(v, &[("encrypted", Storage::Encrypted), ("memory", Storage::Memory)])
}

/// Without empty entries.
fn list_of(v: &Value) -> Result<Vec<String>, String> {
    match v {
        Value::Array(items) => Ok(items.iter().filter(|s| !s.trim().is_empty()).cloned().collect()),
        _ => Err("expected an array of strings".into()),
    }
}

fn hotkey_of(v: &Value) -> Result<String, String> {
    let s = string_of(v)?.trim();
    if !s.is_empty() && parse_hotkey(s).is_none() {
        return Err(format!("invalid hotkey `{s}`, expected e.g. `Alt+H` or `Ctrl+Shift+F5`"));
    }
    Ok(s.to_string())
}

fn accent_of(v: &Value) -> Result<Option<[u8; 3]>, String> {
    let s = string_of(v)?;
    if s == "system" {
        return Ok(None);
    }
    let hex = s.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()));
    let Some(h) = hex else {
        return Err(format!("invalid accent `{s}`, expected `system` or `#RRGGBB`"));
    };
    let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0);
    Ok(Some([byte(0), byte(2), byte(4)]))
}

fn apply(cfg: &mut Config, key: &str, v: &Value, notes: &mut Vec<String>) -> Result<(), String> {
    match key {
        "mode" => {
            cfg.mode = choice(v, &[("thin-line", Mode::ThinLine), ("floating", Mode::Floating), ("notch", Mode::Notch)])?
        }
        "expand" => {
            cfg.expand =
                choice(v, &[("hover", ExpandOn::Hover), ("click", ExpandOn::Click), ("double-click", ExpandOn::DoubleClick)])?
        }
        "open_delay_ms" => cfg.open_delay_ms = int_of(v, 0, 2000, notes)?,
        "close_delay_ms" => cfg.close_delay_ms = int_of(v, 0, 2000, notes)?,
        "thin_line_height" => cfg.thin_line_height = int_of(v, 2, 12, notes)?,
        "hot_zone_height" => cfg.hot_zone_height = int_of(v, 2, 12, notes)?,
        "animation" => {
            cfg.animation =
                choice(v, &[("smooth", Animation::Smooth), ("lively", Animation::Lively), ("off", Animation::Off)])?
        }
        "theme" => cfg.theme = choice(v, &[("system", Theme::System), ("dark", Theme::Dark), ("light", Theme::Light)])?,
        "accent" => cfg.accent = accent_of(v)?,
        "media_flash" => cfg.media_flash = bool_of(v)?,
        "mute_repeat_sources" => cfg.mute_repeat_sources = bool_of(v)?,
        "hide_in_fullscreen" => cfg.hide_in_fullscreen = bool_of(v)?,
        "position" => {
            cfg.position =
                choice(v, &[("top", Position::Top), ("bottom", Position::Bottom), ("left", Position::Left), ("right", Position::Right)])?
        }
        "monitor" => {
            cfg.monitor = match v {
                Value::Int(_) => MonitorChoice::Number(int_of(v, 1, 9, notes)? as u8),
                _ => choice(v, &[("primary", MonitorChoice::Primary), ("pointer", MonitorChoice::Pointer)]).map_err(|e| {
                    format!("{e} or a number 1-9")
                })?,
            }
        }
        "volume_flash" => {
            cfg.volume_flash =
                choice(v, &[("keys", VolumeFlash::Keys), ("always", VolumeFlash::Always), ("off", VolumeFlash::Off)])?
        }
        "replace_volume_osd" => cfg.replace_volume_osd = bool_of(v)?,
        "power_flash" => cfg.power_flash = bool_of(v)?,
        "brightness_flash" => cfg.brightness_flash = bool_of(v)?,
        "headphone_flash" => cfg.headphone_flash = bool_of(v)?,
        "external_messages" => cfg.external_messages = bool_of(v)?,
        "usb_drives" => cfg.usb_drives = bool_of(v)?,
        "timer_minutes" => cfg.timer_minutes = int_of(v, 1, 180, notes)?,
        "pomodoro_minutes" => cfg.pomodoro_minutes = int_of(v, 1, 180, notes)?,
        "pomodoro_break_minutes" => cfg.pomodoro_break_minutes = int_of(v, 1, 60, notes)?,
        "timer_sound" => cfg.timer_sound = bool_of(v)?,
        "hotkey" => cfg.hotkey = hotkey_of(v)?,
        "mic_hotkey" => cfg.mic_hotkey = hotkey_of(v)?,
        "autostart" => cfg.autostart = bool_of(v)?,
        "clipboard" => cfg.clipboard = bool_of(v)?,
        // A history without an end is not offered.
        "clipboard_keep" => cfg.clipboard_keep = choice(v, &KEEP[..4])?,
        "clipboard_storage" => cfg.clipboard_storage = storage_of(v)?,
        "clipboard_max_items" => cfg.clipboard_max_items = int_of(v, 10, 500, notes)?,
        "clipboard_exclude" => cfg.clipboard_exclude = list_of(v)?,
        "shelf" => cfg.shelf = bool_of(v)?,
        "shelf_keep" => cfg.shelf_keep = choice(v, &KEEP)?,
        "shelf_downloads" => cfg.shelf_downloads = bool_of(v)?,
        "shelf_storage" => cfg.shelf_storage = storage_of(v)?,
        // In the default file of 1.0.0, but it never did anything.
        "device_batteries" => {}
        "quick_launch" => {
            let mut list = list_of(v)?;
            if list.len() > MAX_QUICK_LAUNCH {
                notes.push(format!("only the first {MAX_QUICK_LAUNCH} entries are used"));
                list.truncate(MAX_QUICK_LAUNCH);
            }
            cfg.quick_launch = list;
        }
        _ => return Err(format!("unknown key `{key}`")),
    }
    Ok(())
}

/// Never panics. Returns the settings and one warning per problem.
pub fn parse(text: &str) -> (Config, Vec<Warning>) {
    let mut cfg = Config::default();
    let mut warnings = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut sc = Scanner::new(text);

    loop {
        sc.skip_blank();
        if sc.peek().is_none() {
            break;
        }
        let line = sc.line;
        let mut warn = |message: String| warnings.push(Warning { line, message });

        if sc.peek() == Some('[') {
            warn("section headers are not supported".into());
            sc.skip_line();
            continue;
        }
        let Some(key) = sc.key() else {
            warn("expected `key = value`".into());
            sc.skip_line();
            continue;
        };
        let value = match sc.value() {
            Ok(v) => v,
            Err(e) => {
                warn(format!("{key}: {e}"));
                sc.skip_line();
                continue;
            }
        };
        sc.skip_spaces();
        if !matches!(sc.peek(), None | Some('\n' | '\r' | '#')) {
            warn(format!("{key}: unexpected text after value"));
            sc.skip_line();
            continue;
        }
        if key.is_empty() {
            warn("missing key".into());
            continue;
        }
        let mut notes = Vec::new();
        match apply(&mut cfg, &key, &value, &mut notes) {
            Ok(()) => {
                if seen.contains(&key) {
                    notes.push("duplicate key, the last value wins".into());
                }
                seen.push(key.clone());
            }
            Err(e) => warn(format!("{key}: {e}")),
        }
        for n in notes {
            warn(format!("{key}: {n}"));
        }
    }
    (cfg, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> (Config, Vec<Warning>) {
        parse(text)
    }

    fn msgs(w: &[Warning]) -> Vec<String> {
        w.iter().map(|w| format!("{}:{}", w.line, w.message)).collect()
    }

    #[test]
    fn default_text_roundtrips() {
        let (cfg, w) = parse(DEFAULT_TEXT);
        assert_eq!(w, vec![]);
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn empty_and_comment_only() {
        assert_eq!(parse(""), (Config::default(), vec![]));
        assert_eq!(parse("# hi\n\n   \n# x = 1"), (Config::default(), vec![]));
    }

    #[test]
    fn every_value_type() {
        let t = "mode = \"notch\"\nexpand='double-click'\nopen_delay_ms = 100\nmedia_flash = false\n\
                 accent = \"#ff8000\"\nhotkey = \"Ctrl+F5\"\nquick_launch = [\"a\", 'b']\ntheme = \"dark\"\nanimation = \"off\"";
        let (c, w) = one(t);
        assert_eq!(w, vec![]);
        assert_eq!(c.mode, Mode::Notch);
        assert_eq!(c.expand, ExpandOn::DoubleClick);
        assert_eq!(c.open_delay_ms, 100);
        assert!(!c.media_flash);
        assert_eq!(c.accent, Some([255, 128, 0]));
        assert_eq!(c.hotkey, "Ctrl+F5");
        assert_eq!(c.quick_launch, vec!["a", "b"]);
        assert_eq!(c.theme, Theme::Dark);
        assert_eq!(c.animation, Animation::Off);
    }

    #[test]
    fn accent_system_and_bad() {
        assert_eq!(one("accent = \"system\"").0.accent, None);
        for bad in ["\"#12345\"", "\"#GG0000\"", "\"red\"", "\"#ffffff0\"", "\"#éééé\"", "3"] {
            let (c, w) = one(&format!("accent = {bad}"));
            assert_eq!(c.accent, None, "{bad}");
            assert_eq!(w.len(), 1, "{bad}");
        }
    }

    #[test]
    fn comments_trailing_and_in_strings() {
        let (c, w) = one("open_delay_ms = 7 # ms\nquick_launch = ['C:\\a#b'] # note\nhotkey = \"Alt+H\"#x");
        assert_eq!(w, vec![]);
        assert_eq!(c.open_delay_ms, 7);
        assert_eq!(c.quick_launch, vec!["C:\\a#b"]);
    }

    #[test]
    fn escapes() {
        let (c, w) = one(r#"quick_launch = ["a\\b", "q\"q", "t\tn\nx"]"#);
        assert_eq!(w, vec![]);
        assert_eq!(c.quick_launch, vec!["a\\b", "q\"q", "t\tn\nx"]);
        let (c, w) = one(r#"quick_launch = ["\u00e7\U0001F600"]"#);
        assert_eq!(w, vec![]);
        assert_eq!(c.quick_launch, vec!["\u{e7}\u{1F600}"]);
        let (c, w) = one("quick_launch = ['C:\\Users\\x\\n']");
        assert_eq!(w, vec![]);
        assert_eq!(c.quick_launch, vec!["C:\\Users\\x\\n"]);
    }

    #[test]
    fn bad_escapes() {
        for bad in [r#""\q""#, r#""\u12""#, r#""\uD800""#, r#""\U00110000""#, r#""\u12G4""#, "\"abc\\"] {
            let (c, w) = one(&format!("hotkey = {bad}\nautostart = true"));
            assert_eq!(c.hotkey, "Alt+H", "{bad}");
            assert_eq!(w.len(), 1, "{bad}: {w:?}");
        }
    }

    #[test]
    fn multi_line_array() {
        let t = "quick_launch = [\n  # first\n  'a', # c1\n  \"b\",\n\n  'c',\n]\nautostart = true";
        let (c, w) = one(t);
        assert_eq!(w, vec![]);
        assert_eq!(c.quick_launch, vec!["a", "b", "c"]);
        assert!(c.autostart);
    }

    #[test]
    fn quick_launch_keeps_three() {
        let (c, w) = one("quick_launch = ['1','2','3','4','5']");
        assert_eq!(c.quick_launch, vec!["1", "2", "3"]);
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn turkish_characters() {
        let t = "# şüphe İğ\nquick_launch = ['C:\\Kullanıcılar\\Şükrü\\Masaüstü\\çalış.exe', \"ığ\"]\nhotkey = \"Alt+Ş\"\nbaşka = 1";
        let (c, w) = one(t);
        assert_eq!(c.quick_launch[0], "C:\\Kullanıcılar\\Şükrü\\Masaüstü\\çalış.exe");
        assert_eq!(c.quick_launch[1], "ığ");
        assert_eq!(c.hotkey, "Alt+H");
        assert_eq!(w.len(), 2);
        assert!(w[1].message.contains("başka"));
    }

    #[test]
    fn bom_and_crlf() {
        let (c, w) = one("\u{feff}mode = \"floating\"\r\n# c\r\nquick_launch = [\r\n 'a',\r\n]\r\nautostart = true\r\n");
        assert_eq!(w, vec![]);
        assert_eq!(c.mode, Mode::Floating);
        assert_eq!(c.quick_launch, vec!["a"]);
        assert!(c.autostart);
    }

    #[test]
    fn clamping() {
        let (c, w) = one("open_delay_ms = 5000\nclose_delay_ms = -3\nthin_line_height = 1\nhot_zone_height = 99999999999999999999999");
        assert_eq!((c.open_delay_ms, c.close_delay_ms, c.thin_line_height, c.hot_zone_height), (2000, 0, 2, 12));
        assert_eq!(w.len(), 4);
        assert_eq!(w[0].line, 1);
        assert_eq!(w[3].line, 4);
        let (c, w) = one("open_delay_ms = 2000\nclose_delay_ms = 0\nthin_line_height = 12");
        assert_eq!(w, vec![]);
        assert_eq!((c.open_delay_ms, c.close_delay_ms, c.thin_line_height), (2000, 0, 12));
    }

    #[test]
    fn integer_forms() {
        assert_eq!(one("open_delay_ms = +50").0.open_delay_ms, 50);
        assert_eq!(one("open_delay_ms = 1_000").0.open_delay_ms, 1000);
        let (c, w) = one("open_delay_ms = 1.5");
        assert_eq!(c.open_delay_ms, 40);
        assert_eq!(w.len(), 1);
        assert_eq!(one("open_delay_ms = _1").1.len(), 1);
        assert_eq!(one("open_delay_ms = -").1.len(), 1);
    }

    #[test]
    fn bad_values_keep_default_for_that_key_only() {
        let t = "mode = \"nope\"\nexpand = 5\nopen_delay_ms = \"x\"\nmedia_flash = yes\nautostart = true\nhotkey = \"H\"";
        let (c, w) = one(t);
        assert_eq!(c.mode, Mode::ThinLine);
        assert_eq!(c.expand, ExpandOn::Hover);
        assert_eq!(c.open_delay_ms, 40);
        assert!(c.media_flash);
        assert!(c.autostart);
        assert_eq!(c.hotkey, "Alt+H");
        assert_eq!(w.iter().map(|w| w.line).collect::<Vec<_>>(), vec![1, 2, 3, 4, 6]);
    }

    #[test]
    fn unknown_key_section_and_syntax() {
        let (c, w) = one("foo = 1\n[window]\nautostart = true\njunk\n= 3\nmode =\nbool = true x");
        assert!(c.autostart);
        assert_eq!(c.mode, Mode::ThinLine);
        let m = msgs(&w);
        assert_eq!(m.len(), 6, "{m:?}");
        assert!(m[0].starts_with("1:") && m[0].contains("unknown key"));
        assert!(m[1].starts_with("2:") && m[1].contains("section"));
        assert!(m[2].starts_with("4:"));
        assert!(m[3].starts_with("5:") && m[3].contains("missing key"));
        assert!(m[4].starts_with("6:") && m[4].contains("missing value"));
        assert!(m[5].starts_with("7:"));
    }

    #[test]
    fn unterminated_string() {
        let (c, w) = one("hotkey = \"Alt+H\nautostart = true\nquick_launch = ['a\nmode = \"notch\"");
        assert!(c.autostart);
        assert_eq!(c.mode, Mode::Notch);
        assert_eq!(w.len(), 2);
        assert!(w[0].message.contains("unterminated"));
        assert_eq!(w[1].line, 3);
    }

    #[test]
    fn unterminated_array() {
        let (c, w) = one("autostart = true\nquick_launch = [\n 'a',\n 'b'");
        assert!(c.autostart);
        assert!(c.quick_launch.is_empty());
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].line, 2);
        assert!(w[0].message.contains("unterminated array"));
        assert_eq!(one("quick_launch = [").1.len(), 1);
        assert_eq!(one("quick_launch = ['a'").1.len(), 1);
    }

    #[test]
    fn bad_array_items() {
        let (c, w) = one("quick_launch = ['a', 5, 'b']\nautostart = true");
        assert!(c.quick_launch.is_empty());
        assert!(c.autostart);
        assert_eq!(w.len(), 1);
        let (c, w) = one("quick_launch = ['a' 'b']\nautostart = true");
        assert!(c.autostart);
        assert_eq!(w.len(), 1);
        assert!(c.quick_launch.is_empty());
        let (_, w) = one("quick_launch = 'a'");
        assert_eq!(w.len(), 1);
        let (_, w) = one("autostart = ['a']");
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn duplicate_key_last_wins_with_warning() {
        let (c, w) = one("open_delay_ms = 1\nopen_delay_ms = 2");
        assert_eq!(c.open_delay_ms, 2);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].line, 2);
    }

    #[test]
    fn new_keys() {
        let t = "position = \"bottom\"\nmonitor = 3\nvolume_flash = \"always\"\nreplace_volume_osd = true\npower_flash = false\n\
                 brightness_flash = false\nheadphone_flash = false\ntimer_minutes = 25\ntimer_sound = false";
        let (c, w) = one(t);
        assert_eq!(w, vec![]);
        assert_eq!((c.position, c.monitor, c.volume_flash), (Position::Bottom, MonitorChoice::Number(3), VolumeFlash::Always));
        assert!(c.replace_volume_osd && !c.power_flash && !c.brightness_flash && !c.headphone_flash && !c.timer_sound);
        assert_eq!(c.timer_minutes, 25);
        assert_eq!(one("position = 'left'").0.position, Position::Left);
        assert_eq!(one("position = 'right'").0.position, Position::Right);
        assert_eq!(one("monitor = 'pointer'").0.monitor, MonitorChoice::Pointer);
        assert_eq!(one("monitor = 'primary'\nvolume_flash = 'off'").0.volume_flash, VolumeFlash::Off);
    }

    #[test]
    fn new_keys_bad_and_clamped() {
        let d = Config::default();
        for bad in ["position = 'middle'", "position = 1", "monitor = 'second'", "monitor = true", "volume_flash = true",
                    "replace_volume_osd = 1", "power_flash = 'yes'", "timer_minutes = 'x'", "timer_sound = 3"] {
            let (c, w) = one(bad);
            assert_eq!(c, d, "{bad}");
            assert_eq!(w.len(), 1, "{bad}");
        }
        let (c, w) = one("monitor = 0\ntimer_minutes = 999");
        assert_eq!((c.monitor, c.timer_minutes, w.len()), (MonitorChoice::Number(1), 180, 2));
        let (c, w) = one("monitor = 12\ntimer_minutes = 0");
        assert_eq!((c.monitor, c.timer_minutes, w.len()), (MonitorChoice::Number(9), 1, 2));
    }

    #[test]
    fn store_keys() {
        let t = "clipboard = true\nclipboard_keep = '30d'\nclipboard_storage = 'memory'\nclipboard_max_items = 900\n\
                 clipboard_exclude = ['a.exe', '']\nshelf = false\nshelf_keep = 'forever'\nshelf_storage = 'memory'\ndevice_batteries = false";
        let (c, w) = one(t);
        assert_eq!(msgs(&w).len(), 1, "only the clamped number");
        assert!(c.clipboard && !c.shelf);
        assert_eq!((c.clipboard_keep, c.shelf_keep), (Keep::Month, Keep::Forever));
        assert_eq!((c.clipboard_storage, c.shelf_storage), (Storage::Memory, Storage::Memory));
        assert_eq!((c.clipboard_max_items, c.clipboard_exclude), (500, vec!["a.exe".to_string()]));
        let (c, w) = one("clipboard_keep = 'forever'");
        assert_eq!((c.clipboard_keep, w.len()), (Keep::Day, 1));
        assert_eq!(Keep::Week.ms(), Some(604_800_000));
        assert_eq!(Keep::Forever.ms(), None);
    }

    #[test]
    fn quick_launch_is_last_in_default_text() {
        let last = DEFAULT_TEXT.lines().rfind(|l| !l.starts_with('#') && l.contains('=')).unwrap();
        assert!(last.starts_with("quick_launch"));
    }

    #[test]
    fn hotkey_setting() {
        let (c, w) = one("hotkey = \"\"");
        assert_eq!((c.hotkey.as_str(), w.len()), ("", 0));
        let (c, w) = one("hotkey = \" ctrl + shift + f5 \"");
        assert_eq!((c.hotkey.as_str(), w.len()), ("ctrl + shift + f5", 0));
        assert_eq!(one("hotkey = \"F5\"").1.len(), 1);
        let (c, w) = one("mic_hotkey = 'Ctrl+Alt+M'");
        assert_eq!((c.mic_hotkey.as_str(), c.hotkey.as_str(), w.len()), ("Ctrl+Alt+M", "Alt+H", 0));
        assert_eq!(one("mic_hotkey = 'M'").0.mic_hotkey, "");
    }

    #[test]
    fn hotkeys() {
        let k = |t| parse_hotkey(t).unwrap();
        assert_eq!(k("Alt+H"), Hotkey { ctrl: false, alt: true, shift: false, win: false, key: b'H' as u16 });
        assert_eq!(k("ctrl+shift+f5"), Hotkey { ctrl: true, alt: false, shift: true, win: false, key: 0x74 });
        assert_eq!(k(" Win + 7 ").key, b'7' as u16);
        assert!(k("Windows+a").win);
        assert_eq!(k("Control+F1").key, 0x70);
        assert_eq!(k("Alt+F24").key, 0x87);
        assert_eq!(k("Ctrl+Alt+Shift+Win+z").key, b'Z' as u16);
        for bad in [
            "", "  ", "H", "F5", "Alt", "Alt+", "+H", "Alt++H", "Alt+F0", "Alt+F25", "Alt+F05", "Alt+HH", "Alt+Ş",
            "Foo+H", "Alt+F+1", "Alt+-", "Alt+f 5",
        ] {
            assert_eq!(parse_hotkey(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn never_panics_on_garbage() {
        let pieces = ["\"", "'", "[", "]", "=", "#", "\\", "\n", "\r", "\u{feff}", "ş", "\u{1F600}", "a", " ", ",", "-", "1", "\\u"];
        let mut seed: u64 = 12345;
        for _ in 0..3000 {
            let mut s = String::new();
            for _ in 0..30 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                s.push_str(pieces[(seed >> 33) as usize % pieces.len()]);
            }
            let _ = parse(&s);
            let _ = parse_hotkey(&s);
        }
    }
}
