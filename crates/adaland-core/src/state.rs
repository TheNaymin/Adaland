//! Island state machine. Time comes in as milliseconds, so every rule is testable.

use crate::config::{Config, ExpandOn, Mode, VolumeFlash};

/// The island does not close in this time after it opens.
pub const MIN_OPEN_MS: u64 = 600;
/// One wheel gesture must not skip over a tab.
pub const TAB_SWITCH_MS: u64 = 400;
/// The user sees what came onto the shelf for this time.
pub const AFTER_DROP_MS: u64 = 2000;
/// A volume change this long after a key press comes from the user.
const VOLUME_KEY_MS: u64 = 600;
/// The change can arrive before the key that made it.
const VOLUME_EARLY_MS: u64 = 150;

/// Short messages of the island.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flash {
    Media,
    Power,
    Device,
    LowBattery,
    /// A USB drive came, or it can go.
    Drive,
    /// A line from another program.
    Message,
    Timer,
    Mic,
    Brightness,
    Volume,
}

impl Flash {
    pub fn duration_ms(self) -> u64 {
        match self {
            Self::Volume | Self::Brightness => 1200,
            Self::Mic => 1500,
            Self::Power => 2500,
            Self::Media => 3600,
            Self::Device | Self::LowBattery => 3800,
            Self::Message | Self::Drive => 5000,
            Self::Timer => 8000,
        }
    }

    /// A lower rank never replaces a higher one.
    fn rank(self) -> u8 {
        match self {
            Self::Media => 0,
            Self::Power | Self::Device | Self::Drive | Self::Message => 1,
            Self::LowBattery => 2,
            Self::Timer => 3,
            Self::Mic | Self::Brightness | Self::Volume => 4,
        }
    }

    /// These wait when they cannot be shown now; the others are dropped.
    fn must_be_seen(self) -> bool {
        matches!(self, Self::Timer | Self::LowBattery | Self::Message)
    }

    /// A level changes while the user looks elsewhere, so it ignores the pointer.
    /// A drive waits for a click.
    fn opens_on_hover(self) -> bool {
        !matches!(self, Self::Drive | Self::Mic | Self::Brightness | Self::Volume)
    }

