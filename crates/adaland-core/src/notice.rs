//! Text that another program wants to show on the island.

pub const MAX_CHARS: usize = 80;

/// One plain line. `None`: nothing to show. Characters that change the direction of
/// text or have no width go away: with them a text can look like a different one.
pub fn clean(text: &str) -> Option<String> {
    let visible: String = text.chars().filter(|&c| !is_hidden(c)).collect();
    let words = visible.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty());
    let mut line = words.collect::<Vec<_>>().join(" ");
    if let Some((end, _)) = line.char_indices().nth(MAX_CHARS - 1).filter(|_| line.chars().count() > MAX_CHARS) {
        line.truncate(end);
        line.push('…');
    }
    (!line.is_empty()).then_some(line)
}

fn is_hidden(c: char) -> bool {
    matches!(c, '\u{AD}' | '\u{61C}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_one_line() {
        assert_eq!(clean("  Build\r\n\tdone \u{7} ").as_deref(), Some("Build done"));
        assert_eq!(clean("Derleme bitti ✓").as_deref(), Some("Derleme bitti ✓"));
        for empty in ["", " \n\t", "\u{202E}\u{200B}", "\0"] {
            assert_eq!(clean(empty), None, "{empty:?}");
        }
    }

    #[test]
    fn removes_hidden_characters() {
        assert_eq!(clean("a\u{202E}b \u{200B} c\u{2066}").as_deref(), Some("ab c"));
    }

    #[test]
    fn cuts_a_long_text() {
        let fits = "ş".repeat(MAX_CHARS);
        assert_eq!(clean(&fits), Some(fits.clone()));
        for long in [format!("{fits}x"), format!("{fits} x"), "word ".repeat(1000)] {
            let cut = clean(&long).unwrap();
            assert_eq!((cut.chars().count(), cut.ends_with('…')), (MAX_CHARS, true), "{cut}");
        }
    }
}
