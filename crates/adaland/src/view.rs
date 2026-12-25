//! Drawing of every scene. Coordinates come from `adaland_core::layout`.

use adaland_core::cards::{Age, Filter, PER_PAGE, Pager};
use adaland_core::config::{Config, Mode, Position};
use adaland_core::layout::*;
use adaland_core::media::format_time;
use adaland_core::state::{Flash, Tab};
use adaland_core::timer::{Phase, Pomodoro};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::core::Result;

use crate::draw::{Align, Canvas, Pen, d2d, icon};
use crate::model::{Card, CardKind, Cover, Model, Pixels, Volume};
use crate::strings::strings;
use crate::theme::{Palette, mix};

/// One frame of the island body.
pub struct Frame<'a> {
    pub cfg: &'a Config,
    pub shape: Shape,
    /// Old and new content with their opacity.
    pub scenes: [(Scene, f32); 2],
    pub hover: Option<Hit>,
    pub pressed: Option<Hit>,
    /// The pointer is on the island.
    pub under_pointer: bool,
    /// Thickness of one physical pixel.
    pub hairline: f32,
    pub now: u64,
}

pub struct View {
    canvas: Canvas,
    cover: Option<ID2D1Bitmap1>,
    cover_small: Option<ID2D1Bitmap1>,
    slot_icons: [Option<ID2D1Bitmap1>; SLOTS],
    card_images: [Option<ID2D1Bitmap1>; PER_PAGE],
}

impl View {
    pub fn new(ctx: &ID2D1DeviceContext) -> Result<Self> {
        Ok(Self {
            canvas: Canvas::new(ctx)?,
            cover: None,
            cover_small: None,
            slot_icons: Default::default(),
            card_images: Default::default(),
        })
    }

    pub fn set_cover(&mut self, cover: Option<&Cover>) {
        self.cover = cover.and_then(|c| self.canvas.bitmap(&c.large).ok());
        self.cover_small = cover.and_then(|c| self.canvas.bitmap(&c.small).ok());
    }

    pub fn set_slot_icon(&mut self, index: usize, pixels: Option<&Pixels>) {
        self.slot_icons[index] = pixels.and_then(|p| self.canvas.bitmap(p).ok());
    }

    pub fn clear_card_images(&mut self) {
        self.card_images = Default::default();
    }

    /// Picture of a card on the shown page.
    pub fn set_card_image(&mut self, index: usize, pixels: Option<&Pixels>) {
        self.card_images[index] = pixels.and_then(|p| self.canvas.bitmap(p).ok());
    }

    pub fn draw(&self, f: &Frame, model: &Model, colors: &Palette) -> Result<()> {
        let body = adaland_core::layout::body(f.cfg.position, f.shape);
        unsafe { self.canvas.ctx.Clear(Some(&D2D1_COLOR_F::default())) };
        self.draw_body(f, body, colors);

        unsafe { self.canvas.ctx.PushAxisAlignedClip(&d2d(body), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        for (scene, alpha) in f.scenes {
            if alpha > 0.0 {
                // Content keeps its own size while the body moves around it.
                let size = shape(scene, f.cfg, model.media_facts());
                let origin = adaland_core::layout::body(f.cfg.position, Shape { gap: f.shape.gap, ..size });
                let pen = Pen { canvas: &self.canvas, colors, alpha, origin };
                Painter { view: self, f, model, pen }.scene(scene);
            }
        }
        unsafe { self.canvas.ctx.PopAxisAlignedClip() };
        Ok(())
    }

    fn draw_body(&self, f: &Frame, body: Rect, colors: &Palette) {
        let thick = body.w.min(body.h);
        let radius = RADIUS.min(thick / 2.0);
        let half = f.hairline / 2.0;
        // A notch starts behind the screen edge: the corners there are square.
        let outer = match f.cfg.position {
            _ if f.cfg.mode != Mode::Notch => body,
            Position::Top => Rect { y: body.y - radius, h: body.h + radius, ..body },
            Position::Bottom => Rect { h: body.h + radius, ..body },
            Position::Left => Rect { x: body.x - radius, w: body.w + radius, ..body },
            Position::Right => Rect { w: body.w + radius, ..body },
        };
        let inner = Rect::new(outer.x + half, outer.y + half, outer.w - f.hairline, outer.h - f.hairline);
        // The thin line turns into the panel surface while it grows.
        let t = ((thick - 12.0) / 20.0).clamp(0.0, 1.0);
        let fill = mix(colors.line, colors.surface, t);
        let rounded = |r: Rect, radius: f32| D2D1_ROUNDED_RECT { rect: d2d(r), radiusX: radius, radiusY: radius };
        unsafe {
            self.canvas.brush.SetOpacity(1.0);
            self.canvas.brush.SetColor(&fill);
            self.canvas.ctx.FillRoundedRectangle(&rounded(outer, radius), &self.canvas.brush);
            if t > 0.0 {
                self.canvas.brush.SetColor(&mix(colors.line, colors.border, t));
                self.canvas.ctx.DrawRoundedRectangle(&rounded(inner, radius - half), &self.canvas.brush, f.hairline, None);
            }
        }
    }
}

/// Draws one scene. Scene coordinates start at the top-left corner of `origin`.
struct Painter<'a> {
    view: &'a View,
    f: &'a Frame<'a>,
    model: &'a Model,
    pen: Pen<'a>,
}

impl<'a> std::ops::Deref for Painter<'a> {
    type Target = Pen<'a>;