    fn is_on(self, cfg: &Config) -> bool {
        match self {
            Self::Media => cfg.media_flash,
            Self::Power | Self::LowBattery => cfg.power_flash,
            Self::Device => cfg.headphone_flash,
            Self::Brightness => cfg.brightness_flash,
            Self::Volume => cfg.volume_flash != VolumeFlash::Off,
            Self::Drive => cfg.usb_drives,
            Self::Message => cfg.external_messages,
            Self::Mic => !cfg.mic_hotkey.is_empty(),
            Self::Timer => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    ThinLine,
    Idle,
    Expanded,
    Flash(Flash),
    /// Something is dragged over the island.
    Drop,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Media,
    Launch,
    Tools,
    /// Cards: the drop shelf and the clipboard history.
    Cards,
    /// Volume of every program. Not in the row of tabs: its button is under the volume.
    Mixer,
}

impl Tab {
    /// Top to bottom. The last one exists only while it has something to show.
    const ALL: [Self; 4] = [Self::Media, Self::Launch, Self::Tools, Self::Cards];

    pub fn enabled(with_cards: bool) -> &'static [Self] {
        if with_cards { &Self::ALL } else { &Self::ALL[..3] }
    }

    fn step(self, forward: bool, tabs: &[Self]) -> Self {
        let count = tabs.len();
        let at = tabs.iter().position(|&t| t == self).unwrap_or(0);
        tabs[(at + if forward { 1 } else { count - 1 }) % count]
    }
}

pub fn has_cards(cfg: &Config) -> bool {
    cfg.shelf || cfg.clipboard
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The pointer is now inside (`true`) or outside the island.
    Pointer(bool),
    Click,
    DoubleClick,
    /// A drag keeps the island open, even when the pointer is outside.
    Drag(bool),
    /// Something from another app came over the island, or left it.
    DropHover(bool),
    /// It was dropped here.
    Dropped,
    Wheel(i32),
    SelectTab(Tab),
    Flash(Flash),
    /// The subject of this flash does not exist any more.
    FlashGone(Flash),
    /// The user pressed a media key or turned the wheel on the volume icon.
    VolumeKey,
    VolumeChanged,
    Fullscreen(bool),
    /// The pointer went to the island of another monitor. An open panel stays behind.
    OtherMonitor,
    ToggleHidden,
    ConfigChanged,
    Tick,
}

#[derive(Debug)]
pub struct Island {
    state: State,
    tab: Tab,
    /// The tab before the mixer. The mixer goes back to it.
    before_mixer: Tab,
    inside: bool,
    dragging: bool,
    fullscreen: bool,
    user_hidden: bool,
    open_at: Option<u64>,
    close_at: Option<u64>,
    flash_until: Option<u64>,
    /// Flashes that wait for a free island.
    waiting_timer: bool,
    waiting_battery: bool,
    waiting_message: bool,
    volume_key_until: u64,
    volume_changed_at: Option<u64>,
    min_open_until: u64,
    tab_locked_until: u64,
}

impl Island {
    pub fn new(cfg: &Config) -> Self {
        Self {
            state: resting(cfg),
            tab: Tab::Media,
            before_mixer: Tab::Media,
            inside: false,
            dragging: false,
            fullscreen: false,
            user_hidden: false,
            open_at: None,
            close_at: None,
            flash_until: None,
            waiting_timer: false,
            waiting_battery: false,
            waiting_message: false,
            volume_key_until: 0,
            volume_changed_at: None,
            min_open_until: 0,
            tab_locked_until: 0,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// The wheel gesture that came to this tab can still go on.
    pub fn tab_is_locked(&self, now: u64) -> bool {
        now < self.tab_locked_until
    }

    /// The message is on the island or still has to come.
    pub fn needs_message(&self) -> bool {
        self.waiting_message || self.state == State::Flash(Flash::Message)
    }

    pub fn user_hidden(&self) -> bool {
        self.user_hidden
    }

    /// Time of the next `Event::Tick` the island needs. `None`: nothing to wait for.
    pub fn next_deadline(&self) -> Option<u64> {
        [self.open_at, self.close_at, self.flash_until].into_iter().flatten().min()
    }

    pub fn handle(&mut self, event: Event, now: u64, cfg: &Config) {
        match event {
            Event::Pointer(inside) => {
                if self.inside != inside {
                    self.inside = inside;
                    self.pointer_changed(now, cfg);
                }
            }
            Event::Click if cfg.expand != ExpandOn::DoubleClick => self.open(now),
            Event::DoubleClick => self.open(now),
            Event::Click => {}
            Event::Drag(on) => {
                self.dragging = on;
                self.pointer_changed(now, cfg);
            }
            Event::DropHover(true) if self.state != State::Hidden => {
                if let State::Flash(current) = self.state {
                    self.wait(current);
                }
                self.state = State::Drop;
                self.open_at = None;
                self.close_at = None;
                self.flash_until = None;
            }
            Event::DropHover(_) if self.state != State::Drop => {}
            Event::DropHover(_) => {
                self.state = resting(cfg);
                self.show_waiting(now, cfg);
            }
            Event::Dropped if self.state == State::Drop => {
                self.tab = Tab::Cards;
                self.state = State::Expanded;
                self.min_open_until = now + AFTER_DROP_MS;
                // During a drag Windows reports no pointer. If it is here, it moves soon.
                self.inside = false;
                self.close_at = Some(self.min_open_until);
            }
            Event::Dropped => {}
            Event::Wheel(steps) => {
                if self.state == State::Expanded && steps != 0 && now >= self.tab_locked_until {
                    // Down goes forward, as in a list.
                    self.leave_mixer();
                    self.tab = self.tab.step(steps < 0, Tab::enabled(has_cards(cfg)));
                    self.tab_locked_until = now + TAB_SWITCH_MS;
                }
            }
            // A second click on its button closes the mixer.
            Event::SelectTab(Tab::Mixer) if self.tab == Tab::Mixer => self.leave_mixer(),
            Event::SelectTab(tab) => {
                self.before_mixer = self.tab;
                self.tab = tab;
            }
            Event::Flash(flash) => self.flash(flash, now, cfg),
            Event::FlashGone(flash) => {
                match flash {
                    Flash::Timer => self.waiting_timer = false,
                    Flash::LowBattery => self.waiting_battery = false,
                    Flash::Message => self.waiting_message = false,
                    _ => {}
                }
                if self.state == State::Flash(flash) {
                    self.end_flash(now, cfg);
                }
            }
            Event::VolumeKey => {
                self.volume_key_until = now + VOLUME_KEY_MS;
                if self.volume_changed_at.is_some_and(|at| now <= at + VOLUME_EARLY_MS) {
                    self.flash(Flash::Volume, now, cfg);
                }
            }
            Event::VolumeChanged => {
                self.volume_changed_at = Some(now);
                // A held key sends one report, so an open flash is proof enough.
                let by_user = now <= self.volume_key_until || self.state == State::Flash(Flash::Volume);
                if cfg.volume_flash == VolumeFlash::Always || by_user {
                    self.flash(Flash::Volume, now, cfg);
                }
            }
            Event::Fullscreen(on) => {
                self.fullscreen = on;
                self.visibility_changed(now, cfg);
            }
            Event::OtherMonitor => {
                self.inside = false;
                self.open_at = None;
                if matches!(self.state, State::Expanded | State::Drop) {
                    self.dragging = false;
                    self.close_at = None;
                    self.state = resting(cfg);
                    self.show_waiting(now, cfg);
                }
            }
            Event::ToggleHidden => {
                self.user_hidden = !self.user_hidden;
                self.visibility_changed(now, cfg);
            }
            Event::ConfigChanged => {
                if self.before_mixer == Tab::Cards && !has_cards(cfg) {
                    self.before_mixer = Tab::Media;
                }
                if self.tab == Tab::Cards && !has_cards(cfg) {
                    self.tab = Tab::Media;
                }
                if matches!(self.state, State::ThinLine | State::Idle) {
                    self.state = resting(cfg);
                }
                self.visibility_changed(now, cfg);
            }
            Event::Tick => self.tick(now, cfg),
        }
    }

    fn tick(&mut self, now: u64, cfg: &Config) {
        let due = |t: Option<u64>| t.is_some_and(|t| now >= t);
        if due(self.open_at) {
            self.open(now);
        }
        if due(self.close_at) {
            self.close_at = None;
            self.state = resting(cfg);
            self.show_waiting(now, cfg);
        }
        if due(self.flash_until) {
            self.end_flash(now, cfg);
        }
    }

    fn end_flash(&mut self, now: u64, cfg: &Config) {
        self.flash_until = None;
        self.state = resting(cfg);
        self.show_waiting(now, cfg);
        // The pointer may have waited on the island while the flash was shown.
        self.pointer_changed(now, cfg);
    }

    fn show_waiting(&mut self, now: u64, cfg: &Config) {
        if std::mem::take(&mut self.waiting_timer) {
            self.flash(Flash::Timer, now, cfg);
        }
        if std::mem::take(&mut self.waiting_battery) {
            self.flash(Flash::LowBattery, now, cfg);
        }
        if std::mem::take(&mut self.waiting_message) {
            self.flash(Flash::Message, now, cfg);
        }
    }

    fn pointer_changed(&mut self, now: u64, cfg: &Config) {
        self.open_at = None;
        self.close_at = None;
        match self.state {
            State::ThinLine | State::Idle | State::Flash(_) => {
                let opens = !matches!(self.state, State::Flash(f) if !f.opens_on_hover());
                if self.inside && opens && cfg.expand == ExpandOn::Hover {
                    self.open_at = Some(now + cfg.open_delay_ms as u64);
                }
            }
            State::Expanded => {
                if !self.inside && !self.dragging {
                    self.close_at = Some((now + cfg.close_delay_ms as u64).max(self.min_open_until));
                }
            }
            State::Drop | State::Hidden => {}
        }
    }

    fn leave_mixer(&mut self) {
        if self.tab == Tab::Mixer {
            self.tab = self.before_mixer;
        }
    }

    fn open(&mut self, now: u64) {
        if matches!(self.state, State::Expanded | State::Drop | State::Hidden) {
            return;
        }
        self.leave_mixer();
        match self.state {
            State::Flash(Flash::Timer) => self.tab = Tab::Tools,
            State::Flash(Flash::Media) => self.tab = Tab::Media,
            _ => {}
        }
        self.state = State::Expanded;
        self.min_open_until = now + MIN_OPEN_MS;
        self.open_at = None;
        self.flash_until = None;
        // A fast pointer can leave before the click arrives.
        self.close_at = (!self.inside).then_some(self.min_open_until);
    }

    fn flash(&mut self, flash: Flash, now: u64, cfg: &Config) {
        if !flash.is_on(cfg) {
            return;
        }
        let free = match self.state {
            State::ThinLine | State::Idle => true,
            State::Flash(current) => flash.rank() >= current.rank(),
            // The open tools panel already shows the end of the timer.
            State::Expanded if self.tab == Tab::Tools && flash == Flash::Timer => return,
            State::Expanded | State::Drop | State::Hidden => false,
        };
        if !free {
            self.wait(flash);
            return;
        }
        if let State::Flash(current) = self.state
            && current != flash
        {
            self.wait(current);
        }
        if !flash.opens_on_hover() {
            self.open_at = None;
        }
        self.state = State::Flash(flash);
        self.flash_until = Some(now + flash.duration_ms());
    }

    fn wait(&mut self, flash: Flash) {
        if flash.must_be_seen() {
            self.waiting_timer |= flash == Flash::Timer;
            self.waiting_battery |= flash == Flash::LowBattery;
            self.waiting_message |= flash == Flash::Message;
        }
    }

    fn visibility_changed(&mut self, now: u64, cfg: &Config) {
        let hide = self.user_hidden || (self.fullscreen && cfg.hide_in_fullscreen);
        if hide == (self.state == State::Hidden) {
            return;
        }
        if let State::Flash(current) = self.state {
            self.wait(current);
        }
        self.state = if hide { State::Hidden } else { resting(cfg) };
        self.inside = false;
        self.dragging = false;
        self.open_at = None;
        self.close_at = None;
        self.flash_until = None;
        if !hide {
            self.show_waiting(now, cfg);
        }
    }
}

/// What the island shows when nothing happens.
pub fn resting(cfg: &Config) -> State {
    if cfg.mode == Mode::ThinLine { State::ThinLine } else { State::Idle }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (Island, Config) {
        let cfg = Config::default();
        (Island::new(&cfg), cfg)
    }

    fn opened_at_40() -> (Island, Config) {
        let (mut i, cfg) = setup();
        i.handle(Event::Pointer(true), 0, &cfg);
        i.handle(Event::Tick, 40, &cfg);
        assert_eq!(i.state(), State::Expanded);
        (i, cfg)
    }

    #[test]
    fn hover_opens_after_the_delay_only() {
        let (mut i, cfg) = setup();
        i.handle(Event::Pointer(true), 0, &cfg);
        i.handle(Event::Tick, 39, &cfg);
        assert_eq!(i.state(), State::ThinLine);
        assert_eq!(i.next_deadline(), Some(40));
        i.handle(Event::Tick, 40, &cfg);
        assert_eq!(i.state(), State::Expanded);
        assert_eq!(i.next_deadline(), None);
    }

    #[test]
    fn fast_pass_does_not_open() {
        let (mut i, cfg) = setup();
        i.handle(Event::Pointer(true), 0, &cfg);
        i.handle(Event::Pointer(false), 20, &cfg);
        assert_eq!(i.next_deadline(), None);
        i.handle(Event::Tick, 100, &cfg);
        assert_eq!(i.state(), State::ThinLine);
    }

    #[test]
    fn stays_open_for_the_minimum_time() {
        let (mut i, cfg) = opened_at_40();
        i.handle(Event::Pointer(false), 100, &cfg);
        assert_eq!(i.next_deadline(), Some(640));
        i.handle(Event::Tick, 640, &cfg);
        assert_eq!(i.state(), State::ThinLine);
    }

    #[test]
    fn closes_after_the_delay_and_return_cancels_it() {
        let (mut i, cfg) = opened_at_40();
        i.handle(Event::Pointer(false), 5000, &cfg);
        assert_eq!(i.next_deadline(), Some(5040));
        i.handle(Event::Pointer(true), 5020, &cfg);
        assert_eq!(i.next_deadline(), None);
    }

    #[test]
    fn drag_keeps_it_open() {
        let (mut i, cfg) = opened_at_40();
        i.handle(Event::Drag(true), 1000, &cfg);
        i.handle(Event::Pointer(false), 1100, &cfg);
        assert_eq!(i.next_deadline(), None);
        i.handle(Event::Drag(false), 2000, &cfg);
        assert_eq!(i.next_deadline(), Some(2040));
    }

    #[test]
    fn click_modes() {
        let (mut i, mut cfg) = setup();
        cfg.expand = ExpandOn::Click;
        i.handle(Event::Pointer(true), 0, &cfg);
        assert_eq!(i.next_deadline(), None);
        i.handle(Event::Click, 10, &cfg);
        assert_eq!(i.state(), State::Expanded);

        let (mut i, mut cfg) = setup();
        cfg.expand = ExpandOn::DoubleClick;
        i.handle(Event::Pointer(true), 0, &cfg);
        i.handle(Event::Click, 10, &cfg);
        assert_eq!(i.state(), State::ThinLine);
        i.handle(Event::DoubleClick, 20, &cfg);
        assert_eq!(i.state(), State::Expanded);
    }

    #[test]
    fn media_flash_shows_and_ends() {
        let (mut i, cfg) = setup();
        i.handle(Event::Flash(Flash::Media), 0, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Media));
        i.handle(Event::Tick, 3600, &cfg);
        assert_eq!(i.state(), State::ThinLine);
        assert_eq!(i.next_deadline(), None);
    }

    #[test]
    fn mic_flash_needs_the_shortcut() {
        let (mut i, mut cfg) = setup();
        i.handle(Event::Flash(Flash::Mic), 0, &cfg);
        assert_eq!(i.state(), State::ThinLine);
        cfg.mic_hotkey = "Ctrl+Alt+M".into();
        i.handle(Event::Flash(Flash::Timer), 0, &cfg);
        i.handle(Event::Flash(Flash::Mic), 10, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Mic));
        i.handle(Event::Tick, 1510, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Timer), "the end of the timer still comes");
    }

