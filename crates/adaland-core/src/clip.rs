//! What a copied or dropped thing is, and the short text for its card.

use crate::store::Kind;

/// More than a card can show, and little enough for a list of 500.
const SUMMARY: usize = 160;
const MAX_LINK: usize = 2048;
/// A record bigger than this is not stored.
pub const MAX_BYTES: usize = 10 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub kind: Kind,
    pub title: String,
    pub detail: String,
}

/// One line without double spaces, cut on a character border.
fn short(text: &str) -> String {
    let mut out = String::new();
    let mut count = 0;
    for word in text.split_whitespace() {
        if count > 0 {
            out.push(' ');
            count += 1;
        }
        for c in word.chars() {
            if count >= SUMMARY {
                return out;
            }
            out.push(c);
            count += 1;
        }
    }
    out
}

/// `None` for text without a visible character.
pub fn describe(text: &str) -> Option<Summary> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let is_link = text.len() <= MAX_LINK && !text.contains(char::is_whitespace);
    let after = |scheme: &str| text.get(..scheme.len()).filter(|s| s.eq_ignore_ascii_case(scheme)).map(|s| &text[s.len()..]);
    let rest = after("https://").or_else(|| after("http://")).filter(|r| is_link && !r.is_empty());
    let Some(rest) = rest else {
        return Some(Summary { kind: Kind::Text, title: short(text), detail: String::new() });
    };
    let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    // A name and a password in front of the host must not be on the card.
    let host = host.rsplit('@').next().unwrap_or(host);
    let path = if path == "/" { "" } else { path };
    Some(Summary { kind: Kind::Link, title: short(host.strip_prefix("www.").unwrap_or(host)), detail: short(path) })
}

/// `detail` of a record with a folder or several files. No file name has a colon,
/// so these are not extensions.
pub const FOLDER: &str = ":folder";
pub const MANY_FILES: &str = ":many";

/// `None` without a path. `is_folder` is about the first one.
pub fn describe_files(paths: &[String], is_folder: bool) -> Option<Summary> {
    let first = paths.first()?.trim_end_matches(['\\', '/']);
    let name = first.rsplit(['\\', '/']).next().filter(|n| !n.is_empty()).unwrap_or(first);
    let (title, detail) = match paths.len() {
        1 if is_folder => (name.to_string(), FOLDER.to_string()),
        1 => {
            let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
            (name.to_string(), extension.to_lowercase())
        }
        n => (format!("{name} +{}", n - 1), MANY_FILES.to_string()),
    };
    Some(Summary { kind: Kind::Files, title, detail })
}

/// `program` is a file name. The user can write it without `.exe`.
pub fn is_excluded(program: &str, list: &[String]) -> bool {
    let bare = |s: &str| {
        let s = s.trim().rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase();
        s.strip_suffix(".exe").map(str::to_string).unwrap_or(s)
    };
    let program = bare(program);
    !program.is_empty() && list.iter().any(|entry| bare(entry) == program)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> (Kind, String, String) {
        let s = describe(text).unwrap();
        (s.kind, s.title, s.detail)
    }

    #[test]
    fn links() {
        let link = |t: &str, host: &str, path: &str| assert_eq!(d(t), (Kind::Link, host.into(), path.into()), "{t}");
        link("https://www.example.com/a/b?x=1\r\n", "example.com", "/a/b?x=1");
        link("HTTP://example.com/", "example.com", "");
        link("https://example.com?q=1", "example.com", "?q=1");
        link("https://me:secret@example.com/x", "example.com", "/x");
        for text in ["https://", "see https://example.com", "https://a.com https://b.com", "ftp://x.y", "ığü://x"] {
            assert_eq!(d(text).0, Kind::Text, "{text}");
        }
        assert_eq!(d(&format!("https://a.com/{}", "x".repeat(3000))).0, Kind::Text);
    }

    #[test]
    fn text() {
        assert_eq!(describe(" \r\n\t "), None);
        assert_eq!(describe(""), None);
        assert_eq!(d("  bir\r\n\r\n\tiki  üç ").1, "bir iki üç");
        assert_eq!(d(&"ş".repeat(1000)).1.chars().count(), SUMMARY);
        assert!(d(&"a ".repeat(1000)).1.chars().count() <= SUMMARY + 1);
    }

    #[test]
    fn files() {
        let f = |paths: &[&str], folder| {
            let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
            describe_files(&paths, folder).map(|s| (s.title, s.detail))
        };
        let pair = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        assert_eq!(f(&[r"C:\a\Rapor.PDF"], false), pair("Rapor.PDF", "pdf"));
        assert_eq!(f(&[r"C:\a.b\LICENSE"], false), pair("LICENSE", ""));
        assert_eq!(f(&[r"C:\a.b\"], true), pair("a.b", FOLDER));
        assert_eq!(f(&[r"D:\"], true), pair("D:", FOLDER));
        assert_eq!(f(&[r"C:\x.txt", r"C:\y.txt", r"C:\z"], false), pair("x.txt +2", MANY_FILES));
        assert_eq!(f(&[], false), None);
    }

    #[test]
    fn excluded_programs() {
        let list = ["KeePassXC.exe".to_string(), " 1password ".into(), r"C:\Apps\Vault.exe".into(), "".into()];
        for yes in ["keepassxc.exe", "1Password.EXE", r"C:\x\vault.exe"] {
            assert!(is_excluded(yes, &list), "{yes}");
        }
        for no in ["keepass.exe", "", "notepad.exe"] {
            assert!(!is_excluded(no, &list), "{no}");
        }
    }
}
