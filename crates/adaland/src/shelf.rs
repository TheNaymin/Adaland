//! Drop shelf: takes what the user drops on the island, and lets cards be dragged
//! out again. Files are never moved or deleted: only copy and link are offered.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use adaland_core::clip::{MAX_BYTES, describe_files};
use adaland_core::store::{Kind, Origin, Record};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::core::{HSTRING, PCWSTR, Ref, Result, implement, w};

use crate::clipboard::{self, Give, record, store_png, store_text};
use crate::images;
use crate::messages::{Msg, post, push};
use crate::store::{Files, Part};
use crate::window;

const URL: PCWSTR = w!("UniformResourceLocatorW");
const FILE_LIST: PCWSTR = w!("FileGroupDescriptorW");
const FILE_CONTENT: PCWSTR = w!("FileContents");
const PNG: PCWSTR = w!("PNG");

/// A card of our own is on its way out. It must not come back in.
static OWN_DRAG: AtomicBool = AtomicBool::new(false);

/// Content of a drop, taken out before the other app ends the drag.
pub enum Dropped {
    Files(Vec<String>),
    /// Came by itself from the internet, so nothing here opens it, not even for a preview.
    Download(String),
    Text(String),
    /// The file of a picture, in any format that Windows can read.
    Picture(Vec<u8>),
}

fn named(name: PCWSTR) -> u16 {
    unsafe { RegisterClipboardFormatW(name) as u16 }
}

fn format(id: u16, index: i32, tymed: TYMED) -> FORMATETC {
    FORMATETC { cfFormat: id, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: index, tymed: tymed.0 as u32 }
}

fn has(data: &IDataObject, id: u16) -> bool {
    // `S_FALSE` is a "no" that looks like success.
    unsafe { data.QueryGetData(&format(id, -1, TYMED_HGLOBAL)) == S_OK }
}

fn can_take(data: &IDataObject) -> bool {
    let url = named(URL);
    [CF_HDROP.0, url, CF_UNICODETEXT.0, named(PNG), CF_DIB.0, named(FILE_LIST)].into_iter().any(|f| has(data, f))
}

fn bytes(data: &IDataObject, id: u16) -> Option<Vec<u8>> {
    unsafe {
        let mut medium = data.GetData(&format(id, -1, TYMED_HGLOBAL)).ok()?;
        let out = (medium.tymed == TYMED_HGLOBAL.0 as u32).then(|| global_bytes(medium.u.hGlobal)).flatten();
        ReleaseStgMedium(&mut medium);
        out
    }
}

unsafe fn global_bytes(memory: HGLOBAL) -> Option<Vec<u8>> {
    unsafe {
        let size = GlobalSize(memory);
        let data = GlobalLock(memory) as *const u8;
        let out = (!data.is_null() && size > 0).then(|| std::slice::from_raw_parts(data, size).to_vec());
        let _ = GlobalUnlock(memory);
        out
    }
}

fn text(data: &IDataObject, id: u16) -> Option<String> {
    let data = bytes(data, id)?;
    let wide = data.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).take_while(|&c| c != 0);
    let text: String = char::decode_utf16(wide).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect();
    (!text.trim().is_empty() && text.len() <= MAX_BYTES).then_some(text)
}

fn paths(data: &IDataObject) -> Option<Vec<String>> {
    unsafe {
        let mut medium = data.GetData(&format(CF_HDROP.0, -1, TYMED_HGLOBAL)).ok()?;
        let drop = HDROP(medium.u.hGlobal.0);
        let count = DragQueryFileW(drop, u32::MAX, None);
        let path = |i| {
            let mut buf = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
            let len = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
            String::from_utf16(&buf[..len]).ok().filter(|p| !p.is_empty())
        };
        let all: Vec<String> = (0..count).filter_map(path).collect();
        ReleaseStgMedium(&mut medium);
        (!all.is_empty()).then_some(all)
    }
}

/// A file that exists only in the other app, for example a picture of a web page.
fn virtual_file(data: &IDataObject) -> Option<Vec<u8>> {
    if !has(data, named(FILE_LIST)) {
        return None;
    }
    let both = TYMED(TYMED_HGLOBAL.0 | TYMED_ISTREAM.0);
    unsafe {
        let mut medium = data.GetData(&format(named(FILE_CONTENT), 0, both)).ok()?;
        let out = if medium.tymed == TYMED_ISTREAM.0 as u32 {
            (*medium.u.pstm).as_ref().and_then(read_stream)
        } else {
            global_bytes(medium.u.hGlobal)
        };
        ReleaseStgMedium(&mut medium);
        out.filter(|d| d.len() <= MAX_BYTES)
    }
}

