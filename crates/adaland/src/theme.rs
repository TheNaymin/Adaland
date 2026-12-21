//! Colours. Dark and light follow Windows; the accent is the one Windows uses.

use adaland_core::config::{Config, Theme};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::System::Registry::*;
use windows::core::{PCWSTR, w};

const PERSONALIZE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
const ACCENT: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent");

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub surface: D2D1_COLOR_F,
    pub border: D2D1_COLOR_F,
    /// The thin line has no content, so it needs more contrast than the surface.
    pub line: D2D1_COLOR_F,
    pub text: D2D1_COLOR_F,
    pub dim: D2D1_COLOR_F,
    pub hover: D2D1_COLOR_F,
    pub track: D2D1_COLOR_F,
    pub accent: D2D1_COLOR_F,
    /// Text on the accent colour.
    pub on_accent: D2D1_COLOR_F,
    /// Text of a problem, or of something that cannot be undone.
    pub danger: D2D1_COLOR_F,
    /// A card at rest. Weaker than `hover`.
    pub card: D2D1_COLOR_F,
}

fn rgba(rgb: u32, a: f32) -> D2D1_COLOR_F {
    let c = |shift: u32| (rgb >> shift & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r: c(16), g: c(8), b: c(0), a }
}

pub fn solid([r, g, b]: [u8; 3]) -> D2D1_COLOR_F {
    rgba((r as u32) << 16 | (g as u32) << 8 | b as u32, 1.0)
}

pub fn mix(a: D2D1_COLOR_F, b: D2D1_COLOR_F, t: f32) -> D2D1_COLOR_F {
    let f = |a: f32, b: f32| a + (b - a) * t;
    D2D1_COLOR_F { r: f(a.r, b.r), g: f(a.g, b.g), b: f(a.b, b.b), a: f(a.a, b.a) }
}

pub fn palette(cfg: &Config) -> Palette {
    let dark = match cfg.theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::System => read_dword(PERSONALIZE, w!("AppsUseLightTheme")) == Some(0),
    };
    let accent = match cfg.accent {
        Some([r, g, b]) => (r as u32) << 16 | (g as u32) << 8 | b as u32,
        None => system_accent(dark).unwrap_or(if dark { 0x60CDFF } else { 0x005FB8 }),
    };
    let on_accent = text_on(accent);
    if dark {
        Palette {
            surface: rgba(0x202020, 1.0),
            border: rgba(0x3D3D3D, 1.0),
            line: rgba(0x8A8A8A, 1.0),
            text: rgba(0xFFFFFF, 1.0),
            dim: rgba(0xFFFFFF, 0.62),
            hover: rgba(0xFFFFFF, 0.08),
            track: rgba(0xFFFFFF, 0.18),
            accent: rgba(accent, 1.0),
            on_accent,
            danger: rgba(0xFF99A4, 1.0),
            card: rgba(0xFFFFFF, 0.055),
        }
    } else {
        Palette {
            surface: rgba(0xF6F6F6, 1.0),
            border: rgba(0xD0D0D0, 1.0),
            line: rgba(0x707070, 1.0),
            text: rgba(0x1B1B1B, 1.0),
            dim: rgba(0x000000, 0.60),
            hover: rgba(0x000000, 0.06),
            track: rgba(0x000000, 0.16),
            accent: rgba(accent, 1.0),
            on_accent,
            danger: rgba(0xB3261E, 1.0),
            card: rgba(0x000000, 0.04),
        }
    }
}

/// Black or white, whichever is easier to read on `rgb`.
fn text_on(rgb: u32) -> D2D1_COLOR_F {
    let c = rgba(rgb, 1.0);
    let light = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b > 0.55;
    rgba(if light { 0x1B1B1B } else { 0xFFFFFF }, 1.0)
}

/// Taskbar theme. It can differ from the app theme.
pub fn taskbar_is_dark() -> bool {
    read_dword(PERSONALIZE, w!("SystemUsesLightTheme")) != Some(1)
}

/// Windows stores eight RGBA shades, light to dark. Its own controls use
/// shade 1 on dark surfaces and shade 4 on light ones.
fn system_accent(dark: bool) -> Option<u32> {
    let mut shades = [0u8; 32];
    let mut size = shades.len() as u32;
    let data = Some(shades.as_mut_ptr() as *mut _);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, ACCENT, w!("AccentPalette"), RRF_RT_REG_BINARY, None, data, Some(&mut size)) }
        .ok()
        .ok()?;
    let s = &shades[if dark { 4 } else { 16 }..];
    Some((s[0] as u32) << 16 | (s[1] as u32) << 8 | s[2] as u32)
}

fn read_dword(key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let (mut data, mut size) = (0u32, 4u32);
    let out = Some(&mut data as *mut u32 as *mut _);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, value, RRF_RT_REG_DWORD, None, out, Some(&mut size)) }.ok().ok()?;
    Some(data)
}
