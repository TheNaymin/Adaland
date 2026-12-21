//! Media timeline math and new-track notification rules.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timeline {
    pub position_ms: i64,
    pub duration_ms: i64,
    /// Clock time (ms) when `position_ms` was read.
    pub updated_at_ms: u64,
    pub playing: bool,
    pub rate: f64,
}

impl Timeline {
    /// Exact position in ms, extrapolated only while playing.
    fn exact_at(&self, now_ms: u64) -> f64 {
        let mut pos = self.position_ms as f64;
        if self.playing && self.rate > 0.0 {
            pos += now_ms.saturating_sub(self.updated_at_ms) as f64 * self.rate;
        }
        pos.clamp(0.0, self.duration_ms.max(0) as f64)
    }

    pub fn position_at(&self, now_ms: u64) -> i64 {
        self.exact_at(now_ms) as i64
    }

    pub fn fraction_at(&self, now_ms: u64) -> f32 {
        if self.duration_ms <= 0 {
            return 0.0;
        }
        (self.exact_at(now_ms) / self.duration_ms as f64).clamp(0.0, 1.0) as f32
    }

    /// Wall time until the shown `m:ss` changes. `None` when it never will.
    pub fn ms_to_next_second(&self, now_ms: u64) -> Option<u32> {
        if !self.playing || self.rate.is_nan() || self.rate <= 0.0 {
            return None;
        }
        let pos = self.exact_at(now_ms);
        let boundary = ((pos / 1000.0).floor() + 1.0) * 1000.0;
        if boundary > self.duration_ms as f64 {
            return None;
        }
        let wall = ((boundary - pos) / self.rate).ceil();
        Some(wall.clamp(1.0, u32::MAX as f64) as u32)
    }
}