fn read_stream(stream: &IStream) -> Option<Vec<u8>> {
    unsafe {
        let copy = CreateStreamOnHGlobal(HGLOBAL::default(), true).ok()?;
        let mut len = 0;
        let _ = stream.Seek(0, STREAM_SEEK_SET, None);
        stream.CopyTo(&copy, MAX_BYTES as u64 + 1, None, Some(&mut len)).ok()?;
        let memory = GetHGlobalFromStream(&copy).ok()?;
        global_bytes(memory).map(|mut d| {
            d.truncate(len as usize);
            d
        })
    }
}

/// The header that turns the memory form of a bitmap into a file.
fn bmp_file(dib: Vec<u8>) -> Option<Vec<u8>> {
    let number = |at: usize| Some(u32::from_le_bytes(dib.get(at..at + 4)?.try_into().ok()?));
    let (head, depth, compression, colors) = (number(0)?, number(12)? >> 16, number(16)?, number(32)?);
    let palette = if colors == 0 && depth <= 8 { 1 << depth } else { colors };
    let masks = if head == 40 && compression == 3 { 12 } else { 0 };
    let start = 14 + head.checked_add(masks)?.checked_add(palette.checked_mul(4)?)?;
    let mut file = b"BM".to_vec();
    file.extend((14 + dib.len() as u32).to_le_bytes());
    file.extend([0; 4]);
    file.extend(start.to_le_bytes());
    file.extend(dib);
    Some(file)
}

/// Files first, then what is the most exact: the picture itself, a link, text.
fn extract(data: &IDataObject) -> Option<Dropped> {
    if has(data, CF_HDROP.0)
        && let Some(all) = paths(data)
    {
        return Some(Dropped::Files(all));
    }
    if let Some(file) = virtual_file(data).filter(|f| images::is_picture(f)) {
        return Some(Dropped::Picture(file));
    }
    if let Some(text) = text(data, named(URL)).or_else(|| text(data, CF_UNICODETEXT.0)) {
        return Some(Dropped::Text(text));
    }
    bytes(data, named(PNG)).or_else(|| bmp_file(bytes(data, CF_DIB.0)?)).map(Dropped::Picture)
}

#[implement(IDropTarget)]
struct OnDrop {
    window: isize,
    accepts: AtomicBool,
}

impl OnDrop_Impl {
    /// Copy, or a link when the other app allows nothing else. Never move.
    fn answer(&self, effect: *mut DROPEFFECT) {
        unsafe {
            *effect = match *effect {
                _ if !self.accepts.load(Ordering::Relaxed) => DROPEFFECT_NONE,
                allowed if allowed.contains(DROPEFFECT_COPY) => DROPEFFECT_COPY,
                allowed => allowed & DROPEFFECT_LINK,
            };
        }
    }
}

impl IDropTarget_Impl for OnDrop_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let accepts = !OWN_DRAG.load(Ordering::Relaxed) && data.as_ref().is_some_and(can_take);
        self.accepts.store(accepts, Ordering::Relaxed);
        if accepts {
            window::pointer_on(self.window);
            push(Msg::DropHover(true));
        }
        self.answer(effect);
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.answer(effect);
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if self.accepts.swap(false, Ordering::Relaxed) {
            push(Msg::DropHover(false));
        }
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.answer(effect);
        if self.accepts.swap(false, Ordering::Relaxed) {
            push(match data.as_ref().and_then(extract) {
                Some(dropped) => Msg::Dropped(dropped),
                None => Msg::DropHover(false),
            });
        }
        Ok(())
    }
}

/// Lives while the shelf is on.
pub struct Target(HWND);

impl Target {
    pub fn new(hwnd: HWND) -> Result<Self> {
        unsafe {
            OleInitialize(None)?;
            let target: IDropTarget = OnDrop { window: hwnd.0 as isize, accepts: AtomicBool::new(false) }.into();
            RegisterDragDrop(hwnd, &target).inspect_err(|_| OleUninitialize())?;
        }
        Ok(Self(hwnd))
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        unsafe {
            let _ = RevokeDragDrop(self.0);
            OleUninitialize();
        }
    }
}

