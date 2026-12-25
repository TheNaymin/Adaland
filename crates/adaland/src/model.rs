//! Everything the views show. Feature modules fill it, `view` only reads it.

use adaland_core::cards::{Age, Filter, Pager};
use adaland_core::clip::{FOLDER, MANY_FILES};
use adaland_core::drives::UsbDisk;
use adaland_core::layout::{CardFacts, Facts, MediaFacts, SLOTS};
use adaland_core::media::Timeline;
use adaland_core::power::PowerWatch;
use adaland_core::store::{Kind, Origin, Record};
use adaland_core::timer::{Countdown, Pomodoro, Stopwatch};

/// Premultiplied BGRA pixels, ready for Direct2D.
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pixels({}x{})", self.w, self.h)
    }
}

/// Two sizes, so that drawing never has to shrink a picture by much.
#[derive(Debug)]
pub struct Cover {
    pub large: Pixels,
    pub small: Pixels,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub source: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub can_previous: bool,
    pub can_next: bool,
    pub can_seek: bool,
    /// Another player is open too.
    pub many_sessions: bool,
    pub timeline: Option<Timeline>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Volume {
    pub level: f32,
    pub muted: bool,
}

/// One program in the mixer.
#[derive(Debug, Clone, PartialEq)]
pub struct AppVolume {
    /// Empty for the sounds of Windows.
    pub path: String,
    pub name: String,
    pub volume: Volume,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Headset {
    /// Equal for all endpoints of one device.
    pub key: String,
    pub name: String,
    pub battery: Option<u8>,
    pub connected: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CardKind {
    Text,
    Link,
    /// The picture itself is in the view.
    Picture,
    /// Glyph of the file type.
    File(&'static str),
}

impl CardKind {
    /// `detail` of a file record is its type: an extension, or a word with a colon.
    pub fn of(record: &Record) -> Self {
        match record.kind {
            Kind::Text => Self::Text,
            Kind::Link => Self::Link,
            Kind::Picture => Self::Picture,
            Kind::Files => Self::File(match record.detail.as_str() {
                FOLDER => "\u{E8B7}",
                MANY_FILES => "\u{E8C8}",
                "pdf" => "\u{EA90}",
                "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "heic" | "svg" | "ico" => "\u{EB9F}",
                "mp4" | "mkv" | "mov" | "avi" | "webm" => "\u{E714}",
                "mp3" | "flac" | "wav" | "ogg" | "m4a" => "\u{E8D6}",
                "zip" | "rar" | "7z" | "gz" | "tar" => "\u{F012}",
                "exe" | "msi" | "lnk" => "\u{E737}",
                _ => "\u{E8A5}",
            }),
        }
    }
}

/// What one card shows. The content stays on the disk.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub origin: Origin,
    pub id: u32,
    pub kind: CardKind,
    pub title: String,
    /// Second part of a link.
    pub detail: String,
    pub age: Age,
    pub pinned: bool,
    /// The file is not there any more.
    pub missing: bool,
}

pub struct Cards {
    pub pager: Pager,
    /// Cards that pass the filter, on all pages.
    pub count: usize,
    /// This page only.
    pub page: Vec<Card>,
    /// Place of a card that is on the clipboard now, but was not pasted.
    pub copied: Option<usize>,
    pub shelf_on: bool,
    pub clipboard_on: bool,
}

impl Cards {
    /// The clipboard history is off and this filter would show it.
    pub fn offers_clipboard(&self) -> bool {
        !self.clipboard_on && self.pager.filter != Filter::Shelf
    }
}

pub struct Model {
    pub time: String,
    pub short_date: String,
    pub long_date: String,
    pub track: Option<Track>,
    /// Position under the pointer while the user drags the seek bar, 0-1.
    pub seek_preview: Option<f32>,
    /// `None` without an output device.
    pub volume: Option<Volume>,
    /// Filled while the mixer is open.
    pub apps: Vec<AppVolume>,
    /// The microphone button is there.
    pub mic_on: bool,
    /// `None` without a microphone.
    pub mic_muted: Option<bool>,
    pub slots: [Option<String>; SLOTS],
    pub countdown: Countdown,
    pub stopwatch: Stopwatch,
    /// The countdown goes through work and breaks.
    pub pomodoro: Option<Pomodoro>,
    /// The screen stays on.
    pub awake: bool,
    pub power: PowerWatch,
    pub brightness: u8,
    /// Last headphone that was connected or removed.
    pub headset: Option<Headset>,
    /// Name and letters of the drive in the message, and whether it is out.
    pub drive: Option<(UsbDisk, bool)>,
    /// Line from another program. Only here, never on the disk.
    pub message: Option<String>,
    pub cards: Cards,
}

impl Model {
    pub fn new(timer_minutes: u32) -> Self {
        Self {
            time: String::new(),
            short_date: String::new(),
            long_date: String::new(),
            track: None,
            seek_preview: None,
            volume: None,
            apps: Vec::new(),
            mic_on: false,
            mic_muted: None,
            slots: Default::default(),
            countdown: Countdown::new(timer_minutes),
            stopwatch: Stopwatch::new(),
            pomodoro: None,
            awake: false,
            power: PowerWatch::default(),
            brightness: 0,
            headset: None,
            drive: None,
            message: None,
            cards: Cards {
                pager: Pager::new(Filter::Shelf),
                count: 0,
                page: Vec::new(),
                copied: None,
                shelf_on: true,
                clipboard_on: false,
            },
        }
    }

    /// Nothing to take back: the timer is new, and so is the round.
    pub fn timer_is_fresh(&self) -> bool {
        !self.countdown.is_active() && self.pomodoro.as_ref().is_none_or(|p| *p == Pomodoro::new())
    }

    pub fn facts(&self) -> Facts {
        let c = &self.cards;
        let cards = CardFacts {
            shown: c.page.len(),
            pages: Pager::pages(c.count),
            has_shelf: c.shelf_on,
            offer: c.offers_clipboard(),
        };
        Facts { media: self.media_facts(), has_cards: c.shelf_on || c.clipboard_on, has_mic: self.mic_on, apps: self.apps.len(), cards }
    }

    pub fn media_facts(&self) -> MediaFacts {
        MediaFacts {
            has_timeline: self.track.as_ref().is_some_and(|t| t.timeline.is_some()),
            many_sessions: self.track.as_ref().is_some_and(|t| t.many_sessions),
        }
    }
}
