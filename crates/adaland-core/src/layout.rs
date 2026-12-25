//! Sizes and hit areas, in DPI-independent units.

use crate::cards::{Filter, PER_PAGE};
use crate::config::{Config, Mode, Position};
use crate::state::{Flash, State, Tab};

/// Space between the screen edge and a floating island.
pub const GAP: f32 = 8.0;
pub const RADIUS: f32 = 16.0;
pub const SLOTS: usize = 3;
/// Drawing surface: the biggest island plus room for spring overshoot.
pub const SURFACE_W: f32 = 680.0;
pub const SURFACE_H: f32 = 132.0;

const PANEL_W: f32 = 640.0;
const PANEL_H: f32 = 112.0;
const PANEL_H_SHORT: f32 = 80.0;
pub const MESSAGE_W: f32 = 480.0;
/// Length of the resting island on the left and right edge.
const SIDE_H: f32 = 120.0;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
}

/// What the island shows. Each scene has its own drawing code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    Line,
    Idle,
    Media,
    Launch,
    Tools,
    Cards,
    Mixer,
    /// Place to drop something.
    Drop,
    Flash(Flash),
}

impl Scene {
    /// `None` while the island is hidden.
    pub fn of(state: State, tab: Tab) -> Option<Self> {
        Some(match (state, tab) {
            (State::ThinLine, _) => Self::Line,
            (State::Idle, _) => Self::Idle,
            (State::Expanded, Tab::Media) => Self::Media,
            (State::Expanded, Tab::Launch) => Self::Launch,
            (State::Expanded, Tab::Tools) => Self::Tools,
            (State::Expanded, Tab::Cards) => Self::Cards,
            (State::Expanded, Tab::Mixer) => Self::Mixer,
            (State::Drop, _) => Self::Drop,
            (State::Flash(flash), _) => Self::Flash(flash),
            (State::Hidden, _) => return None,
        })
    }

    /// Only the island under the pointer shows this. The other monitors stay at rest.
    pub fn is_for_one(self) -> bool {
        self.is_panel() || self == Self::Drop
    }

    pub fn is_panel(self) -> bool {
        matches!(self, Self::Media | Self::Launch | Self::Tools | Self::Cards | Self::Mixer)
    }
}

/// Facts about the media that change the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MediaFacts {
    pub has_timeline: bool,
    pub many_sessions: bool,
}

/// What the cards panel has to offer now.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CardFacts {
    /// Cards on this page.
    pub shown: usize,
    pub pages: usize,
    pub has_shelf: bool,
    /// A button that turns the clipboard history on, in place of the cards.
    pub offer: bool,
}

/// Everything that decides which controls a panel has.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Facts {
    pub media: MediaFacts,
    pub has_cards: bool,
    pub has_mic: bool,
    /// Programs in the mixer.
    pub apps: usize,
    pub cards: CardFacts,
}

/// Size of the island body and its distance to the screen edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub w: f32,
    pub h: f32,
    pub gap: f32,
}

pub fn is_side(position: Position) -> bool {
    matches!(position, Position::Left | Position::Right)
}

pub fn shape(scene: Scene, cfg: &Config, media: MediaFacts) -> Shape {
    let gap = if cfg.mode == Mode::Notch { 0.0 } else { GAP };
    let side = is_side(cfg.position);
    let (w, h) = match scene {
        Scene::Line => {
            let thick = cfg.thin_line_height as f32;
            let (w, h) = if side { (thick, SIDE_H) } else { (180.0, thick) };
            return Shape { w, h, gap: 0.0 };
        }
        Scene::Idle if side => (44.0, SIDE_H),
        Scene::Idle => (200.0, 34.0),
        Scene::Media if !media.has_timeline => (PANEL_W, PANEL_H_SHORT),
        Scene::Media | Scene::Launch | Scene::Tools | Scene::Cards | Scene::Mixer | Scene::Drop => (PANEL_W, PANEL_H),
        Scene::Flash(Flash::Media) => (400.0, 64.0),
        Scene::Flash(Flash::Volume | Flash::Brightness) => (240.0, 36.0),
        Scene::Flash(Flash::Message) => (MESSAGE_W, 44.0),
        Scene::Flash(_) => (300.0, 44.0),
    };
    Shape { w, h, gap }
}

