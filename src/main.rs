// SPDX-License-Identifier: GPL-3.0-only

//! COSMIC panel applet that toggles UPower's battery charge limit
//! ("Preserve battery health"), the same switch GNOME Settings offers.

mod app;
mod localize;
mod upower;

use tracing_subscriber::{EnvFilter, fmt};

fn main() -> cosmic::iced::Result {
    fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn")),
        )
        .init();
    let _ = tracing_log::LogTracer::init();
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "starting");

    localize::init();
    cosmic::applet::run::<app::BatteryHealth>(())
}
