//! Which cards the shelf panel shows: filter and page.

/// Cards on one page. More pictures than these are never in memory.
pub const PER_PAGE: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    Shelf,
    All,
    Text,
    Link,
    Picture,
    Pinned,
}

impl Filter {
    const ALL: [Self; 6] = [Self::Shelf, Self::All, Self::Text, Self::Link, Self::Picture, Self::Pinned];

    /// Left to right.
    pub fn enabled(with_shelf: bool) -> &'static [Self] {
        if with_shelf { &Self::ALL } else { &Self::ALL[1..] }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pager {
    pub filter: Filter,
    pub page: usize,
}

impl Pager {
    pub fn new(filter: Filter) -> Self {
        Self { filter, page: 0 }
    }

    pub fn pages(count: usize) -> usize {
        count.div_ceil(PER_PAGE).max(1)
    }

    /// Goes to another page and stays inside of the list. `true`: the page changed.
    pub fn turn(&mut self, steps: i32, count: usize) -> bool {
        let last = Self::pages(count) as i64 - 1;
        let page = (self.page as i64 + steps as i64).clamp(0, last) as usize;
        std::mem::replace(&mut self.page, page) != page
    }

    /// Places of the shown cards in the list.
    pub fn range(&self, count: usize) -> std::ops::Range<usize> {
        let start = (self.page * PER_PAGE).min(count);
        start..(start + PER_PAGE).min(count)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Age {
    Now,
    Minutes(u32),
    Hours(u32),
    Days(u32),
}

/// Both times in ms. A clock that went back gives `Now`.
pub fn age(created: u64, now: u64) -> Age {
    let minutes = now.saturating_sub(created) / 60_000;
    match minutes {
        0 => Age::Now,
        1..60 => Age::Minutes(minutes as u32),
        60..1440 => Age::Hours((minutes / 60) as u32),
        _ => Age::Days((minutes / 1440) as u32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages() {
        assert_eq!([0, 1, 5, 6, 100].map(Pager::pages), [1, 1, 1, 2, 20]);
        let mut p = Pager::new(Filter::All);
        assert!(!p.turn(-1, 12) && !p.turn(1, 5));
        assert!(p.turn(1, 12) && p.turn(9, 12));
        assert_eq!((p.page, p.range(12)), (2, 10..12));
        // Records went away: the page must exist again.
        assert_eq!(p.range(3), 3..3);
        assert!(p.turn(0, 3));
        assert_eq!((p.page, p.range(3)), (0, 0..3));
        assert_eq!(Pager::new(Filter::All).range(0), 0..0);
    }

    #[test]
    fn filters() {
        assert_eq!(Filter::enabled(true)[0], Filter::Shelf);
        assert_eq!(Filter::enabled(false)[0], Filter::All);
    }

    #[test]
    fn ages() {
        const MIN: u64 = 60_000;
        let at = |ms| age(1000, 1000 + ms);
        assert_eq!([at(0), at(MIN - 1), at(MIN)], [Age::Now, Age::Now, Age::Minutes(1)]);
        assert_eq!([at(60 * MIN), at(1439 * MIN), at(1440 * MIN)], [Age::Hours(1), Age::Hours(23), Age::Days(1)]);
        assert_eq!(age(5 * MIN, 0), Age::Now);
    }
}
