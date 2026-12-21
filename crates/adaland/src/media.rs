//! Media session of Windows. One thread owns every WinRT object and sleeps until
//! a session event or a command arrives, so a slow player cannot block the UI.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use adaland_core::media::Timeline;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::IRandomAccessStreamReference;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::WinRT::CreateStreamOverRandomAccessStream;
use windows::Win32::Foundation::E_FAIL;
use windows::core::{Error, HSTRING, Result, RuntimeType};
use windows_future::IAsyncOperation;

use crate::clock::now_ms;
use crate::messages::{Msg, post};
use crate::model::{Cover, Pixels, Track};

/// One track change raises several events. They become one read.
const SETTLE: Duration = Duration::from_millis(150);
/// A player that hangs must not stop the thread for ever.
const PATIENCE: Duration = Duration::from_secs(5);
const START_TRIES: u32 = 12;
const START_PAUSE: Duration = Duration::from_secs(5);
const TICKS_PER_MS: i64 = 10_000;

enum Cmd {
    /// The display scale changed.
    CoverSize(u32),
    SessionChanged,
    PropertiesChanged,
    PlaybackChanged,
    /// Show the next player and stay with it.
    NextSession,
    /// The panel with the playing time is visible or not.
    WatchTimeline(bool),
    PlayPause,
    Previous,
    Next,
    Seek(i64),
}

pub struct Media {
    tx: Sender<Cmd>,
}

impl Media {
    /// `cover_px` is the size of the biggest place that shows the cover.
    pub fn start(cover_px: u32) -> Self {
        let (tx, rx) = channel();
        let events = tx.clone();
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            // At logon the media service can start after this app.
            for _ in 0..START_TRIES {
                if let Ok(mut worker) = Worker::new(events.clone(), cover_px) {
                    return worker.run(rx);
                }
                std::thread::sleep(START_PAUSE);
            }
        });
        Self { tx }
    }

    fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }

    pub fn set_cover_size(&self, px: u32) {
        self.send(Cmd::CoverSize(px));
    }

    pub fn watch_timeline(&self, on: bool) {
        self.send(Cmd::WatchTimeline(on));
    }

    pub fn play_pause(&self) {
        self.send(Cmd::PlayPause);
    }

    pub fn next_session(&self) {
        self.send(Cmd::NextSession);
    }

    pub fn previous(&self) {
        self.send(Cmd::Previous);
    }

    pub fn next(&self) {
        self.send(Cmd::Next);
    }

    pub fn seek(&self, position_ms: i64) {
        self.send(Cmd::Seek(position_ms));
    }
}

/// `join` with a time limit.
fn wait<T: RuntimeType + 'static>(op: IAsyncOperation<T>) -> Result<T> {
    let (tx, rx) = channel();
    op.when(move |_| {
        let _ = tx.send(());
    })?;
    rx.recv_timeout(PATIENCE).map_err(|_| Error::from(E_FAIL))?;
    op.GetResults()
}

struct Worker {
    tx: Sender<Cmd>,
    cover_px: u32,
    manager: Manager,
    session: Option<Subscription>,
    /// Player that the user selected: app id, and its place among equal ids.
    /// `None` follows Windows.
    chosen: Option<(String, usize)>,
    watch_timeline: bool,
    track: Option<Track>,
}

/// A session and the event tokens to remove when another session takes over.
struct Subscription {
    session: Session,
    properties: i64,
    playback: i64,
    timeline: Option<i64>,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.properties);
        let _ = self.session.RemovePlaybackInfoChanged(self.playback);
        if let Some(token) = self.timeline {
            let _ = self.session.RemoveTimelinePropertiesChanged(token);
        }
    }
}