/// Place of the island on the surface. The surface touches the same edge.
pub fn body(position: Position, s: Shape) -> Rect {
    let (x, y) = ((SURFACE_W - s.w) / 2.0, (SURFACE_H - s.h) / 2.0);
    match position {
        Position::Top => Rect::new(x, s.gap, s.w, s.h),
        Position::Bottom => Rect::new(x, SURFACE_H - s.gap - s.h, s.w, s.h),
        Position::Left => Rect::new(s.gap, y, s.w, s.h),
        Position::Right => Rect::new(SURFACE_W - s.gap - s.w, y, s.w, s.h),
    }
}

/// Grows a body over its gap to the screen edge.
fn to_edge(position: Position, b: Rect) -> Rect {
    match position {
        Position::Top => Rect { y: 0.0, h: b.bottom(), ..b },
        Position::Bottom => Rect { h: SURFACE_H - b.y, ..b },
        Position::Left => Rect { x: 0.0, w: b.right(), ..b },
        Position::Right => Rect { w: SURFACE_W - b.x, ..b },
    }
}

/// Area that takes the mouse. It reaches the screen edge, so a pointer pushed
/// against the edge is on the island.
pub fn hot_area(scene: Scene, s: Shape, cfg: &Config) -> Rect {
    let mut s = s;
    if scene == Scene::Line {
        let zone = cfg.hot_zone_height as f32;
        if is_side(cfg.position) { s.w = s.w.max(zone) } else { s.h = s.h.max(zone) }
    }
    to_edge(cfg.position, body(cfg.position, s))
}

/// Window area during a motion: start, target and the overshoot of the spring.
pub fn motion_area(now: Shape, target: Shape, cfg: &Config) -> Rect {
    let big = Shape { w: now.w.max(target.w) + 24.0, h: now.h.max(target.h) + 8.0, gap: now.gap.max(target.gap) };
    let a = to_edge(cfg.position, body(cfg.position, big));
    let (x, y) = (a.x.max(0.0), a.y.max(0.0));
    Rect::new(x, y, a.right().min(SURFACE_W) - x, a.bottom().min(SURFACE_H) - y)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Cover,
    Session,
    Previous,
    PlayPause,
    Next,
    Seek,
    Volume,
    /// Place in the mixer.
    AppVolume(usize),
    AppMute(usize),
    Tab(Tab),
    Slot(usize),
    TimerDigits,
    TimerLess,
    TimerMore,
    TimerToggle,
    TimerReset,
    WatchToggle,
    WatchReset,
    Pomodoro,
    Awake,
    Mic,
    Filter(Filter),
    PageBack,
    PageNext,
    /// Place on the page, from the left.
    Card(usize),
    PinCard(usize),
    DeleteCard(usize),
    ClipboardOn,
}

impl Hit {
    /// The card under the pointer, also when the pointer is on one of its buttons.
    pub fn card(self) -> Option<usize> {
        match self {
            Self::Card(i) | Self::PinCard(i) | Self::DeleteCard(i) => Some(i),
            _ => None,
        }
    }
}

/// Positions inside the media panel. The origin is the panel's top-left corner.
#[derive(Debug, Clone, Copy)]
pub struct MediaPanel {
    pub cover: Rect,
    pub title: Rect,
    pub artist: Rect,
    /// Switches to the next player. Only with more than one.
    pub session: Option<Rect>,
    pub previous: Rect,
    pub play: Rect,
    pub next: Rect,
    pub elapsed: Rect,
    pub duration: Rect,
    /// Visible track of the seek bar.
    pub track: Rect,
    /// Larger area that takes the click.
    pub seek: Rect,
}

pub fn media_panel(media: MediaFacts) -> MediaPanel {
    let (cover, text_y, button_y) = if media.has_timeline {
        (Rect::new(16.0, 16.0, 80.0, 80.0), 18.0, 16.0)
    } else {
        (Rect::new(14.0, 14.0, 52.0, 52.0), 19.0, 22.0)
    };
    let x = cover.right() + 16.0;
    let text_w = 412.0 - x - if media.many_sessions { 36.0 } else { 0.0 };
    let button = |i: f32| Rect::new(424.0 + i * 38.0, button_y, 36.0, 36.0);
    let track = Rect::new(x + 42.0, 83.0, 534.0 - 42.0 - x - 42.0, 4.0);
    MediaPanel {
        cover,
        title: Rect::new(x, text_y, text_w, 22.0),
        artist: Rect::new(x, text_y + 22.0, text_w, 19.0),
        session: media.many_sessions.then(|| Rect::new(384.0, button_y + 4.0, 28.0, 28.0)),
        previous: button(0.0),
        play: button(1.0),
        next: button(2.0),
        elapsed: Rect::new(x, 76.0, 40.0, 18.0),
        duration: Rect::new(494.0, 76.0, 40.0, 18.0),
        track,
        seek: Rect::new(track.x, 73.0, track.w, 24.0),
    }
}

