//! Drawing that the island and the settings page share: text, shapes, pictures.

use adaland_core::layout::Rect;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::{PCWSTR, Result, w};
use windows_numerics::Matrix3x2;

use crate::model::Pixels;
use crate::strings::strings;
use crate::theme::Palette;

/// Glyphs of "Segoe Fluent Icons", part of Windows 11.
pub mod icon {
    pub const PLAY: &str = "\u{F5B0}";
    pub const PAUSE: &str = "\u{F8AE}";
    pub const PREVIOUS: &str = "\u{F8AC}";
    pub const NEXT: &str = "\u{F8AD}";
    pub const MUTE: &str = "\u{E74F}";
    pub const VOLUME: [&str; 4] = ["\u{E992}", "\u{E993}", "\u{E994}", "\u{E995}"];
    pub const MIC: &str = "\u{E720}";
    pub const MIC_OFF: &str = "\u{F781}";
    pub const MESSAGE: &str = "\u{E8BD}";
    pub const AWAKE: &str = "\u{EC32}";
    pub const POMODORO: &str = "\u{E8EE}";
    pub const USB: &str = "\u{E88E}";
    pub const MIXER: &str = "\u{E9E9}";
    pub const MUSIC: &str = "\u{E8D6}";
    pub const APPS: &str = "\u{E71D}";
    pub const ADD: &str = "\u{E710}";
    pub const REMOVE: &str = "\u{E738}";
    pub const TIMER: &str = "\u{E916}";
    pub const RESET: &str = "\u{E777}";
    pub const SWITCH: &str = "\u{E8AB}";
    pub const BRIGHTNESS: &str = "\u{E706}";
    pub const HEADPHONE: &str = "\u{E7F6}";
    pub const PLUG: &str = "\u{E945}";
    pub const BATTERY: &str = "\u{E83F}";
    pub const BATTERY_LOW: &str = "\u{E851}";
    pub const CARDS: &str = "\u{F0E3}";
    pub const DROP: &str = "\u{E896}";
    pub const BACK: &str = "\u{E76B}";
    pub const FORWARD: &str = "\u{E76C}";
    pub const PIN: &str = "\u{E718}";
    pub const UNPIN: &str = "\u{E77A}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const LOOK: &str = "\u{E790}";
    pub const BELL: &str = "\u{EA8F}";
    pub const INFO: &str = "\u{E946}";
    pub const DONE: &str = "\u{E73E}";
    pub const PINNED: &str = "\u{E842}";
    pub const DELETE: &str = "\u{E74D}";
    pub const PICTURE: &str = "\u{EB9F}";
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// A device context with the fonts and the one brush that everything uses.
pub struct Canvas {
    pub ctx: ID2D1DeviceContext,
    pub brush: ID2D1SolidColorBrush,
    pub title: IDWriteTextFormat,
    pub body: IDWriteTextFormat,
    pub caption: IDWriteTextFormat,
    pub clock: IDWriteTextFormat,
    pub clock_big: IDWriteTextFormat,
    pub icon: IDWriteTextFormat,
    pub icon_big: IDWriteTextFormat,
    pub icon_small: IDWriteTextFormat,
    /// Several lines, from the top.
    pub card: IDWriteTextFormat,
    pub card_bold: IDWriteTextFormat,
    pub tiny: IDWriteTextFormat,
    dw: IDWriteFactory,
}

/// One line, in the middle of its height, with "..." when it is too long.
fn text_format(dw: &IDWriteFactory, family: PCWSTR, size: f32, weight: DWRITE_FONT_WEIGHT) -> Result<IDWriteTextFormat> {
    let (style, stretch) = (DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL);
    unsafe {
        let f = dw.CreateTextFormat(family, None, weight, style, stretch, size, strings().locale)?;
        f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
        f.SetTrimming(&trim, &dw.CreateEllipsisTrimmingSign(&f)?)?;
        Ok(f)
    }
}

impl Canvas {
    pub fn new(ctx: &ID2D1DeviceContext) -> Result<Self> {
        unsafe {
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let format = |family, size, weight| text_format(&dw, family, size, weight);
            let (text, display) = (w!("Segoe UI Variable Text"), w!("Segoe UI Variable Display"));
            let icons = w!("Segoe Fluent Icons");
            let (normal, semi) = (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD);
            let card = format(text, 11.5, normal)?;
            card.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
            card.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            card.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, 14.0, 11.5)?;
            Ok(Self {
                ctx: ctx.clone(),
                brush: ctx.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?,
                title: format(text, 15.0, semi)?,
                body: format(text, 13.0, normal)?,
                caption: format(text, 11.5, normal)?,
                clock: format(text, 14.0, semi)?,
                clock_big: format(display, 34.0, semi)?,
                icon: format(icons, 16.0, normal)?,
                icon_big: format(icons, 24.0, normal)?,
                icon_small: format(icons, 12.0, normal)?,
                card,
                card_bold: format(text, 11.5, semi)?,
                tiny: format(text, 10.0, normal)?,
                dw,
            })
        }
    }

