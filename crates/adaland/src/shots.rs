//! Debug builds only: `adaland --shots <folder>` draws every scene with sample
//! content into PNG files. No window, so a change of the look is easy to compare.

use std::path::Path;

use adaland_core::cards::{Age, Filter, Pager};
use adaland_core::config::{Config, Theme};
use adaland_core::drives::UsbDisk;
use adaland_core::layout::{Hit, Scene, shape};
use adaland_core::media::Timeline;
use adaland_core::state::{Flash, Tab};
use adaland_core::store::Origin;
use adaland_core::timer::Pomodoro;
use windows::Win32::Foundation::{GENERIC_WRITE, HMODULE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::{HSTRING, Interface, Result};

use crate::clock;
use crate::model::{AppVolume, Card, CardKind, Model, Pixels, Track, Volume};
use crate::theme;
use crate::view::{Frame, View};

pub const SCALE: f32 = 1.5;

pub fn canvas(w: f32, h: f32) -> Result<(ID2D1DeviceContext, ID2D1Bitmap1)> {
    unsafe {
        let mut d3d: Option<ID3D11Device> = None;
        D3D11CreateDevice(
            None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None,
            D3D11_SDK_VERSION, Some(&mut d3d), None, None,
        )?;
        let dxgi: IDXGIDevice = d3d.unwrap().cast()?;
        let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let ctx = factory.CreateDevice(&dxgi)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        ctx.SetDpi(96.0 * SCALE, 96.0 * SCALE);
        let size = D2D_SIZE_U { width: (w * SCALE).ceil() as u32, height: (h * SCALE).ceil() as u32 };
        let target = ctx.CreateBitmap(size, None, 0, &props(D2D1_BITMAP_OPTIONS_TARGET))?;
        ctx.SetTarget(&target);
        Ok((ctx, target))
    }
}

fn props(options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0 * SCALE,
        dpiY: 96.0 * SCALE,
        bitmapOptions: options,
        ..Default::default()
    }
}