    #[test]
    fn a_message_waits_for_a_free_island() {
        let (mut i, mut cfg) = setup();
        i.handle(Event::Flash(Flash::Message), 0, &cfg);
        assert!(!i.needs_message(), "off by default");
        cfg.external_messages = true;
        i.handle(Event::ToggleHidden, 0, &cfg);
        i.handle(Event::Flash(Flash::Message), 10, &cfg);
        assert_eq!(i.state(), State::Hidden);
        assert!(i.needs_message());
        i.handle(Event::ToggleHidden, 20, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Message));
        i.handle(Event::Flash(Flash::Timer), 30, &cfg);
        i.handle(Event::Flash(Flash::Media), 40, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Timer));
        i.handle(Event::Tick, 8030, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Message));
        i.handle(Event::Tick, 13030, &cfg);
        assert_eq!((i.state(), i.needs_message()), (State::ThinLine, false));
    }

    #[test]
    fn a_drive_stays_under_the_pointer() {
        let (mut i, mut cfg) = setup();
        i.handle(Event::Flash(Flash::Drive), 0, &cfg);
        assert_eq!(i.state(), State::ThinLine, "off by default");
        cfg.usb_drives = true;
        i.handle(Event::Flash(Flash::Drive), 0, &cfg);
        i.handle(Event::Pointer(true), 100, &cfg);
        i.handle(Event::Tick, 200, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Drive), "a click must reach it");
        i.handle(Event::FlashGone(Flash::Drive), 300, &cfg);
        assert_eq!(i.state(), State::ThinLine);
    }

    #[test]
    fn the_mixer_goes_back() {
        let (mut i, mut cfg) = opened_at_40();
        i.handle(Event::SelectTab(Tab::Tools), 100, &cfg);
        i.handle(Event::SelectTab(Tab::Mixer), 200, &cfg);
        assert_eq!(i.tab(), Tab::Mixer);
        i.handle(Event::SelectTab(Tab::Mixer), 300, &cfg);
        assert_eq!(i.tab(), Tab::Tools);
        i.handle(Event::SelectTab(Tab::Mixer), 400, &cfg);
        i.handle(Event::Wheel(-1), 500, &cfg);
        assert_eq!(i.tab(), Tab::Cards, "the one after the tools");
        i.handle(Event::SelectTab(Tab::Mixer), 1000, &cfg);
        (cfg.shelf, cfg.clipboard) = (false, false);
        i.handle(Event::ConfigChanged, 1100, &cfg);
        i.handle(Event::Pointer(false), 1200, &cfg);
        i.handle(Event::Tick, 1300, &cfg);
        i.handle(Event::Click, 1400, &cfg);
        assert_eq!((i.state(), i.tab()), (State::Expanded, Tab::Media), "a closed mixer does not come back");
    }

    #[test]
    fn media_flash_ends_with_its_session() {
        let (mut i, cfg) = setup();
        i.handle(Event::Flash(Flash::Media), 0, &cfg);
        i.handle(Event::FlashGone(Flash::Media), 100, &cfg);
        assert_eq!(i.state(), State::ThinLine);
        assert_eq!(i.next_deadline(), None);
        i.handle(Event::Flash(Flash::Volume), 200, &cfg);
        i.handle(Event::FlashGone(Flash::Media), 300, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Volume));
    }

    #[test]
    fn hover_on_media_flash_opens() {
        let (mut i, cfg) = setup();
        i.handle(Event::Flash(Flash::Media), 0, &cfg);
        i.handle(Event::Pointer(true), 100, &cfg);
        i.handle(Event::Tick, 140, &cfg);
        assert_eq!(i.state(), State::Expanded);
        assert_eq!(i.next_deadline(), None);
    }

    #[test]
    fn volume_beats_media_and_restarts_its_time() {
        let (mut i, cfg) = setup();
        i.handle(Event::Flash(Flash::Media), 0, &cfg);
        i.handle(Event::Flash(Flash::Volume), 100, &cfg);
        i.handle(Event::Flash(Flash::Media), 200, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Volume));
        i.handle(Event::Flash(Flash::Volume), 1000, &cfg);
        assert_eq!(i.next_deadline(), Some(1000 + 1200));
    }

    #[test]
    fn waiting_pointer_opens_after_the_volume_flash() {
        let (mut i, cfg) = setup();
        i.handle(Event::Flash(Flash::Volume), 0, &cfg);
        i.handle(Event::Pointer(true), 100, &cfg);
        i.handle(Event::Tick, 1200, &cfg);
        i.handle(Event::Tick, 1200 + 40, &cfg);
        assert_eq!(i.state(), State::Expanded);
    }

    #[test]
    fn no_flash_while_expanded() {
        let (mut i, cfg) = opened_at_40();
        i.handle(Event::Flash(Flash::Media), 1000, &cfg);
        i.handle(Event::Flash(Flash::Volume), 1000, &cfg);
        assert_eq!(i.state(), State::Expanded);
        assert_eq!(i.next_deadline(), None);
    }

    #[test]
    fn media_flash_can_be_off() {
        let (mut i, mut cfg) = setup();
        cfg.media_flash = false;
        i.handle(Event::Flash(Flash::Media), 0, &cfg);
        assert_eq!(i.state(), State::ThinLine);
    }

    #[test]
    fn wheel_changes_the_tab_once_per_gesture() {
        let (mut i, cfg) = opened_at_40();
        i.handle(Event::Wheel(-1), 1000, &cfg);
        assert_eq!(i.tab(), Tab::Launch);
        i.handle(Event::Wheel(-1), 1399, &cfg);
        assert_eq!(i.tab(), Tab::Launch);
        i.handle(Event::Wheel(1), 1400, &cfg);
        assert_eq!(i.tab(), Tab::Media);
        i.handle(Event::Wheel(1), 1800, &cfg);
        assert_eq!(i.tab(), Tab::Cards);
        assert!(i.tab_is_locked(2199) && !i.tab_is_locked(2200));
    }

    #[test]
    fn the_cards_tab_needs_shelf_or_clipboard() {
        let (mut i, mut cfg) = opened_at_40();
        i.handle(Event::SelectTab(Tab::Cards), 1000, &cfg);
        cfg.shelf = false;
        cfg.clipboard = true;
        i.handle(Event::ConfigChanged, 1100, &cfg);
        assert_eq!(i.tab(), Tab::Cards);
        cfg.clipboard = false;
        i.handle(Event::ConfigChanged, 1200, &cfg);
        assert_eq!((i.state(), i.tab()), (State::Expanded, Tab::Media));
        i.handle(Event::Wheel(1), 2000, &cfg);
        assert_eq!(i.tab(), Tab::Tools);
        i.handle(Event::Wheel(-1), 3000, &cfg);
        assert_eq!(i.tab(), Tab::Media);
    }

    #[test]
    fn hidden_stops_every_deadline() {
        let (mut i, cfg) = opened_at_40();
        i.handle(Event::Pointer(false), 1000, &cfg);
        i.handle(Event::Fullscreen(true), 1010, &cfg);
        assert_eq!(i.state(), State::Hidden);
        assert_eq!(i.next_deadline(), None);
        i.handle(Event::Flash(Flash::Volume), 1020, &cfg);
        i.handle(Event::Flash(Flash::Media), 1020, &cfg);
        i.handle(Event::Click, 1020, &cfg);
        assert_eq!(i.state(), State::Hidden);
        i.handle(Event::Fullscreen(false), 2000, &cfg);
        assert_eq!(i.state(), State::ThinLine);
    }

    #[test]
    fn a_drag_opens_in_every_mode_and_leaves_without_a_trace() {
        for expand in [ExpandOn::Hover, ExpandOn::Click, ExpandOn::DoubleClick] {
            let (mut i, mut cfg) = setup();
            cfg.expand = expand;
            i.handle(Event::Flash(Flash::Timer), 0, &cfg);
            i.handle(Event::DropHover(true), 10, &cfg);
            assert_eq!((i.state(), i.next_deadline()), (State::Drop, None), "it waits for the drag");
            i.handle(Event::Pointer(false), 20, &cfg);
            i.handle(Event::Flash(Flash::Volume), 30, &cfg);
            i.handle(Event::Click, 40, &cfg);
            assert_eq!((i.state(), i.next_deadline()), (State::Drop, None));
            i.handle(Event::DropHover(false), 50, &cfg);
            assert_eq!(i.state(), State::Flash(Flash::Timer), "the message waited");
        }
    }

    #[test]
    fn a_drop_shows_the_cards() {
        let (mut i, cfg) = setup();
        i.handle(Event::DropHover(true), 0, &cfg);
        i.handle(Event::Dropped, 1000, &cfg);
        assert_eq!((i.state(), i.tab(), i.next_deadline()), (State::Expanded, Tab::Cards, Some(3000)));
        i.handle(Event::Pointer(true), 1100, &cfg);
        assert_eq!(i.next_deadline(), None);
        i.handle(Event::Pointer(false), 1200, &cfg);
        assert_eq!(i.next_deadline(), Some(3000));
        i.handle(Event::Tick, 3000, &cfg);
        assert_eq!(i.state(), State::ThinLine);
    }

    #[test]
    fn a_hidden_island_takes_no_drop() {
        let (mut i, cfg) = setup();
        i.handle(Event::ToggleHidden, 0, &cfg);
        i.handle(Event::DropHover(true), 1, &cfg);
        i.handle(Event::Dropped, 2, &cfg);
        assert_eq!(i.state(), State::Hidden);
    }

    #[test]
    fn user_hide_survives_fullscreen_exit() {
        let (mut i, cfg) = setup();
        i.handle(Event::ToggleHidden, 0, &cfg);
        i.handle(Event::Fullscreen(true), 1, &cfg);
        i.handle(Event::Fullscreen(false), 2, &cfg);
        assert_eq!(i.state(), State::Hidden);
        i.handle(Event::ToggleHidden, 3, &cfg);
        assert_eq!(i.state(), State::ThinLine);
    }

    #[test]
    fn config_change_applies_to_mode_and_fullscreen_rule() {
        let (mut i, mut cfg) = setup();
        cfg.mode = Mode::Floating;
        i.handle(Event::ConfigChanged, 0, &cfg);
        assert_eq!(i.state(), State::Idle);
        i.handle(Event::Fullscreen(true), 1, &cfg);
        cfg.hide_in_fullscreen = false;
        i.handle(Event::ConfigChanged, 2, &cfg);
        assert_eq!(i.state(), State::Idle);
    }

    #[test]
    fn volume_shows_only_for_the_user() {
        let (mut i, mut cfg) = setup();
        i.handle(Event::VolumeChanged, 1000, &cfg);
        assert_eq!(i.state(), State::ThinLine, "an app changed it");
        i.handle(Event::VolumeKey, 2000, &cfg);
        i.handle(Event::VolumeChanged, 2601, &cfg);
        assert_eq!(i.state(), State::ThinLine, "too late");
        i.handle(Event::VolumeKey, 3000, &cfg);
        i.handle(Event::VolumeChanged, 3600, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Volume));
        // A held key: more changes, no more reports.
        i.handle(Event::VolumeChanged, 4700, &cfg);
        assert_eq!(i.next_deadline(), Some(5900));
        i.handle(Event::Tick, 5900, &cfg);
        cfg.volume_flash = VolumeFlash::Always;
        i.handle(Event::VolumeChanged, 9000, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Volume));
    }

    #[test]
    fn volume_change_can_arrive_before_its_key() {
        let (mut i, cfg) = setup();
        i.handle(Event::VolumeChanged, 1000, &cfg);
        i.handle(Event::VolumeKey, 1150, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Volume));
    }

    #[test]
    fn rank_decides_and_important_flashes_wait() {
        let (mut i, cfg) = setup();
        i.handle(Event::Flash(Flash::Timer), 0, &cfg);
        i.handle(Event::Flash(Flash::LowBattery), 10, &cfg);
        i.handle(Event::Flash(Flash::Media), 20, &cfg);
        i.handle(Event::Flash(Flash::Device), 30, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Timer));
        i.handle(Event::Flash(Flash::Volume), 100, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Volume));
        i.handle(Event::Tick, 1300, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Timer), "it starts again");
        i.handle(Event::Tick, 9300, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::LowBattery));
        i.handle(Event::Tick, 13_100, &cfg);
        assert_eq!(i.state(), State::ThinLine);
        assert_eq!(i.next_deadline(), None);
    }

    #[test]
    fn timer_waits_for_a_hidden_or_open_island() {
        let (mut i, cfg) = setup();
        i.handle(Event::Fullscreen(true), 0, &cfg);
        i.handle(Event::Flash(Flash::Timer), 10, &cfg);
        assert_eq!(i.state(), State::Hidden);
        i.handle(Event::Fullscreen(false), 1000, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Timer));

        let (mut i, cfg) = opened_at_40();
        i.handle(Event::Flash(Flash::Timer), 1000, &cfg);
        i.handle(Event::Pointer(false), 2000, &cfg);
        i.handle(Event::Tick, 2040, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Timer));

        let (mut i, cfg) = opened_at_40();
        i.handle(Event::SelectTab(Tab::Tools), 900, &cfg);
        i.handle(Event::Flash(Flash::Timer), 1000, &cfg);
        i.handle(Event::Pointer(false), 2000, &cfg);
        i.handle(Event::Tick, 2040, &cfg);
        assert_eq!(i.state(), State::ThinLine, "the user saw it on the panel");
    }

    #[test]
    fn another_monitor_closes_the_panel_only() {
        let (mut i, cfg) = opened_at_40();
        i.handle(Event::Flash(Flash::Timer), 50, &cfg);
        i.handle(Event::OtherMonitor, 60, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Timer), "the end of the timer waited for this");
        i.handle(Event::OtherMonitor, 70, &cfg);
        assert_eq!(i.state(), State::Flash(Flash::Timer));
        i.handle(Event::Pointer(true), 80, &cfg);
        i.handle(Event::Tick, 1000, &cfg);
        assert_eq!(i.state(), State::Expanded, "it opens where the pointer is now");
        i.handle(Event::ToggleHidden, 1100, &cfg);
        i.handle(Event::OtherMonitor, 1200, &cfg);
        assert_eq!(i.state(), State::Hidden);
    }

    #[test]
    fn a_flash_opens_its_own_tab() {
        let (mut i, cfg) = setup();
        i.handle(Event::Flash(Flash::Timer), 0, &cfg);
        i.handle(Event::Click, 100, &cfg);
        assert_eq!((i.state(), i.tab()), (State::Expanded, Tab::Tools));
    }

    #[test]
    fn each_flash_can_be_off() {
        let cfg = Config {
            power_flash: false,
            headphone_flash: false,
            brightness_flash: false,
            volume_flash: VolumeFlash::Off,
            ..Config::default()
        };
        for flash in [Flash::Power, Flash::LowBattery, Flash::Device, Flash::Brightness, Flash::Volume] {
            let mut i = Island::new(&cfg);
            i.handle(Event::Flash(flash), 0, &cfg);
            assert_eq!(i.state(), State::ThinLine, "{flash:?}");
        }
    }
}