    /// A font that only one view needs.
    pub fn format(&self, family: PCWSTR, size: f32, weight: DWRITE_FONT_WEIGHT) -> Result<IDWriteTextFormat> {
        text_format(&self.dw, family, size, weight)
    }

    /// Width and height of a text in a column of this width.
    pub fn measure(&self, text: &str, format: &IDWriteTextFormat, width: f32) -> (f32, f32) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            let _ = format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            if let Ok(layout) = self.dw.CreateTextLayout(&wide, format, width, 10_000.0) {
                let _ = layout.GetMetrics(&mut m);
            }
        }
        (m.widthIncludingTrailingWhitespace, m.height)
    }

    pub fn bitmap(&self, p: &Pixels) -> Result<ID2D1Bitmap1> {
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let size = D2D_SIZE_U { width: p.w, height: p.h };
        unsafe { self.ctx.CreateBitmap(size, Some(p.data.as_ptr() as *const _), p.w * 4, &props) }
    }
}

/// Draws with one opacity, relative to the top-left corner of `origin`.
#[derive(Clone, Copy)]
pub struct Pen<'a> {
    pub canvas: &'a Canvas,
    pub colors: &'a Palette,
    pub alpha: f32,
    pub origin: Rect,
}

impl Pen<'_> {
    /// Moves a rect from scene coordinates to the surface.
    pub fn at(&self, r: Rect) -> Rect {
        Rect::new(self.origin.x + r.x, self.origin.y + r.y, r.w, r.h)
    }

    pub fn color(&self, c: D2D1_COLOR_F) -> &ID2D1SolidColorBrush {
        unsafe {
            self.canvas.brush.SetColor(&c);
            self.canvas.brush.SetOpacity(self.alpha);
        }
        &self.canvas.brush
    }

    pub fn text(&self, text: &str, format: &IDWriteTextFormat, align: Align, r: Rect, c: D2D1_COLOR_F) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let align = match align {
            Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
            Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
        };
        unsafe {
            let _ = format.SetTextAlignment(align);
            let (options, mode) = (D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, DWRITE_MEASURING_MODE_NATURAL);
            self.canvas.ctx.DrawText(&wide, format, &d2d(r), self.color(c), options, mode);
        }
    }

    pub fn fill(&self, r: Rect, radius: f32, c: D2D1_COLOR_F) {
        let rounded = D2D1_ROUNDED_RECT { rect: d2d(r), radiusX: radius, radiusY: radius };
        unsafe { self.canvas.ctx.FillRoundedRectangle(&rounded, self.color(c)) };
    }

    /// Outline, inside of `r`.
    pub fn frame(&self, r: Rect, radius: f32, width: f32, c: D2D1_COLOR_F) {
        let inner = Rect::new(r.x + width / 2.0, r.y + width / 2.0, r.w - width, r.h - width);
        let rounded = D2D1_ROUNDED_RECT { rect: d2d(inner), radiusX: radius, radiusY: radius };
        unsafe { self.canvas.ctx.DrawRoundedRectangle(&rounded, self.color(c), width, None) };
    }

    pub fn image(&self, bitmap: &ID2D1Bitmap1, r: Rect, radius: f32) {
        unsafe {
            let size = bitmap.GetSize();
            // The high quality mode costs 5-10 MB: Direct2D builds an effect pipeline for it.
            let (extend, mode) = (D2D1_EXTEND_MODE_CLAMP, D2D1_INTERPOLATION_MODE_LINEAR);
            let props = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: extend, extendModeY: extend, interpolationMode: mode };
            let Ok(brush) = self.canvas.ctx.CreateBitmapBrush(bitmap, Some(&props), None) else { return };
            brush.SetTransform(&Matrix3x2 {
                m11: r.w / size.width,
                m12: 0.0,
                m21: 0.0,
                m22: r.h / size.height,
                m31: r.x,
                m32: r.y,
            });
            brush.SetOpacity(self.alpha);
            let rounded = D2D1_ROUNDED_RECT { rect: d2d(r), radiusX: radius, radiusY: radius };
            self.canvas.ctx.FillRoundedRectangle(&rounded, &brush);
        }
    }

    pub fn bar(&self, r: Rect, fraction: f32, c: D2D1_COLOR_F) {
        let radius = r.h / 2.0;
        self.fill(r, radius, self.colors.track);
        if fraction > 0.0 {
            self.fill(Rect { w: (r.w * fraction).max(r.h), ..r }, radius, c);
        }
    }
}

pub fn d2d(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() }
}
