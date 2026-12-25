//! The windows of the island: one, or one on every monitor. All show the same
//! island; an open panel is only on the active one, where the pointer is.

use windows::Win32::Foundation::HWND;

use crate::fullscreen;
use crate::shelf;
use crate::window::{self, Placement};

pub struct Screen {
    pub hwnd: HWND,
    pub place: Placement,
    /// Exists while a setting needs the active window of other apps.
    pub watch: Option<fullscreen::Watch>,
    /// Exists while the shelf is on.
    pub drop_target: Option<shelf::Target>,
    /// A full-screen app is on this monitor and another one still has an island.
    pub covered: bool,
    pub shown: bool,
    /// This window has an old picture.
    pub owed: bool,
    /// The swap chain gave permission for one frame that is not drawn yet.
    pub ready: bool,
}

impl Screen {
    pub fn new(hwnd: HWND, place: Placement) -> Self {
        Self { hwnd, place, watch: None, drop_target: None, covered: false, shown: false, owed: true, ready: false }
    }

    /// `first`: this window listens for all monitors.
    pub fn equip(&mut self, first: bool, watches: bool, takes_drops: bool) {
        if watches != self.watch.is_some() {
            self.watch = watches.then(|| fullscreen::Watch::new(self.hwnd, first));
        }
        if takes_drops != self.drop_target.is_some() {
            self.drop_target = takes_drops.then(|| shelf::Target::new(self.hwnd).ok()).flatten();
        }
    }

    pub fn show(&mut self, on: bool) {
        if on != self.shown {
            self.shown = on;
            self.owed = on;
            window::set_visible(self.hwnd, on);
        }
    }

    /// For the islands of the other monitors. The main window lives as long as the program.
    pub fn close(mut self) {
        self.watch = None;
        self.drop_target = None;
        window::destroy(self.hwnd);
    }
}
