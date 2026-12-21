//! Debug builds only: `adaland --demo` plays the messages of hardware that this
//! PC may not have. Each one stays alone on the screen for a moment.

use std::time::Duration;

use adaland_core::power::Reading;

use crate::messages::{Msg, post};
use crate::model::Headset;

pub fn start() {
    std::thread::spawn(|| {
        let headset = |battery, connected| {
            Msg::Headset(Headset { key: "demo".into(), name: "Demo Headphones".into(), battery, connected })
        };
        let steps = [
            Msg::Power(Reading::OnAc(true)),
            Msg::Power(Reading::Battery(64)),
            Msg::Power(Reading::Brightness(40)),
            Msg::Power(Reading::OnAc(false)),
            Msg::Power(Reading::Brightness(75)),
            Msg::Power(Reading::Battery(19)),
            Msg::Power(Reading::OnAc(true)),
            headset(None, true),
            headset(Some(80), false),
        ];
        std::thread::sleep(Duration::from_secs(3));
        for step in steps {
            post(step);
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}