/// One clock of the tools panel.
#[derive(Debug, Clone, Copy)]
pub struct ClockPanel {
    pub caption: Rect,
    pub digits: Rect,
    pub toggle: Rect,
    pub reset: Rect,
    pub bar: Rect,
}

const fn clock_panel(x: f32) -> ClockPanel {
    ClockPanel {
        caption: Rect::new(x, 12.0, 140.0, 20.0),
        digits: Rect::new(x, 36.0, 132.0, 42.0),
        toggle: Rect::new(x + 136.0, 39.0, 36.0, 36.0),
        reset: Rect::new(x + 176.0, 39.0, 36.0, 36.0),
        bar: Rect::new(x, 90.0, 212.0, 4.0),
    }
}

pub const TIMER: ClockPanel = clock_panel(24.0);
pub const WATCH: ClockPanel = clock_panel(284.0);
/// Mutes the microphone. Only when that feature is on.
pub const MIC: Rect = Rect::new(504.0, 18.0, 36.0, 36.0);
pub const POMODORO: Rect = Rect::new(240.0, 10.0, 24.0, 24.0);
pub const TIMER_LESS: Rect = Rect::new(184.0, 10.0, 24.0, 24.0);
pub const TIMER_MORE: Rect = Rect::new(212.0, 10.0, 24.0, 24.0);

/// Keeps the screen on. In line with the clocks when there is no microphone button.
pub fn awake_button(has_mic: bool) -> Rect {
    Rect::new(504.0, if has_mic { 58.0 } else { 39.0 }, 36.0, 36.0)
}

/// Volume control and tab buttons have the same place on every panel.
pub fn volume_button(panel_h: f32) -> Rect {
    Rect::new(546.0, panel_h / 2.0 - 26.0, 44.0, 52.0)
}

/// Opens the mixer. The short panel has no room for it.
pub fn mixer_button(panel_h: f32) -> Option<Rect> {
    (panel_h >= PANEL_H).then_some(Rect::new(556.0, 84.0, 24.0, 24.0))
}

/// Most programs in the mixer.
pub const MAX_APPS: usize = 6;

/// One program: a mute button, the name, a bar and a number.
#[derive(Debug, Clone, Copy)]
pub struct AppRow {
    /// The wheel changes the volume here.
    pub area: Rect,
    pub mute: Rect,
    pub name: Rect,
    pub bar: Rect,
    pub number: Rect,
}

/// Two columns, first down and then to the right.
pub fn app_row(index: usize) -> AppRow {
    let (x, y) = (12.0 + (index / 3) as f32 * 264.0, 7.0 + (index % 3) as f32 * 33.0);
    AppRow {
        area: Rect::new(x, y, 258.0, 32.0),
        mute: Rect::new(x + 2.0, y + 2.0, 28.0, 28.0),
        name: Rect::new(x + 36.0, y, 102.0, 32.0),
        bar: Rect::new(x + 144.0, y + 14.0, 74.0, 4.0),
        number: Rect::new(x + 222.0, y, 30.0, 32.0),
    }
}

/// Four buttons need less space on the short panel.
pub fn tab_button(tab: Tab, panel_h: f32, has_cards: bool) -> Rect {
    let count = Tab::enabled(has_cards).len() as f32;
    let pitch = if panel_h < count * 25.0 { 19.0 } else { 25.0 };
    let top = ((panel_h - (count * pitch - 1.0)) / 2.0).floor();
    Rect::new(602.0, top + tab as usize as f32 * pitch, 24.0, pitch - 1.0)
}

pub const LAUNCH_CLOCK: Rect = Rect::new(24.0, 0.0, 180.0, PANEL_H);
/// Side of the icon inside a slot.
pub const SLOT_ICON: f32 = 32.0;

pub fn slot(index: usize) -> Rect {
    Rect::new(214.0 + index as f32 * 108.0, 12.0, 104.0, 88.0)
}

