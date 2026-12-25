//! The app: turns messages into island events, then makes the window match the
//! island state. There is one wait in the main loop and no polling.

use std::sync::Arc;
use std::time::Instant;

use adaland_core::anim::Motion;
use adaland_core::cards::{Filter, Pager, age};
use adaland_core::config::{Animation, Config, MonitorChoice, VolumeFlash, Warning};
use adaland_core::config_edit::Setting;
use adaland_core::device::DeviceWatch;
use adaland_core::drives::{UsbDisk, letters};
use adaland_core::layout::*;
use adaland_core::media::TrackWatch;
use adaland_core::power::{Notice, Reading};
use adaland_core::state::{Tab, resting, Event, Flash, Island};
use adaland_core::store::{Origin, visible};
use adaland_core::timer::{Phase, Pomodoro};
use windows::Win32::Foundation::*;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Result};

use crate::audio::Audio;
use crate::awake;
use crate::clipboard::{self, Copied};
use crate::clock::{self, now_ms, unix_ms};
use crate::downloads;
use crate::drives;
use crate::headset;
use crate::input::{self, HOTKEY_MIC, HOTKEY_TOGGLE, VolumeKey};
use crate::launch;
use crate::media::Media;
use crate::messages::{self, Msg};
use crate::mic::Mic;
use crate::mixer::Mixer;
use crate::model::{Card, CardKind, Cover, Model, Track, Volume};
use crate::notify;
use crate::player;
use crate::power;
use crate::render::Renderer;
use crate::settings::{self, Watch};
use crate::settings_ui;
use crate::screens::Screen;
use crate::shelf::{self, Dropped};
use crate::store::{self, Files, Vault};
use crate::strings::strings;
use crate::theme::{self, Palette};
use crate::tray::{Action, Tray};
use crate::view::{Frame, View};
use crate::window::{self, Placement};

/// First frame after a rest: there is no earlier frame to measure from.
const FIRST_STEP: f32 = 1.0 / 120.0;
/// Editors write a file in several steps.
const CONFIG_SETTLE_MS: u64 = 200;
/// A window can become active before it has its full-screen size.
const FULLSCREEN_SETTLE_MS: u64 = 250;
/// Pause after a failed rebuild of the drawing device.
const DEVICE_RETRY_MS: u64 = 1000;

/// The shelf has no setting for this. It is far more than anybody can find again.
const MAX_ON_SHELF: usize = 500;

const WITH_TIMELINE: MediaFacts = MediaFacts { has_timeline: true, many_sessions: false };

/// Size of the biggest place that shows the cover.
fn cover_px(places: &[Placement]) -> u32 {
    let scale = places.iter().map(|p| p.scale).fold(1.0, f32::max);
    (media_panel(WITH_TIMELINE).cover.w * scale).ceil() as u32
}

pub struct App {
    /// The main window: hotkeys, tray and system messages.
    hwnd: HWND,
    cfg: Config,
    /// The file that `cfg` comes from.
    config_file: Vec<u8>,
    /// `None` when the settings folder cannot be watched.
    watch: Option<Watch>,
    config_at: Option<u64>,
    /// The main window is the first. Never empty.
    screens: Vec<Screen>,
    /// Index of the island that the pointer is on, or was on last.
    active: usize,
    /// `None` while the drawing device is lost.
    renderer: Option<Renderer>,
    view: View,
    palette: Palette,
    model: Model,
    /// Kept to fill a new device after a display driver restart.
    cover: Option<Cover>,
    media: Media,
    tracks: TrackWatch,
    /// `None` when the audio service does not run.
    audio: Option<Audio>,
    tray: Tray,
    mic: Option<Mic>,
    /// Exists while the mixer is on the screen.
    mixer: Option<Mixer>,
    /// USB drives for the tray menu. Empty while that feature is off.
    drives: Vec<UsbDisk>,
    /// These exist only while a setting needs them.
    power: Option<power::Watch>,
    media_keys: bool,
    volume_keys: bool,
    /// Another app had the volume keys. Not tried again until the settings change.
    volume_keys_busy: bool,
    shelf: Option<Vault>,
    clipboard: Option<Vault>,
    /// Exists while the clipboard history is on and not paused.
    copies: Option<clipboard::Listener>,
    copies_paused: bool,
    /// Exists while finished downloads go to the shelf.
    downloads: Option<downloads::Watch>,
    /// Where the button went down on a card, in physical pixels.
    card_grip: Option<(usize, i32, i32)>,
    /// A record gets too old at this time.
    store_at: Option<u64>,
    devices: DeviceWatch,
    fullscreen_at: Option<u64>,

    island: Island,
    motion: Motion,
    /// Shown scene and target shape; `sync` compares them with the island state.
    scene: Option<Scene>,
    old_scene: Scene,
    target: Shape,

    /// Last pointer position in DPI-independent units, while it is on the window.
    pointer: Option<(f32, f32)>,
    /// A flash can grow under a pointer that does not move. That is not a hover.
    /// Position on the screen.
    parked: Option<(i32, i32)>,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    wheel: i32,

    /// Next change of the shown clock and of the shown playing time.
    minute_at: u64,
    second_at: Option<u64>,
    dirty: bool,
    moving: bool,
    last_frame: Option<Instant>,
    /// The drawing device is gone; build a new one at this time.
    device_at: Option<u64>,
}

impl App {
    pub fn new() -> Result<Self> {
        let config_file = settings::read_or_create().unwrap_or_default();
        let (cfg, warnings) = settings::parse_file(&config_file);
        let place = window::placements(&cfg)[0];
        let hwnd = window::create(place)?;
        messages::set_target(hwnd);
        let renderer = Renderer::new(hwnd, place.surface())?;
        let view = View::new(&renderer.ctx)?;
        let island = Island::new(&cfg);
        let first = Scene::of(island.state(), island.tab()).unwrap_or(Scene::Idle);
        let target = shape(first, &cfg, MediaFacts::default());
        let mut app = Self {
            hwnd,
            config_file,
            watch: Watch::new(),
            config_at: None,
            screens: vec![Screen::new(hwnd, place)],
            active: 0,
            renderer: Some(renderer),
            view,
            palette: theme::palette(&cfg),
            model: Model::new(cfg.timer_minutes),
            cover: None,
            media: Media::start(cover_px(&[place])),
            tracks: TrackWatch::default(),
            audio: Audio::new().ok(),
            tray: Tray::new(hwnd),
            mic: None,
            mixer: None,
            drives: Vec::new(),
            power: None,
            media_keys: false,
            volume_keys: false,
            volume_keys_busy: false,
            shelf: None,
            clipboard: None,
            copies: None,
            copies_paused: false,
            downloads: None,
            card_grip: None,
            store_at: None,
            devices: DeviceWatch::new(now_ms()),
            fullscreen_at: None,
            island,
            motion: Motion::new(target),
            scene: None,
            old_scene: first,
            target,
            pointer: None,
            parked: None,
            hover: None,
            pressed: None,
            wheel: 0,
            minute_at: 0,
            second_at: None,
            dirty: true,
            moving: false,
            last_frame: None,
            device_at: None,
            cfg,
        };
        app.model.volume = app.audio.as_ref().and_then(Audio::read);
        app.apply_config(None);
        app.report(&warnings);
        app.sync();
        Ok(app)
    }