/// Writes the content on its own thread and answers with `Msg::Stored`.
pub fn store(files: Arc<Files>, id: u32, dropped: Dropped) {
    std::thread::spawn(move || {
        if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
            return;
        }
        let record = match dropped {
            Dropped::Files(paths) => store_paths(&files, id, &paths, true),
            Dropped::Download(path) => store_paths(&files, id, &[path], false),
            Dropped::Text(text) => store_text(&files, id, &text),
            Dropped::Picture(file) => images::to_png(file).ok().and_then(|png| store_png(&files, id, &png)),
        };
        match record {
            Some(record) => post(Msg::Stored(files, record)),
            None => post(Msg::NotStored),
        }
        unsafe { CoUninitialize() };
    });
}

/// Only the paths: the files stay where they are.
fn store_paths(files: &Files, id: u32, paths: &[String], preview: bool) -> Option<Record> {
    let is_folder = std::path::Path::new(paths.first()?).is_dir();
    let summary = describe_files(paths, is_folder)?;
    if let [path] = paths
        && preview
        && !is_folder
        && let Ok(preview) = images::preview_of_file(path)
    {
        files.write_picture(id, &preview).ok()?;
    }
    let content = paths.join("\n");
    files.write(id, Part::Content, content.as_bytes()).ok()?;
    Some(record(id, summary, content.as_bytes()))
}

/// Finds files that are gone. On its own thread: a network drive can be slow.
pub fn check_paths(records: Vec<(Arc<Files>, u32)>) {
    std::thread::spawn(move || {
        let gone = |(files, id): &(Arc<Files>, u32)| {
            let Ok(data) = files.read(*id, Part::Content) else { return false };
            let text = String::from_utf8_lossy(&data);
            !text.lines().any(|path| std::path::Path::new(path).exists())
        };
        let missing: Vec<(Origin, u32)> = records.iter().filter(|r| gone(r)).map(|(f, id)| (f.origin(), *id)).collect();
        if !missing.is_empty() {
            post(Msg::Missing(missing));
        }
    });
}

/// Drags a record to another app. Returns when the user lets the button go.
pub fn drag_out(hwnd: HWND, files: &Files, record: &Record) -> Result<()> {
    let data = data_object(&Give::load(files, record)?, record.kind)?;
    OWN_DRAG.store(true, Ordering::Relaxed);
    // Windows brings its own drag picture and reads Esc.
    let result = unsafe { SHDoDragDrop(Some(hwnd), &data, None, DROPEFFECT_COPY | DROPEFFECT_LINK) };
    OWN_DRAG.store(false, Ordering::Relaxed);
    result.map(|_| ())
}

struct IdList(*mut ITEMIDLIST);

impl Drop for IdList {
    fn drop(&mut self) {
        unsafe { ILFree(Some(self.0)) };
    }
}