/// Right end of the cards area. The wheel turns pages left of it.
pub const CARDS_END: f32 = 534.0;
pub const PAGE_BACK: Rect = Rect::new(448.0, 8.0, 22.0, 22.0);
pub const PAGE_TEXT: Rect = Rect::new(470.0, 8.0, 42.0, 22.0);
pub const PAGE_NEXT: Rect = Rect::new(512.0, 8.0, 22.0, 22.0);
pub const CLIPBOARD_ON: Rect = Rect::new(448.0, 54.0, 86.0, 30.0);
const CARDS_X: f32 = 16.0;

/// Filter buttons in one line. The widths fit the Turkish and the English words.
pub fn filter_button(filter: Filter, has_shelf: bool) -> Rect {
    let width = |f: Filter| match f {
        Filter::Shelf | Filter::All => 48.0,
        Filter::Text => 50.0,
        Filter::Link => 66.0,
        Filter::Picture => 52.0,
        Filter::Pinned => 56.0,
    };
    let before = Filter::enabled(has_shelf).iter().take_while(|&&f| f != filter);
    Rect::new(CARDS_X + before.map(|&f| width(f) + 2.0).sum::<f32>(), 8.0, width(filter), 22.0)
}

pub fn card(index: usize) -> Rect {
    let w = 98.0;
    Rect::new(CARDS_X + index as f32 * (w + 7.0), 36.0, w, 68.0)
}

/// The buttons of the card under the pointer, at its bottom right corner.
pub fn card_buttons(index: usize) -> [Rect; 2] {
    let c = card(index);
    [48.0, 26.0].map(|from_right| Rect::new(c.right() - from_right, c.bottom() - 26.0, 22.0, 22.0))
}

fn card_controls(facts: CardFacts) -> Vec<(Rect, Hit)> {
    let filters = Filter::enabled(facts.has_shelf).iter();
    let mut all: Vec<_> = filters.map(|&f| (filter_button(f, facts.has_shelf), Hit::Filter(f))).collect();
    if facts.pages > 1 {
        all.extend([(PAGE_BACK, Hit::PageBack), (PAGE_NEXT, Hit::PageNext)]);
    }
    if facts.offer {
        all.push((CLIPBOARD_ON, Hit::ClipboardOn));
    }
    // The buttons are on their card, so they come first.
    for i in 0..facts.shown.min(PER_PAGE) {
        let [pin, delete] = card_buttons(i);
        all.extend([(pin, Hit::PinCard(i)), (delete, Hit::DeleteCard(i)), (card(i), Hit::Card(i))]);
    }
    all
}

/// Every control of a panel with its place. The first match wins.
pub fn controls(scene: Scene, facts: Facts) -> Vec<(Rect, Hit)> {
    let media = facts.media;
    let mut all = match scene {
        Scene::Media => {
            let p = media_panel(media);
            let mut all = vec![
                (p.cover, Hit::Cover),
                (p.previous, Hit::Previous),
                (p.play, Hit::PlayPause),
                (p.next, Hit::Next),
            ];
            all.extend(p.session.map(|r| (r, Hit::Session)));
            all.extend(media.has_timeline.then_some((p.seek, Hit::Seek)));
            all
        }
        Scene::Launch => (0..SLOTS).map(|i| (slot(i), Hit::Slot(i))).collect(),
        Scene::Tools => [
            (TIMER.digits, Hit::TimerDigits),
            (TIMER_LESS, Hit::TimerLess),
            (TIMER_MORE, Hit::TimerMore),
            (TIMER.toggle, Hit::TimerToggle),
            (TIMER.reset, Hit::TimerReset),
            (WATCH.toggle, Hit::WatchToggle),
            (WATCH.reset, Hit::WatchReset),
            (POMODORO, Hit::Pomodoro),
            (awake_button(facts.has_mic), Hit::Awake),
        ]
        .into_iter()
        .chain(facts.has_mic.then_some((MIC, Hit::Mic)))
        .collect(),
        Scene::Cards => card_controls(facts.cards),
        // The button is on its row, so it comes first.
        Scene::Mixer => (0..facts.apps.min(MAX_APPS))
            .flat_map(|i| [(app_row(i).mute, Hit::AppMute(i)), (app_row(i).area, Hit::AppVolume(i))])
            .collect(),
        _ => return Vec::new(),
    };
    let panel_h = panel_height(scene, media);
    all.push((volume_button(panel_h), Hit::Volume));
    all.extend(mixer_button(panel_h).map(|r| (r, Hit::Tab(Tab::Mixer))));
    let tabs = Tab::enabled(facts.has_cards).iter();
    all.extend(tabs.map(|&tab| (tab_button(tab, panel_h, facts.has_cards), Hit::Tab(tab))));
    all
}

