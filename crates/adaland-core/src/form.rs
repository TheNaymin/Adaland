//! Settings page without a screen: rows, their places, and the keyboard focus.

use crate::config_edit::Setting;
use crate::layout::Rect;

pub const WIDTH: f32 = 820.0;
pub const HEIGHT: f32 = 568.0;
/// Sections on the left.
const NAV_X: f32 = 8.0;
const NAV_W: f32 = 180.0;
/// Rows on the right. The page scrolls below `TOP`.
pub const LEFT: f32 = 216.0;
pub const RIGHT: f32 = 792.0;
pub const TOP: f32 = 52.0;
const BOTTOM_SPACE: f32 = 16.0;
const ROW_H: f32 = 54.0;
const MODES_H: f32 = 90.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    PickProgram(usize),
    RemoveProgram(usize),
    AddExcluded,
    RemoveExcluded(usize),
    OpenFile,
    OpenReleases,
    AskErase,
    Erase,
    KeepRecords,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Button {
    pub label: String,
    pub command: Command,
    pub danger: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Words,
    /// Small drawings of the island.
    Modes,
    /// The first option is a word, the others are colours.
    Colors,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Control {
    None,
    Switch(bool),
    /// `None`: the file has a value that is not in the list.
    Choice { look: Look, options: Vec<(String, Setting)>, selected: Option<usize> },
    Slider { value: u32, min: u32, max: u32, step: u32, unit: &'static str },
    /// Text of a shortcut, or the request to press one.
    Keys { text: String, recording: bool },
    Buttons(Vec<Button>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// Key in the settings file. Empty for rows without a setting.
    pub key: &'static str,
    pub title: String,
    pub note: String,
    /// The note is about a problem.
    pub alert: bool,
    /// Place of a quick launch picture.
    pub icon: Option<usize>,
    pub control: Control,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Heading(String),
    Paragraph(String),
    Row(Row),
}

/// Sizes of text, from whatever draws it.
pub trait Measure {
    fn width(&self, text: &str) -> f32;
    fn paragraph(&self, text: &str, width: f32) -> f32;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub rect: Rect,
    /// Areas that take a click: options, buttons, or the one control.
    pub parts: Vec<Rect>,
}

pub fn nav(index: usize) -> Rect {
    Rect::new(NAV_X, 8.0 + index as f32 * 38.0, NAV_W, 36.0)
}

/// Places from `TOP` down, not scrolled.
pub fn place(items: &[Item], measure: &dyn Measure) -> Vec<Placed> {
    let mut y = TOP;
    items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let (gap, h) = match item {
                Item::Heading(_) => (if i == 0 { 0.0 } else { 20.0 }, 24.0),
                Item::Paragraph(text) => (10.0, measure.paragraph(text, RIGHT - LEFT) + 6.0),
                Item::Row(Row { control: Control::Choice { look: Look::Modes, .. }, .. }) => (0.0, MODES_H),
                Item::Row(_) => (0.0, ROW_H),
            };
            let rect = Rect::new(LEFT, y + gap, RIGHT - LEFT, h);
            y = rect.bottom();
            let parts = if let Item::Row(row) = item { parts(&row.control, rect, measure) } else { Vec::new() };
            Placed { rect, parts }
        })
        .collect()
}

fn parts(control: &Control, row: Rect, measure: &dyn Measure) -> Vec<Rect> {
    // A choice has a frame of 2 around its options.
    let right = row.right() - if matches!(control, Control::Choice { look: Look::Words | Look::Colors, .. }) { 2.0 } else { 0.0 };
    let one = |w: f32, h: f32| vec![Rect::new(right - w, row.y + (row.h - h) / 2.0, w, h)];
    // Side by side, the last one at the right end.
    let line = |widths: Vec<f32>, gap: f32, h: f32| {
        let mut x = right - widths.iter().sum::<f32>() - gap * (widths.len() as f32 - 1.0);
        let place = |w: f32| {
            let r = Rect::new(x, row.y + (row.h - h) / 2.0, w, h);
            x += w + gap;
            r
        };
        widths.into_iter().map(place).collect()
    };
    match control {
        Control::None => Vec::new(),
        Control::Switch(_) => one(40.0, 20.0),
        // Track, then the number.
        Control::Slider { .. } => vec![Rect::new(right - 250.0, row.y + (row.h - 28.0) / 2.0, 186.0, 28.0)],
        Control::Keys { text, .. } => one((measure.width(text) + 28.0).max(120.0), 30.0),
        Control::Buttons(all) => line(all.iter().map(|b| measure.width(&b.label).ceil() + 26.0).collect(), 8.0, 30.0),
        Control::Choice { look: Look::Words, options, .. } => {
            line(options.iter().map(|o| (measure.width(&o.0).ceil() + 22.0).max(30.0)).collect(), 0.0, 26.0)
        }
        Control::Choice { look: Look::Modes, options, .. } => line(vec![104.0; options.len()], 8.0, 74.0),
        Control::Choice { look: Look::Colors, options, .. } => {
            let first = options.first().map(|o| measure.width(&o.0).ceil() + 22.0);
            line(first.into_iter().chain(options.iter().skip(1).map(|_| 26.0)).collect(), 4.0, 26.0)
        }
    }
}

/// Line that shows the value of a slider: the knob moves between its ends.
pub fn track(part: Rect) -> Rect {
    Rect::new(part.x + 8.0, part.y + part.h / 2.0 - 2.0, part.w - 16.0, 4.0)
}

/// Value at a pointer position, on a step.
pub fn slide(part: Rect, x: f32, min: u32, max: u32, step: u32) -> u32 {
    let t = track(part);
    let exact = min as f32 + ((x - t.x) / t.w).clamp(0.0, 1.0) * (max - min) as f32;
    snap(exact, min, max, step)
}

fn snap(exact: f32, min: u32, max: u32, step: u32) -> u32 {
    if exact <= min as f32 {
        return min;
    }
    // Steps count from zero: 10, 20, 30 and not 12, 22, 32.
    ((exact / step as f32).round() as u32 * step).clamp(min, max)
}

/// One step with an arrow key. A value between two steps goes to the next one.
pub fn step_value(value: u32, up: bool, min: u32, max: u32, step: u32) -> u32 {
    let next = if up { (value / step + 1) * step } else { value.div_ceil(step).saturating_sub(1) * step };
    next.clamp(min, max)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Sections,
    /// Item and the part in it. A choice is one stop: arrows select in it.
    Part(usize, usize),
}

/// Stops of the Tab key, in order.
fn stops(items: &[Item]) -> Vec<Focus> {
    let mut all = vec![Focus::Sections];
    for (i, item) in items.iter().enumerate() {
        let Item::Row(row) = item else { continue };
        let count = match &row.control {
            Control::None => 0,
            Control::Buttons(buttons) => buttons.len(),
            _ => 1,
        };
        all.extend((0..count).map(|part| Focus::Part(i, part)));
    }
    all
}

pub fn next_focus(items: &[Item], now: Focus, back: bool) -> Focus {
    let all = stops(items);
    let at = all.iter().position(|&f| f == now).unwrap_or(0);
    all[if back { at + all.len() - 1 } else { at + 1 } % all.len()]
}

/// The rows can change under the focus. Then it goes to the nearest stop before.
pub fn keep_focus(items: &[Item], now: Focus) -> Focus {
    let Focus::Part(item, part) = now else { return now };
    let before = |f: &Focus| matches!(f, Focus::Part(i, p) if (*i, *p) <= (item, part));
    stops(items).into_iter().rfind(before).unwrap_or(Focus::Sections)
}

pub fn scroll_range(placed: &[Placed]) -> f32 {
    let end = placed.last().map_or(TOP, |p| p.rect.bottom());
    (end + BOTTOM_SPACE - HEIGHT).max(0.0)
}

/// Scroll position that shows this item as a whole.
pub fn scroll_to(placed: &[Placed], item: usize, now: f32) -> f32 {
    let Some(r) = placed.get(item).map(|p| p.rect) else { return now };
    now.min(r.y - TOP).max(r.bottom() + 8.0 - HEIGHT).clamp(0.0, scroll_range(placed))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed;

    impl Measure for Fixed {
        fn width(&self, text: &str) -> f32 {
            text.chars().count() as f32 * 7.0
        }

        fn paragraph(&self, text: &str, width: f32) -> f32 {
            (self.width(text) / width).ceil() * 18.0
        }
    }

    fn row(control: Control) -> Item {
        Item::Row(Row { key: "k", title: "t".into(), note: String::new(), alert: false, icon: None, control })
    }

    fn choice(look: Look, count: usize) -> Control {
        let options = (0..count).map(|i| (format!("option {i}"), Setting::Int(i as u32))).collect();
        Control::Choice { look, options, selected: Some(0) }
    }

    fn button(command: Command) -> Button {
        Button { label: "Press".into(), command, danger: false }
    }

    fn page() -> Vec<Item> {
        vec![
            Item::Heading("h".into()),
            row(Control::Switch(true)),
            row(choice(Look::Words, 5)),
            row(choice(Look::Modes, 3)),
            row(choice(Look::Colors, 7)),
            Item::Paragraph("long ".repeat(60)),
            row(Control::None),
            row(Control::Slider { value: 5, min: 1, max: 180, step: 1, unit: "" }),
            row(Control::Keys { text: "Alt + H".into(), recording: false }),
            row(Control::Buttons(vec![button(Command::AskErase), button(Command::OpenFile)])),
        ]
    }

    #[test]
    fn parts_stay_in_their_row_and_apart() {
        let placed = place(&page(), &Fixed);
        for (i, p) in placed.iter().enumerate() {
            assert!(p.rect.x >= LEFT && p.rect.right() <= RIGHT);
            if i > 0 {
                assert!(p.rect.y >= placed[i - 1].rect.bottom());
            }
            for (j, a) in p.parts.iter().enumerate() {
                assert!(a.x >= LEFT && a.right() <= RIGHT + 0.01 && a.y >= p.rect.y && a.bottom() <= p.rect.bottom(), "{i} {a:?}");
                assert!(p.parts[j + 1..].iter().all(|b| b.x >= a.right()));
            }
        }
        assert_eq!(placed[9].parts.len(), 2);
    }

    #[test]
    fn sections_do_not_touch_the_rows() {
        assert!(nav(6).bottom() < HEIGHT && nav(0).right() < LEFT);
    }

    #[test]
    fn tab_goes_around() {
        let items = page();
        let mut at = Focus::Sections;
        let mut seen = Vec::new();
        loop {
            at = next_focus(&items, at, false);
            if at == Focus::Sections {
                break;
            }
            seen.push(at);
        }
        let expected = [(1, 0), (2, 0), (3, 0), (4, 0), (7, 0), (8, 0), (9, 0), (9, 1)].map(|(i, p)| Focus::Part(i, p));
        assert_eq!(seen, expected);
        assert_eq!(next_focus(&items, Focus::Sections, true), Focus::Part(9, 1));
        assert_eq!(next_focus(&items, Focus::Part(7, 0), true), Focus::Part(4, 0));
    }

    #[test]
    fn focus_survives_a_change_of_the_rows() {
        let items = page();
        assert_eq!(keep_focus(&items, Focus::Part(9, 1)), Focus::Part(9, 1));
        assert_eq!(keep_focus(&items, Focus::Part(9, 5)), Focus::Part(9, 1));
        assert_eq!(keep_focus(&items, Focus::Part(6, 0)), Focus::Part(4, 0));
        assert_eq!(keep_focus(&items[..1], Focus::Part(9, 0)), Focus::Sections);
    }

    #[test]
    fn slider_values() {
        let part = Rect::new(100.0, 0.0, 186.0, 28.0);
        let t = track(part);
        let at = |x: f32| slide(part, x, 10, 500, 10);
        assert_eq!((at(0.0), at(t.x), at(t.right()), at(999.0)), (10, 10, 500, 500));
        assert_eq!(at(t.x + t.w / 2.0) % 10, 0);
        assert_eq!(slide(part, t.x + t.w * 0.49, 1, 180, 5) % 5, 0);
        let step = |v, up| step_value(v, up, 0, 2000, 20);
        assert_eq!((step(40, true), step(40, false), step(45, true), step(45, false)), (60, 20, 60, 40));
        assert_eq!((step(0, false), step(2000, true)), (0, 2000));
        assert_eq!(step_value(1, false, 1, 180, 1), 1);
    }

    #[test]
    fn scrolling_shows_the_whole_row() {
        let items: Vec<Item> = (0..30).map(|_| row(Control::Switch(true))).collect();
        let placed = place(&items, &Fixed);
        let end = scroll_range(&placed);
        assert!(end > 0.0);
        assert_eq!(scroll_to(&placed, 0, end), 0.0);
        assert_eq!(scroll_to(&placed, 29, 0.0), end - 8.0);
        assert_eq!(scroll_to(&placed, 1, 10.0), 10.0, "it is visible already");
        assert_eq!(scroll_range(&placed[..3]), 0.0);
    }
}
