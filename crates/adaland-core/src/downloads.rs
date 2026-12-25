//! Tells which file events are a finished download. A browser writes to a temporary
//! name and renames the file when it is complete, so no waiting and no guess is needed.

/// Chrome, Edge, Firefox, Opera and older browsers.
const TEMPORARY: [&str; 5] = ["crdownload", "part", "partial", "opdownload", "download"];

fn is_temporary(name: &str) -> bool {
    let kind = name.rsplit_once('.').map_or("", |(_, kind)| kind);
    TEMPORARY.iter().any(|t| t.eq_ignore_ascii_case(kind))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    RenamedFrom,
    RenamedTo,
    Other,
}

/// Remembers the first half of a rename: the halves can come in two reports.
#[derive(Debug, Default)]
pub struct Downloads {
    from_temporary: bool,
}

impl Downloads {
    /// `true` when `name` is a download that is complete now.
    pub fn on(&mut self, change: Change, name: &str) -> bool {
        match change {
            Change::RenamedFrom => self.from_temporary = is_temporary(name),
            Change::RenamedTo => return std::mem::take(&mut self.from_temporary) && !is_temporary(name),
            Change::Other => {}
        }
        false
    }

    /// Windows lost some reports.
    pub fn forget(&mut self) {
        self.from_temporary = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Change::*;

    fn found(events: &[(Change, &str)]) -> Vec<String> {
        let mut d = Downloads::default();
        events.iter().filter(|(c, n)| d.on(*c, n)).map(|(_, n)| n.to_string()).collect()
    }

    #[test]
    fn browsers() {
        let chrome = [
            (Other, "5f3a.tmp"),
            (RenamedFrom, "5f3a.tmp"),
            (RenamedTo, "Unconfirmed 81.crdownload"),
            (Other, "Unconfirmed 81.crdownload"),
            (RenamedFrom, "Unconfirmed 81.crdownload"),
            (RenamedTo, "report.pdf"),
            (Other, "report.pdf"),
        ];
        assert_eq!(found(&chrome), ["report.pdf"]);
        let firefox = [
            (Other, "setup.zip"),
            (Other, "aB3x.setup.zip.part"),
            (Other, "setup.zip"),
            (RenamedFrom, "aB3x.setup.zip.PART"),
            (RenamedTo, "setup.zip"),
        ];
        assert_eq!(found(&firefox), ["setup.zip"]);
    }

    #[test]
    fn other_changes_are_not_downloads() {
        assert!(found(&[(RenamedFrom, "a.txt"), (RenamedTo, "b.txt")]).is_empty(), "the user renames");
        assert!(found(&[(RenamedFrom, "a.part"), (RenamedTo, "b.part")]).is_empty());
        assert!(found(&[(Other, "photo.jpg"), (RenamedTo, "x.zip")]).is_empty());
        let mut d = Downloads::default();
        d.on(RenamedFrom, "a.crdownload");
        d.forget();
        assert!(!d.on(RenamedTo, "a.zip"));
    }
}
