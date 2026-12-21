//! Changes one value in the settings file. Comments, order, line ends, the byte
//! order mark and unknown keys stay as the user wrote them.

use crate::config::Scanner;

#[derive(Debug, Clone, PartialEq)]
pub enum Setting {
    Bool(bool),
    Int(u32),
    Text(String),
    List(Vec<String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError {
    NotUtf8,
    /// An array has no clear end, so the place of the other keys is not known.
    BrokenArray,
}

/// Changes the last line with `key`, because the last one wins. A missing key goes
/// to the end of the file.
pub fn set(file: &[u8], key: &str, value: &Setting) -> Result<Vec<u8>, EditError> {
    let text = std::str::from_utf8(file).map_err(|_| EditError::NotUtf8)?;
    let (mark, text) = match text.strip_prefix('\u{feff}') {
        Some(rest) => ("\u{feff}", rest),
        None => ("", text),
    };
    let mut sc = Scanner::new(text);
    let mut found = None;
    loop {
        sc.skip_blank();
        match sc.peek() {
            None => break,
            Some('[') => {
                sc.skip_line();
                continue;
            }
            _ => {}
        }
        let Some(name) = sc.key() else {
            sc.skip_line();
            continue;
        };
        let (start, is_array) = (sc.pos, sc.peek() == Some('['));
        let ok = sc.value().is_ok();
        if is_array && !ok {
            return Err(EditError::BrokenArray);
        }
        let end = sc.pos;
        sc.skip_spaces();
        let clean = ok && matches!(sc.peek(), None | Some('\n' | '\r' | '#'));
        sc.skip_line();
        if name == key {
            // A value that cannot be read ends with its line.
            let line = &sc.c[start..sc.pos];
            let to_line_end = start + line.len() - line.iter().rev().take_while(|c| c.is_whitespace()).count();
            found = Some((start, if clean { end } else { to_line_end }));
        }
    }
    let part = |from: usize, to: usize| sc.c[from..to].iter().collect::<String>();
    let all = sc.c.len();
    let out = match found {
        Some((start, end)) => format!("{mark}{}{}{}", part(0, start), write(value), part(end, all)),
        None => {
            let line_end = if text.contains("\r\n") { "\r\n" } else { "\n" };
            let gap = if text.is_empty() || text.ends_with('\n') { "" } else { line_end };
            format!("{mark}{text}{gap}{key} = {}{line_end}", write(value))
        }
    };
    Ok(out.into_bytes())
}

fn write(value: &Setting) -> String {
    match value {
        Setting::Bool(b) => b.to_string(),
        Setting::Int(n) => n.to_string(),
        Setting::Text(s) => quote(s),
        Setting::List(items) => format!("[{}]", items.iter().map(|s| quote(s)).collect::<Vec<_>>().join(", ")),
    }
}

/// Paths stay readable: single quotes need no escapes.
fn quote(s: &str) -> String {
    let control = s.chars().any(char::is_control);
    if !control && !s.contains(['"', '\\']) {
        return format!("\"{s}\"");
    }
    if !control && !s.contains('\'') {
        return format!("'{s}'");
    }
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out + "\""
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, DEFAULT_TEXT, parse};

    fn edit(text: &str, key: &str, value: Setting) -> String {
        String::from_utf8(set(text.as_bytes(), key, &value).unwrap()).unwrap()
    }

    fn word(s: &str) -> Setting {
        Setting::Text(s.into())
    }

    #[test]
    fn only_the_value_changes() {
        let t = "# şüphe\r\nmode  =\t'notch'   # my note\r\nfoo = 1\r\n";
        assert_eq!(edit(t, "mode", word("floating")), t.replace("'notch'", "\"floating\""));
        assert_eq!(edit("a = 1\nautostart = true", "autostart", Setting::Bool(false)), "a = 1\nautostart = false");
    }

    #[test]
    fn the_mark_and_a_missing_last_line_end() {
        assert_eq!(edit("\u{feff}x = 1", "shelf", Setting::Bool(false)), "\u{feff}x = 1\nshelf = false\n");
        assert_eq!(edit("x = 1\r\ny = 2", "shelf", Setting::Bool(false)), "x = 1\r\ny = 2\r\nshelf = false\r\n");
        assert_eq!(edit("", "timer_minutes", Setting::Int(9)), "timer_minutes = 9\n");
        assert_eq!(edit("# only a note", "shelf", Setting::Bool(true)), "# only a note\nshelf = true\n");
    }

    #[test]
    fn the_last_duplicate_changes() {
        assert_eq!(edit("shelf = true\nshelf = true\n", "shelf", Setting::Bool(false)), "shelf = true\nshelf = false\n");
    }

    #[test]
    fn a_comment_or_a_string_is_not_a_key() {
        let t = "# shelf = true\nhotkey = \"Alt+H\" # shelf = true\n";
        assert_eq!(edit(t, "shelf", Setting::Bool(false)), format!("{t}shelf = false\n"));
        let t = "quick_launch = [\n 'shelf = true',\n]\n";
        assert_eq!(edit(t, "shelf", Setting::Bool(false)), format!("{t}shelf = false\n"));
    }

    #[test]
    fn a_bad_value_is_repaired() {
        for bad in ["mode =", "mode = \"notch", "mode = nope x", "mode = 'notch' x # y"] {
            let out = edit(&format!("{bad}  \r\nautostart = true\r\n"), "mode", word("floating"));
            let (cfg, warnings) = parse(&out);
            assert_eq!(warnings, vec![], "{bad}: {out}");
            assert!(cfg.autostart && cfg.mode == crate::config::Mode::Floating, "{bad}");
        }
    }

    #[test]
    fn lists() {
        let t = "quick_launch = [ # one\n 'a', # two\n]\nshelf = false\n";
        let items = vec![r"C:\Kullanıcılar\x.exe".to_string(), "it's \"it\"\\\n".into(), "b".into()];
        let out = edit(t, "quick_launch", Setting::List(items.clone()));
        let (cfg, warnings) = parse(&out);
        assert_eq!((cfg.quick_launch, warnings.len(), cfg.shelf), (items, 0, false));
        assert_eq!(edit(t, "quick_launch", Setting::List(vec![])), "quick_launch = []\nshelf = false\n");
    }

    #[test]
    fn unclear_files_are_refused() {
        let no = |t: &[u8]| set(t, "shelf", &Setting::Bool(true)).unwrap_err();
        assert_eq!(no(b"shelf = \xff"), EditError::NotUtf8);
        assert_eq!(no(b"quick_launch = [\n 'a'\nshelf = false\n"), EditError::BrokenArray);
        assert_eq!(no(b"quick_launch = ['a' 'b']\nshelf = false\n"), EditError::BrokenArray);
    }

    #[test]
    fn every_key_of_the_default_file() {
        let changes = [
            ("mode", word("notch")),
            ("accent", word("#ff8000")),
            ("hotkey", word("")),
            ("monitor", Setting::Int(2)),
            ("clipboard", Setting::Bool(true)),
            ("clipboard_exclude", Setting::List(vec!["keepass.exe".into()])),
            ("quick_launch", Setting::List(vec![r"C:\a b.exe".into()])),
        ];
        let mut text = DEFAULT_TEXT.to_string();
        for (key, value) in changes {
            text = edit(&text, key, value);
        }
        assert_eq!(text.lines().count(), DEFAULT_TEXT.lines().count());
        let (cfg, warnings) = parse(&text);
        assert_eq!(warnings, vec![]);
        let expected = Config {
            mode: crate::config::Mode::Notch,
            accent: Some([255, 128, 0]),
            hotkey: String::new(),
            monitor: crate::config::MonitorChoice::Number(2),
            clipboard: true,
            clipboard_exclude: vec!["keepass.exe".into()],
            quick_launch: vec![r"C:\a b.exe".into()],
            ..Config::default()
        };
        assert_eq!(cfg, expected);
    }
}
