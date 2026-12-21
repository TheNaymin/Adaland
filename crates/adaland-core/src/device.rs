//! Decides whether a headphone connect or disconnect event is news.

const QUIET_MS: u64 = 2000;
const MAX_DEVICES: usize = 32;

#[derive(Debug)]
pub struct DeviceWatch {
    quiet_until: u64,
    /// Last known state per device, oldest change first.
    seen: Vec<(String, bool)>,
}

impl DeviceWatch {
    pub fn new(now_ms: u64) -> Self {
        Self { quiet_until: now_ms.saturating_add(QUIET_MS), seen: Vec::new() }
    }

    /// Call after resume: the system replays device events then.
    pub fn quiet(&mut self, now_ms: u64) {
        self.quiet_until = now_ms.saturating_add(QUIET_MS);
    }

    /// `true` when the event is a real change the user should see. The state is always stored.
    pub fn on(&mut self, device: &str, connected: bool, now_ms: u64) -> bool {
        // A device has several endpoints that report one key. Only the first report of a state counts.
        match self.seen.iter().position(|(d, _)| d == device) {
            Some(i) if self.seen[i].1 == connected => return false,
            Some(i) => {
                self.seen.remove(i);
            }
            None => {}
        }
        self.seen.push((device.to_string(), connected));
        if self.seen.len() > MAX_DEVICES {
            self.seen.remove(0);
        }
        now_ms >= self.quiet_until
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_at_start_but_state_is_stored() {
        let mut d = DeviceWatch::new(1000);
        assert!(!d.on("buds", true, 1000));
        assert!(!d.on("buds", true, 2999));
        // Same state after the quiet time: not news.
        assert!(!d.on("buds", true, 3000));
        assert!(d.on("buds", false, 3001));
    }

    #[test]
    fn quiet_boundary() {
        let mut d = DeviceWatch::new(0);
        assert!(!d.on("a", true, 1999));
        assert!(d.on("b", true, 2000));
        d.quiet(10_000);
        assert!(!d.on("a", false, 11_999));
        assert!(d.on("b", false, 12_000));
    }

    #[test]
    fn two_endpoints_give_one_notice() {
        let mut d = DeviceWatch::new(0);
        assert!(d.on("buds", true, 5000));
        assert!(!d.on("buds", true, 5001));
        assert!(d.on("buds", false, 9000));
        assert!(!d.on("buds", false, 9002));
    }

    #[test]
    fn change_back_within_3s_is_news() {
        let mut d = DeviceWatch::new(0);
        assert!(d.on("buds", true, 5000));
        assert!(d.on("buds", false, 6000));
        assert!(d.on("buds", true, 7000));
        assert!(!d.on("buds", true, 7001));
    }

    #[test]
    fn first_disconnect_of_unknown_device_is_news() {
        let mut d = DeviceWatch::new(0);
        assert!(d.on("buds", false, 5000));
        assert!(!d.on("buds", false, 5001));
        assert!(d.on("other", true, 5002));
    }

    #[test]
    fn devices_are_independent() {
        let mut d = DeviceWatch::new(0);
        assert!(d.on("a", true, 5000));
        assert!(d.on("b", true, 5000));
        assert!(d.on("a", false, 5001));
        assert!(!d.on("b", true, 5001));
    }

    #[test]
    fn map_stays_bounded() {
        let mut d = DeviceWatch::new(0);
        for i in 0..1000 {
            d.on(&format!("dev{i}"), true, 5000 + i);
            assert!(d.seen.len() <= MAX_DEVICES);
        }
        assert_eq!(d.seen.len(), MAX_DEVICES);
        // An old device was dropped, so it reads as new again. A recent one is remembered.
        assert!(d.on("dev0", true, 9000));
        assert!(!d.on("dev999", true, 9000));
        // A device that changed lately survives churn of others.
        let mut d = DeviceWatch::new(0);
        d.on("keep", true, 5000);
        for i in 0..31 {
            d.on(&format!("x{i}"), true, 5000);
        }
        d.on("keep", false, 5001);
        d.on("new", true, 5002);
        assert!(!d.on("keep", false, 5003));
    }
}