pub fn save(ctx: &ID2D1DeviceContext, target: &ID2D1Bitmap1, path: &Path) -> Result<()> {
    unsafe {
        let size = target.GetPixelSize();
        let copy = ctx.CreateBitmap(size, None, 0, &props(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW))?;
        copy.CopyFromBitmap(None, target, None)?;
        let map = copy.Map(D2D1_MAP_OPTIONS_READ)?;
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.unwrap();
        frame.Initialize(None)?;
        let pixels = std::slice::from_raw_parts(map.bits, (map.pitch * size.height) as usize);
        let source = wic.CreateBitmapFromMemory(size.width, size.height, &GUID_WICPixelFormat32bppPBGRA, map.pitch, pixels)?;
        frame.WriteSource(&source, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
        copy.Unmap()
    }
}

fn model() -> Model {
    let mut m = Model::new(5);
    clock::update(&mut m);
    (m.time, m.short_date, m.long_date) = ("14:30".into(), "14 Ara".into(), "14 Aralık Pazartesi".into());
    m.volume = Some(Volume { level: 0.42, muted: false });
    m.slots = [Some("Terminal".into()), Some("YouTube Music for Desktop".into()), None];
    m.track = Some(Track {
        source: "demo".into(),
        title: "A song with a long title that does not fit in the line at all".into(),
        artist: "Somebody".into(),
        playing: true,
        can_previous: true,
        can_next: false,
        can_seek: true,
        many_sessions: true,
        timeline: Some(Timeline { position_ms: 61_000, duration_ms: 200_000, updated_at_ms: 0, playing: false, rate: 1.0 }),
    });
    m
}

fn cards(shelf: bool) -> Vec<Card> {
    let card = |kind, title: &str, detail: &str, age, pinned, missing| {
        Card { origin: Origin::Shelf, id: 0, kind, title: title.into(), detail: detail.into(), age, pinned, missing }
    };
    let file = CardKind::File;
    if shelf {
        return vec![
            card(file("\u{E8B7}"), "Teklif", "", Age::Hours(3), false, false),
            card(file("\u{EA90}"), "Sözleşme-2026-son.pdf", "", Age::Hours(5), true, false),
            card(CardKind::Picture, "", "", Age::Days(1), true, false),
            card(file("\u{E8A5}"), "notlar.txt", "", Age::Days(1), false, false),
            card(file("\u{E8A5}"), "eski-rapor.docx", "", Age::Days(6), false, true),
        ];
    }
    vec![
        card(CardKind::Text, "Toplantı saat 14.30'a alındı, notları ekliyorum. Sunumu da gönder.", "", Age::Minutes(2), false, false),
        card(CardKind::Text, "cargo build --release", "", Age::Minutes(5), false, false),
        card(CardKind::Picture, "", "", Age::Minutes(9), false, false),
        card(CardKind::Link, "learn.microsoft.com", "/windows/win32/dataxchg/clipboard-formats", Age::Hours(2), true, false),
        card(CardKind::Text, "0123456789012345678901234567890123456789012345678901234567890123", "", Age::Days(1), true, false),
    ]
}

/// A gradient in the size of a card picture.
fn picture() -> Pixels {
    let (w, h) = (196u32, 136u32);
    let data = (0..w * h).flat_map(|i| [(i / w) as u8 + 60, (i % w) as u8 / 2 + 40, 200 - (i / w) as u8, 255]).collect();
    Pixels { w, h, data }
}

pub fn run(folder: &str) -> Result<()> {
    let folder = Path::new(folder);
    let _ = std::fs::create_dir_all(folder);
    let (w, h) = (adaland_core::layout::SURFACE_W, adaland_core::layout::SURFACE_H);
    crate::settings_ui::shots(folder)?;
    let (ctx, target) = canvas(w, h)?;
    let mut model = model();
    // The contrast theme "Night sky" of Windows 11.
    let contrast = theme::high_contrast(0x000000, 0xFFFFFF, 0xD6B4FD, 0x2B2B2B);
    for (theme, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light"), (Theme::Dark, "contrast")] {
        // The default file: the settings of the user must not change the pictures.
        let cfg = Config { theme, accent: Some([0x60, 0xCD, 0xFF]), ..Config::default() };
        let palette = if theme_name == "contrast" { contrast } else { theme::palette(&cfg) };
        let mut view = View::new(&ctx)?;
        view.set_card_image(2, Some(&picture()));
        let shot = |name: &str, scene: Scene, hover: Option<Hit>, model: &Model| -> Result<()> {
            let frame = Frame {
                cfg: &cfg,
                shape: shape(scene, &cfg, model.media_facts()),
                scenes: [(scene, 0.0), (scene, 1.0)],
                hover,
                pressed: None,
                under_pointer: name == "drive",
                hairline: 1.0 / SCALE,
                now: 0,
            };
            unsafe { ctx.BeginDraw() };
            view.draw(&frame, model, &palette)?;
            unsafe { ctx.EndDraw(None, None)? };
            save(&ctx, &target, &folder.join(format!("{name}-{theme_name}.png")))
        };
        shot("idle", Scene::Idle, None, &model)?;
        shot("media", Scene::Media, Some(Hit::PlayPause), &model)?;
        shot("launch", Scene::Launch, Some(Hit::Slot(1)), &model)?;
        shot("tools", Scene::Tools, Some(Hit::Tab(Tab::Media)), &model)?;
        for (name, muted) in [("mic-on", Some(false)), ("mic-off", Some(true)), ("mic-none", None)] {
            (model.mic_on, model.mic_muted) = (true, muted);
            shot(name, Scene::Flash(Flash::Mic), None, &model)?;
            shot(&format!("tools-{name}"), Scene::Tools, Some(Hit::Mic), &model)?;
        }
        (model.awake, model.pomodoro) = (true, Some(Pomodoro::new()));
        shot("tools-pomodoro", Scene::Tools, Some(Hit::Awake), &model)?;
        model.pomodoro.as_mut().unwrap().end_phase();
        model.countdown.toggle(0);
        shot("tools-break", Scene::Tools, Some(Hit::Pomodoro), &model)?;
        shot("timer-break", Scene::Flash(Flash::Timer), None, &model)?;
        model.countdown.reset();
        (model.awake, model.pomodoro, model.mic_on) = (false, None, false);
        let disk = |label: &str| UsbDisk { number: 1, letters: vec!['E', 'F'], label: label.into() };
        for (name, label, out) in [("drive", "KINGSTON", false), ("drive-new", "", false), ("drive-out", "KINGSTON 64 GB", true)] {
            model.drive = Some((disk(label), out));
            shot(name, Scene::Flash(Flash::Drive), None, &model)?;
        }
        for (name, text) in [("message", "Derleme bitti: 157 test geçti"), ("message-long", &"Uzun bir ileti ".repeat(6)[..80])] {
            model.message = Some(text.into());
            shot(name, Scene::Flash(Flash::Message), None, &model)?;
        }
        shot("volume", Scene::Flash(Flash::Volume), None, &model)?;
        shot("track", Scene::Flash(Flash::Media), None, &model)?;
        for (name, filter, on, page, count, hover) in [
            ("cards", Filter::All, true, cards(false), 33, Hit::Card(1)),
            ("cards-shelf", Filter::Shelf, true, cards(true), 7, Hit::PinCard(3)),
            ("cards-empty-shelf", Filter::Shelf, true, vec![], 0, Hit::Filter(Filter::Link)),
            ("cards-empty", Filter::Link, true, vec![], 0, Hit::Tab(Tab::Cards)),
            ("cards-off", Filter::All, false, vec![], 0, Hit::ClipboardOn),
        ] {
            model.cards.pager = Pager::new(filter);
            (model.cards.clipboard_on, model.cards.page, model.cards.count) = (on, page, count);
            shot(name, Scene::Cards, Some(hover), &model)?;
        }
        shot("mixer-empty", Scene::Mixer, None, &model)?;
        let app = |name: &str, level, muted| AppVolume { path: String::new(), name: name.into(), volume: Volume { level, muted } };
        model.apps = vec![
            app("YouTube Music for Desktop", 0.8, false),
            app("Discord", 1.0, false),
            app("Helium", 0.35, true),
            app("Windows sesleri", 0.0, false),
        ];
        shot("mixer", Scene::Mixer, Some(Hit::AppMute(1)), &model)?;
        model.apps.clear();
        shot("drop", Scene::Drop, None, &model)?;
        let track = model.track.clone();
        model.track.as_mut().unwrap().timeline = None;
        shot("media-short", Scene::Media, None, &model)?;
        model.track = track;
        shot("timer", Scene::Flash(Flash::Timer), None, &model)?;
    }
    Ok(())
}