impl Worker {
    fn new(tx: Sender<Cmd>, cover_px: u32) -> Result<Self> {
        let manager = wait(Manager::RequestAsync()?)?;
        let events = tx.clone();
        manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = events.send(Cmd::SessionChanged);
            Ok(())
        }))?;
        let events = tx.clone();
        manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            let _ = events.send(Cmd::SessionChanged);
            Ok(())
        }))?;
        Ok(Self { tx, cover_px, manager, session: None, chosen: None, watch_timeline: false, track: None })
    }

    fn run(&mut self, rx: Receiver<Cmd>) {
        self.bind_session();
        let mut read_at = Some(Instant::now());
        loop {
            let cmd = match read_at {
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(at) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
            };
            match cmd {
                Ok(Cmd::SessionChanged) => {
                    self.bind_session();
                    read_at.get_or_insert(Instant::now() + SETTLE);
                }
                Ok(Cmd::NextSession) => {
                    self.choose_next();
                    self.bind_session();
                    read_at = Some(Instant::now());
                }
                Ok(Cmd::PropertiesChanged) => {
                    read_at.get_or_insert(Instant::now() + SETTLE);
                }
                Ok(Cmd::CoverSize(px)) => {
                    self.cover_px = px;
                    read_at.get_or_insert(Instant::now());
                }
                Ok(Cmd::PlaybackChanged) => self.update_playback(),
                Ok(Cmd::WatchTimeline(on)) => {
                    self.watch_timeline = on;
                    self.subscribe_timeline();
                    if on {
                        self.update_playback();
                    }
                }
                Ok(cmd) => {
                    if let Some(s) = &self.session {
                        // The result comes back as a playback event.
                        let _ = command(&s.session, cmd);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    read_at = None;
                    self.read_track();
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn bind_session(&mut self) {
        self.session = None;
        // Windows reports "no session" as an error.
        let Some(session) = self.pick_session() else { return };
        let (a, b) = (self.tx.clone(), self.tx.clone());
        let properties = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            let _ = a.send(Cmd::PropertiesChanged);
            Ok(())
        }));
        let playback = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            let _ = b.send(Cmd::PlaybackChanged);
            Ok(())
        }));
        if let (Ok(properties), Ok(playback)) = (properties, playback) {
            self.session = Some(Subscription { session, properties, playback, timeline: None });
            self.subscribe_timeline();
        }
    }

    /// Every player with its selection key.
    fn sessions(&self) -> Vec<(Session, (String, usize))> {
        let Ok(list) = self.manager.GetSessions() else { return Vec::new() };
        let mut all: Vec<(Session, (String, usize))> = Vec::new();
        for session in list {
            let id = app_id(&session);
            let nth = all.iter().filter(|s| s.1.0 == id).count();
            all.push((session, (id, nth)));
        }
        all
    }

    fn pick_session(&mut self) -> Option<Session> {
        if let Some(chosen) = &self.chosen {
            let found = self.sessions().into_iter().find(|s| s.1 == *chosen);
            if let Some((session, _)) = found {
                return Some(session);
            }
            // The player was closed.
            self.chosen = None;
        }
        self.manager.GetCurrentSession().ok()
    }

    fn choose_next(&mut self) {
        let all = self.sessions();
        if all.is_empty() {
            return;
        }
        let Some(now) = self.session.as_ref().map(|s| &s.session) else { return };
        // Two windows of one app have the same id, so look for the object first.
        let same = all.iter().position(|s| s.0 == *now);
        let at = same.or_else(|| all.iter().position(|s| s.1.0 == app_id(now)));
        let next = at.map_or(0, |i| (i + 1) % all.len());
        self.chosen = all.into_iter().nth(next).map(|s| s.1);
    }

    /// Some players report the position several times per second, so this event
    /// is on only while the time is visible.
    fn subscribe_timeline(&mut self) {
        let Some(s) = &mut self.session else { return };
        if self.watch_timeline == s.timeline.is_some() {
            return;
        }
        if let Some(token) = s.timeline.take() {
            let _ = s.session.RemoveTimelinePropertiesChanged(token);
            return;
        }
        let tx = self.tx.clone();
        let handler = TypedEventHandler::new(move |_, _| {
            let _ = tx.send(Cmd::PlaybackChanged);
            Ok(())
        });
        s.timeline = s.session.TimelinePropertiesChanged(&handler).ok();
    }

    /// Reads everything, with the cover last because it is slow.
    fn read_track(&mut self) {
        let read = || -> Option<(Track, Result<IRandomAccessStreamReference>)> {
            let session = &self.session.as_ref()?.session;
            let p = wait(session.TryGetMediaPropertiesAsync().ok()?).ok()?;
            let mut track = Track {
                source: app_id(session),
                title: text(p.Title()),
                artist: text(p.Artist()),
                playing: false,
                can_previous: false,
                can_next: false,
                can_seek: false,
                many_sessions: self.manager.GetSessions().and_then(|s| s.Size()).is_ok_and(|n| n > 1),
                timeline: None,
            };
            let _ = read_playback(session, &mut track);
            (!track.title.is_empty()).then(|| (track, p.Thumbnail()))
        };
        let (track, thumbnail) = read().unzip();
        self.track = track;
        post(Msg::Track(self.track.clone()));
        let cover = thumbnail.and_then(|t| decode_cover(&t.ok()?, self.cover_px).ok());
        post(Msg::Cover(cover));
    }

    fn update_playback(&mut self) {
        let (Some(s), Some(track)) = (&self.session, &mut self.track) else { return };
        let before = track.clone();
        if read_playback(&s.session, track).is_ok() && *track != before {
            post(Msg::Track(Some(track.clone())));
        }
    }
}

