//! Drawing of the settings page.

use adaland_core::form::*;
use adaland_core::layout::Rect;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{Result, w};

use super::pages;
use crate::draw::{Align, Canvas, Pen, d2d, icon};
use crate::model::Pixels;
use crate::theme::{Palette, mix, solid};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Section(usize),
    Part(usize, usize),
}

/// Everything that one picture of the page needs.
pub struct Page<'a> {
    pub section: usize,
    pub items: &'a [Item],
    pub placed: &'a [Placed],
    pub scroll: f32,
    pub hover: Option<Hit>,
    pub pressed: Option<Hit>,
    /// `None` while the user works with the mouse.
    pub focus: Option<Focus>,
    /// A problem that the user must know.
    pub alert: &'a str,
}

pub struct View {
    canvas: Canvas,
    heading: IDWriteTextFormat,
    paragraph: IDWriteTextFormat,
    icons: Vec<Option<ID2D1Bitmap1>>,
}

impl Measure for View {
    fn width(&self, text: &str) -> f32 {
        self.canvas.measure(text, &self.canvas.body, 10_000.0).0
    }

    fn paragraph(&self, text: &str, width: f32) -> f32 {
        self.canvas.measure(text, &self.paragraph, width).1
    }
}

impl View {
    pub fn new(ctx: &ID2D1DeviceContext) -> Result<Self> {
        let canvas = Canvas::new(ctx)?;
        let heading = canvas.format(w!("Segoe UI Variable Display"), 22.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let paragraph = canvas.format(w!("Segoe UI Variable Text"), 13.0, DWRITE_FONT_WEIGHT_NORMAL)?;
        unsafe {
            paragraph.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            paragraph.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            paragraph.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, 19.0, 14.5)?;
        }
        Ok(Self { canvas, heading, paragraph, icons: Vec::new() })
    }

    pub fn set_icons(&mut self, icons: Vec<Option<Pixels>>) {
        self.icons = icons.into_iter().map(|i| self.canvas.bitmap(&i?).ok()).collect();
    }

