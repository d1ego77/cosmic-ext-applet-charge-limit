// SPDX-License-Identifier: GPL-3.0-only

//! UPower backend: reads and toggles the battery charge limit, mirroring
//! what GNOME Settings does in `panels/power/cc-power-panel.c`.

mod model;
mod proxy;

use std::{collections::HashMap, time::Duration};

use cosmic::iced::{
    futures::{SinkExt, Stream, channel::mpsc},
    stream,
};
use futures_util::{StreamExt, stream::select_all};
use zbus::{
    Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant as OwnedValue,
    fdo::PropertiesProxy, message::Type as MessageType, names::InterfaceName,
    proxy::CacheProperties,
};

use model::DEVICE_KIND_BATTERY;
pub use model::{Availability, BatteryReading, ChargeLimit};
use proxy::{DEVICE_INTERFACE, DeviceProxy, MANAGER_INTERFACE, SERVICE, UPowerProxy, props};

/// How long to wait before reconnecting after losing the system bus.
const RETRY_DELAY: Duration = Duration::from_secs(10);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no battery on this system accepts a charge limit")]
    Unsupported,
    #[error("not authorized to change the battery charge limit")]
    NotAuthorized,
    #[error(transparent)]
    DBus(#[from] zbus::Error),
}

impl Error {
    fn from_call(err: zbus::Error) -> Self {
        match &err {
            zbus::Error::MethodError(name, ..)
                if ["NotAuthorized", "AccessDenied", "PermissionDenied"]
                    .iter()
                    .any(|needle| name.as_str().contains(needle)) =>
            {
                Self::NotAuthorized
            }
            _ => Self::DBus(err),
        }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Handle to UPower on the system bus. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Client {
    conn: Connection,
}

/// A system battery as UPower reports it.
#[derive(Debug, Clone)]
struct Battery {
    path: OwnedObjectPath,
    reading: BatteryReading,
}

impl Client {
    pub async fn connect() -> Result<Self> {
        Ok(Self {
            conn: Connection::system().await?,
        })
    }

    /// Current charge limit availability. Never fails: if UPower cannot be
    /// reached the result is [`Availability::ServiceMissing`].
    pub async fn availability(&self) -> Availability {
        match self.batteries().await {
            Ok(batteries) => {
                let readings: Vec<_> = batteries.iter().map(|b| b.reading).collect();
                Availability::from_batteries(&readings)
            }
            Err(err) => {
                tracing::debug!(%err, "UPower is not reachable");
                Availability::ServiceMissing
            }
        }
    }

    /// Enables or disables the charge limit on every battery that supports
    /// it, like GNOME does. All batteries are attempted; the first error is
    /// returned.
    pub async fn set_charge_limit(&self, enabled: bool) -> Result<()> {
        let supported: Vec<_> = self
            .batteries()
            .await?
            .into_iter()
            .filter(|b| b.reading.supported)
            .collect();

        if supported.is_empty() {
            return Err(Error::Unsupported);
        }

        let mut first_error = None;
        for battery in supported {
            tracing::info!(path = %battery.path, enabled, "setting charge limit");
            if let Err(err) = self.enable_on(&battery.path, enabled).await {
                tracing::warn!(path = %battery.path, %err, "EnableChargeThreshold failed");
                first_error.get_or_insert(err);
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    async fn enable_on(&self, path: &OwnedObjectPath, enabled: bool) -> Result<()> {
        let device = DeviceProxy::builder(&self.conn)
            .path(path)
            .cache_properties(CacheProperties::No)
            .build()
            .await?;
        device
            .enable_charge_threshold(enabled)
            .await
            .map_err(Error::from_call)
    }

    /// Batteries that power the system (excludes mice, phones, UPS…).
    async fn batteries(&self) -> Result<Vec<Battery>> {
        let manager = UPowerProxy::new(&self.conn).await?;
        let mut batteries = Vec::new();

        for path in manager.enumerate_devices().await? {
            let properties = PropertiesProxy::builder(&self.conn)
                .destination(SERVICE)
                .path(&path)
                .cache_properties(CacheProperties::No)
                .build()
                .await?;
            let interface = InterfaceName::from_static_str_unchecked(DEVICE_INTERFACE);
            let values = match properties.get_all(interface).await {
                Ok(values) => values,
                // The device may vanish between EnumerateDevices and GetAll.
                Err(err) => {
                    tracing::debug!(%path, %err, "skipping device");
                    continue;
                }
            };

            let is_system_battery = get::<u32>(&values, props::TYPE) == Some(DEVICE_KIND_BATTERY)
                && get::<bool>(&values, props::POWER_SUPPLY).unwrap_or(false);
            if is_system_battery {
                batteries.push(Battery {
                    path,
                    reading: reading_from(&values),
                });
            }
        }
        Ok(batteries)
    }
}

fn get<T>(values: &HashMap<String, OwnedValue>, key: &str) -> Option<T>
where
    T: TryFrom<OwnedValue>,
{
    let value = values.get(key)?.try_clone().ok()?;
    T::try_from(value).ok()
}

fn reading_from(values: &HashMap<String, OwnedValue>) -> BatteryReading {
    BatteryReading {
        supported: get(values, props::CHARGE_THRESHOLD_SUPPORTED).unwrap_or(false),
        enabled: get(values, props::CHARGE_THRESHOLD_ENABLED).unwrap_or(false),
        start: get(values, props::CHARGE_START_THRESHOLD).unwrap_or(0),
        end: get(values, props::CHARGE_END_THRESHOLD).unwrap_or(0),
    }
}

/// Stream of [`Availability`] updates: the current value first, then a new
/// one whenever UPower reports a relevant change, a battery appears or
/// disappears, or the daemon starts or stops.
pub fn watch() -> impl Stream<Item = Availability> {
    stream::channel(4, async |mut output: mpsc::Sender<Availability>| {
        loop {
            match watch_session(&mut output).await {
                // The applet dropped the subscription.
                Ok(()) => return,
                Err(err) => {
                    tracing::warn!(%err, "UPower watch failed; retrying");
                    if output.send(Availability::ServiceMissing).await.is_err() {
                        return;
                    }
                    tokio::time::sleep(RETRY_DELAY).await;
                }
            }
        }
    })
}

/// Runs until the receiver goes away (`Ok`) or the bus connection fails.
async fn watch_session(output: &mut mpsc::Sender<Availability>) -> zbus::Result<()> {
    let client = Client::connect().await.map_err(|err| match err {
        Error::DBus(err) => err,
        other => zbus::Error::Failure(other.to_string()),
    })?;
    let conn = &client.conn;

    // Subscribe before the first read so no change is missed in between.
    let device_props = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender(SERVICE)
        .interface("org.freedesktop.DBus.Properties")
        .member("PropertiesChanged")
        .arg(0, DEVICE_INTERFACE)
        .build()?;
    let manager_signals = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender(SERVICE)
        .interface(MANAGER_INTERFACE)
        .build()?;
    let owner_changes = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender("org.freedesktop.DBus")
        .interface("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg(0, SERVICE)
        .build()?;

    let mut events = select_all([
        MessageStream::for_match_rule(device_props, conn, None).await?,
        MessageStream::for_match_rule(manager_signals, conn, None).await?,
        MessageStream::for_match_rule(owner_changes, conn, None).await?,
    ]);

    let mut last = client.availability().await;
    if output.send(last).await.is_err() {
        return Ok(());
    }

    while let Some(message) = events.next().await {
        if !is_relevant(&message?) {
            continue;
        }
        let current = client.availability().await;
        if current != last {
            last = current;
            if output.send(current).await.is_err() {
                return Ok(());
            }
        }
    }

    Err(zbus::Error::Failure("D-Bus message stream ended".into()))
}

/// Filters out the frequent battery updates (percentage, energy rate…) that
/// do not concern the charge limit.
fn is_relevant(message: &zbus::Message) -> bool {
    type Changed = (String, HashMap<String, OwnedValue>, Vec<String>);

    let header = message.header();
    if header.member().map(zbus::names::MemberName::as_str) != Some("PropertiesChanged") {
        return true;
    }

    match message.body().deserialize::<Changed>() {
        Ok((_, changed, invalidated)) => changed
            .keys()
            .chain(invalidated.iter())
            .any(|name| props::is_relevant(name)),
        Err(_) => true,
    }
}

/// Tests against the real system bus. Ignored by default because they depend
/// on the machine: `cargo test -- --ignored --test-threads=1`.
#[cfg(test)]
mod system_tests {
    use super::*;

    #[tokio::test]
    #[ignore = "needs UPower on the system bus"]
    async fn reads_availability() {
        let client = Client::connect().await.unwrap();
        let availability = client.availability().await;
        println!("{availability:?}");
        assert_ne!(availability, Availability::ServiceMissing);
    }

    /// Flips the limit and restores the original value.
    #[tokio::test]
    #[ignore = "changes the battery charge limit (restored afterwards)"]
    async fn toggles_and_restores_charge_limit() {
        let client = Client::connect().await.unwrap();
        let Some(original) = client.availability().await.charge_limit() else {
            eprintln!("charge limit not supported here; skipping");
            return;
        };

        client.set_charge_limit(!original.enabled).await.unwrap();
        let flipped = client.availability().await.charge_limit().unwrap();
        client.set_charge_limit(original.enabled).await.unwrap();
        let restored = client.availability().await.charge_limit().unwrap();

        assert_eq!(flipped.enabled, !original.enabled);
        assert_eq!(restored.enabled, original.enabled);
    }

    /// The watch stream reports a change made by someone else.
    #[tokio::test]
    #[ignore = "changes the battery charge limit (restored afterwards)"]
    async fn watch_reports_external_changes() {
        let mut updates = Box::pin(watch());
        let Some(original) = updates.next().await.unwrap().charge_limit() else {
            eprintln!("charge limit not supported here; skipping");
            return;
        };

        let client = Client::connect().await.unwrap();
        client.set_charge_limit(!original.enabled).await.unwrap();
        let seen = tokio::time::timeout(Duration::from_secs(5), updates.next()).await;
        client.set_charge_limit(original.enabled).await.unwrap();

        let seen = seen.expect("no update within 5 s").unwrap();
        assert_eq!(seen.charge_limit().unwrap().enabled, !original.enabled);
    }
}