fn text(t: Result<HSTRING>) -> String {
    t.map(|t| t.to_string_lossy()).unwrap_or_default()
}

fn app_id(session: &Session) -> String {
    text(session.SourceAppUserModelId())
}

fn read_playback(session: &Session, track: &mut Track) -> Result<()> {
    let info = session.GetPlaybackInfo()?;
    track.playing = info.PlaybackStatus()? == Status::Playing;
    let controls = info.Controls()?;
    track.can_previous = controls.IsPreviousEnabled().unwrap_or(false);
    track.can_next = controls.IsNextEnabled().unwrap_or(false);
    track.can_seek = controls.IsPlaybackPositionEnabled().unwrap_or(false);
    let rate = info.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.0);
    track.timeline = read_timeline(session, track.playing, rate).ok().flatten();
    Ok(())
}

/// `None` for live streams and players that do not report a length.
fn read_timeline(session: &Session, playing: bool, rate: f64) -> Result<Option<Timeline>> {
    let t = session.GetTimelineProperties()?;
    let start = t.StartTime()?.duration;
    let duration_ms = (t.EndTime()?.duration - start) / TICKS_PER_MS;
    if duration_ms <= 0 {
        return Ok(None);
    }
    let mut position_ms = (t.Position()?.duration - start) / TICKS_PER_MS;
    let updated = t.LastUpdatedTime()?.universal_time;
    if playing && updated > 0 {
        let now = unsafe { GetSystemTimeAsFileTime() };
        let now = (now.dwHighDateTime as i64) << 32 | now.dwLowDateTime as i64;
        let age = ((now - updated) / TICKS_PER_MS).max(0);
        position_ms += (age as f64 * rate) as i64;
    }
    let position_ms = position_ms.clamp(0, duration_ms);
    Ok(Some(Timeline { position_ms, duration_ms, updated_at_ms: now_ms(), playing, rate }))
}

fn command(session: &Session, cmd: Cmd) -> Result<()> {
    match cmd {
        Cmd::PlayPause => drop(session.TryTogglePlayPauseAsync()?),
        Cmd::Previous => drop(session.TrySkipPreviousAsync()?),
        Cmd::Next => drop(session.TrySkipNextAsync()?),
        Cmd::Seek(ms) => {
            let start = session.GetTimelineProperties()?.StartTime()?.duration;
            drop(session.TryChangePlaybackPositionAsync(start + ms * TICKS_PER_MS)?);
        }
        _ => {}
    }
    Ok(())
}

/// Decodes at the size it is shown and cuts the centre square out.
fn decode_cover(thumbnail: &IRandomAccessStreamReference, px: u32) -> Result<Cover> {
    unsafe {
        let stream: IStream = CreateStreamOverRandomAccessStream(&wait(thumbnail.OpenReadAsync()?)?)?;
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let short = w.min(h).max(1) as u64;
        let fit = |side: u32| (side as u64 * px as u64).div_ceil(short) as u32;
        let (w, h) = (fit(w), fit(h));
        let read = |source: &IWICBitmapSource, px: u32| -> Result<Pixels> {
            let mut data = vec![0; (px * px * 4) as usize];
            source.CopyPixels(std::ptr::null(), px * 4, &mut data)?;
            Ok(Pixels { w: px, h: px, data })
        };
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&frame, w, h, WICBitmapInterpolationModeFant)?;
        let square = wic.CreateBitmapClipper()?;
        let side = px as i32;
        let centre = WICRect { X: (w - px) as i32 / 2, Y: (h - px) as i32 / 2, Width: side, Height: side };
        square.Initialize(&scaler, &centre)?;
        let pixels = wic.CreateFormatConverter()?;
        let (dither, palette) = (WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom);
        pixels.Initialize(&square, &GUID_WICPixelFormat32bppPBGRA, dither, None, 0.0, palette)?;
        let large = read(&pixels, px)?;
        // From the finished pixels: a second pass over the file would decode it again.
        let copy = wic.CreateBitmapFromMemory(px, px, &GUID_WICPixelFormat32bppPBGRA, px * 4, &large.data)?;
        let half = px.div_ceil(2);
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&copy, half, half, WICBitmapInterpolationModeFant)?;
        Ok(Cover { small: read(&scaler, half)?, large })
    }
}
