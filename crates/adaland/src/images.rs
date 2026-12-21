//! Pictures of cards: PNG files, small previews, and GDI bitmaps for other apps.
//! Needs COM on the calling thread.

use adaland_core::clip::MAX_BYTES;
use adaland_core::layout::{Rect, card};
use windows::Win32::Foundation::{ERROR_INVALID_DATA, HGLOBAL};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows::Win32::System::Com::*;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{Error, HSTRING, Result};

use crate::model::Pixels;

fn wic() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

fn first_frame(wic: &IWICImagingFactory, file: &[u8]) -> Result<IWICBitmapFrameDecode> {
    unsafe {
        let stream = SHCreateMemStream(Some(file)).ok_or_else(Error::from_thread)?;
        wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)
    }
}

/// The bitmap stays with its owner.
pub fn png_of_bitmap(bitmap: HBITMAP) -> Result<Vec<u8>> {
    unsafe {
        let wic = wic()?;
        // Most programs leave the fourth byte empty; as alpha it would hide the picture.
        encode(&wic, &wic.CreateBitmapFromHBITMAP(bitmap, HPALETTE::default(), WICBitmapIgnoreAlpha)?.into())
    }
}

/// An error when the result is too big to store.
fn encode(wic: &IWICImagingFactory, source: &IWICBitmapSource) -> Result<Vec<u8>> {
    unsafe {
        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(Error::from_thread)?;
        frame.Initialize(None)?;
        frame.WriteSource(source, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut stat = STATSTG::default();
        stream.Stat(&mut stat, STATFLAG_NONAME)?;
        if stat.cbSize > MAX_BYTES as u64 {
            return Err(ERROR_INVALID_DATA.into());
        }
        let memory = GetHGlobalFromStream(&stream)?;
        let data = std::slice::from_raw_parts(GlobalLock(memory) as *const u8, stat.cbSize as usize).to_vec();
        let _ = GlobalUnlock(memory);
        Ok(data)
    }
}

pub fn is_picture(file: &[u8]) -> bool {
    wic().and_then(|wic| first_frame(&wic, file)).is_ok()
}

/// A PNG stays as it is. Everything else is converted.
pub fn to_png(file: Vec<u8>) -> Result<Vec<u8>> {
    if file.starts_with(b"\x89PNG") {
        return Ok(file);
    }
    let wic = wic()?;
    encode(&wic, &first_frame(&wic, &file)?.into())
}

/// Twice the size of a card, cut to its shape.
pub fn preview(file: &[u8]) -> Result<Pixels> {
    let wic = wic()?;
    preview_of(&wic, &first_frame(&wic, file)?)
}

/// The same for a picture file that stays where it is.
pub fn preview_of_file(path: &str) -> Result<Pixels> {
    unsafe {
        let wic = wic()?;
        let access = windows::Win32::Foundation::GENERIC_READ;
        let decoder = wic.CreateDecoderFromFilename(&HSTRING::from(path), None, access, WICDecodeMetadataCacheOnDemand)?;
        preview_of(&wic, &decoder.GetFrame(0)?)
    }
}

fn preview_of(wic: &IWICImagingFactory, frame: &IWICBitmapFrameDecode) -> Result<Pixels> {
    let Rect { w, h, .. } = card(0);
    let (to_w, to_h) = (w as u32 * 2, h as u32 * 2);
    unsafe {
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let scale = (to_w as f64 / w.max(1) as f64).max(to_h as f64 / h.max(1) as f64);
        // A very long picture would need a huge scaled copy; it is cut first.
        let crop_w = ((to_w as f64 / scale).round() as u32).clamp(1, w);
        let crop_h = ((to_h as f64 / scale).round() as u32).clamp(1, h);
        let middle = WICRect {
            X: (w - crop_w) as i32 / 2,
            Y: (h - crop_h) as i32 / 2,
            Width: crop_w as i32,
            Height: crop_h as i32,
        };
        let cut = wic.CreateBitmapClipper()?;
        cut.Initialize(frame, &middle)?;
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&cut, to_w, to_h, WICBitmapInterpolationModeFant)?;
        read(wic, &scaler, to_w, to_h)
    }
}

fn read(wic: &IWICImagingFactory, source: &IWICBitmapSource, w: u32, h: u32) -> Result<Pixels> {
    unsafe {
        let pixels = wic.CreateFormatConverter()?;
        let (dither, palette) = (WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom);
        pixels.Initialize(source, &GUID_WICPixelFormat32bppPBGRA, dither, None, 0.0, palette)?;
        let mut data = vec![0; w as usize * h as usize * 4];
        pixels.CopyPixels(std::ptr::null(), w * 4, &mut data)?;
        Ok(Pixels { w, h, data })
    }
}

/// For apps that do not read PNG. They know no transparency, so it becomes white.
fn on_white(file: &[u8]) -> Result<(BITMAPINFOHEADER, Vec<u8>)> {
    let wic = wic()?;
    let frame = first_frame(&wic, file)?;
    let (mut w, mut h) = (0, 0);
    unsafe { frame.GetSize(&mut w, &mut h)? };
    let mut p = read(&wic, &frame, w, h)?;
    for pixel in p.data.as_chunks_mut::<4>().0 {
        let white = 255 - pixel[3];
        *pixel = [pixel[0] + white, pixel[1] + white, pixel[2] + white, 255];
    }
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w as i32,
        biHeight: -(h as i32),
        biPlanes: 1,
        biBitCount: 32,
        ..Default::default()
    };
    Ok((header, p.data))
}

/// The caller owns the bitmap.
pub fn bitmap_of_png(file: &[u8]) -> Result<HBITMAP> {
    let (header, pixels) = on_white(file)?;
    let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
    unsafe {
        let dc = GetDC(None);
        let data = Some(pixels.as_ptr() as *const _);
        let bitmap = CreateDIBitmap(dc, Some(&header), CBM_INIT as u32, data, Some(&info), DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if bitmap.is_invalid() { Err(Error::from_thread()) } else { Ok(bitmap) }
    }
}

/// `CF_DIB`: header and pixels, bottom line first, because some apps read no other order.
pub fn dib_of_png(file: &[u8]) -> Result<Vec<u8>> {
    let (mut header, pixels) = on_white(file)?;
    header.biHeight = -header.biHeight;
    let head = size_of::<BITMAPINFOHEADER>();
    let mut out = Vec::with_capacity(head + pixels.len());
    out.extend_from_slice(unsafe { std::slice::from_raw_parts(&header as *const _ as *const u8, head) });
    pixels.chunks_exact(header.biWidth as usize * 4).rev().for_each(|line| out.extend_from_slice(line));
    Ok(out)
}
