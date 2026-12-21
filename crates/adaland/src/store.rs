//! Encrypted files of the shelf and of the clipboard history. Each has its own
//! folder and key: `key.bin`, `index.bin`, and per record `<id>.bin` (content) and
//! `<id>.pic` (small picture).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use adaland_core::config::Storage;
use adaland_core::store::{List, Origin, Record};
use windows::Win32::Foundation::ERROR_INVALID_DATA;
use windows::core::{Error, Result};

use crate::crypto::{self, Key};
use crate::model::Pixels;
use crate::settings;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    Content,
    Picture,
}

impl Part {
    fn extension(self) -> &'static str {
        match self {
            Self::Content => "bin",
            Self::Picture => "pic",
        }
    }
}

/// Reads and writes single files. Worker threads share it with the app.
pub struct Files {
    dir: PathBuf,
    key: Key,
    origin: Origin,
}

impl Files {
    pub fn origin(&self) -> Origin {
        self.origin
    }

    fn path(&self, id: u32, part: Part) -> PathBuf {
        self.dir.join(format!("{id}.{}", part.extension()))
    }

    fn name(&self, id: u32, part: &str) -> Vec<u8> {
        format!("{:?}/{id}.{part}", self.origin).into_bytes()
    }

    pub fn write(&self, id: u32, part: Part, data: &[u8]) -> Result<()> {
        let file = self.key.seal(data, &self.name(id, part.extension()))?;
        Ok(settings::replace_file(&self.path(id, part), &file)?)
    }

    pub fn read(&self, id: u32, part: Part) -> Result<Vec<u8>> {
        self.key.open(&std::fs::read(self.path(id, part))?, &self.name(id, part.extension()))
    }

    pub fn write_picture(&self, id: u32, p: &Pixels) -> Result<()> {
        let data = [&p.w.to_le_bytes()[..], &p.h.to_le_bytes(), &p.data].concat();
        self.write(id, Part::Picture, &data)
    }

    pub fn read_picture(&self, id: u32) -> Result<Pixels> {
        let data = self.read(id, Part::Picture)?;
        let number = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
        match (number(0), number(4)) {
            (Some(w), Some(h)) if data.len() as u64 == 8 + w as u64 * h as u64 * 4 => {
                Ok(Pixels { w, h, data: data[8..].to_vec() })
            }
            _ => Err(ERROR_INVALID_DATA.into()),
        }
    }

    pub fn has_picture(&self, id: u32) -> bool {
        self.path(id, Part::Picture).exists()
    }

    fn remove(&self, ids: &[u32]) {
        for &id in ids {
            for part in [Part::Content, Part::Picture] {
                let _ = std::fs::remove_file(self.path(id, part));
            }
        }
    }
}

/// `%USERPROFILE%\.config\adaland\store`
pub fn root() -> PathBuf {
    settings::path().with_file_name("store")
}

fn folder(root: &Path, origin: Origin) -> PathBuf {
    root.join(match origin {
        Origin::Shelf => "shelf",
        Origin::Clipboard => "clipboard",
    })
}

/// The list in memory and its files.
pub struct Vault {
    pub list: List,
    files: Arc<Files>,
    secret: crypto::Secret,
    storage: Storage,
}