fn data_object(give: &Give, kind: Kind) -> Result<IDataObject> {
    unsafe {
        if let Give::Paths(paths) = give {
            // The data object of the shell, as in Explorer. Files that are gone are left out.
            let mut ids = Vec::new();
            for path in paths {
                let mut id = std::ptr::null_mut();
                if SHParseDisplayName(&HSTRING::from(path), None, &mut id, 0, None).is_ok() {
                    ids.push(IdList(id));
                }
            }
            let list: Vec<*const ITEMIDLIST> = ids.iter().map(|id| id.0 as *const _).collect();
            if list.is_empty() {
                return Err(ERROR_FILE_NOT_FOUND.into());
            }
            return SHCreateShellItemArrayFromIDLists(&list)?.BindToHandler(None, &BHID_DataObject);
        }
        // An empty object of the shell keeps every format that it gets.
        let data: IDataObject = SHCreateDataObject(None, None, None)?;
        let set = |id: u16, bytes: &[u8]| -> Result<()> {
            let memory = clipboard::global(bytes)?;
            let medium = STGMEDIUM {
                tymed: TYMED_HGLOBAL.0 as u32,
                u: STGMEDIUM_0 { hGlobal: memory },
                pUnkForRelease: Default::default(),
            };
            data.SetData(&format(id, -1, TYMED_HGLOBAL), &medium, true).inspect_err(|_| {
                let _ = GlobalFree(Some(memory));
            })
        };
        match give {
            Give::Text(text) => {
                let wide = clipboard::wide_bytes(text);
                if kind == Kind::Link {
                    set(named(URL), &clipboard::wide_bytes(text.trim()))?;
                }
                set(CF_UNICODETEXT.0, &wide)?;
            }
            Give::Png(png) => {
                set(named(PNG), png)?;
                set(CF_DIB.0, &images::dib_of_png(png)?)?;
            }
            Give::Paths(_) => {}
        }
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(give: Give, kind: Kind) -> Dropped {
        unsafe {
            let _ = OleInitialize(None);
        }
        let data = data_object(&give, kind).unwrap();
        assert!(can_take(&data));
        extract(&data).unwrap()
    }

    #[test]
    fn text_and_links() {
        let Dropped::Text(t) = round_trip(Give::Text("şğ\r\niki".into()), Kind::Text) else { panic!() };
        assert_eq!(t, "şğ\r\niki");
        let Dropped::Text(t) = round_trip(Give::Text(" https://example.com/a ".into()), Kind::Link) else { panic!() };
        assert_eq!(t, "https://example.com/a");
    }

    #[test]
    fn files() {
        let dir = std::env::temp_dir().join(format!("adaland-shelf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
        std::fs::write(path("ığ 1.txt"), "x").unwrap();
        std::fs::write(path("b.txt"), "x").unwrap();
        let all = vec![path("ığ 1.txt"), path("gone.txt"), path("b.txt")];
        let Dropped::Files(mut back) = round_trip(Give::Paths(all.clone()), Kind::Files) else { panic!() };
        // Windows can give the long form of a short path.
        back.iter_mut().for_each(|p| *p = p.rsplit('\\').next().unwrap().to_string());
        assert_eq!(back, ["ığ 1.txt", "b.txt"]);
        assert!(data_object(&Give::Paths(vec![path("gone.txt")]), Kind::Files).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pictures() {
        unsafe {
            let _ = OleInitialize(None);
            let pixels = [0u8, 0, 255, 0, 0, 255, 0, 0];
            let bitmap = windows::Win32::Graphics::Gdi::CreateBitmap(2, 1, 1, 32, Some(pixels.as_ptr() as *const _));
            let png = images::png_of_bitmap(bitmap).unwrap();
            let Dropped::Picture(back) = round_trip(Give::Png(png.clone()), Kind::Picture) else { panic!() };
            assert_eq!(back, png);
            // The form that old programs give.
            let bmp = bmp_file(images::dib_of_png(&png).unwrap()).unwrap();
            assert!(images::is_picture(&bmp) && !images::is_picture(b"<html>"));
            let preview = images::preview(&images::to_png(bmp).unwrap()).unwrap();
            assert_eq!(&preview.data[..4], [0, 0, 255, 255]);
        }
    }

    /// Plays the calls that Windows makes during a drag.
    #[test]
    fn the_target_never_moves_and_ignores_our_own_drag() {
        unsafe {
            let _ = OleInitialize(None);
        }
        let data = data_object(&Give::Text("x".into()), Kind::Text).unwrap();
        let target: IDropTarget = OnDrop { window: 0, accepts: AtomicBool::new(false) }.into();
        let (keys, at) = (MODIFIERKEYS_FLAGS(0), POINTL::default());
        let all = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
        let enter = |allowed: DROPEFFECT| {
            let mut effect = allowed;
            unsafe { target.DragEnter(&data, keys, at, &mut effect).unwrap() };
            effect
        };
        assert_eq!(enter(all), DROPEFFECT_COPY);
        assert!(matches!(crate::messages::pop(), Some(Msg::DropHover(true))));
        unsafe { target.DragLeave().unwrap() };
        assert!(matches!(crate::messages::pop(), Some(Msg::DropHover(false))));
        assert_eq!(enter(DROPEFFECT_LINK | DROPEFFECT_MOVE), DROPEFFECT_LINK);
        assert_eq!(enter(DROPEFFECT_MOVE), DROPEFFECT_NONE);
        let mut effect = all;
        unsafe { target.Drop(&data, keys, at, &mut effect).unwrap() };
        assert_eq!(effect, DROPEFFECT_COPY);
        let messages: Vec<Msg> = std::iter::from_fn(crate::messages::pop).collect();
        assert!(matches!(messages.last(), Some(Msg::Dropped(Dropped::Text(t))) if t == "x"));

        OWN_DRAG.store(true, Ordering::Relaxed);
        assert_eq!(enter(all), DROPEFFECT_NONE);
        unsafe { target.DragLeave().unwrap() };
        OWN_DRAG.store(false, Ordering::Relaxed);
        assert!(crate::messages::pop().is_none());
    }

    #[test]
    fn broken_bitmap_headers() {
        assert!(bmp_file(vec![]).is_none());
        assert!(bmp_file(vec![255; 40]).is_none());
    }
}