    pub fn draw(&self, page: &Page, colors: &Palette) {
        let ctx = &self.canvas.ctx;
        let pen = Pen { canvas: &self.canvas, colors, alpha: 1.0, origin: Rect::default() };
        unsafe { ctx.Clear(Some(&colors.surface)) };
        self.sections(page, &pen);

        let (_, name) = pages::sections()[page.section];
        let area = Rect::new(LEFT - 8.0, 0.0, WIDTH - LEFT + 8.0, HEIGHT);
        unsafe { ctx.PushAxisAlignedClip(&d2d(area), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        let title = Rect::new(LEFT, 8.0 - page.scroll, RIGHT - LEFT, 30.0);
        pen.text(name, &self.heading, Align::Left, title, colors.text);
        for (i, (item, placed)) in page.items.iter().zip(page.placed).enumerate() {
            let r = up(placed.rect, page.scroll);
            if r.bottom() < 0.0 || r.y > HEIGHT {
                continue;
            }
            match item {
                Item::Heading(text) => pen.text(text, &self.canvas.title, Align::Left, r, colors.text),
                Item::Paragraph(text) => pen.text(text, &self.paragraph, Align::Left, r, colors.dim),
                Item::Row(row) => {
                    let line = matches!(page.items.get(i + 1), Some(Item::Row(_)));
                    self.row(page, &pen, i, row, placed, line);
                }
            }
        }
        let range = scroll_range(page.placed);
        if range > 0.0 {
            let room = HEIGHT - 8.0;
            let h = room * HEIGHT / (HEIGHT + range);
            let y = 4.0 + (room - h) * page.scroll / range;
            pen.fill(Rect::new(WIDTH - 9.0, y, 4.0, h), 2.0, colors.track);
        }
        unsafe { ctx.PopAxisAlignedClip() };
    }

    fn sections(&self, page: &Page, pen: &Pen) {
        let colors = pen.colors;
        for (i, (glyph, name)) in pages::sections().into_iter().enumerate() {
            let r = nav(i);
            let on = i == page.section;
            if on || page.hover == Some(Hit::Section(i)) {
                pen.fill(r, 7.0, colors.hover);
            }
            if on && page.focus == Some(Focus::Sections) {
                pen.frame(r, 7.0, 2.0, colors.text);
            }
            let (c, glyph_color) = if on { (colors.text, colors.accent) } else { (colors.dim, colors.dim) };
            pen.text(glyph, &self.canvas.icon, Align::Center, Rect::new(r.x + 8.0, r.y, 20.0, r.h), glyph_color);
            pen.text(name, &self.canvas.body, Align::Left, Rect::new(r.x + 38.0, r.y, r.w - 44.0, r.h), c);
        }
        let place = Rect::new(18.0, HEIGHT - 120.0, 168.0, 112.0);
        pen.text(page.alert, &self.paragraph, Align::Left, place, colors.danger);
    }

    fn row(&self, page: &Page, pen: &Pen, index: usize, row: &Row, placed: &Placed, line: bool) {
        let colors = pen.colors;
        let r = up(placed.rect, page.scroll);
        let parts: Vec<Rect> = placed.parts.iter().map(|&p| up(p, page.scroll)).collect();
        if line {
            pen.fill(Rect::new(r.x, r.bottom() - 1.0, r.w, 1.0), 0.0, colors.hover);
        }
        let mut x = r.x;
        if let Some(i) = row.icon {
            let place = Rect::new(r.x, r.y + 11.0, 32.0, 32.0);
            if let Some(Some(bitmap)) = self.icons.get(i) {
                pen.image(bitmap, place, 0.0);
            } else {
                pen.fill(place, 7.0, colors.hover);
                let glyph = if row.note.is_empty() { icon::ADD } else { icon::APPS };
                pen.text(glyph, &self.canvas.icon, Align::Center, place, colors.dim);
            }
            x += 46.0;
        }
        let w = parts.first().map_or(r.right(), |p| p.x) - x - 16.0;
        let middle = r.y + r.h / 2.0;
        let title_y = if row.note.is_empty() { middle - 10.0 } else { middle - 19.0 };
        pen.text(&row.title, &self.canvas.body, Align::Left, Rect::new(x, title_y, w, 20.0), colors.text);
        let c = if row.alert { colors.danger } else { colors.dim };
        pen.text(&row.note, &self.canvas.caption, Align::Left, Rect::new(x, middle + 1.0, w, 16.0), c);

        let hover = |part| page.hover == Some(Hit::Part(index, part));
        let focus = match page.focus {
            Some(Focus::Part(i, part)) if i == index => Some(part),
            _ => None,
        };
        let ring = |r: Rect, radius: f32| {
            let out = Rect::new(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0);
            pen.frame(out, radius + 3.0, 2.0, colors.text);
        };
        match &row.control {
            Control::None => {}
            Control::Switch(on) => {
                let r = parts[0];
                let (fill, knob) = if *on { (colors.accent, colors.on_accent) } else { (colors.track, colors.text) };
                pen.fill(r, 10.0, if hover(0) { mix(fill, colors.text, 0.12) } else { fill });
                let x = if *on { r.right() - 16.0 } else { r.x + 4.0 };
                pen.fill(Rect::new(x, r.y + 4.0, 12.0, 12.0), 6.0, knob);
                if focus.is_some() {
                    ring(r, 10.0);
                }
            }
            Control::Slider { value, min, max, unit, .. } => {
                let t = track(parts[0]);
                let at = (*value - *min) as f32 / (*max - *min) as f32;
                pen.fill(t, 2.0, colors.track);
                pen.fill(Rect { w: t.w * at, ..t }, 2.0, colors.accent);
                let knob = Rect::new(t.x + t.w * at - 8.0, t.y - 6.0, 16.0, 16.0);
                pen.fill(knob, 8.0, colors.text);
                let place = Rect::new(r.right() - 60.0, r.y, 60.0, r.h);
                pen.text(format!("{value} {unit}").trim(), &self.canvas.body, Align::Right, place, colors.dim);
                if focus.is_some() {
                    ring(knob, 8.0);
                }
            }
            Control::Keys { text, recording } => {
                let r = parts[0];
                pen.fill(r, 7.0, if hover(0) { colors.track } else { colors.hover });
                if *recording {
                    pen.frame(r, 7.0, 1.5, colors.accent);
                }
                let c = if *recording { colors.dim } else { colors.text };
                pen.text(text, &self.canvas.body, Align::Center, r, c);
                if focus.is_some() && !recording {
                    ring(r, 7.0);
                }
            }
            Control::Buttons(all) => {
                for (i, (b, &r)) in all.iter().zip(&parts).enumerate() {
                    pen.fill(r, 7.0, if hover(i) { colors.track } else { colors.hover });
                    if page.pressed == Some(Hit::Part(index, i)) {
                        pen.fill(r, 7.0, colors.hover);
                    }
                    let c = if b.danger { colors.danger } else { colors.text };
                    pen.text(&b.label, &self.canvas.body, Align::Center, r, c);
                    if focus == Some(i) {
                        ring(r, 7.0);
                    }
                }
            }
            Control::Choice { look, options, selected } => {
                let (first, last) = (parts[0], parts[parts.len() - 1]);
                let all = Rect::new(first.x - 2.0, first.y - 2.0, last.right() - first.x + 4.0, first.h + 4.0);
                if *look == Look::Words {
                    pen.fill(all, 8.0, colors.hover);
                }
                for (i, ((text, value), &r)) in options.iter().zip(&parts).enumerate() {
                    let on = *selected == Some(i);
                    match look {
                        Look::Words => self.word(pen, text, r, on, hover(i)),
                        Look::Modes => self.mode(pen, i, text, r, on, hover(i)),
                        Look::Colors => self.color(pen, text, value, r, on, hover(i)),
                    }
                }
                if focus.is_some() {
                    ring(all, 8.0);
                }
            }
        }
    }

    fn word(&self, pen: &Pen, text: &str, r: Rect, on: bool, hovered: bool) {
        let colors = pen.colors;
        if on {
            pen.fill(r, 6.0, colors.track);
        } else if hovered {
            pen.fill(r, 6.0, colors.hover);
        }
        pen.text(text, &self.canvas.body, Align::Center, r, if on { colors.text } else { colors.dim });
    }

    fn color(&self, pen: &Pen, text: &str, value: &adaland_core::config_edit::Setting, r: Rect, on: bool, hovered: bool) {
        let Some(c) = pages::color_of(value) else {
            pen.fill(Rect::new(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0), 8.0, pen.colors.hover);
            return self.word(pen, text, r, on, hovered);
        };
        let inset = if on || hovered { 4.0 } else { 2.0 };
        let dot = Rect::new(r.x + inset, r.y + inset, r.w - 2.0 * inset, r.h - 2.0 * inset);
        pen.fill(dot, dot.h / 2.0, solid(c));
        if on {
            pen.frame(r, r.h / 2.0, 2.0, pen.colors.text);
        }
    }

    /// A screen with the island on its upper edge.
    fn mode(&self, pen: &Pen, index: usize, name: &str, r: Rect, on: bool, hovered: bool) {
        let colors = pen.colors;
        let screen = Rect::new(r.x, r.y, r.w, 52.0);
        pen.fill(screen, 8.0, if hovered && !on { colors.track } else { colors.hover });
        let middle = r.x + r.w / 2.0;
        match index {
            0 => pen.fill(Rect::new(middle - 22.0, r.y + 2.0, 44.0, 2.0), 1.0, colors.text),
            1 => pen.fill(Rect::new(middle - 25.0, r.y + 8.0, 50.0, 11.0), 5.5, colors.text),
            _ => {
                pen.fill(Rect::new(middle - 25.0, r.y + 2.0, 50.0, 12.0), 5.0, colors.text);
                pen.fill(Rect::new(middle - 25.0, r.y + 2.0, 50.0, 6.0), 0.0, colors.text);
            }
        }
        if on {
            pen.frame(screen, 8.0, 1.5, colors.accent);
        }
        let label = Rect::new(r.x, r.y + 56.0, r.w, 18.0);
        pen.text(name, &self.canvas.caption, Align::Center, label, if on { colors.text } else { colors.dim });
    }
}

fn up(r: Rect, scroll: f32) -> Rect {
    Rect { y: r.y - scroll, ..r }
}