impl Vault {
    /// `true`: an old store was damaged. It is now in a folder with the end `.bad`.
    pub fn open(root: &Path, origin: Origin, storage: Storage) -> Result<(Self, bool)> {
        let dir = folder(root, origin);
        if storage == Storage::Encrypted && dir.join("key.bin").exists() {
            // A file that cannot be read now, for example during a virus scan, is not
            // damaged. The key is written first, so a new store can have no index yet.
            let key = std::fs::read(dir.join("key.bin"))?;
            let index = match std::fs::read(dir.join("index.bin")) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                read => Some(read?),
            };
            if let Ok(vault) = Self::open_old(&dir, origin, &key, index.as_deref()) {
                return Ok((vault, false));
            }
            let bad = dir.with_extension("bad");
            let _ = std::fs::remove_dir_all(&bad);
            std::fs::rename(&dir, bad)?;
            return Ok((Self::create(&dir, origin, storage)?, true));
        }
        Ok((Self::create(&dir, origin, storage)?, false))
    }

    /// Files without a key cannot be read, so they go.
    fn create(dir: &Path, origin: Origin, storage: Storage) -> Result<Self> {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir)?;
        let secret = crypto::random()?;
        let files = Arc::new(Files { dir: dir.into(), key: Key::new(&secret)?, origin });
        let vault = Self { list: List::default(), files, secret, storage };
        vault.save_all()?;
        Ok(vault)
    }

    fn open_old(dir: &Path, origin: Origin, key: &[u8], index: Option<&[u8]>) -> Result<Self> {
        let secret = crypto::unprotect(key)?;
        let files = Arc::new(Files { dir: dir.into(), key: Key::new(&secret)?, origin });
        let mut list = List::default();
        if let Some(index) = index {
            let data = files.key.open(index, &files.name(0, "index"))?;
            list = List::decode(&data).ok_or_else(|| Error::from(ERROR_INVALID_DATA))?;
        }
        let is_lost = |id: &u32| !files.path(*id, Part::Content).exists();
        let lost: Vec<u32> = list.records().iter().map(|r| r.id).filter(is_lost).collect();
        for &id in &lost {
            list.remove(id);
        }
        files.remove(&lost);
        // Content is written before its record: after a stop in between it has no owner.
        for entry in std::fs::read_dir(dir)?.flatten() {
            let path = entry.path();
            let id = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse().ok());
            let owned = id.is_some_and(|id| list.get(id).is_some()) && path.extension().is_some_and(|e| e != "tmp");
            let own_file = ["key.bin", "index.bin"].iter().any(|n| entry.file_name() == *n);
            if !owned && !own_file {
                let _ = std::fs::remove_file(path);
            }
        }
        Ok(Self { list, files, secret, storage: Storage::Encrypted })
    }

    pub fn files(&self) -> Arc<Files> {
        self.files.clone()
    }

    /// A worker can finish after its store was deleted or closed.
    pub fn owns(&self, files: &Arc<Files>) -> bool {
        Arc::ptr_eq(&self.files, files)
    }

    fn save_all(&self) -> Result<()> {
        if self.storage == Storage::Encrypted {
            settings::replace_file(&self.files.dir.join("key.bin"), &crypto::protect(&self.secret)?)?;
        }
        self.save_index()
    }

    fn save_index(&self) -> Result<()> {
        if self.storage == Storage::Memory {
            return Ok(());
        }
        let data = self.files.key.seal(&self.list.encode(), &self.files.name(0, "index"))?;
        Ok(settings::replace_file(&self.files.dir.join("index.bin"), &data)?)
    }

    /// First the index, then the files: a stop in between leaves no broken card.
    fn changed(&self, gone: &[u32]) {
        if self.save_index().is_ok() {
            self.files.remove(gone);
        }
    }

    /// The content must be on the disk already.
    pub fn add(&mut self, record: Record, max: usize) {
        let gone = self.list.add(record, max);
        self.changed(&gone);
    }

    pub fn remove(&mut self, id: u32) {
        if self.list.remove(id) {
            self.changed(&[id]);
        }
    }

    pub fn toggle_pin(&mut self, id: u32) {
        self.list.toggle_pin(id);
        self.changed(&[]);
    }

    /// Applies age and number. `true`: some records are gone.
    pub fn tidy(&mut self, now: u64, keep: Option<u64>, max: usize) -> bool {
        let mut gone = self.list.expire(now, keep);
        gone.extend(self.list.limit(max));
        if !gone.is_empty() {
            self.changed(&gone);
        }
        !gone.is_empty()
    }

    /// To `Memory`: without its key file nobody can read the store after the end of
    /// this process. Back: the key and the list go to the disk again.
    pub fn set_storage(&mut self, storage: Storage) {
        if std::mem::replace(&mut self.storage, storage) == storage {
            return;
        }
        if storage == Storage::Memory {
            for name in ["key.bin", "index.bin"] {
                let _ = std::fs::remove_file(self.files.dir.join(name));
            }
        } else {
            let _ = self.save_all();
        }
    }
}

/// Deletes the records, the key, and an old damaged store.
pub fn erase(root: &Path, origin: Origin) {
    let dir = folder(root, origin);
    let _ = std::fs::remove_dir_all(dir.with_extension("bad"));
    let _ = std::fs::remove_dir_all(dir);
}

pub fn erase_all() {
    for origin in [Origin::Shelf, Origin::Clipboard] {
        erase(&root(), origin);
    }
}

/// A store whose feature is off still loses its old records.
pub fn tidy_closed(root: &Path, origin: Origin, storage: Storage, now: u64, keep: Option<u64>) {
    if !folder(root, origin).exists() {
        return;
    }
    if storage == Storage::Memory {
        erase(root, origin);
    } else if let Ok((mut vault, _)) = Vault::open(root, origin, storage) {
        vault.tidy(now, keep, usize::MAX);
    }
}

#[cfg(test)]
mod tests {
    use adaland_core::store::{Kind, hash};

    use super::*;

    struct Root(PathBuf);