    pub fn run(mut self) -> Result<()> {
        let mut msg = MSG::default();
        loop {
            // Frames first, then the settings folder.
            let mut handles = self.awaited_frames();
            let frames = handles.len();
            handles.extend(self.watch.as_ref().map(Watch::handle));
            let timeout = self.timeout();
            let woke = unsafe { MsgWaitForMultipleObjectsEx(Some(&handles), timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
            let signaled = woke.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
            if signaled < frames {
                self.frame_came(handles[signaled]);
            } else if signaled < handles.len() {
                self.config_at = Some(now_ms() + CONFIG_SETTLE_MS);
                self.watch = self.watch.take().filter(Watch::rearm);
            }
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                if msg.message == WM_QUIT {
                    return Ok(());
                }
                unsafe { DispatchMessageW(&msg) };
            }
            while let Some(msg) = messages::pop() {
                self.handle(msg);
            }
            self.tick();
            self.sync();
            if self.screens[self.active].ready && self.wants_frame() {
                self.draw();
            }
            self.draw_others();
        }
    }

    fn wants_frame(&self) -> bool {
        self.scene.is_some() && self.device_at.is_none() && (self.dirty || self.moving)
    }

    /// Every monitor has its own speed, so every window waits for its own frame.
    fn awaited_frames(&self) -> Vec<HANDLE> {
        let Some(renderer) = self.renderer.as_ref().filter(|_| self.device_at.is_none()) else { return Vec::new() };
        let wants = |i: usize, s: &Screen| !s.ready && if i == self.active { self.wants_frame() } else { s.shown && s.owed };
        let waiting = self.screens.iter().enumerate().filter(|(i, s)| wants(*i, s));
        waiting.filter_map(|(i, _)| renderer.frame_handle(i)).collect()
    }

    fn frame_came(&mut self, handle: HANDLE) {
        if let Some(renderer) = &self.renderer {
            for (i, screen) in self.screens.iter_mut().enumerate() {
                screen.ready |= renderer.frame_handle(i) == Some(handle);
            }
        }
    }

    fn place(&self) -> Placement {
        self.screens[self.active].place
    }

    fn capture_mouse(&self, on: bool) {
        window::capture_mouse(self.screens[self.active].hwnd, on);
    }

    /// Time to the next deadline. Without one the process sleeps until a message.
    fn timeout(&self) -> u32 {
        let minute = self.clock_visible().then_some(self.minute_at);
        let others = [self.second_at, self.config_at, self.fullscreen_at, self.device_at, self.store_at];
        // The end of the timer comes also when nothing is visible.
        let timer = self.model.countdown.next_change(now_ms(), false);
        match [self.island.next_deadline(), minute, timer].into_iter().chain(others).flatten().min() {
            Some(at) => at.saturating_sub(now_ms()).min(INFINITE as u64 - 1) as u32,
            None => INFINITE,
        }
    }

    fn clock_visible(&self) -> bool {
        self.rests_elsewhere() || matches!(self.scene, Some(Scene::Idle | Scene::Launch))
    }

    /// Another monitor shows clock and timer beside an open panel.
    fn rests_elsewhere(&self) -> bool {
        self.screens.len() > 1 && self.scene.is_some_and(Scene::is_for_one) && self.rest_scene() == Scene::Idle
    }

    /// Next change of a running time, and only while a scene shows it.
    fn next_second(&self, now: u64) -> Option<u64> {
        let elsewhere = self.rests_elsewhere().then(|| self.model.countdown.next_change(now, true)).flatten();
        [elsewhere, self.next_second_here(now)].into_iter().flatten().min()
    }

    fn next_second_here(&self, now: u64) -> Option<u64> {
        match self.scene? {
            Scene::Media => {
                let wait = self.model.track.as_ref()?.timeline.as_ref()?.ms_to_next_second(now)?;
                Some(now + wait as u64)
            }
            Scene::Idle => self.model.countdown.next_change(now, true),
            Scene::Tools => {
                let (timer, watch) = (&self.model.countdown, &self.model.stopwatch);
                [timer.next_change(now, true), watch.next_change(now, true)].into_iter().flatten().min()
            }
            _ => None,
        }
    }

    fn send(&mut self, event: Event) {
        self.island.handle(event, now_ms(), &self.cfg);
    }

    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::PointerOn(window) => self.pointer_on(window),
            Msg::PointerMove(x, y) if self.parked == Some((x + self.place().x, y + self.place().y)) => {}
            Msg::PointerMove(x, y) => {
                self.point_at(x, y);
                self.drag_card(x, y);
            }
            Msg::PointerLeave => {
                self.pointer = None;
                self.pointer_changed();
            }
            Msg::Down(x, y) => {
                self.point_at(x, y);
                self.pressed = self.hover;
                self.dirty = true;
                if let Some(Hit::Card(i)) = self.hover {
                    // A fast drag must not lose its first move outside of the window.
                    self.capture_mouse(true);
                    self.card_grip = Some((i, x, y));
                }
                if self.hover == Some(Hit::Seek) && self.model.track.as_ref().is_some_and(|t| t.can_seek) {
                    self.capture_mouse(true);
                    self.send(Event::Drag(true));
                    self.preview_seek();
                }
            }
            Msg::Up(x, y) => {
                self.point_at(x, y);
                let pressed = self.pressed.take();
                self.dirty = true;
                if self.card_grip.take().is_some() {
                    self.capture_mouse(false);
                }
                if let Some(fraction) = self.model.seek_preview.take() {
                    self.seek(fraction);
                    self.end_drag();
                } else if self.has_controls() {
                    if let Some(hit) = pressed.filter(|_| pressed == self.hover) {
                        self.activate(hit);
                    }
                } else if self.is_inside() {
                    if let (Some(Scene::Flash(Flash::Drive)), Some((disk, false))) = (self.scene, &self.model.drive) {
                        launch::open(&format!("{}:\\", disk.letters[0]));
                        return self.send(Event::FlashGone(Flash::Drive));
                    }
                    self.send(Event::Click);
                }
            }
            Msg::DoubleClick => self.send(Event::DoubleClick),
            Msg::Wheel(delta) => self.wheel(delta),
            Msg::DisplayChanged => self.relocate(),
            Msg::SettingsChanged => {
                // The taskbar can have a new place or size.
                self.relocate();
                self.apply_animation_style();
                let palette = theme::palette(&self.cfg);
                self.dirty |= palette != self.palette;
                self.palette = palette;
                self.minute_at = 0;
                self.tray.refresh();
            }
            Msg::TimeChanged => {
                self.minute_at = 0;
                self.tidy_store();
            }
            Msg::Resumed => {
                self.minute_at = 0;
                self.tidy_store();
                self.devices.quiet(now_ms());
            }
            Msg::Power(reading) => self.power_changed(reading),
            Msg::MediaKey => self.send(Event::VolumeKey),
            Msg::VolumeKey(key) => {
                if let Some(audio) = &self.audio {
                    match key {
                        VolumeKey::Down => audio.change(-1),
                        VolumeKey::Up => audio.change(1),
                        VolumeKey::Mute => audio.toggle_mute(),
                    }
                    // At 0 and 100 % there is no change event, but the user must see it.
                    self.send(Event::Flash(Flash::Volume));
                }
            }
            Msg::Endpoint(id, active) => {
                if self.cfg.headphone_flash {
                    headset::read(id, active);
                }
            }
            Msg::Headset(headset) => {
                if self.devices.on(&headset.key, headset.connected, now_ms()) {
                    self.model.headset = Some(headset);
                    self.dirty = true;
                    self.send(Event::Flash(Flash::Device));
                }
            }
            Msg::HeadsetBattery(key, level) => {
                if let Some(h) = self.model.headset.as_mut().filter(|h| h.key == key && h.connected) {
                    h.battery = Some(level);
                    self.dirty = true;
                }
            }
            Msg::ForegroundChanged => {
                if self.cfg.monitor == MonitorChoice::Pointer && !self.scene.is_some_and(Scene::is_panel) {
                    self.relocate();
                }
                self.check_fullscreen();
                self.fullscreen_at = Some(now_ms() + FULLSCREEN_SETTLE_MS);
                for screen in &self.screens {
                    window::bring_to_top(screen.hwnd);
                }
            }
            Msg::ToggleHidden => self.send(Event::ToggleHidden),
            Msg::TrayMenu => match self.tray_menu() {
                Some(Action::PauseClipboard) => {
                    self.copies_paused = !self.copies_paused;
                    self.listen_to_copies();
                }
                Some(Action::Eject(i)) => {
                    if let Some(disk) = self.drives.get(i) {
                        drives::eject(disk.clone());
                    }
                }
                Some(Action::KeepAwake) => self.toggle_awake(),
                Some(Action::ToggleHidden) => self.send(Event::ToggleHidden),
                Some(Action::Settings) => launch::settings(0),
                Some(Action::SettingsFile) => launch::edit(&settings::path()),
                Some(Action::Quit) => unsafe { PostQuitMessage(0) },
                None => {}
            },
            Msg::TaskbarCreated => {
                self.tray.refresh();
                // The app bar registration was lost with the old Explorer.
                for screen in &mut self.screens {
                    screen.watch = None;
                }
                self.equip_screens();
            }
            Msg::Quit => unsafe { PostQuitMessage(0) },
            Msg::CaptureLost => {
                self.card_grip = None;
                if self.model.seek_preview.take().is_some() {
                    self.end_drag();
                }
            }
            Msg::Volume(volume) => self.volume_changed(volume),
            Msg::AudioDeviceChanged => {
                if let Some(audio) = &mut self.audio {
                    audio.rebind();
                    self.model.volume = audio.read();
                    self.dirty |= self.scene != Some(Scene::Line);
                }
                if self.mixer.is_some() {
                    self.open_mixer();
                }
            }
            Msg::VolumesChanged(letters, came) if self.cfg.usb_drives => drives::scan(if came { letters } else { 0 }),
            Msg::VolumesChanged(..) => {}
            Msg::Drives(disks, came) if self.cfg.usb_drives => {
                let new = disks.iter().find(|d| letters(came).any(|l| d.letters.contains(&l))).cloned();
                self.drives = disks;
                if let Some((disk, false)) = &self.model.drive
                    && !self.drives.contains(disk)
                {
                    self.send(Event::FlashGone(Flash::Drive));
                }
                if let Some(disk) = new {
                    self.show_drive(disk, false);
                }
            }
            Msg::Drives(..) => {}
            Msg::Ejected(disk, true) => self.show_drive(disk, true),
            Msg::Ejected(_, false) => self.tray.notify(strings().not_ejected, strings().not_ejected_hint),
            Msg::Notify(text) => {
                self.model.message = Some(text);
                self.dirty = true;
                self.send(Event::Flash(Flash::Message));
            }
            Msg::MicKey => self.toggle_mic(),
            Msg::MicChanged => self.read_mic(),
            Msg::MicDeviceChanged => {
                if let Some(mic) = &mut self.mic {
                    mic.rebind();
                }
                self.read_mic();
            }
            Msg::SlotIcon(slot, pixels) => {
                if self.scene == Some(Scene::Launch) {
                    self.view.set_slot_icon(slot, Some(&pixels));
                    self.dirty = true;
                }
            }
            Msg::EraseRecords => {
                // Closed first: an open store would write its files again.
                (self.shelf, self.clipboard) = (None, None);
                store::erase_all();
                self.open_stores();
                self.tidy_store();
                self.load_cards();
            }
            Msg::ClipboardChanged => {
                if let Some(vault) = self.clipboard.as_mut().filter(|_| self.copies.is_some()) {
                    let id = vault.list.reserve();
                    clipboard::capture(self.hwnd, &self.cfg.clipboard_exclude, vault.files(), id);
                }
            }
            Msg::Stored(files, record) => {
                for (vault, max) in
                    [(&mut self.shelf, MAX_ON_SHELF), (&mut self.clipboard, self.cfg.clipboard_max_items as usize)]
                {
                    if let Some(vault) = vault.as_mut().filter(|v| v.owns(&files)) {
                        vault.add(record, max);
                        break;
                    }
                }
                self.tidy_store();
                self.load_cards();
            }
            Msg::NotStored => self.tray.notify("Adaland", strings().not_stored),
            Msg::DropHover(on) => self.send(Event::DropHover(on)),
            Msg::Dropped(dropped) => {
                self.model.cards.pager = Pager::new(Filter::Shelf);
                self.send(Event::Dropped);
                if let Some(vault) = &mut self.shelf {
                    shelf::store(vault.files(), vault.list.reserve(), dropped);
                }
            }
            Msg::Downloaded(path) => {
                if let Some(vault) = self.shelf.as_mut().filter(|_| self.downloads.is_some()) {
                    shelf::store(vault.files(), vault.list.reserve(), Dropped::Download(path));
                }
            }
            Msg::Missing(missing) => {
                for card in &mut self.model.cards.page {
                    card.missing |= missing.contains(&(card.origin, card.id));
                }
                self.dirty = true;
            }
            Msg::Copied(files, id, result) => self.copied(&files, id, result),
            Msg::SlotName(target, name) => {
                for (slot, _) in self.model.slots.iter_mut().zip(&self.cfg.quick_launch).filter(|(_, t)| **t == target) {
                    *slot = Some(name.clone());
                }
                for app in self.model.apps.iter_mut().filter(|a| a.path == target) {
                    app.name = name.clone();
                }
                self.dirty |= matches!(self.scene, Some(Scene::Launch | Scene::Mixer));
            }
            Msg::Track(track) => self.track_changed(track),
            Msg::Cover(pixels) => {
                self.view.set_cover(pixels.as_ref());
                self.cover = pixels;
                self.dirty |= self.scene != Some(Scene::Line);
            }
        }
    }

    fn wheel(&mut self, delta: i32) {
        // Touchpads send many small steps; a new direction starts from zero.
        if self.wheel.signum() != delta.signum() {
            self.wheel = 0;
        }
        self.wheel += delta;
        let steps = self.wheel / WHEEL_DELTA as i32;
        self.wheel %= WHEEL_DELTA as i32;
        if let Some(Hit::AppVolume(i) | Hit::AppMute(i)) = self.hover {
            return self.change_app(i, |mixer| mixer.change(i, steps));
        }
        match &self.audio {
            Some(audio) if steps != 0 && self.hover == Some(Hit::Volume) => audio.change(steps),
            _ if self.hover == Some(Hit::TimerDigits) => self.adjust_timer(steps),
            // Down goes forward, as for the tabs.
            _ if self.is_on_cards() => self.turn_page(-steps),
            _ => self.send(Event::Wheel(steps)),
        }
    }

    /// The wheel turns pages there. With one page it changes the tab everywhere.
    fn is_on_cards(&self) -> bool {
        let x = self.pointer.map(|(x, _)| x - body(self.cfg.position, self.target).x);
        self.scene == Some(Scene::Cards)
            && x.is_some_and(|x| x < CARDS_END)
            && Pager::pages(self.model.cards.count) > 1
            && !self.island.tab_is_locked(now_ms())
    }

    fn turn_page(&mut self, steps: i32) {
        let cards = &mut self.model.cards;
        if cards.pager.turn(steps, cards.count) {
            self.load_cards();
        }
    }

    fn vault(&mut self, origin: Origin) -> Option<&mut Vault> {
        match origin {
            Origin::Shelf => self.shelf.as_mut(),
            Origin::Clipboard => self.clipboard.as_mut(),
        }
    }

    /// Fills the shown page. Nothing to do while nobody sees it.
    fn load_cards(&mut self) {
        if self.scene != Some(Scene::Cards) {
            return;
        }
        let cards = &mut self.model.cards;
        let list = |vault: &Option<Vault>| vault.as_ref().map(|v| v.list.clone());
        let mut all = visible(list(&self.shelf).as_ref(), list(&self.clipboard).as_ref(), cards.pager.filter);
        if cards.offers_clipboard() {
            all.clear();
        }
        cards.count = all.len();
        cards.pager.turn(0, cards.count);
        let now = unix_ms();
        cards.copied = None;
        cards.page.clear();
        self.view.clear_card_images();
        for &(origin, id) in &all[cards.pager.range(cards.count)] {
            let vault = if origin == Origin::Shelf { &self.shelf } else { &self.clipboard };
            let Some((vault, record)) = vault.as_ref().and_then(|v| Some((v, v.list.get(id)?))) else { continue };
            if vault.files().has_picture(id) {
                self.view.set_card_image(cards.page.len(), vault.files().read_picture(id).ok().as_ref());
            }
            cards.page.push(Card {
                origin,
                id,
                kind: CardKind::of(record),
                title: record.title.clone(),
                detail: record.detail.clone(),
                age: age(record.created, now),
                pinned: record.pinned,
                missing: false,
            });
        }
        let paths = cards.page.iter().filter(|c| matches!(c.kind, CardKind::File(_)));
        let vault = |origin| if origin == Origin::Shelf { &self.shelf } else { &self.clipboard };
        let paths: Vec<_> = paths.filter_map(|c| Some((vault(c.origin).as_ref()?.files(), c.id))).collect();
        if !paths.is_empty() {
            shelf::check_paths(paths);
        }
        self.dirty = true;
        self.update_hover();
    }

    /// Starts a drag when the pointer moved far enough with the button down.
    fn drag_card(&mut self, x: i32, y: i32) {
        let Some((index, from_x, from_y)) = self.card_grip else { return };
        let (wide, high) = unsafe { (GetSystemMetrics(SM_CXDRAG), GetSystemMetrics(SM_CYDRAG)) };
        if (x - from_x).abs() <= wide && (y - from_y).abs() <= high {
            return;
        }
        self.card_grip = None;
        self.pressed = None;
        self.capture_mouse(false);
        let Some(card) = self.model.cards.page.get(index).filter(|c| !c.missing) else { return };
        let vault = if card.origin == Origin::Shelf { &self.shelf } else { &self.clipboard };
        if let Some(vault) = vault
            && let Some(record) = vault.list.get(card.id)
        {
            let _ = shelf::drag_out(self.hwnd, &vault.files(), record);
        }
        // The drag took every pointer message, also the last one.
        self.pointer = None;
        self.pointer_changed();
    }

    /// Removes old records and finds the time of the next one.
    fn tidy_store(&mut self) {
        let (now, cfg) = (unix_ms(), &self.cfg);
        let mut next = None;
        let mut gone = false;
        for (vault, keep, max) in [
            (&mut self.shelf, cfg.shelf_keep, MAX_ON_SHELF),
            (&mut self.clipboard, cfg.clipboard_keep, cfg.clipboard_max_items as usize),
        ] {
            let Some(vault) = vault else { continue };
            gone |= vault.tidy(now, keep.ms(), max);
            next = [next, vault.list.next_expiry(keep.ms())].into_iter().flatten().min();
        }
        self.store_at = next.map(|at| now_ms() + at.saturating_sub(now));
        if gone {
            self.load_cards();
        }
    }

    /// Puts the card on the clipboard and pastes it where the user works.
    fn use_card(&mut self, index: usize) {
        let Some(card) = self.model.cards.page.get(index) else { return };
        let (origin, id, missing) = (card.origin, card.id, card.missing);
        let hwnd = self.hwnd;
        let Some(vault) = self.vault(origin) else { return };
        let Some(record) = vault.list.get(id).filter(|_| !missing) else { return };
        clipboard::copy(hwnd, vault.files(), record.clone());
    }

    fn copied(&mut self, files: &Arc<Files>, id: u32, result: Copied) {
        let vaults = [&mut self.shelf, &mut self.clipboard];
        let Some(vault) = vaults.into_iter().flatten().find(|v| v.owns(files)) else { return };
        let origin = files.origin();
        match result {
            Copied::Failed => {}
            // A damaged file costs only its own card.
            Copied::Damaged => {
                vault.remove(id);
                self.load_cards();
            }
            Copied::Done if clipboard::paste(self.hwnd) => {}
            Copied::Done => {
                let cards = &mut self.model.cards;
                cards.copied = cards.page.iter().position(|c| (c.origin, c.id) == (origin, id));
                self.dirty = true;
            }
        }
    }

    fn listen_to_copies(&mut self) {
        let wanted = self.clipboard.is_some() && !self.copies_paused;
        if wanted != self.copies.is_some() {
            self.copies = wanted.then(|| clipboard::Listener::new(self.hwnd).ok()).flatten();
        }
    }

    /// Changes the store of the card at this place on the page.
    fn change_card(&mut self, index: usize, change: impl FnOnce(&mut Vault, u32)) {
        let Some((origin, id)) = self.model.cards.page.get(index).map(|c| (c.origin, c.id)) else { return };
        if let Some(vault) = self.vault(origin) {
            change(vault, id);
            self.tidy_store();
            self.load_cards();
        }
    }

    fn change_setting(&self, key: &str, value: Setting) {
        // The watch of the settings folder applies the new value.
        if !settings::change(key, &value) {
            self.tray.notify(strings().config_not_changed, strings().config_not_changed_hint);
        }
    }

    fn volume_changed(&mut self, volume: Volume) {
        // Windows also reports changes of single channels.
        if self.model.volume == Some(volume) {
            return;
        }
        self.model.volume = Some(volume);
        self.dirty |= self.scene != Some(Scene::Line);
        self.send(Event::VolumeChanged);
    }

    fn open_mixer(&mut self) {
        self.mixer = Mixer::open().ok();
        self.model.apps = self.mixer.as_ref().map(Mixer::read).unwrap_or_default();
        if let Some(mixer) = &self.mixer {
            launch::load_names(&mixer.paths());
        }
        self.dirty = true;
        self.update_hover();
    }

    fn change_app(&mut self, index: usize, change: impl FnOnce(&Mixer) -> Option<Volume>) {
        let new = self.mixer.as_ref().and_then(change);
        if let (Some(app), Some(volume)) = (self.model.apps.get_mut(index), new) {
            app.volume = volume;
            self.dirty = true;
        }
    }

    fn show_drive(&mut self, disk: UsbDisk, out: bool) {
        self.model.drive = Some((disk, out));
        self.dirty = true;
        self.send(Event::Flash(Flash::Drive));
    }

    fn read_mic(&mut self) {
        let muted = self.mic.as_ref().and_then(Mic::muted);
        self.dirty |= muted != self.model.mic_muted && self.scene != Some(Scene::Line);
        self.model.mic_muted = muted;
    }

    fn toggle_mic(&mut self) {
        self.model.mic_muted = self.mic.as_ref().and_then(Mic::toggle);
        self.dirty = true;
        self.send(Event::Flash(Flash::Mic));
    }

    fn has_controls(&self) -> bool {
        self.scene.is_some_and(Scene::is_panel)
    }

    fn activate(&mut self, hit: Hit) {
        let track = self.model.track.as_ref();
        let now = now_ms();
        match hit {
            Hit::Cover => {
                if let Some(t) = track {
                    player::bring_to_front(&t.source);
                }
            }
            Hit::Session => self.media.next_session(),
            Hit::TimerLess => self.adjust_timer(-1),
            Hit::TimerMore => self.adjust_timer(1),
            Hit::TimerToggle => self.model.countdown.toggle(now),
            Hit::TimerReset => {
                self.model.countdown.reset();
                // Without pomodoro the length that the user chose stays.
                if self.model.pomodoro.is_some() {
                    self.model.pomodoro = Some(Pomodoro::new());
                    self.model.countdown.set_length(self.timer_length());
                }
            }
            Hit::Pomodoro if !self.model.countdown.is_active() => {
                self.model.pomodoro = self.model.pomodoro.is_none().then(Pomodoro::new);
                self.model.countdown.set_length(self.timer_length());
            }
            Hit::Awake => self.toggle_awake(),
            Hit::WatchToggle => self.model.stopwatch.toggle(now),
            Hit::WatchReset => self.model.stopwatch.reset(),
            Hit::AppMute(i) => self.change_app(i, |mixer| mixer.toggle_mute(i)),
            Hit::Mic => self.toggle_mic(),
            Hit::Tab(tab) => self.send(Event::SelectTab(tab)),
            Hit::Volume => {
                if let Some(audio) = &self.audio {
                    audio.toggle_mute();
                }
            }
            Hit::Slot(i) => match self.cfg.quick_launch.get(i) {
                Some(target) => launch::open(target),
                None => launch::settings(settings_ui::QUICK_LAUNCH),
            },
            Hit::Filter(filter) => {
                self.model.cards.pager = Pager::new(filter);
                self.load_cards();
            }
            Hit::PageBack => self.turn_page(-1),
            Hit::PageNext => self.turn_page(1),
            Hit::Card(i) => self.use_card(i),
            Hit::PinCard(i) => self.change_card(i, Vault::toggle_pin),
            Hit::DeleteCard(i) => self.change_card(i, Vault::remove),
            Hit::ClipboardOn => self.change_setting("clipboard", Setting::Bool(true)),
            Hit::PlayPause => self.media.play_pause(),
            Hit::Previous if track.is_some_and(|t| t.can_previous) => self.media.previous(),
            Hit::Next if track.is_some_and(|t| t.can_next) => self.media.next(),
            _ => {}
        }
    }

    fn tray_menu(&self) -> Option<Action> {
        let paused = self.clipboard.is_some().then_some(self.copies_paused);
        self.tray.menu(self.island.user_hidden(), self.model.awake, paused, &self.drives)
    }

    fn toggle_awake(&mut self) {
        let on = !self.model.awake;
        if awake::set(on) {
            self.model.awake = on;
        }
        self.dirty = true;
    }

    /// Minutes of the timer, or of the phase that is next.
    fn timer_length(&self) -> u32 {
        let phase = |p: &Pomodoro| p.minutes(self.cfg.pomodoro_minutes, self.cfg.pomodoro_break_minutes);
        self.model.pomodoro.as_ref().map_or(self.cfg.timer_minutes, phase)
    }

    fn adjust_timer(&mut self, minutes: i32) {
        self.model.countdown.adjust(minutes, now_ms());
        self.dirty = true;
    }

    fn power_changed(&mut self, reading: Reading) {
        if let Reading::Brightness(level) = reading {
            self.model.brightness = level;
        }
        self.dirty |= self.scene != Some(Scene::Line);
        match self.model.power.on(reading, now_ms()) {
            Some(Notice::Plugged(on)) => {
                if on {
                    self.send(Event::FlashGone(Flash::LowBattery));
                }
                self.send(Event::Flash(Flash::Power));
            }
            Some(Notice::Low(_)) => self.send(Event::Flash(Flash::LowBattery)),
            Some(Notice::Brightness(_)) => self.send(Event::Flash(Flash::Brightness)),
            None => {}
        }
    }

    fn track_changed(&mut self, track: Option<Track>) {
        // On the open panel the user sees the track, also after a change of the player.
        let on_panel = self.has_controls();
        let is_new = track.as_ref().is_some_and(|t| {
            if on_panel {
                self.tracks.seen(&t.source, &t.title, &t.artist);
                return false;
            }
            t.playing && self.tracks.accept(&t.source, &t.title, &t.artist, self.cfg.mute_repeat_sources)
        });
        self.dirty |= self.scene != Some(Scene::Line);
        self.model.track = track;
        if self.model.track.is_none() {
            self.send(Event::FlashGone(Flash::Media));
        }
        if is_new {
            self.send(Event::Flash(Flash::Media));
        }
        self.update_hover();
    }

    fn preview_seek(&mut self) {
        let Some((x, _)) = self.pointer else { return };
        let track = media_panel(WITH_TIMELINE).track;
        let left = body(self.cfg.position, self.target).x + track.x;
        self.model.seek_preview = Some(((x - left) / track.w).clamp(0.0, 1.0));
        self.dirty = true;
    }

    fn seek(&mut self, fraction: f32) {
        let timeline = self.model.track.as_mut().and_then(|t| t.timeline.as_mut());
        let Some(t) = timeline else { return };
        // Shown at once; the player confirms it later.
        t.position_ms = (fraction as f64 * t.duration_ms as f64) as i64;
        t.updated_at_ms = now_ms();
        self.media.seek(t.position_ms);
    }

    fn end_drag(&mut self) {
        self.capture_mouse(false);
        self.dirty = true;
        self.send(Event::Drag(false));
        self.pointer_changed();
    }

    /// The window can be larger than the island during a motion, so the position
    /// decides, not the enter and leave messages.
    fn is_inside(&self) -> bool {
        let (Some((x, y)), Some(scene)) = (self.pointer, self.scene) else { return false };
        hot_area(scene, self.target, &self.cfg).contains(x, y)
    }

    fn point_at(&mut self, x: i32, y: i32) {
        self.parked = None;
        self.pointer = Some((x as f32 / self.place().scale, y as f32 / self.place().scale));
        self.pointer_changed();
        if self.model.seek_preview.is_some() {
            self.preview_seek();
        }
    }

    fn pointer_changed(&mut self) {
        self.send(Event::Pointer(self.is_inside()));
        self.update_hover();
    }

    fn update_hover(&mut self) {
        let hover = match (self.pointer, self.scene) {
            (Some((x, y)), Some(scene)) => {
                let panel = body(self.cfg.position, self.target);
                hit(scene, self.model.facts(), x - panel.x, y - panel.y)
            }
            _ => None,
        };
        if hover != self.hover {
            self.hover = hover;
            self.dirty = true;
        }
    }

    fn tick(&mut self) {
        let now = now_ms();
        if self.island.next_deadline().is_some_and(|at| now >= at) {
            self.send(Event::Tick);
        }
        if self.clock_visible() && now >= self.minute_at {
            self.update_clock(now);
        }
        if self.model.countdown.poll(now) {
            self.timer_ended();
        }
        if self.second_at.is_some_and(|at| now >= at) {
            self.second_at = None;
            self.dirty = true;
        }
        if self.config_at.is_some_and(|at| now >= at) {
            self.config_at = None;
            self.reload_config();
        }
        if self.fullscreen_at.is_some_and(|at| now >= at) {
            self.fullscreen_at = None;
            self.check_fullscreen();
        }
        if self.store_at.is_some_and(|at| now >= at) {
            self.tidy_store();
        }
        if self.device_at.is_some_and(|at| now >= at) {
            self.device_at = self.rebuild_device().is_err().then_some(now + DEVICE_RETRY_MS);
        }
    }

    /// The display driver can restart, and it can need some time for that.
    fn rebuild_device(&mut self) -> Result<()> {
        // A window can have one composition target, so the old one goes first.
        self.renderer = None;
        let mut renderer = Renderer::new(self.hwnd, self.screens[0].place.surface())?;
        for screen in &self.screens[1..] {
            renderer.add(screen.hwnd, screen.place.surface())?;
        }
        self.view = View::new(&renderer.ctx)?;
        self.renderer = Some(renderer);
        self.view.set_cover(self.cover.as_ref());
        if self.scene == Some(Scene::Launch) {
            self.load_slot_icons();
        }
        self.load_cards();
        for screen in &mut self.screens {
            (screen.ready, screen.owed) = (false, true);
        }
        self.dirty = true;
        Ok(())
    }

    fn timer_ended(&mut self) {
        if self.cfg.timer_sound {
            let _ = unsafe { MessageBeep(MB_ICONASTERISK) };
        }
        if let Some(phase) = self.model.pomodoro.as_mut().map(Pomodoro::end_phase) {
            self.model.countdown.set_length(self.timer_length());
            // Work waits for a click: nobody may be at the desk.
            if phase != Phase::Work {
                self.model.countdown.toggle(now_ms());
            }
        }
        self.dirty = true;
        self.send(Event::Flash(Flash::Timer));
    }

    /// Moves the windows to the places that the settings and the monitors ask for.
    fn relocate(&mut self) {
        let places = window::placements(&self.cfg);
        if places.iter().eq(self.screens.iter().map(|s| &s.place)) {
            return;
        }
        let old_place = self.place();
        if self.active >= places.len() {
            // Its monitor is gone, or the setting changed.
            self.leave_screen(0);
        }
        if places.len() < self.screens.len() {
            // The picture goes before its window.
            if let Some(renderer) = &mut self.renderer {
                renderer.truncate(places.len());
            }
            self.screens.drain(places.len()..).for_each(Screen::close);
        }
        for (i, &place) in places.iter().enumerate() {
            let Some(screen) = self.screens.get_mut(i) else {
                let Ok(hwnd) = window::create_mirror(place) else { break };
                self.screens.push(Screen::new(hwnd, place));
                if self.renderer.as_mut().is_some_and(|r| r.add(hwnd, place.surface()).is_err()) {
                    self.device_at = Some(now_ms());
                }
                continue;
            };
            let old = std::mem::replace(&mut screen.place, place);
            if place == old {
                continue;
            }
            screen.owed = true;
            window::set_placement(screen.hwnd, place);
            if place.monitor != old.monitor {
                // The shell reports full screen only for the monitor of the registration.
                screen.watch = None;
            }
            if place.surface() != old.surface() && self.renderer.as_mut().is_some_and(|r| r.resize(i, place.surface()).is_err()) {
                self.device_at = Some(now_ms());
            }
        }
        self.equip_screens();
        self.media.set_cover_size(cover_px(&places));
        if self.place().scale != old_place.scale && self.scene == Some(Scene::Launch) {
            self.load_slot_icons();
        }
        self.update_region();
        self.check_fullscreen();
        self.dirty = true;
    }

    fn equip_screens(&mut self) {
        let (watches, takes_drops) = (self.needs_foreground(), self.shelf.is_some());
        for (i, screen) in self.screens.iter_mut().enumerate() {
            screen.equip(i == 0, watches, takes_drops);
        }
    }

    fn pointer_on(&mut self, window: isize) {
        if let Some(i) = self.screens.iter().position(|s| s.hwnd.0 as isize == window).filter(|i| *i != self.active) {
            self.leave_screen(i);
        }
    }

    /// Makes another island the active one. An open panel closes at once: its
    /// window shows the island at rest from now on.
    fn leave_screen(&mut self, next: usize) {
        self.pointer = None;
        self.card_grip = None;
        let was_for_one = self.others_rest();
        self.send(Event::OtherMonitor);
        self.sync();
        self.active = next;
        window::set_pointer_on(self.screens[next].hwnd);
        if was_for_one && let Some(scene) = self.scene {
            self.old_scene = scene;
            self.motion.snap(self.target);
        }
        for screen in &mut self.screens {
            screen.owed = true;
        }
        self.update_region();
        self.update_hover();
        self.dirty = true;
    }

    fn show_screens(&mut self) {
        let on = self.scene.is_some();
        for screen in &mut self.screens {
            screen.show(on && !screen.covered);
        }
    }

    /// Takes the volume keys only while the island can show the result. Else
    /// Windows keeps its own display.
    fn update_volume_keys(&mut self) {
        let wanted = self.cfg.replace_volume_osd
            && self.cfg.volume_flash != VolumeFlash::Off
            && self.scene.is_some()
            && self.model.volume.is_some()
            && !self.volume_keys_busy;
        if wanted == self.volume_keys {
            return;
        }
        let done = input::take_volume_keys(self.hwnd, wanted);
        self.volume_keys = wanted && done;
        if !done {
            self.volume_keys_busy = true;
            self.tray.notify("Adaland", strings().keys_in_use);
        }
    }

    fn needs_foreground(&self) -> bool {
        self.cfg.hide_in_fullscreen || self.cfg.monitor == MonitorChoice::Pointer
    }

    /// A full-screen app hides the island of its own monitor. When every monitor has
    /// one, the island itself is hidden.
    fn check_fullscreen(&mut self) {
        let mut all = true;
        for screen in &mut self.screens {
            let monitor = screen.place.monitor;
            screen.covered = screen.watch.as_mut().is_some_and(|w| w.is_active(monitor));
            all &= screen.covered;
        }
        if all || !self.cfg.hide_in_fullscreen {
            for screen in &mut self.screens {
                screen.covered = false;
            }
        }
        self.send(Event::Fullscreen(all));
        if self.screens[self.active].covered
            && let Some(free) = self.screens.iter().position(|s| !s.covered)
        {
            self.leave_screen(free);
        }
        self.show_screens();
    }

    fn report(&self, warnings: &[Warning]) {
        if let Some(w) = warnings.first() {
            let s = strings();
            self.tray.notify(s.config_problem, &format!("{} {}: {}", s.line, w.line, w.message));
        }
    }

    /// An unreadable file keeps the settings that are active.
    fn reload_config(&mut self) {
        // Other files in the folder wake the watch too.
        let Some(file) = settings::read().filter(|f| *f != self.config_file) else { return };
        let (cfg, warnings) = settings::parse_file(&file);
        self.config_file = file;
        self.report(&warnings);
        if cfg != self.cfg {
            let old = std::mem::replace(&mut self.cfg, cfg);
            self.apply_config(Some(old));
        }
    }

    /// `old` is `None` at the start.
    fn apply_config(&mut self, old: Option<Config>) {
        let changed = |same: fn(&Config, &Config) -> bool| old.as_ref().is_none_or(|old| !same(old, &self.cfg));
        let power_changed =
            changed(|a, b| (a.power_flash, a.brightness_flash) == (b.power_flash, b.brightness_flash));
        let (moved, timer_changed) = (changed(|a, b| a.position == b.position), changed(|a, b| {
            let lengths = |c: &Config| (c.timer_minutes, c.pomodoro_minutes, c.pomodoro_break_minutes);
            lengths(a) == lengths(b)
        }));
        let drives_changed = changed(|a, b| a.usb_drives == b.usb_drives);
        let launch_changed = changed(|a, b| a.quick_launch == b.quick_launch);
        if power_changed {
            self.power = None;
            self.power = Some(power::Watch::new(self.hwnd, &self.cfg));
        }
        if timer_changed {
            self.model.countdown.set_length(self.timer_length());
        }
        if moved && let Some(scene) = self.scene {
            // No flight over the screen: the island starts at its new edge.
            self.target = shape(scene, &self.cfg, self.model.media_facts());
            self.motion.snap(self.target);
        }
        self.relocate();
        let media_keys = self.cfg.volume_flash == VolumeFlash::Keys;
        if media_keys != self.media_keys {
            self.media_keys = input::watch_media_keys(self.hwnd, media_keys) && media_keys;
        }
        self.volume_keys_busy = false;
        if launch_changed {
            for (i, slot) in self.model.slots.iter_mut().enumerate() {
                *slot = self.cfg.quick_launch.get(i).map(|target| launch::name(target));
            }
            launch::load_names(&self.cfg.quick_launch);
        }
        if self.scene == Some(Scene::Launch) {
            self.load_slot_icons();
        }
        self.apply_cards_config();
        settings::set_autostart(self.cfg.autostart);
        if !self.cfg.usb_drives {
            self.drives.clear();
            self.send(Event::FlashGone(Flash::Drive));
        } else if drives_changed {
            drives::scan(0);
        }
        notify::accept(self.cfg.external_messages);
        if !self.cfg.external_messages {
            self.send(Event::FlashGone(Flash::Message));
        }
        self.model.mic_on = !self.cfg.mic_hotkey.is_empty();
        if self.model.mic_on != self.mic.is_some() {
            self.mic = self.model.mic_on.then(|| Mic::new().ok()).flatten();
            self.read_mic();
        }
        for keys in self.tray.set_hotkeys([(HOTKEY_TOGGLE, &self.cfg.hotkey), (HOTKEY_MIC, &self.cfg.mic_hotkey)]) {
            self.tray.notify(keys, strings().hotkey_in_use);
        }
        self.equip_screens();
        self.check_fullscreen();
        self.palette = theme::palette(&self.cfg);
        self.apply_animation_style();
        self.send(Event::ConfigChanged);
        self.update_region();
        self.dirty = true;
    }

    fn apply_cards_config(&mut self) {
        let cards = &mut self.model.cards;
        (cards.shelf_on, cards.clipboard_on) = (self.cfg.shelf, self.cfg.clipboard);
        let filters = Filter::enabled(cards.shelf_on);
        if !filters.contains(&cards.pager.filter) {
            cards.pager = Pager::new(filters[0]);
        }
        self.open_stores();
        self.listen_to_copies();
        let watched = self.cfg.shelf_downloads && self.shelf.is_some();
        if watched != self.downloads.is_some() {
            self.downloads = watched.then(|| downloads::Watch::new().ok()).flatten();
        }
        self.tidy_store();
        self.load_cards();
    }

    /// A feature that is off has no open store.
    fn open_stores(&mut self) {
        let (cfg, root) = (&self.cfg, store::root());
        for (vault, origin, on, storage, keep) in [
            (&mut self.shelf, Origin::Shelf, cfg.shelf, cfg.shelf_storage, cfg.shelf_keep),
            (&mut self.clipboard, Origin::Clipboard, cfg.clipboard, cfg.clipboard_storage, cfg.clipboard_keep),
        ] {
            if !on {
                *vault = None;
                store::tidy_closed(&root, origin, storage, unix_ms(), keep.ms());
            } else if let Some(vault) = vault {
                vault.set_storage(storage);
            } else {
                match Vault::open(&root, origin, storage) {
                    Ok((new, damaged)) => {
                        *vault = Some(new);
                        if damaged {
                            self.tray.notify(strings().store_damaged, strings().store_damaged_hint);
                        }
                    }
                    Err(e) => self.tray.notify(strings().store_failed, &e.message()),
                }
            }
        }
    }

    fn load_slot_icons(&mut self) {
        self.clear_slot_icons();
        launch::load_icons(&self.cfg.quick_launch, (SLOT_ICON * self.place().scale).ceil() as u32);
    }

    fn clear_slot_icons(&mut self) {
        for i in 0..SLOTS {
            self.view.set_slot_icon(i, None);
        }
    }

    fn update_clock(&mut self, now: u64) {
        self.minute_at = now + clock::update(&mut self.model);
        self.dirty = true;
    }

    fn apply_animation_style(&mut self) {
        let mut on = BOOL(1);
        let out = Some(&mut on as *mut BOOL as *mut _);
        let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, out, Default::default()) };
        self.motion.set_style(if on.as_bool() { self.cfg.animation } else { Animation::Off });
    }

    /// Makes scene, size and visibility match the island state.
    fn sync(&mut self) {
        self.sync_scene();
        self.update_volume_keys();
    }

    fn sync_scene(&mut self) {
        let scene = Scene::of(self.island.state(), self.island.tab());
        let Some(next) = scene else {
            if self.scene.take().is_some() {
                self.mixer = None;
                self.model.apps.clear();
                self.show_screens();
                self.pointer = None;
                self.hover = None;
                self.pressed = None;
                self.moving = false;
                self.last_frame = None;
                self.second_at = None;
                if self.model.seek_preview.take().is_some() {
                    self.capture_mouse(false);
                }
                self.media.watch_timeline(false);
            }
            return;
        };
        let target = shape(next, &self.cfg, self.model.media_facts());
        if self.scene == scene && self.target == target {
            return;
        }
        let was_hidden = self.scene.is_none();
        if self.scene != scene {
            self.old_scene = self.scene.unwrap_or(next);
            self.scene = scene;
            self.motion.start_fade();
            self.media.watch_timeline(next == Scene::Media);
            self.load_cards();
            if next == Scene::Mixer {
                self.open_mixer();
            } else {
                self.mixer = None;
            }
            if next == Scene::Launch && !self.cfg.quick_launch.is_empty() {
                self.load_slot_icons();
            }
        }
        self.target = target;
        if self.pointer.is_none() && matches!(next, Scene::Flash(_)) {
            self.parked = Some(window::pointer_position());
        }
        if was_hidden {
            self.motion.snap(target);
        } else {
            self.motion.go(target);
        }
        self.moving = true;
        self.dirty = true;
        self.second_at = None;
        if self.clock_visible() {
            self.update_clock(now_ms());
        }
        self.update_region();
        if was_hidden {
            self.show_screens();
        }
        // The island moved under a pointer that did not.
        self.pointer_changed();
    }

    /// What the island shows when nothing happens.
    fn rest_scene(&self) -> Scene {
        Scene::of(resting(&self.cfg), Tab::Media).unwrap_or(Scene::Idle)
    }

    /// A panel is on the active monitor only. The others rest until it is closed.
    fn others_rest(&self) -> bool {
        self.scene.is_some_and(Scene::is_for_one) || self.moving && self.old_scene.is_for_one()
    }

    /// At rest a window is exactly the island. In motion it covers start,
    /// target and the overshoot of the spring.
    fn update_region(&self) {
        let Some(scene) = self.scene else { return };
        let area = if self.moving {
            motion_area(self.motion.shape(), self.target, &self.cfg)
        } else {
            hot_area(scene, self.target, &self.cfg)
        };
        let others = if self.others_rest() {
            let rest = self.rest_scene();
            hot_area(rest, shape(rest, &self.cfg, MediaFacts::default()), &self.cfg)
        } else {
            area
        };
        for (i, screen) in self.screens.iter().enumerate() {
            window::set_region(screen.hwnd, if i == self.active { area } else { others }, screen.place.scale);
        }
    }

    fn draw(&mut self) {
        let Some(scene) = self.scene else { return };
        self.screens[self.active].ready = false;
        // During the motion of a panel the others do not change.
        let others_change = self.dirty || !self.others_rest();
        self.dirty = false;
        if self.moving {
            let now = Instant::now();
            let dt = self.last_frame.map_or(FIRST_STEP, |t| (now - t).as_secs_f32());
            self.last_frame = Some(now);
            self.moving = self.motion.advance(dt);
        }
        if self.paint(self.active, scene).is_err() {
            self.device_at = Some(now_ms());
            return;
        }
        for (i, screen) in self.screens.iter_mut().enumerate() {
            screen.owed = i != self.active && (screen.owed || others_change || !self.moving);
        }
        self.second_at = self.next_second(now_ms());
        if !self.moving && self.last_frame.take().is_some() {
            self.update_region();
            if scene != Scene::Launch {
                self.clear_slot_icons();
            }
            if scene != Scene::Mixer {
                self.model.apps.clear();
            }
            if !self.island.needs_message() {
                self.model.message = None;
            }
            if scene != Scene::Cards {
                self.model.cards.page.clear();
                self.view.clear_card_images();
            }
            if !scene.is_panel()
                && let Some(renderer) = &self.renderer
            {
                renderer.trim();
            }
        }
    }

    /// The picture of the other monitors. It costs nothing with one monitor.
    fn draw_others(&mut self) {
        let Some(scene) = self.scene.filter(|_| self.device_at.is_none()) else { return };
        for i in 0..self.screens.len() {
            let screen = &mut self.screens[i];
            if i == self.active || !(screen.shown && screen.owed && screen.ready) {
                continue;
            }
            (screen.owed, screen.ready) = (false, false);
            if self.paint(i, scene).is_err() {
                self.device_at = Some(now_ms());
                return;
            }
        }
    }

    fn paint(&self, index: usize, scene: Scene) -> Result<()> {
        let (old, new) = self.motion.opacity();
        let is_active = index == self.active;
        let (shape, scenes) = if is_active || !self.others_rest() {
            (self.motion.shape(), [(self.old_scene, old), (scene, new)])
        } else {
            let rest = self.rest_scene();
            (shape(rest, &self.cfg, MediaFacts::default()), [(rest, 0.0), (rest, 1.0)])
        };
        let frame = Frame {
            cfg: &self.cfg,
            shape,
            scenes,
            hover: self.hover.filter(|_| is_active),
            pressed: self.pressed.filter(|_| is_active),
            under_pointer: is_active && self.is_inside(),
            hairline: 1.0 / self.screens[index].place.scale,
            now: now_ms(),
        };
        let Some(renderer) = &self.renderer else { return Ok(()) };
        renderer.frame(index, || self.view.draw(&frame, &self.model, &self.palette))
    }
}