    fn deref(&self) -> &Pen<'a> {
        &self.pen
    }
}

impl Painter<'_> {
    fn scene(&self, scene: Scene) {
        match scene {
            Scene::Line => {}
            Scene::Idle if is_side(self.f.cfg.position) => self.idle_side(),
            Scene::Idle => self.idle(),
            Scene::Media => self.media(),
            Scene::Launch => self.launch(),
            Scene::Tools => self.tools(),
            Scene::Cards => self.cards(),
            Scene::Mixer => self.mixer(),
            Scene::Drop => self.drop_place(),
            Scene::Flash(Flash::Media) => self.track(),
            Scene::Flash(Flash::Volume) => self.volume(),
            Scene::Flash(Flash::Brightness) => {
                let level = self.model.brightness as f32 / 100.0;
                self.level(icon::BRIGHTNESS, level, self.colors.text, self.colors.accent);
            }
            Scene::Flash(Flash::Timer) => {
                // The next phase is already here.
                let text = match self.model.pomodoro.as_ref().map(Pomodoro::phase) {
                    None => strings().time_is_up,
                    Some(Phase::Work) => strings().back_to_work,
                    Some(_) => strings().break_time,
                };
                self.notice(icon::TIMER, text, "");
            }
            Scene::Flash(Flash::Drive) => {
                let Some((disk, out)) = &self.model.drive else { return };
                let name = if disk.label.is_empty() { strings().usb_drive } else { &disk.label };
                let (glyph, detail) = if *out { (icon::DONE, strings().can_remove.into()) } else { (icon::USB, disk.places()) };
                if self.f.under_pointer && !out {
                    self.fill(self.at(Rect::new(4.0, 4.0, 292.0, 36.0)), 12.0, self.colors.hover);
                }
                self.notice(glyph, name, &detail);
            }
            Scene::Flash(Flash::Message) => {
                let Some(message) = &self.model.message else { return };
                let at = |x, w| self.at(Rect::new(x, 0.0, w, 44.0));
                self.text(icon::MESSAGE, &self.canvas.icon, Align::Center, at(12.0, 28.0), self.colors.accent);
                self.text(message, &self.canvas.title, Align::Left, at(48.0, MESSAGE_W - 64.0), self.colors.text);
            }
            Scene::Flash(Flash::Mic) => {
                let (glyph, text) = match self.model.mic_muted {
                    Some(false) => (icon::MIC, strings().mic_on),
                    Some(true) => (icon::MIC_OFF, strings().mic_off),
                    None => (icon::MIC_OFF, strings().mic_none),
                };
                self.notice(glyph, text, "");
            }
            Scene::Flash(Flash::Power) => {
                let on_ac = self.model.power.on_ac() == Some(true);
                let (glyph, text) =
                    if on_ac { (icon::PLUG, strings().charging) } else { (icon::BATTERY, strings().on_battery) };
                self.notice(glyph, text, &battery(self.model.power.battery()));
            }
            Scene::Flash(Flash::LowBattery) => {
                self.notice(icon::BATTERY_LOW, strings().battery_low, &battery(self.model.power.battery()));
            }
            Scene::Flash(Flash::Device) => {
                let Some(h) = &self.model.headset else { return };
                let state = if h.connected { strings().connected } else { strings().disconnected };
                // The level of a device that is gone is old news.
                let detail = h.battery.filter(|_| h.connected).map_or_else(|| state.to_string(), |level| battery(Some(level)));
                self.notice(icon::HEADPHONE, &h.name, &detail);
            }
        }
    }

    /// Hover and press feedback behind a control.
    fn feedback(&self, hit: Hit, r: Rect, radius: f32) {
        if self.f.hover == Some(hit) {
            self.fill(r, radius, self.colors.hover);
            if self.f.pressed == Some(hit) {
                self.fill(r, radius, self.colors.hover);
            }
        }
    }

    fn cover(&self, r: Rect, radius: f32) {
        let small = r.w <= 44.0;
        let Some(bitmap) = (if small { &self.view.cover_small } else { &self.view.cover }) else {
            self.fill(r, radius, self.colors.hover);
            let format = if r.w > 40.0 { &self.canvas.icon_big } else { &self.canvas.icon };
            return self.text(icon::MUSIC, format, Align::Center, r, self.colors.dim);
        };
        self.image(bitmap, r, radius);
    }

    fn idle(&self) {
        let at = |x, y, w, h| self.at(Rect::new(x, y, w, h));
        let mut x = 16.0;
        if self.model.track.is_some() {
            self.cover(at(6.0, 6.0, 22.0, 22.0), 10.0);
            x = 38.0;
        }
        let left = at(x, 0.0, 90.0, 34.0);
        match self.timer_text() {
            Some(rest) => self.text(&rest, &self.canvas.body, Align::Left, left, self.timer_color()),
            None => self.text(&self.model.short_date, &self.canvas.body, Align::Left, left, self.colors.dim),
        }
        self.text(&self.model.time, &self.canvas.clock, Align::Right, at(104.0, 0.0, 80.0, 34.0), self.colors.text);
    }

    /// Narrow pill on the left or right edge: hours above minutes.
    fn idle_side(&self) {
        let at = |y, h| self.at(Rect::new(0.0, y, 44.0, h));
        if self.model.track.is_some() {
            self.cover(self.at(Rect::new(10.0, 10.0, 24.0, 24.0)), 8.0);
        }
        let (hours, minutes) = self.model.time.split_once([':', '.']).unwrap_or((&self.model.time, ""));
        // The 12 hour format ends with AM or PM; there is no room for it.
        let minutes = minutes.get(..2).unwrap_or(minutes);
        self.text(hours, &self.canvas.title, Align::Center, at(40.0, 20.0), self.colors.text);
        self.text(minutes, &self.canvas.title, Align::Center, at(60.0, 20.0), self.colors.text);
        if let Some(rest) = self.timer_text() {
            self.text(&rest, &self.canvas.caption, Align::Center, at(90.0, 18.0), self.timer_color());
        }
    }

    fn timer_text(&self) -> Option<String> {
        let timer = &self.model.countdown;
        timer.is_active().then(|| format_time(timer.shown_ms(self.f.now)))
    }

    /// A paused timer is dim.
    fn timer_color(&self) -> D2D1_COLOR_F {
        if self.model.countdown.is_running() { self.colors.accent } else { self.colors.dim }
    }

    fn media(&self) {
        self.common(Scene::Media);
        let l = media_panel(self.model.media_facts());
        let at = |r| self.at(r);
        self.cover(at(l.cover), 10.0);
        if self.model.track.is_some() {
            self.feedback(Hit::Cover, at(l.cover), 10.0);
        }
        let Some(track) = &self.model.track else {
            let wide = |r: Rect| at(Rect { w: 440.0, ..r });
            self.text(strings().nothing_playing, &self.canvas.title, Align::Left, wide(l.title), self.colors.text);
            self.text(strings().nothing_playing_hint, &self.canvas.body, Align::Left, wide(l.artist), self.colors.dim);
            return;
        };
        self.text(&track.title, &self.canvas.title, Align::Left, at(l.title), self.colors.text);
        self.text(&track.artist, &self.canvas.body, Align::Left, at(l.artist), self.colors.dim);

        if let Some(r) = l.session {
            self.button(Hit::Session, r, icon::SWITCH, true);
        }
        for (hit, r, glyph, on) in [
            (Hit::Previous, l.previous, icon::PREVIOUS, track.can_previous),
            (Hit::Next, l.next, icon::NEXT, track.can_next),
        ] {
            self.button(hit, r, glyph, on);
        }
        self.play_button(Hit::PlayPause, l.play, track.playing);

        if let Some(timeline) = &track.timeline {
            let (fraction, position) = match self.model.seek_preview {
                Some(f) => (f, (f as f64 * timeline.duration_ms as f64) as i64),
                None => (timeline.fraction_at(self.f.now), timeline.position_at(self.f.now)),
            };
            self.text(&format_time(position), &self.canvas.caption, Align::Left, at(l.elapsed), self.colors.dim);
            let end = format_time(timeline.duration_ms);
            self.text(&end, &self.canvas.caption, Align::Right, at(l.duration), self.colors.dim);
            let active = track.can_seek && (self.f.hover == Some(Hit::Seek) || self.model.seek_preview.is_some());
            let bar = at(l.track);
            self.bar(bar, fraction, self.colors.accent);
            if active {
                self.fill(Rect::new(bar.x + bar.w * fraction - 6.0, bar.y - 4.0, 12.0, 12.0), 6.0, self.colors.text);
            }
        }
    }

    /// Round icon button. A button that does nothing now is faint.
    fn button(&self, hit: Hit, r: Rect, glyph: &str, on: bool) {
        let r = self.at(r);
        if on {
            self.feedback(hit, r, r.h / 2.0);
        }
        let c = if on { self.colors.text } else { self.colors.track };
        self.text(glyph, &self.canvas.icon, Align::Center, r, c);
    }

    /// Round button of something that is on or off.
    fn lamp(&self, hit: Hit, r: Rect, glyph: &str, lit: bool, on: bool) {
        let r = self.at(r);
        if on {
            self.feedback(hit, r, r.h / 2.0);
        }
        let c = match (lit, on) {
            (true, _) => self.colors.accent,
            (_, true) => self.colors.text,
            _ => self.colors.track,
        };
        self.text(glyph, &self.canvas.icon, Align::Center, r, c);
    }

    fn play_button(&self, hit: Hit, r: Rect, playing: bool) {
        let r = self.at(r);
        let glyph = if playing { icon::PAUSE } else { icon::PLAY };
        let hovered = self.f.hover == Some(hit);
        let fill = if hovered { mix(self.colors.text, self.colors.surface, 0.14) } else { self.colors.text };
        self.fill(r, r.h / 2.0, fill);
        self.text(glyph, &self.canvas.icon, Align::Center, r, self.colors.surface);
    }

    fn tools(&self) {
        self.common(Scene::Tools);
        let (timer, watch) = (&self.model.countdown, &self.model.stopwatch);
        let now = self.f.now;
        let clock = |l: &ClockPanel, caption: &str, ms: i64, active: bool| {
            self.text(caption, &self.canvas.body, Align::Left, self.at(l.caption), self.colors.dim);
            let c = if active { self.colors.text } else { self.colors.dim };
            self.text(&format_time(ms), &self.canvas.clock_big, Align::Left, self.at(l.digits), c);
        };
        // The length of a timer that did not start is a setting, so it is not dim.
        let s = strings();
        let caption = match &self.model.pomodoro {
            None => s.timer.to_string(),
            Some(p) => {
                let name = match p.phase() {
                    Phase::Work => s.work,
                    Phase::Break => s.rest,
                    Phase::LongBreak => s.long_rest,
                };
                format!("{name} {}/{}", p.number(), Pomodoro::ROUND)
            }
        };
        clock(&TIMER, &caption, timer.shown_ms(now), true);
        clock(&WATCH, strings().stopwatch, watch.elapsed_ms(now), watch.is_active());
        self.button(Hit::TimerLess, TIMER_LESS, icon::REMOVE, true);
        self.button(Hit::TimerMore, TIMER_MORE, icon::ADD, true);
        self.play_button(Hit::TimerToggle, TIMER.toggle, timer.is_running());
        // Not during a run: a click must not throw the time away.
        self.lamp(Hit::Pomodoro, POMODORO, icon::POMODORO, self.model.pomodoro.is_some(), !timer.is_active());
        self.lamp(Hit::Awake, awake_button(self.model.mic_on), icon::AWAKE, self.model.awake, true);
        self.button(Hit::TimerReset, TIMER.reset, icon::RESET, !self.model.timer_is_fresh());
        self.play_button(Hit::WatchToggle, WATCH.toggle, watch.is_running());
        self.button(Hit::WatchReset, WATCH.reset, icon::RESET, watch.is_active());
        if self.model.mic_on {
            // Muted is the state that one must not forget.
            let (glyph, c) = match self.model.mic_muted {
                Some(false) => (icon::MIC, self.colors.text),
                Some(true) => (icon::MIC_OFF, self.colors.danger),
                None => (icon::MIC_OFF, self.colors.track),
            };
            let r = self.at(MIC);
            self.feedback(Hit::Mic, r, r.h / 2.0);
            self.text(glyph, &self.canvas.icon, Align::Center, r, c);
        }
        if timer.is_active() {
            self.bar(self.at(TIMER.bar), timer.fraction(now), self.colors.accent);
        }
    }

    /// Icon, text and a short detail on the right.
    fn notice(&self, glyph: &str, text: &str, detail: &str) {
        let at = |x, y, w, h| self.at(Rect::new(x, y, w, h));
        let text_w = if detail.is_empty() { 238.0 } else { 136.0 };
        self.text(glyph, &self.canvas.icon, Align::Center, at(12.0, 0.0, 28.0, 44.0), self.colors.accent);
        self.text(text, &self.canvas.title, Align::Left, at(48.0, 0.0, text_w, 44.0), self.colors.text);
        self.text(detail, &self.canvas.body, Align::Right, at(184.0, 0.0, 100.0, 44.0), self.colors.dim);
    }

    fn launch(&self) {
        self.common(Scene::Launch);
        let at = |r| self.at(r);
        let c = LAUNCH_CLOCK;
        let time = at(Rect { y: 22.0, h: 42.0, ..c });
        self.text(&self.model.time, &self.canvas.clock_big, Align::Left, time, self.colors.text);
        let date = at(Rect { y: 66.0, h: 20.0, ..c });
        self.text(&self.model.long_date, &self.canvas.body, Align::Left, date, self.colors.dim);
        for i in 0..SLOTS {
            let r = at(slot(i));
            self.feedback(Hit::Slot(i), r, 10.0);
            let glyph = Rect::new(r.x + (r.w - SLOT_ICON) / 2.0, r.y + 13.0, SLOT_ICON, SLOT_ICON);
            // Room for two lines: many programs have a long name.
            let label = Rect::new(r.x + 5.0, r.y + 52.0, r.w - 10.0, 28.0);
            let Some(name) = &self.model.slots[i] else {
                self.text(icon::ADD, &self.canvas.icon, Align::Center, glyph, self.colors.dim);
                self.text(strings().add, &self.canvas.card, Align::Center, label, self.colors.dim);
                continue;
            };
            if let Some(bitmap) = &self.view.slot_icons[i] {
                self.image(bitmap, glyph, 0.0);
            }
            self.text(name, &self.canvas.card, Align::Center, label, self.colors.text);
        }
    }

    fn cards(&self) {
        self.common(Scene::Cards);
        let (s, cards, facts) = (strings(), &self.model.cards, self.model.facts().cards);
        for &filter in Filter::enabled(facts.has_shelf) {
            let name = match filter {
                Filter::Shelf => s.shelf,
                Filter::All => s.all,
                Filter::Text => s.text,
                Filter::Link => s.link,
                Filter::Picture => s.picture,
                Filter::Pinned => s.pinned,
            };
            let r = self.at(filter_button(filter, facts.has_shelf));
            let on = filter == cards.pager.filter;
            if on {
                self.fill(r, r.h / 2.0, self.colors.hover);
            }
            self.feedback(Hit::Filter(filter), r, r.h / 2.0);
            self.text(name, &self.canvas.caption, Align::Center, r, if on { self.colors.text } else { self.colors.dim });
        }
        if facts.pages > 1 {
            let (page, last) = (cards.pager.page + 1, Pager::pages(cards.count));
            for (hit, r, glyph, on) in
                [(Hit::PageBack, PAGE_BACK, icon::BACK, page > 1), (Hit::PageNext, PAGE_NEXT, icon::FORWARD, page < last)]
            {
                let r = self.at(r);
                if on {
                    self.feedback(hit, r, 11.0);
                }
                let c = if on { self.colors.dim } else { self.colors.track };
                self.text(glyph, &self.canvas.icon_small, Align::Center, r, c);
            }
            let number = format!("{page} / {last}");
            self.text(&number, &self.canvas.caption, Align::Center, self.at(PAGE_TEXT), self.colors.dim);
        }
        if cards.offers_clipboard() {
            self.empty(icon::CARDS, s.clipboard_off, s.clipboard_off_hint);
            let r = self.at(CLIPBOARD_ON);
            let hovered = self.f.hover == Some(Hit::ClipboardOn);
            let fill = if hovered { mix(self.colors.accent, self.colors.text, 0.14) } else { self.colors.accent };
            self.fill(r, 7.0, fill);
            self.text(s.turn_on, &self.canvas.body, Align::Center, r, self.colors.on_accent);
        } else if cards.page.is_empty() {
            match cards.pager.filter {
                Filter::Shelf => self.empty(icon::DROP, s.shelf_empty, s.shelf_empty_hint),
                _ => self.empty(icon::CARDS, s.history_empty, s.history_empty_hint),
            }
        }
        for (i, card) in cards.page.iter().enumerate().take(PER_PAGE) {
            self.card(i, card);
        }
    }

    fn mixer(&self) {
        self.common(Scene::Mixer);
        if self.model.apps.is_empty() {
            self.empty(icon::MIXER, strings().no_sound, strings().no_sound_hint);
        }
        for (i, app) in self.model.apps.iter().enumerate().take(MAX_APPS) {
            let (row, v) = (app_row(i), app.volume);
            if [Some(Hit::AppVolume(i)), Some(Hit::AppMute(i))].contains(&self.f.hover) {
                self.fill(self.at(row.area), 9.0, self.colors.card);
            }
            self.feedback(Hit::AppMute(i), self.at(row.mute), 14.0);
            let (c, bar) = if v.muted { (self.colors.dim, self.colors.dim) } else { (self.colors.text, self.colors.accent) };
            self.text(volume_icon(v), &self.canvas.icon, Align::Center, self.at(row.mute), c);
            self.text(&app.name, &self.canvas.body, Align::Left, self.at(row.name), c);
            self.bar(self.at(row.bar), v.level, bar);
            self.text(&percent(v), &self.canvas.caption, Align::Right, self.at(row.number), self.colors.dim);
        }
    }

    fn drop_place(&self) {
        let at = |x, y, w, h| self.at(Rect::new(x, y, w, h));
        let r = at(8.0, 8.0, 624.0, 96.0);
        self.frame(r, 10.0, 1.5, self.colors.accent);
        self.text(icon::DROP, &self.canvas.icon_big, Align::Center, at(254.0, 40.0, 32.0, 32.0), self.colors.accent);
        self.text(strings().drop_here, &self.canvas.title, Align::Left, at(298.0, 40.0, 220.0, 32.0), self.colors.text);
    }

    /// Says why there are no cards.
    fn empty(&self, glyph: &str, title: &str, hint: &str) {
        let at = |x, y, w, h| self.at(Rect::new(x, y, w, h));
        self.text(glyph, &self.canvas.icon_big, Align::Center, at(22.0, 54.0, 28.0, 32.0), self.colors.dim);
        self.text(title, &self.canvas.title, Align::Left, at(64.0, 50.0, 376.0, 20.0), self.colors.text);
        self.text(hint, &self.canvas.body, Align::Left, at(64.0, 70.0, 376.0, 18.0), self.colors.dim);
    }

    fn card(&self, index: usize, card: &Card) {
        let r = self.at(adaland_core::layout::card(index));
        let hit = self.f.hover.filter(|h| h.card() == Some(index));
        let picture = self.view.card_images[index].as_ref();
        self.fill(r, 9.0, if hit.is_some() { self.colors.track } else { self.colors.card });
        // Faint like a disabled control; the buttons on it still work.
        let pen = Pen { alpha: self.alpha * if card.missing { 0.45 } else { 1.0 }, ..self.pen };
        let line = |y, h| Rect::new(r.x + 8.0, r.y + y, r.w - 16.0, h);
        let pin_room = if card.pinned || self.model.cards.copied == Some(index) { 14.0 } else { 0.0 };
        let small = &self.canvas.card;
        match (card.kind, picture) {
            (_, Some(bitmap)) => pen.image(bitmap, r, 9.0),
            (CardKind::Picture, None) => pen.text(icon::PICTURE, &self.canvas.icon_big, Align::Center, r, self.colors.dim),
            (CardKind::Text, None) => {
                let text = Rect { w: r.w - 16.0 - pin_room, ..line(6.0, 42.0) };
                pen.text(&card.title, small, Align::Left, text, self.colors.text);
            }
            (CardKind::Link, None) => {
                let host = Rect { w: r.w - 16.0 - pin_room, ..line(6.0, 14.0) };
                pen.text(&card.title, &self.canvas.card_bold, Align::Left, host, self.colors.text);
                pen.text(&card.detail, small, Align::Left, line(20.0, 28.0), self.colors.dim);
            }
            (CardKind::File(glyph), None) => {
                pen.text(glyph, &self.canvas.icon_big, Align::Left, line(8.0, 24.0), self.colors.accent);
                pen.text(&card.title, &self.canvas.caption, Align::Left, line(35.0, 16.0), self.colors.text);
            }
        }
        if picture.is_none() && card.kind != CardKind::Picture {
            let note = if card.missing { strings().missing.to_string() } else { age(card.age) };
            pen.text(&note, &self.canvas.tiny, Align::Left, line(51.0, 12.0), self.colors.dim);
        }
        let copied = self.model.cards.copied == Some(index);
        if card.pinned || copied {
            let mark = Rect::new(r.right() - 20.0, r.y + 4.0, 16.0, 16.0);
            if picture.is_some() {
                self.fill(mark, 5.0, self.colors.surface);
            }
            self.text(if copied { icon::DONE } else { icon::PINNED }, &self.canvas.icon_small, Align::Center, mark, self.colors.accent);
        }
        if hit.is_some() {
            let [pin, delete] = card_buttons(index).map(|b| self.at(b));
            self.fill(Rect { w: delete.right() - pin.x, ..pin }, 7.0, self.colors.surface);
            let pin_glyph = if card.pinned { icon::UNPIN } else { icon::PIN };
            for (hit, r, glyph) in [(Hit::PinCard(index), pin, pin_glyph), (Hit::DeleteCard(index), delete, icon::DELETE)] {
                self.feedback(hit, r, 7.0);
                self.text(glyph, &self.canvas.icon_small, Align::Center, r, self.colors.text);
            }
        }
    }

    /// Volume control and tab buttons.
    fn common(&self, scene: Scene) {
        let panel_h = panel_height(scene, self.model.media_facts());
        let at = |r| self.at(r);
        if let Some(v) = self.model.volume {
            let r = at(volume_button(panel_h));
            self.feedback(Hit::Volume, r, 10.0);
            let c = if v.muted { self.colors.dim } else { self.colors.text };
            self.text(volume_icon(v), &self.canvas.icon, Align::Center, Rect { y: r.y + 5.0, h: 24.0, ..r }, c);
            let label = Rect { y: r.y + 29.0, h: 18.0, ..r };
            self.text(&percent(v), &self.canvas.caption, Align::Center, label, self.colors.dim);
        }
        if let Some(r) = mixer_button(panel_h) {
            self.lamp(Hit::Tab(Tab::Mixer), r, icon::MIXER, scene == Scene::Mixer, true);
        }
        let has_cards = self.model.facts().has_cards;
        for &tab in Tab::enabled(has_cards) {
            let (owner, glyph) = match tab {
                Tab::Media => (Scene::Media, icon::MUSIC),
                Tab::Launch => (Scene::Launch, icon::APPS),
                Tab::Tools => (Scene::Tools, icon::TIMER),
                Tab::Cards => (Scene::Cards, icon::CARDS),
                Tab::Mixer => (Scene::Mixer, icon::MIXER),
            };
            let r = at(tab_button(tab, panel_h, has_cards));
            self.feedback(Hit::Tab(tab), r, 8.0);
            let c = if owner == scene { self.colors.accent } else { self.colors.dim };
            self.text(glyph, &self.canvas.icon, Align::Center, r, c);
        }
    }

    fn track(&self) {
        let Some(track) = &self.model.track else { return };
        let at = |x, y, w, h| self.at(Rect::new(x, y, w, h));
        self.cover(at(10.0, 10.0, 44.0, 44.0), 8.0);
        self.text(&track.title, &self.canvas.title, Align::Left, at(68.0, 11.0, 314.0, 22.0), self.colors.text);
        self.text(&track.artist, &self.canvas.body, Align::Left, at(68.0, 33.0, 314.0, 19.0), self.colors.dim);
    }

    fn volume(&self) {
        let Some(v) = self.model.volume else { return };
        let (c, bar) = if v.muted { (self.colors.dim, self.colors.dim) } else { (self.colors.text, self.colors.accent) };
        self.level(volume_icon(v), v.level, c, bar);
    }

    /// Icon, bar and number of a level from 0 to 1.
    fn level(&self, glyph: &str, level: f32, c: D2D1_COLOR_F, bar: D2D1_COLOR_F) {
        let at = |x, y, w, h| self.at(Rect::new(x, y, w, h));
        self.text(glyph, &self.canvas.icon, Align::Center, at(10.0, 0.0, 28.0, 36.0), c);
        self.bar(at(46.0, 16.0, 142.0, 4.0), level, bar);
        let number = format!("{:.0}", level * 100.0);
        self.text(&number, &self.canvas.body, Align::Right, at(188.0, 0.0, 38.0, 36.0), self.colors.text);
    }
}

fn age(age: Age) -> String {
    let s = strings();
    match age {
        Age::Now => s.now.to_string(),
        Age::Minutes(n) => format!("{n} {}", s.minutes),
        Age::Hours(n) => format!("{n} {}", s.hours),
        Age::Days(1) => s.yesterday.to_string(),
        Age::Days(n) => format!("{n} {}", s.days),
    }
}

fn battery(level: Option<u8>) -> String {
    level.map_or_else(String::new, |l| format!("{l}%"))
}

fn percent(v: Volume) -> String {
    format!("{:.0}", v.level * 100.0)
}

fn volume_icon(v: Volume) -> &'static str {
    match (v.muted, (v.level * 100.0).round() as u32) {
        (true, _) => icon::MUTE,
        (_, 0) => icon::VOLUME[0],
        (_, 1..=33) => icon::VOLUME[1],
        (_, 34..=66) => icon::VOLUME[2],
        _ => icon::VOLUME[3],
    }
}
