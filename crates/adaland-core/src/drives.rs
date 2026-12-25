//! USB drives: which letters came, and how a drive is named.

/// All volumes of one USB disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbDisk {
    /// Number that Windows gave to the disk. A disk that comes later can get it again.
    pub number: u32,
    /// In the order of the alphabet, never empty.
    pub letters: Vec<char>,
    /// Name of the first volume that has one.
    pub label: String,
}

impl UsbDisk {
    /// "E:" or "E: F:".
    pub fn places(&self) -> String {
        self.letters.iter().map(|l| format!("{l}:")).collect::<Vec<_>>().join(" ")
    }
}

/// Letters of a drive mask of Windows: bit 0 is A.
pub fn letters(mask: u32) -> impl Iterator<Item = char> {
    (0..26u8).filter(move |i| mask >> i & 1 == 1).map(|i| (b'A' + i) as char)
}

/// Puts volumes (disk number, letter, label) of the same disk together.
pub fn group(volumes: impl IntoIterator<Item = (u32, char, String)>) -> Vec<UsbDisk> {
    let mut disks: Vec<UsbDisk> = Vec::new();
    for (number, letter, label) in volumes {
        match disks.iter_mut().find(|d| d.number == number) {
            Some(disk) => {
                disk.letters.push(letter);
                disk.letters.sort_unstable();
                if disk.label.is_empty() {
                    disk.label = label;
                }
            }
            None => disks.push(UsbDisk { number, letters: vec![letter], label }),
        }
    }
    disks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks() {
        assert_eq!(letters(0).count(), 0);
        assert_eq!(letters(0b1_0000).collect::<String>(), "E");
        assert_eq!(letters(1 | 1 << 25 | 1 << 26).collect::<String>(), "AZ", "there are only 26 letters");
    }

    #[test]
    fn volumes_of_one_disk() {
        let all = [(3, 'F', String::new()), (4, 'G', "BACKUP".into()), (3, 'E', "KEYS".into())];
        let disks = group(all);
        assert_eq!(disks.len(), 2);
        assert_eq!((disks[0].places().as_str(), disks[0].label.as_str()), ("E: F:", "KEYS"));
        assert_eq!((disks[1].places().as_str(), disks[1].number), ("G:", 4));
    }
}
