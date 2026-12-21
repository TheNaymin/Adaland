//! List of stored records: order, limits, age, and the binary index file.
//! The content of a record is not here, only a short summary.

use crate::cards::Filter;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Link,
    Picture,
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Shelf,
    Clipboard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub id: u32,
    pub kind: Kind,
    /// Wall clock, ms since 1970: it must survive a restart.
    pub created: u64,
    pub pinned: bool,
    pub title: String,
    pub detail: String,
    /// Of the content, to find a second copy of it.
    pub hash: u64,
}

impl Record {
    fn passes(&self, origin: Origin, filter: Filter) -> bool {
        match filter {
            Filter::Shelf => origin == Origin::Shelf,
            Filter::All => true,
            Filter::Text => self.kind == Kind::Text,
            Filter::Link => self.kind == Kind::Link,
            Filter::Picture => self.kind == Kind::Picture,
            Filter::Pinned => self.pinned,
        }
    }
}

/// FNV-1a: stable between versions, and fast enough for 10 MB.
pub fn hash(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// Newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List {
    records: Vec<Record>,
    next_id: u32,
}

impl Default for List {
    fn default() -> Self {
        Self { records: Vec::new(), next_id: 1 }
    }
}

impl List {
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    pub fn get(&self, id: u32) -> Option<&Record> {
        self.records.iter().find(|r| r.id == id)
    }

    /// A new id for content that is written before its record exists.
    pub fn reserve(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = id.wrapping_add(1).max(1);
        id
    }

    /// Adds a record and returns the ids that had to go: an older copy of the same
    /// content, and the oldest records over the limit. A pinned copy stays pinned.
    pub fn add(&mut self, mut record: Record, max: usize) -> Vec<u32> {
        let mut gone = Vec::new();
        if let Some(i) = self.records.iter().position(|r| r.kind == record.kind && r.hash == record.hash) {
            let old = self.records.remove(i);
            record.pinned |= old.pinned;
            gone.push(old.id);
        }
        self.records.insert(0, record);
        gone.extend(self.limit(max));
        gone
    }

    /// Pinned records count, but they never go.
    pub fn limit(&mut self, max: usize) -> Vec<u32> {
        let mut extra = self.records.len().saturating_sub(max);
        let mut gone = Vec::new();
        // The newest record stays also when all others are pinned.
        for i in (1..self.records.len()).rev() {
            if extra == 0 {
                break;
            }
            if !self.records[i].pinned {
                gone.push(self.records.remove(i).id);
                extra -= 1;
            }
        }
        gone
    }

    pub fn remove(&mut self, id: u32) -> bool {
        let before = self.records.len();
        self.records.retain(|r| r.id != id);
        self.records.len() != before
    }

    pub fn toggle_pin(&mut self, id: u32) {
        if let Some(r) = self.records.iter_mut().find(|r| r.id == id) {
            r.pinned = !r.pinned;
        }
    }

    /// Removes what is too old. `keep` is `None` without an end.
    pub fn expire(&mut self, now: u64, keep: Option<u64>) -> Vec<u32> {
        let Some(keep) = keep else { return Vec::new() };
        let old = |r: &Record| !r.pinned && now >= r.created.saturating_add(keep);
        let gone = self.records.iter().filter(|r| old(r)).map(|r| r.id).collect();
        self.records.retain(|r| !old(r));
        gone
    }

    pub fn next_expiry(&self, keep: Option<u64>) -> Option<u64> {
        let keep = keep?;
        self.records.iter().filter(|r| !r.pinned).map(|r| r.created.saturating_add(keep)).min()
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![VERSION];
        out.extend(self.next_id.to_le_bytes());
        out.extend((self.records.len() as u32).to_le_bytes());
        for r in &self.records {
            out.extend(r.id.to_le_bytes());
            out.push(r.kind as u8 | (r.pinned as u8) << 7);
            out.extend(r.created.to_le_bytes());
            out.extend(r.hash.to_le_bytes());
            for text in [&r.title, &r.detail] {
                out.extend((text.len() as u32).to_le_bytes());
                out.extend(text.as_bytes());
            }
        }
        out
    }

    /// `None`: the file is damaged or comes from a later version.
    pub fn decode(data: &[u8]) -> Option<Self> {
        let mut r = Reader(data);
        if r.take(1)?[0] != VERSION {
            return None;
        }
        let (next_id, count) = (r.u32()?, r.u32()?);
        let mut records = Vec::new();
        for _ in 0..count {
            let (id, flags) = (r.u32()?, r.take(1)?[0]);
            let kind = match flags & 0x7F {
                0 => Kind::Text,
                1 => Kind::Link,
                2 => Kind::Picture,
                3 => Kind::Files,
                _ => return None,
            };
            let (created, hash) = (r.u64()?, r.u64()?);
            let (title, detail) = (r.text()?, r.text()?);
            records.push(Record { id, kind, created, pinned: flags & 0x80 != 0, title, detail, hash });
        }
        r.0.is_empty().then_some(Self { records, next_id })
    }
}

