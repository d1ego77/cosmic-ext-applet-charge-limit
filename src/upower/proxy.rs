// SPDX-License-Identifier: GPL-3.0-only

//! Minimal D-Bus proxies for the parts of UPower this applet needs.
//!
//! Device properties are read in one `GetAll` call (see [`super::Client`]),
//! so only the method is declared here. The charge threshold API
//! (`ChargeThreshold*` properties and `EnableChargeThreshold`) was added in
//! UPower 1.90.5; older daemons simply do not report those properties and the
//! battery is treated as unsupported.

use zbus::{ObjectPath, OwnedObjectPath};

pub const SERVICE: &str = "org.freedesktop.UPower";
pub const MANAGER_INTERFACE: &str = "org.freedesktop.UPower";
pub const DEVICE_INTERFACE: &str = "org.freedesktop.UPower.Device";

/// Property names of `org.freedesktop.UPower.Device`.
pub mod props {
    pub const TYPE: &str = "Type";
    pub const POWER_SUPPLY: &str = "PowerSupply";
    pub const IS_PRESENT: &str = "IsPresent";
    pub const CHARGE_THRESHOLD_SUPPORTED: &str = "ChargeThresholdSupported";
    pub const CHARGE_THRESHOLD_ENABLED: &str = "ChargeThresholdEnabled";
    pub const CHARGE_START_THRESHOLD: &str = "ChargeStartThreshold";
    pub const CHARGE_END_THRESHOLD: &str = "ChargeEndThreshold";

    /// Properties whose change can alter what the applet shows.
    pub fn is_relevant(name: &str) -> bool {
        name.starts_with("Charge") || matches!(name, TYPE | POWER_SUPPLY | IS_PRESENT)
    }
}

#[zbus::proxy(
    interface = "org.freedesktop.UPower",
    default_service = "org.freedesktop.UPower",
    default_path = "/org/freedesktop/UPower"
)]
pub trait UPower {
    /// Object paths of every power device known to the daemon.
    fn enumerate_devices(&self) -> zbus::Result<Vec<OwnedObjectPath>>;

    #[zbus(signal)]
    fn device_added(&self, device: ObjectPath<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    fn device_removed(&self, device: ObjectPath<'_>) -> zbus::Result<()>;
}

#[zbus::proxy(
    interface = "org.freedesktop.UPower.Device",
    default_service = "org.freedesktop.UPower"
)]
pub trait Device {
    /// Turns the charge limit on or off. Guarded by the polkit action
    /// `org.freedesktop.UPower.enable-charging-limit` (allowed for active
    /// local sessions by default).
    fn enable_charge_threshold(&self, charge_threshold: bool) -> zbus::Result<()>;
}