pub fn format_time(ms: i64) -> String {
    let total = ms.max(0) / 1000;
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// Browser app ids, matched as whole tokens.
const BROWSERS: [&str; 9] = ["chrome", "msedge", "firefox", "opera", "brave", "vivaldi", "helium", "zen", "arc"];
/// Firefox also reports this hashed id.
const FIREFOX_HASH: &str = "308046b0af4a39cb";

fn is_browser(source: &str) -> bool {
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;
    for ch in source.chars() {
        if !ch.is_alphanumeric() {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
            continue;
        }
        // Split camel case: "BraveBrowser" -> "Brave", "Browser".
        if prev_lower && ch.is_uppercase() && !cur.is_empty() {
            tokens.push(std::mem::take(&mut cur));
        }
        prev_lower = ch.is_lowercase();
        cur.extend(ch.to_lowercase());
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens.iter().any(|t| BROWSERS.contains(&t.as_str()) || t == FIREFOX_HASH)
}

#[derive(Default)]
pub struct TrackWatch {
    last: Option<(String, String, String)>,
    last_notified_source: Option<String>,
}

impl TrackWatch {
    /// Stores a track that the user sees anyway, for example on the open panel.
    pub fn seen(&mut self, source: &str, title: &str, artist: &str) {
        if !title.trim().is_empty() {
            self.last = Some((source.to_string(), title.to_string(), artist.to_string()));
        }
    }

    /// Returns `true` when the new track should show a notification.
    pub fn accept(&mut self, source: &str, title: &str, artist: &str, mute_repeat: bool) -> bool {
        if title.trim().is_empty() {
            return false;
        }
        let current = (source.to_string(), title.to_string(), artist.to_string());
        let previous = self.last.replace(current);
        match previous {
            None => return false,
            Some(p) if p.0 == source && p.1 == title && p.2 == artist => return false,
            Some(_) => {}
        }
        if mute_repeat && (is_browser(source) || self.last_notified_source.as_deref() == Some(source)) {
            return false;
        }
        self.last_notified_source = Some(source.to_string());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seen_track_is_not_news_and_does_not_mute_its_source() {
        let mut w = TrackWatch::default();
        w.seen("a", "one", "");
        assert!(!w.accept("a", "one", "", true));
        w.seen("a", "two", "");
        assert!(w.accept("a", "three", "", true));
    }

    fn tl(position_ms: i64, duration_ms: i64, playing: bool, rate: f64) -> Timeline {
        Timeline { position_ms, duration_ms, updated_at_ms: 1000, playing, rate }
    }

    #[test]
    fn position_extrapolates_only_when_playing() {
        assert_eq!(tl(5000, 100_000, true, 1.0).position_at(3000), 7000);
        assert_eq!(tl(5000, 100_000, true, 2.0).position_at(3000), 9000);
        assert_eq!(tl(5000, 100_000, true, 0.5).position_at(3000), 6000);
        assert_eq!(tl(5000, 100_000, false, 1.0).position_at(3000), 5000);
        assert_eq!(tl(5000, 100_000, true, 0.0).position_at(3000), 5000);
        assert_eq!(tl(5000, 100_000, true, -1.0).position_at(3000), 5000);
    }

    #[test]
    fn position_is_clamped() {
        assert_eq!(tl(5000, 6000, true, 1.0).position_at(1_000_000), 6000);
        assert_eq!(tl(-500, 6000, false, 1.0).position_at(1000), 0);
        assert_eq!(tl(9000, 6000, false, 1.0).position_at(1000), 6000);
        assert_eq!(tl(5000, 0, true, 1.0).position_at(2000), 0);
        assert_eq!(tl(5000, -5, true, 1.0).position_at(2000), 0);
        // Clock earlier than the update: no negative elapsed time.
        assert_eq!(tl(5000, 100_000, true, 1.0).position_at(0), 5000);
    }

    #[test]
    fn fraction() {
        assert_eq!(tl(5000, 10_000, false, 1.0).fraction_at(1000), 0.5);
        assert_eq!(tl(5000, 10_000, true, 1.0).fraction_at(2000), 0.6);
        assert_eq!(tl(5000, 0, true, 1.0).fraction_at(2000), 0.0);
        assert_eq!(tl(5000, -1, true, 1.0).fraction_at(2000), 0.0);
        assert_eq!(tl(5000, 10_000, true, 1.0).fraction_at(u64::MAX), 1.0);
        assert_eq!(tl(-5000, 10_000, false, 1.0).fraction_at(1000), 0.0);
    }

    #[test]
    fn next_second() {
        let t = tl(1200, 100_000, true, 1.0);
        assert_eq!(t.ms_to_next_second(1000), Some(800));
        assert_eq!(t.ms_to_next_second(1300), Some(500));
        // On the boundary the next change is a full second away.
        assert_eq!(t.ms_to_next_second(1800), Some(1000));
        assert_eq!(tl(1999, 100_000, true, 1.0).ms_to_next_second(1000), Some(1));
        assert_eq!(tl(1200, 100_000, true, 2.0).ms_to_next_second(1000), Some(400));
        assert_eq!(tl(1200, 100_000, true, 0.5).ms_to_next_second(1000), Some(1600));
    }

    #[test]
    fn next_second_none_cases() {
        assert_eq!(tl(1200, 100_000, false, 1.0).ms_to_next_second(1000), None);
        assert_eq!(tl(1200, 100_000, true, 0.0).ms_to_next_second(1000), None);
        assert_eq!(tl(1200, 100_000, true, -1.0).ms_to_next_second(1000), None);
        assert_eq!(tl(1200, 100_000, true, f64::NAN).ms_to_next_second(1000), None);
        // At the end.
        assert_eq!(tl(5000, 6000, true, 1.0).ms_to_next_second(1000 + 5000), None);
        assert_eq!(tl(6000, 6000, true, 1.0).ms_to_next_second(1000), None);
        assert_eq!(tl(0, 0, true, 1.0).ms_to_next_second(1000), None);
        // The rest of the track ends inside the shown second.
        assert_eq!(tl(5200, 5500, true, 1.0).ms_to_next_second(1000), None);
    }

    #[test]
    fn next_second_is_at_least_one() {
        let t = tl(0, 100_000, true, 1000.0);
        assert_eq!(t.ms_to_next_second(1000), Some(1));
    }

    #[test]
    fn format() {
        assert_eq!(format_time(7_000), "0:07");
        assert_eq!(format_time(7_999), "0:07");
        assert_eq!(format_time(200_000), "3:20");
        assert_eq!(format_time(3_723_000), "1:02:03");
        assert_eq!(format_time(0), "0:00");
        assert_eq!(format_time(-5), "0:00");
        assert_eq!(format_time(i64::MIN), "0:00");
        assert_eq!(format_time(600_000), "10:00");
        assert_eq!(format_time(36_000_000), "10:00:00");
    }

    #[test]
    fn first_call_never_notifies() {
        let mut w = TrackWatch::default();
        assert!(!w.accept("spotify", "A", "x", true));
        assert!(w.accept("spotify", "B", "x", false));
    }

    #[test]
    fn same_track_is_not_new() {
        let mut w = TrackWatch::default();
        w.accept("p", "A", "x", false);
        assert!(!w.accept("p", "A", "x", false));
        assert!(w.accept("p", "B", "x", false));
        assert!(!w.accept("p", "B", "x", false));
        assert!(w.accept("p", "B", "y", false));
        assert!(w.accept("q", "B", "y", false));
    }

    #[test]
    fn empty_title_never_notifies_and_keeps_state() {
        let mut w = TrackWatch::default();
        w.accept("p", "A", "x", false);
        assert!(!w.accept("p", "", "", false));
        assert!(!w.accept("p", "  ", "x", false));
        // State is still "A": the same track is not new.
        assert!(!w.accept("p", "A", "x", false));
        // An empty first call is not the startup state.
        let mut w = TrackWatch::default();
        assert!(!w.accept("p", "", "", false));
        assert!(!w.accept("p", "A", "x", false));
        assert!(w.accept("p", "B", "x", false));
    }

    #[test]
    fn mute_repeat_silences_browsers() {
        for id in [
            "chrome.exe",
            "Chrome",
            "MSEdge",
            "msedge.exe",
            "firefox.exe",
            "308046B0AF4A39CB",
            "opera.exe",
            "Opera_GX",
            "BraveSoftware.BraveBrowser",
            "vivaldi",
            "helium",
            "zen",
            "TheBrowserCompany.Arc_8wekyb3d8bbwe",
            "ARC",
        ] {
            let mut w = TrackWatch::default();
            w.accept(id, "A", "x", true);
            assert!(!w.accept(id, "B", "x", true), "{id}");
            assert!(w.accept(id, "C", "x", false), "{id} unmuted");
        }
    }

    #[test]
    fn browser_match_uses_whole_tokens() {
        for id in ["SearchHost.exe", "Microsoft.Zune", "arcade", "chromeless", "Spotify.exe", "zenith"] {
            let mut w = TrackWatch::default();
            w.accept(id, "A", "x", true);
            assert!(w.accept(id, "B", "x", true), "{id}");
        }
    }

    #[test]
    fn last_notified_source_stays_silent() {
        let mut w = TrackWatch::default();
        w.accept("spotify", "A", "x", true);
        assert!(w.accept("spotify", "B", "x", true));
        assert!(!w.accept("spotify", "C", "x", true));
        assert!(!w.accept("spotify", "D", "x", true));
        // Another source takes over, then the first may notify again.
        assert!(w.accept("vlc", "E", "x", true));
        assert!(!w.accept("vlc", "F", "x", true));
        assert!(w.accept("spotify", "G", "x", true));
    }

    #[test]
    fn muted_track_still_updates_state() {
        let mut w = TrackWatch::default();
        w.accept("chrome", "A", "x", true);
        assert!(!w.accept("chrome", "B", "x", true));
        assert!(!w.accept("chrome", "B", "x", false));
        assert!(w.accept("chrome", "C", "x", false));
        // Muted browser does not become the "last notified" source.
        let mut w = TrackWatch::default();
        w.accept("vlc", "A", "x", true);
        assert!(w.accept("vlc", "B", "x", true));
        assert!(!w.accept("chrome", "C", "x", true));
        assert!(!w.accept("vlc", "D", "x", true));
    }

    #[test]
    fn mute_off_notifies_everything_new() {
        let mut w = TrackWatch::default();
        w.accept("chrome", "A", "x", false);
        assert!(w.accept("chrome", "B", "x", false));
        assert!(w.accept("chrome", "C", "x", false));
    }
}
