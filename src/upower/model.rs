// SPDX-License-Identifier: GPL-3.0-only

//! Pure data model: turns per-battery readings into what the applet shows.
//! Kept free of D-Bus so it can be unit tested.

/// `org.freedesktop.UPower.Device.Type` value for a battery.
pub const DEVICE_KIND_BATTERY: u32 = 2;

/// Charge limit readings of one system battery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BatteryReading {
    pub supported: bool,
    pub enabled: bool,
    /// Percentage below which charging resumes; `0` means unknown.
    pub start: u32,
    /// Percentage at which charging stops; `0` means unknown.
    pub end: u32,
}

/// The charge limit as the applet presents it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChargeLimit {
    pub enabled: bool,
    pub start: Option<u32>,
    pub end: Option<u32>,
}

/// What the system offers, from the applet's point of view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    /// The UPower daemon is not running or not installed.
    ServiceMissing,
    /// UPower runs but reports no system battery (desktop, VM…).
    NoBattery,
    /// There is a battery, but neither the kernel driver nor UPower lets
    /// the OS limit its charge.
    Unsupported,
    /// At least one battery accepts a charge limit.
    Supported(ChargeLimit),
}

impl Availability {
    /// Combines the readings of every system battery the same way GNOME
    /// Settings does: the control is shown if *any* battery supports a limit,
    /// and is on if *any* supported battery has it enabled.
    pub fn from_batteries(batteries: &[BatteryReading]) -> Self {
        if batteries.is_empty() {
            return Self::NoBattery;
        }

        let mut supported = batteries.iter().filter(|b| b.supported).peekable();
        let Some(first) = supported.peek().copied() else {
            return Self::Unsupported;
        };
        let enabled = supported.any(|b| b.enabled);

        Self::Supported(ChargeLimit {
            enabled,
            start: non_zero_percent(first.start),
            end: non_zero_percent(first.end),
        })
    }

    pub fn charge_limit(&self) -> Option<ChargeLimit> {
        match self {
            Self::Supported(limit) => Some(*limit),
            _ => None,
        }
    }

    /// Returns a copy with the limit forced on or off (optimistic UI update).
    #[must_use]
    pub fn with_enabled(self, enabled: bool) -> Self {
        match self {
            Self::Supported(limit) => Self::Supported(ChargeLimit { enabled, ..limit }),
            other => other,
        }
    }
}

fn non_zero_percent(value: u32) -> Option<u32> {
    (1..=100).contains(&value).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUPPORTED_OFF: BatteryReading = BatteryReading {
        supported: true,
        enabled: false,
        start: 75,
        end: 80,
    };

    #[test]
    fn no_batteries() {
        assert_eq!(Availability::from_batteries(&[]), Availability::NoBattery);
    }

    #[test]
    fn battery_without_support() {
        let reading = BatteryReading::default();
        assert_eq!(
            Availability::from_batteries(&[reading]),
            Availability::Unsupported
        );
    }

    #[test]
    fn supported_and_disabled_keeps_thresholds() {
        assert_eq!(
            Availability::from_batteries(&[SUPPORTED_OFF]),
            Availability::Supported(ChargeLimit {
                enabled: false,
                start: Some(75),
                end: Some(80),
            })
        );
    }

    #[test]
    fn any_enabled_battery_turns_it_on() {
        let on = BatteryReading {
            enabled: true,
            ..SUPPORTED_OFF
        };
        let limit = Availability::from_batteries(&[SUPPORTED_OFF, on])
            .charge_limit()
            .unwrap();
        assert!(limit.enabled);
    }

    #[test]
    fn unsupported_batteries_are_ignored_when_another_supports_it() {
        let unsupported_but_flagged = BatteryReading {
            supported: false,
            enabled: true,
            ..Default::default()
        };
        let limit = Availability::from_batteries(&[unsupported_but_flagged, SUPPORTED_OFF])
            .charge_limit()
            .unwrap();
        assert!(!limit.enabled);
    }

    #[test]
    fn invalid_thresholds_are_unknown() {
        let reading = BatteryReading {
            start: 0,
            end: 250,
            ..SUPPORTED_OFF
        };
        let limit = Availability::from_batteries(&[reading])
            .charge_limit()
            .unwrap();
        assert_eq!((limit.start, limit.end), (None, None));
    }

    #[test]
    fn with_enabled_only_touches_supported() {
        assert_eq!(
            Availability::Unsupported.with_enabled(true),
            Availability::Unsupported
        );
        let on = Availability::from_batteries(&[SUPPORTED_OFF]).with_enabled(true);
        assert!(on.charge_limit().unwrap().enabled);
    }
}