    impl Root {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("adaland-test-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }

        fn open(&self, storage: Storage) -> (Vault, bool) {
            Vault::open(&self.0, Origin::Shelf, storage).unwrap()
        }

        fn files(&self) -> Vec<String> {
            let dir = std::fs::read_dir(self.0.join("shelf")).unwrap();
            let mut names: Vec<String> = dir.map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            names.sort();
            names
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn put(vault: &mut Vault, text: &str, created: u64) -> u32 {
        let id = vault.list.reserve();
        vault.files().write(id, Part::Content, text.as_bytes()).unwrap();
        let (title, hash) = (text.to_string(), hash(text.as_bytes()));
        vault.add(Record { id, kind: Kind::Text, created, pinned: false, title, detail: String::new(), hash }, 9);
        id
    }

    #[test]
    fn it_survives_a_restart_and_shows_no_plain_text() {
        let root = Root::new("restart");
        let (mut v, _) = root.open(Storage::Encrypted);
        let id = put(&mut v, "gizli metin", 1);
        let picture = Pixels { w: 2, h: 1, data: vec![1, 2, 3, 4, 5, 6, 7, 8] };
        v.files().write_picture(id, &picture).unwrap();
        drop(v);
        for name in root.files() {
            let data = std::fs::read(root.0.join("shelf").join(&name)).unwrap();
            assert!(!data.windows(5).any(|w| w == b"gizli"), "{name}");
        }
        let (v, damaged) = root.open(Storage::Encrypted);
        assert!(!damaged);
        assert_eq!(v.list.records()[0].title, "gizli metin");
        assert_eq!(v.files().read(id, Part::Content).unwrap(), b"gizli metin");
        assert_eq!(v.files().read_picture(id).unwrap().data, picture.data);
    }

    #[test]
    fn files_without_owner_and_records_without_file_go() {
        let root = Root::new("orphans");
        let (mut v, _) = root.open(Storage::Encrypted);
        let (a, b) = (put(&mut v, "a", 1), put(&mut v, "b", 2));
        let lost = v.list.reserve();
        v.files().write(lost, Part::Content, b"no record").unwrap();
        std::fs::write(root.0.join("shelf").join(format!("{b}.tmp")), b"half").unwrap();
        std::fs::remove_file(root.0.join("shelf").join(format!("{a}.bin"))).unwrap();
        let (v, damaged) = root.open(Storage::Encrypted);
        assert!(!damaged);
        assert_eq!(v.list.records().iter().map(|r| r.id).collect::<Vec<_>>(), [b]);
        assert_eq!(root.files(), [format!("{b}.bin"), "index.bin".into(), "key.bin".into()]);
    }

    #[test]
    fn removed_records_leave_no_files() {
        let root = Root::new("remove");
        let (mut v, _) = root.open(Storage::Encrypted);
        let (a, b) = (put(&mut v, "a", 1), put(&mut v, "b", 2));
        v.remove(a);
        assert_eq!(root.files().len(), 3);
        assert!(v.tidy(100, Some(10), 9));
        assert!(!v.tidy(100, Some(10), 9));
        assert_eq!(root.files(), ["index.bin", "key.bin"]);
        assert!(v.files().read(b, Part::Content).is_err());
    }

    #[test]
    fn a_damaged_index_or_key_moves_away() {
        for name in ["index.bin", "key.bin"] {
            let root = Root::new(&format!("damage-{name}"));
            let (mut v, _) = root.open(Storage::Encrypted);
            put(&mut v, "a", 1);
            std::fs::write(root.0.join("shelf").join(name), b"nonsense").unwrap();
            let (v, damaged) = root.open(Storage::Encrypted);
            assert!(damaged && v.list.records().is_empty(), "{name}");
            assert!(root.0.join("shelf.bad").join(name).exists());
            assert!(!root.open(Storage::Encrypted).1, "it is reported once");
        }
    }

    #[test]
    fn memory_storage_is_gone_after_the_process() {
        let root = Root::new("memory");
        let (mut v, _) = root.open(Storage::Memory);
        let id = put(&mut v, "a", 1);
        assert_eq!(root.files(), [format!("{id}.bin")]);
        v.set_storage(Storage::Encrypted);
        let (mut v, _) = root.open(Storage::Encrypted);
        assert_eq!(v.files().read(id, Part::Content).unwrap(), b"a");
        v.set_storage(Storage::Memory);
        assert_eq!(v.files().read(id, Part::Content).unwrap(), b"a", "this process still has the key");
        assert_eq!(root.files(), [format!("{id}.bin")]);
        let (v, damaged) = root.open(Storage::Encrypted);
        assert!(!damaged && v.list.records().is_empty());
        assert_eq!(root.files(), ["index.bin", "key.bin"]);
    }

    #[test]
    fn erase_removes_everything() {
        let root = Root::new("erase");
        put(&mut root.open(Storage::Encrypted).0, "a", 1);
        std::fs::create_dir_all(root.0.join("shelf.bad")).unwrap();
        erase(&root.0, Origin::Shelf);
        assert_eq!(std::fs::read_dir(&root.0).unwrap().count(), 0);
        tidy_closed(&root.0, Origin::Shelf, Storage::Encrypted, 1, None);
        assert_eq!(std::fs::read_dir(&root.0).unwrap().count(), 0, "a closed store is not created");
    }
}
