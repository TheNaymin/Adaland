//! Power and brightness readings turned into notices. The first reading of each kind is silent.

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reading {
    OnAc(bool),
    /// Percent.
    Battery(u8),
    /// Percent.
    Brightness(u8),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Notice {
    Plugged(bool),
    /// Battery percent at the moment of the notice.
    Low(u8),
    Brightness(u8),
}

const LOW: u8 = 20;
const CRITICAL: u8 = 10;
/// A level must rise this far above a threshold before it can notify again.
const REARM_GAP: u8 = 3;
/// Brightness changes this long after a plug change are the system's doing.
const BRIGHTNESS_QUIET_MS: u64 = 2000;

#[derive(Debug, Default)]
pub struct PowerWatch {
    on_ac: Option<bool>,
    battery: Option<u8>,
    brightness: Option<u8>,
    ac_changed_at: Option<u64>,
    /// `true` after a threshold notified, until the level rises or the charger is plugged in.
    spent_low: bool,
    spent_critical: bool,
}

impl PowerWatch {
    pub fn on(&mut self, r: Reading, now_ms: u64) -> Option<Notice> {
        match r {
            Reading::OnAc(ac) => {
                let prev = self.on_ac.replace(ac);
                if prev.is_none() || prev == Some(ac) {
                    return None;
                }
                self.ac_changed_at = Some(now_ms);
                if ac {
                    self.spent_low = false;
                    self.spent_critical = false;
                }
                Some(Notice::Plugged(ac))
            }
            Reading::Battery(level) => {
                let prev = self.battery.replace(level);
                if level >= LOW + REARM_GAP {
                    self.spent_low = false;
                }
                if level >= CRITICAL + REARM_GAP {
                    self.spent_critical = false;
                }
                let Some(prev) = prev else {
                    // Already low at the first reading: counts as reported.
                    self.spent_low = level <= LOW;
                    self.spent_critical = level <= CRITICAL;
                    return None;
                };
                if self.on_ac != Some(false) || level >= prev {
                    return None;
                }
                let hit = (level <= LOW && !self.spent_low) || (level <= CRITICAL && !self.spent_critical);
                if !hit {
                    return None;
                }
                self.spent_low |= level <= LOW;
                self.spent_critical |= level <= CRITICAL;
                Some(Notice::Low(level))
            }
            Reading::Brightness(v) => {
                let prev = self.brightness.replace(v);
                if prev.is_none() || prev == Some(v) {
                    return None;
                }
                let quiet = self.ac_changed_at.is_some_and(|t| now_ms.saturating_sub(t) < BRIGHTNESS_QUIET_MS);
                if quiet { None } else { Some(Notice::Brightness(v)) }
            }
        }
    }

    pub fn battery(&self) -> Option<u8> {
        self.battery
    }

    pub fn on_ac(&self) -> Option<bool> {
        self.on_ac
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Reading::*;

    fn on_battery(level: u8) -> PowerWatch {
        let mut w = PowerWatch::default();
        assert_eq!(w.on(OnAc(false), 0), None);
        assert_eq!(w.on(Battery(level), 0), None);
        w
    }

    #[test]
    fn first_readings_and_repeats_are_silent() {
        let mut w = PowerWatch::default();
        assert_eq!((w.battery(), w.on_ac()), (None, None));
        assert_eq!(w.on(OnAc(true), 0), None);
        assert_eq!(w.on(OnAc(true), 1), None);
        assert_eq!(w.on(Battery(80), 2), None);
        assert_eq!(w.on(Battery(80), 3), None);
        assert_eq!(w.on(Brightness(50), 4), None);
        assert_eq!(w.on(Brightness(50), 5), None);
        assert_eq!((w.battery(), w.on_ac()), (Some(80), Some(true)));
    }

    #[test]
    fn plug_change_notifies() {
        let mut w = PowerWatch::default();
        w.on(OnAc(true), 0);
        assert_eq!(w.on(OnAc(false), 10), Some(Notice::Plugged(false)));
        assert_eq!(w.on(OnAc(false), 11), None);
        assert_eq!(w.on(OnAc(true), 12), Some(Notice::Plugged(true)));
        assert_eq!(w.on_ac(), Some(true));
    }

    #[test]
    fn low_fires_at_20_then_10() {
        let mut w = on_battery(30);
        assert_eq!(w.on(Battery(21), 1), None);
        assert_eq!(w.on(Battery(20), 2), Some(Notice::Low(20)));
        assert_eq!(w.on(Battery(19), 3), None);
        assert_eq!(w.on(Battery(11), 4), None);
        assert_eq!(w.on(Battery(10), 5), Some(Notice::Low(10)));
        assert_eq!(w.on(Battery(9), 6), None);
        assert_eq!(w.on(Battery(1), 7), None);
    }

    #[test]
    fn a_jump_over_both_gives_one_notice() {
        let mut w = on_battery(40);
        assert_eq!(w.on(Battery(8), 1), Some(Notice::Low(8)));
        assert_eq!(w.on(Battery(7), 2), None);
    }

    #[test]
    fn first_low_reading_is_reported() {
        let mut w = on_battery(18);
        assert_eq!(w.on(Battery(17), 1), None);
        assert_eq!(w.on(Battery(10), 2), Some(Notice::Low(10)));
        let mut w = on_battery(8);
        assert_eq!(w.on(Battery(7), 1), None);
        // Battery before OnAc: still silent first, and silent until on battery is known.
        let mut w = PowerWatch::default();
        assert_eq!(w.on(Battery(15), 0), None);
        assert_eq!(w.on(Battery(9), 1), None);
    }

    #[test]
    fn rearm_by_level_or_plug() {
        let mut w = on_battery(30);
        assert_eq!(w.on(Battery(20), 1), Some(Notice::Low(20)));
        assert_eq!(w.on(Battery(22), 2), None);
        assert_eq!(w.on(Battery(20), 3), None); // 22 < 23: not armed yet
        assert_eq!(w.on(Battery(23), 4), None);
        assert_eq!(w.on(Battery(19), 5), Some(Notice::Low(19)));
        // 10 re-arms at 13.
        assert_eq!(w.on(Battery(10), 6), Some(Notice::Low(10)));
        assert_eq!(w.on(Battery(13), 7), None);
        assert_eq!(w.on(Battery(9), 8), Some(Notice::Low(9)));
        // Plug in and out again.
        assert_eq!(w.on(OnAc(true), 9), Some(Notice::Plugged(true)));
        assert_eq!(w.on(Battery(12), 10), None);
        assert_eq!(w.on(OnAc(false), 11), Some(Notice::Plugged(false)));
        assert_eq!(w.on(Battery(11), 12), Some(Notice::Low(11)));
    }

    #[test]
    fn no_low_notice_on_ac() {
        let mut w = PowerWatch::default();
        w.on(OnAc(true), 0);
        w.on(Battery(50), 0);
        assert_eq!(w.on(Battery(5), 1), None);
        assert_eq!(w.on(Battery(4), 2), None);
        assert_eq!(w.battery(), Some(4));
    }

    #[test]
    fn rising_level_is_silent() {
        let mut w = on_battery(5);
        assert_eq!(w.on(Battery(6), 1), None);
        assert_eq!(w.on(Battery(30), 2), None);
        assert_eq!(w.on(Battery(15), 3), Some(Notice::Low(15)));
    }

    #[test]
    fn brightness_quiet_after_plug_change() {
        let mut w = PowerWatch::default();
        w.on(OnAc(true), 0);
        assert_eq!(w.on(Brightness(50), 100), None);
        assert_eq!(w.on(OnAc(false), 10_000), Some(Notice::Plugged(false)));
        assert_eq!(w.on(Brightness(40), 11_999), None);
        assert_eq!(w.on(Brightness(41), 12_000), Some(Notice::Brightness(41)));
        assert_eq!(w.on(Brightness(41), 12_001), None);
        // Stored while quiet: the same value afterwards is a repeat.
        assert_eq!(w.on(OnAc(true), 20_000), Some(Notice::Plugged(true)));
        assert_eq!(w.on(Brightness(30), 20_500), None);
        assert_eq!(w.on(Brightness(30), 30_000), None);
        // A clock that went back does not panic.
        assert_eq!(w.on(Brightness(31), 1), None);
    }
}
