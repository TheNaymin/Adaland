//! Colours. Dark and light follow Windows; the accent is the one Windows uses.

use adaland_core::config::{Config, Theme};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW};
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
    if high_contrast_is_on() {
        // The user needs these colours, so they win over the theme and the accent.
        let [window, text, highlight, on_highlight] =
            [COLOR_WINDOW, COLOR_WINDOWTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT].map(system_color);
        return high_contrast(window, text, highlight, on_highlight);
    }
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

/// Only the four colours of the Windows contrast theme. Nothing is faint except the
/// ground of a control, and that one never carries the meaning alone.
pub fn high_contrast(window: u32, text: u32, highlight: u32, on_highlight: u32) -> Palette {
    Palette {
        surface: rgba(window, 1.0),
        border: rgba(text, 1.0),
        line: rgba(text, 1.0),
        text: rgba(text, 1.0),
        dim: rgba(text, 1.0),
        hover: rgba(highlight, 0.40),
        track: rgba(text, 0.45),
        accent: rgba(highlight, 1.0),
        on_accent: rgba(on_highlight, 1.0),
        danger: rgba(text, 1.0),
        card: rgba(text, 0.12),
    }
}

fn high_contrast_is_on() -> bool {
    let mut state = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let out = Some(&mut state as *mut HIGHCONTRASTW as *mut _);
    let read = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, state.cbSize, out, Default::default()) };
    read.is_ok() && state.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Windows has blue in the high byte.
fn system_color(index: SYS_COLOR_INDEX) -> u32 {
    let c = unsafe { GetSysColor(index) };
    (c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF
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