pub fn panel_height(scene: Scene, media: MediaFacts) -> f32 {
    if scene == Scene::Media && !media.has_timeline { PANEL_H_SHORT } else { PANEL_H }
}

/// Finds the control at a point relative to the panel's top-left corner.
pub fn hit(scene: Scene, facts: Facts, x: f32, y: f32) -> Option<Hit> {
    controls(scene, facts).into_iter().find(|(r, _)| r.contains(x, y)).map(|(_, h)| h)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLASHES: [Flash; 10] = [
        Flash::Media,
        Flash::Power,
        Flash::Device,
        Flash::LowBattery,
        Flash::Drive,
        Flash::Message,
        Flash::Timer,
        Flash::Mic,
        Flash::Brightness,
        Flash::Volume,
    ];
    const POSITIONS: [Position; 4] = [Position::Top, Position::Bottom, Position::Left, Position::Right];

    fn scenes() -> Vec<Scene> {
        let mut all = vec![Scene::Line, Scene::Idle, Scene::Media, Scene::Launch, Scene::Tools, Scene::Cards, Scene::Mixer, Scene::Drop];
        all.extend(FLASHES.map(Scene::Flash));
        all
    }

    fn facts() -> [MediaFacts; 4] {
        [(false, false), (false, true), (true, false), (true, true)]
            .map(|(has_timeline, many_sessions)| MediaFacts { has_timeline, many_sessions })
    }

    fn at(position: Position) -> Config {
        Config { position, ..Config::default() }
    }

    #[test]
    fn every_shape_fits_the_surface_with_overshoot() {
        for cfg in POSITIONS.map(at) {
            for scene in scenes() {
                for media in facts() {
                    let s = shape(scene, &cfg, media);
                    let big = body(cfg.position, Shape { w: s.w * 1.04, h: s.h * 1.04, gap: s.gap * 1.04 });
                    assert!(big.x >= 0.0 && big.right() <= SURFACE_W, "{scene:?} {big:?}");
                    assert!(big.y >= 0.0 && big.bottom() <= SURFACE_H, "{scene:?} {big:?}");
                    let centred = if is_side(cfg.position) { s.h } else { s.w };
                    assert_eq!(centred % 2.0, 0.0, "odd sizes blur when centred");
                }
            }
        }
    }

    #[test]
    fn the_hot_area_touches_the_edge() {
        for cfg in POSITIONS.map(at) {
            for scene in scenes() {
                let a = hot_area(scene, shape(scene, &cfg, MediaFacts::default()), &cfg);
                let touches = match cfg.position {
                    Position::Top => a.y == 0.0,
                    Position::Bottom => a.bottom() == SURFACE_H,
                    Position::Left => a.x == 0.0,
                    Position::Right => a.right() == SURFACE_W,
                };
                assert!(touches, "{scene:?} {a:?}");
            }
        }
    }

    #[test]
    fn thin_line_takes_the_mouse_in_the_whole_hot_zone() {
        let cfg = Config::default();
        let area = hot_area(Scene::Line, shape(Scene::Line, &cfg, MediaFacts::default()), &cfg);
        assert!(area.contains(SURFACE_W / 2.0, 3.0));
        assert!(!area.contains(SURFACE_W / 2.0, 4.0));
        let cfg = at(Position::Right);
        let area = hot_area(Scene::Line, shape(Scene::Line, &cfg, MediaFacts::default()), &cfg);
        assert!(area.contains(SURFACE_W - 3.0, SURFACE_H / 2.0));
        assert!(!area.contains(SURFACE_W - 5.0, SURFACE_H / 2.0));
    }

    #[test]
    fn the_motion_area_covers_both_ends_and_stays_on_the_surface() {
        for cfg in POSITIONS.map(at) {
            let small = shape(Scene::Line, &cfg, MediaFacts::default());
            let big = shape(Scene::Launch, &cfg, MediaFacts::default());
            for (from, to) in [(small, big), (big, small)] {
                let a = motion_area(from, to, &cfg);
                assert!(a.x >= 0.0 && a.y >= 0.0 && a.right() <= SURFACE_W && a.bottom() <= SURFACE_H);
                for s in [from, to] {
                    let b = body(cfg.position, s);
                    assert!(a.x <= b.x && a.y <= b.y && a.right() >= b.right() && a.bottom() >= b.bottom());
                }
            }
        }
    }

    #[test]
    fn controls_do_not_overlap() {
        let cards = [
            CardFacts { shown: 5, pages: 9, has_shelf: true, offer: false },
            CardFacts { shown: 0, pages: 1, has_shelf: true, offer: true },
            CardFacts { shown: 5, pages: 2, has_shelf: false, offer: false },
        ];
        for scene in [Scene::Media, Scene::Launch, Scene::Tools, Scene::Cards, Scene::Mixer] {
            for (i, media) in facts().into_iter().enumerate() {
                let facts = Facts { media, has_cards: i % 2 == 0 || scene == Scene::Cards, has_mic: i % 2 == 0, apps: 9, cards: cards[i % 3] };
                let h = shape(scene, &Config::default(), media).h;
                let mut all: Vec<Rect> = controls(scene, facts)
                    .into_iter()
                    .filter(|(_, hit)| !matches!(hit, Hit::PinCard(_) | Hit::DeleteCard(_) | Hit::AppMute(_)))
                    .map(|(r, _)| r)
                    .collect();
                if scene == Scene::Media {
                    let p = media_panel(media);
                    all.extend([p.title, p.artist]);
                    if media.has_timeline {
                        all.extend([p.elapsed, p.duration]);
                    }
                }
                if scene == Scene::Cards && facts.cards.pages > 1 {
                    all.push(PAGE_TEXT);
                }
                if scene == Scene::Tools {
                    all.extend([TIMER.caption, TIMER.bar, WATCH.caption]);
                }
                for (i, a) in all.iter().enumerate() {
                    assert!(a.x >= 0.0 && a.right() <= PANEL_W && a.y >= 0.0 && a.bottom() <= h, "{a:?} is outside");
                    for b in &all[i + 1..] {
                        let apart = a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y;
                        assert!(apart, "{scene:?}: {a:?} overlaps {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn hits_follow_the_scene() {
        let media = MediaFacts { has_timeline: true, many_sessions: false };
        let cards = CardFacts { shown: 2, pages: 1, has_shelf: true, offer: false };
        let facts = Facts { media, has_cards: true, has_mic: false, apps: 2, cards };
        let at = |scene, r: Rect| hit(scene, facts, r.x + r.w / 2.0, r.y + r.h / 2.0);
        let p = media_panel(media);
        assert_eq!(at(Scene::Media, p.play), Some(Hit::PlayPause));
        assert_eq!(at(Scene::Media, p.seek), Some(Hit::Seek));
        assert_eq!(at(Scene::Launch, slot(2)), Some(Hit::Slot(2)));
        assert_eq!(at(Scene::Tools, WATCH.reset), Some(Hit::WatchReset));
        assert_eq!(at(Scene::Launch, volume_button(PANEL_H)), Some(Hit::Volume));
        assert_eq!(at(Scene::Tools, MIC), None, "the feature is off");
        assert_eq!(at(Scene::Idle, p.cover), None);
        assert_eq!(at(Scene::Mixer, app_row(1).mute), Some(Hit::AppMute(1)));
        assert_eq!(at(Scene::Mixer, app_row(1).bar), Some(Hit::AppVolume(1)));
        assert_eq!(at(Scene::Mixer, app_row(2).bar), None, "there are only two");
        assert_eq!(at(Scene::Tools, mixer_button(PANEL_H).unwrap()), Some(Hit::Tab(Tab::Mixer)));
        for i in 0..MAX_APPS {
            let row = app_row(i);
            for part in [row.mute, row.name, row.bar, row.number] {
                assert!(part.x >= row.area.x && part.right() <= row.area.right() && part.bottom() <= row.area.bottom());
            }
        }
        assert_eq!(hit(Scene::Media, facts, 2.0, 2.0), None);
        assert_eq!(at(Scene::Cards, card(1)), Some(Hit::Card(1)));
        assert_eq!(at(Scene::Cards, card_buttons(1)[0]), Some(Hit::PinCard(1)));
        assert_eq!(at(Scene::Cards, card_buttons(1)[1]), Some(Hit::DeleteCard(1)));
        assert_eq!(at(Scene::Cards, card(2)), None, "there are only two");
        assert_eq!(at(Scene::Cards, PAGE_NEXT), None, "there is one page");
        assert_eq!(at(Scene::Cards, filter_button(Filter::Pinned, true)), Some(Hit::Filter(Filter::Pinned)));
    }
}