const VERSION: u8 = 1;

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    fn text(&mut self) -> Option<String> {
        let len = self.u32()? as usize;
        String::from_utf8(self.take(len)?.to_vec()).ok()
    }
}

/// Records of both lists that pass the filter, newest first.
pub fn visible(shelf: Option<&List>, clipboard: Option<&List>, filter: Filter) -> Vec<(Origin, u32)> {
    let mut all: Vec<(u64, Origin, u32)> = [(Origin::Shelf, shelf), (Origin::Clipboard, clipboard)]
        .into_iter()
        .flat_map(|(origin, list)| list.map_or(&[][..], List::records).iter().map(move |r| (origin, r)))
        .filter(|(origin, r)| r.passes(*origin, filter))
        .map(|(origin, r)| (r.created, origin, r.id))
        .collect();
    // Stable: records of one list with the same time keep their order.
    all.sort_by_key(|r| std::cmp::Reverse(r.0));
    all.into_iter().map(|(_, origin, id)| (origin, id)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(list: &mut List, text: &str, created: u64) -> Record {
        let id = list.reserve();
        let hash = hash(text.as_bytes());
        Record { id, kind: Kind::Text, created, pinned: false, title: text.into(), detail: String::new(), hash }
    }

    fn add(list: &mut List, text: &str, created: u64, max: usize) -> Vec<u32> {
        let r = record(list, text, created);
        list.add(r, max)
    }

    fn ids(list: &List) -> Vec<u32> {
        list.records().iter().map(|r| r.id).collect()
    }

    #[test]
    fn the_oldest_goes_but_not_a_pinned_one() {
        let mut l = List::default();
        for (i, text) in ["a", "b", "c"].iter().enumerate() {
            assert!(add(&mut l, text, i as u64, 3).is_empty());
        }
        l.toggle_pin(1);
        assert_eq!(add(&mut l, "d", 4, 3), [2]);
        assert_eq!(ids(&l), [4, 3, 1]);
        l.toggle_pin(3);
        l.toggle_pin(4);
        assert_eq!(add(&mut l, "e", 5, 3), [], "all others are pinned");
        assert_eq!(ids(&l), [5, 4, 3, 1]);
        assert_eq!(l.limit(1), []);
    }

    #[test]
    fn a_second_copy_moves_to_the_front() {
        let mut l = List::default();
        add(&mut l, "a", 1, 9);
        add(&mut l, "b", 2, 9);
        l.toggle_pin(1);
        assert_eq!(add(&mut l, "a", 3, 9), [1]);
        assert_eq!(ids(&l), [3, 2]);
        assert!(l.records()[0].pinned);
    }

    #[test]
    fn age() {
        let mut l = List::default();
        assert_eq!(l.next_expiry(Some(10)), None);
        for (i, text) in ["a", "b", "c"].iter().enumerate() {
            add(&mut l, text, 100 + i as u64 * 10, 9);
        }
        l.toggle_pin(1);
        assert_eq!((l.next_expiry(Some(50)), l.next_expiry(None)), (Some(160), None));
        assert_eq!(l.expire(159, Some(50)), []);
        assert_eq!(l.expire(160, Some(50)), [2]);
        assert_eq!(l.expire(u64::MAX, None), []);
        assert_eq!(l.expire(u64::MAX, Some(50)), [3]);
        assert_eq!(ids(&l), [1]);
    }

    #[test]
    fn the_index_comes_back_and_damage_is_found() {
        let mut l = List::default();
        add(&mut l, "şifre ığ", 1, 9);
        let mut r = record(&mut l, "x", u64::MAX);
        (r.kind, r.pinned, r.detail) = (Kind::Files, true, "dir".into());
        l.add(r, 9);
        let data = l.encode();
        assert_eq!(List::decode(&data), Some(l));
        for end in 0..data.len() {
            assert_eq!(List::decode(&data[..end]), None, "{end}");
        }
        assert_eq!(List::decode(&[&data[..], &[0]].concat()), None);
        assert_eq!(List::decode(&[&[9], &data[1..]].concat()), None);
        assert_eq!(List::decode(&List::default().encode()), Some(List::default()));
    }

    #[test]
    fn both_lists_in_one_view() {
        let (mut shelf, mut clip) = (List::default(), List::default());
        add(&mut shelf, "old", 1, 9);
        add(&mut shelf, "new", 9, 9);
        add(&mut clip, "middle", 5, 9);
        clip.toggle_pin(1);
        let all = visible(Some(&shelf), Some(&clip), Filter::All);
        assert_eq!(all, [(Origin::Shelf, 2), (Origin::Clipboard, 1), (Origin::Shelf, 1)]);
        assert_eq!(visible(Some(&shelf), Some(&clip), Filter::Shelf), [(Origin::Shelf, 2), (Origin::Shelf, 1)]);
        assert_eq!(visible(Some(&shelf), Some(&clip), Filter::Pinned), [(Origin::Clipboard, 1)]);
        assert_eq!(visible(None, None, Filter::All), []);
    }
}
