//! Names of the keys of a shortcut, as the settings file has them.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Windows virtual key code.
    pub key: u16,
}

/// Keys without a fixed character. `Oem` keys have another one on every keyboard
/// layout, so the file has their position.
const NAMED: [(&str, u16); 37] = [
    ("Backspace", 0x08), ("Tab", 0x09), ("Enter", 0x0D), ("Pause", 0x13), ("Space", 0x20), ("PageUp", 0x21),
    ("PageDown", 0x22), ("End", 0x23), ("Home", 0x24), ("Left", 0x25), ("Up", 0x26), ("Right", 0x27), ("Down", 0x28),
    ("Insert", 0x2D), ("Delete", 0x2E), ("NumMultiply", 0x6A), ("NumAdd", 0x6B), ("NumSubtract", 0x6D),
    ("NumDecimal", 0x6E), ("NumDivide", 0x6F), ("ScrollLock", 0x91), ("Oem1", 0xBA), ("OemPlus", 0xBB),
    ("OemComma", 0xBC), ("OemMinus", 0xBD), ("OemPeriod", 0xBE), ("Oem2", 0xBF), ("Oem3", 0xC0), ("Oem4", 0xDB),
    ("Oem5", 0xDC), ("Oem6", 0xDD), ("Oem7", 0xDE), ("Oem8", 0xDF), ("Oem102", 0xE2), ("NumEnter", 0x0D),
    ("PgUp", 0x21), ("PgDn", 0x22),
];

/// Name of a key, or `None` when a shortcut cannot have it.
pub fn key_name(key: u16) -> Option<String> {
    Some(match key {
        0x30..=0x39 | 0x41..=0x5A => (key as u8 as char).to_string(),
        0x60..=0x69 => format!("Num{}", key - 0x60),
        0x70..=0x87 => format!("F{}", key - 0x6F),
        _ => NAMED.iter().find(|n| n.1 == key)?.0.to_string(),
    })
}

/// These have no use during normal typing, so they can be a shortcut alone.
pub fn works_alone(key: u16) -> bool {
    matches!(key, 0x70..=0x87 | 0x13 | 0x91)
}

fn key_code(name: &str) -> Option<u16> {
    let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit()).then(|| text.parse::<u16>().ok()).flatten();
    match name.as_bytes() {
        [c] if c.is_ascii_alphanumeric() => return Some(c.to_ascii_uppercase() as u16),
        [b'f', b'1'..=b'9', ..] => return digits(&name[1..]).filter(|n| *n <= 24).map(|n| 0x6F + n),
        [b'n', b'u', b'm', b'0'..=b'9'] => return digits(&name[3..]).map(|n| 0x60 + n),
        _ => {}
    }
    NAMED.iter().find(|n| n.0.eq_ignore_ascii_case(name)).map(|n| n.1)
}

/// Parses "Alt+H", "Ctrl+Shift+F5", "Pause". Empty text gives `None`.
pub fn parse_hotkey(text: &str) -> Option<Hotkey> {
    let parts: Vec<String> = text.split('+').map(|p| p.trim().to_lowercase()).collect();
    let (key, mods) = parts.split_last()?;
    let mut hk = Hotkey { ctrl: false, alt: false, shift: false, win: false, key: key_code(key)? };
    for m in mods {
        match m.as_str() {
            "ctrl" | "control" => hk.ctrl = true,
            "alt" => hk.alt = true,
            "shift" => hk.shift = true,
            "win" | "windows" => hk.win = true,
            _ => return None,
        }
    }
    (!mods.is_empty() || works_alone(hk.key)).then_some(hk)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!((k("F8").key, k("pause").key, k("ScrollLock").key), (0x77, 0x13, 0x91));
        assert_eq!((k("Ctrl+num5").key, k("Alt+Insert").key, k("Ctrl+Oem5").key), (0x65, 0x2D, 0xDC));
        for bad in [
            "", "  ", "H", "Num5", "Space", "Oem1", "Alt", "Alt+", "+H", "Alt++H", "Alt+F0", "Alt+F25", "Alt+F05", "Alt+HH",
            "Alt+Ş", "Foo+H", "Alt+F+1", "Alt+-", "Alt+f 5", "Alt+f5ş", "Alt+Num", "Alt+Num10", "F99999999",
        ] {
            assert_eq!(parse_hotkey(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn every_name_reads_back() {
        let mut names = 0;
        for key in 0..=0xFF {
            let Some(name) = key_name(key) else { continue };
            names += 1;
            assert_eq!(parse_hotkey(&format!("Ctrl+{name}")).map(|h| h.key), Some(key), "{name}");
            assert_eq!(parse_hotkey(&name).is_some(), works_alone(key), "{name}");
        }
        assert_eq!(names, 36 + 10 + 24 + 34);
        for key in [0x10, 0x11, 0x12, 0x1B, 0x5B, 0x90, 0xAD] {
            assert_eq!(key_name(key), None, "{key:#x}");
        }
    }
}
