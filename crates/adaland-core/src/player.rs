//! Finds the window of a media session from its source app id. Whole-name matches only.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub app_id: Option<String>,
    /// File name, e.g. "Spotify.exe".
    pub exe: String,
}

/// Firefox reports this hashed id.
const FIREFOX_HASH: &str = "308046b0af4a39cb";

/// "Spotify.exe" -> "Spotify". Other names stay whole.
fn stem(exe: &str) -> &str {
    match exe.rsplit_once('.') {
        Some((s, ext)) if ext.eq_ignore_ascii_case("exe") => s,
        _ => exe,
    }
}

/// Index of the best window for `source`. Windows come in z-order; the first one wins in each rank.
pub fn best(source: &str, windows: &[Window]) -> Option<usize> {
    let source = source.trim();
    if source.is_empty() {
        return None;
    }
    let file = source.rsplit(['\\', '/']).next().unwrap_or(source);
    let packaged = source.split_once('!');
    // Classic ids only: a packaged id starts with the publisher, not with the program.
    let token = if packaged.is_some() { "" } else { file.split('.').next().unwrap_or("") };
    let app_part = packaged.map_or("", |(_, app)| app);
    let find = |ok: &dyn Fn(&Window) -> bool| windows.iter().position(ok);

    let by_id = || find(&|w| w.app_id.as_deref().is_some_and(|id| id.eq_ignore_ascii_case(source)));
    let by_exe = || find(&|w| !w.exe.is_empty() && w.exe.eq_ignore_ascii_case(file));
    let by_token = || find(&|w| !token.is_empty() && stem(&w.exe).eq_ignore_ascii_case(token));
    let by_firefox = || find(&|w| source.eq_ignore_ascii_case(FIREFOX_HASH) && stem(&w.exe).eq_ignore_ascii_case("firefox"));
    let by_app_part = || find(&|w| !app_part.is_empty() && stem(&w.exe).eq_ignore_ascii_case(app_part));

    by_id().or_else(by_exe).or_else(by_token).or_else(by_firefox).or_else(by_app_part)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(app_id: Option<&str>, exe: &str) -> Window {
        Window { app_id: app_id.map(str::to_string), exe: exe.to_string() }
    }

    #[test]
    fn exact_app_id_wins_over_everything() {
        let ws = [w(None, "Spotify.exe"), w(Some("spotifyab.spotifymusic_zpdnekdrzrea0!spotify"), "ApplicationFrameHost.exe")];
        assert_eq!(best("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", &ws), Some(1));
    }

    #[test]
    fn packaged_falls_back_to_app_part() {
        let ws = [w(None, "chrome.exe"), w(None, "Spotify.exe")];
        assert_eq!(best("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", &ws), Some(1));
        assert_eq!(best("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Other", &ws), None);
    }

    #[test]
    fn exe_names_and_paths() {
        let ws = [w(None, "chrome.exe"), w(None, "Spotify.exe")];
        assert_eq!(best("Spotify.exe", &ws), Some(1));
        assert_eq!(best("spotify.EXE", &ws), Some(1));
        assert_eq!(best("C:\\Program Files\\Spotify\\Spotify.exe", &ws), Some(1));
        assert_eq!(best("C:/x/chrome.exe", &ws), Some(0));
    }

    #[test]
    fn classic_ids() {
        let ws = [w(None, "notepad.exe"), w(None, "msedge.exe"), w(None, "chrome.exe"), w(None, "firefox.exe")];
        assert_eq!(best("Chrome", &ws), Some(2));
        assert_eq!(best("Chrome.UserData.Profile1", &ws), Some(2));
        assert_eq!(best("MSEdge", &ws), Some(1));
        assert_eq!(best("308046B0AF4A39CB", &ws), Some(3));
        assert_eq!(best("Firefox", &ws), Some(3));
        assert_eq!(best("308046B0AF4A39CC", &ws), None);
    }

    #[test]
    fn first_window_wins_in_a_rank() {
        let ws = [w(None, "chrome.exe"), w(None, "chrome.exe")];
        assert_eq!(best("chrome.exe", &ws), Some(0));
        let ws = [w(None, "other.exe"), w(Some("Chrome"), "x.exe"), w(Some("chrome"), "y.exe")];
        assert_eq!(best("CHROME", &ws), Some(1));
        // A higher rank beats an earlier window of a lower rank.
        let ws = [w(None, "chrome.exe"), w(None, "Chrome.Beta.exe")];
        assert_eq!(best("Chrome.Beta.exe", &ws), Some(1));
    }

    #[test]
    fn no_substring_matches() {
        let ws = [w(None, "chromedriver.exe"), w(None, "spotifylauncher.exe"), w(Some("Chrome.Canary"), "canary.exe")];
        assert_eq!(best("chrome", &ws), None);
        assert_eq!(best("Spotify", &ws), None);
        assert_eq!(best("Chrome.Can", &ws), None);
        assert_eq!(best("Chrome.Canary", &ws), Some(2));
        let ws = [w(None, "Microsoft.exe"), w(None, "chrome.exe")];
        assert_eq!(best("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic", &ws), None);
    }

    #[test]
    fn empty_inputs() {
        assert_eq!(best("", &[w(None, "")]), None);
        assert_eq!(best("  ", &[w(None, "a.exe")]), None);
        assert_eq!(best("chrome", &[]), None);
        assert_eq!(best(".", &[w(None, "")]), None);
        assert_eq!(best("a!", &[w(None, "")]), None);
        assert_eq!(best("chrome.exe", &[w(None, "")]), None);
    }
}
