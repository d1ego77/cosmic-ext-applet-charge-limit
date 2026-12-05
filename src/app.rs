// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use cosmic::{
    Element, Task,
    app::Core,
    applet::{menu_button, padded_control},
    cosmic_theme::Spacing,
    iced::{
        Length, Subscription, platform_specific::shell::wayland::commands::popup::destroy_popup,
        window::Id,
    },
    surface, theme,
    widget::{Column, column, divider, text, toggler},
};

use crate::{
    fl,
    upower::{self, Availability, ChargeLimit},
};

const APP_ID: &str = "io.github.d1ego77.CosmicExtAppletChargeLimit";
const ICON_ON: &str = "io.github.d1ego77.CosmicExtAppletChargeLimit-on-symbolic";
const ICON_OFF: &str = "io.github.d1ego77.CosmicExtAppletChargeLimit-off-symbolic";
const ICON_UNAVAILABLE: &str = "io.github.d1ego77.CosmicExtAppletChargeLimit-symbolic";

#[derive(Default)]
pub struct BatteryHealth {
    core: Core,
    popup: Option<Id>,
    client: Option<upower::Client>,
    /// `None` until UPower has been queried for the first time.
    availability: Option<Availability>,
    /// A change requested by the user is in flight.
    pending: bool,
    last_error: Option<Arc<upower::Error>>,
}

#[derive(Debug, Clone)]
pub enum Message {
    TogglePopup,
    PopupClosed(Id),
    Connected(Result<upower::Client, Arc<upower::Error>>),
    AvailabilityChanged(Availability),
    SetChargeLimit(bool),
    ChargeLimitSet(Result<(), Arc<upower::Error>>),
    OpenSettings,
}

impl cosmic::Application for BatteryHealth {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, (): Self::Flags) -> (Self, Task<cosmic::Action<Message>>) {
        let app = Self {
            core,
            ..Self::default()
        };
        let connect = Task::perform(upower::Client::connect(), |result| {
            cosmic::Action::App(Message::Connected(result.map_err(Arc::new)))
        });
        (app, connect)
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::run(upower::watch).map(Message::AvailabilityChanged)
    }

    fn update(&mut self, message: Message) -> Task<cosmic::Action<Message>> {
        match message {
            Message::TogglePopup => return self.toggle_popup(),
            Message::PopupClosed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                }
            }
            Message::Connected(Ok(client)) => self.client = Some(client),
            Message::Connected(Err(err)) => {
                tracing::error!(%err, "cannot connect to the system bus");
            }
            Message::AvailabilityChanged(availability) => {
                self.availability = Some(availability);
            }
            Message::SetChargeLimit(enabled) => return self.set_charge_limit(enabled),
            Message::ChargeLimitSet(result) => {
                self.pending = false;
                if let Err(err) = result {
                    tracing::warn!(%err, "failed to change the charge limit");
                    self.last_error = Some(err);
                    // Undo the optimistic update with the real state.
                    return self.refresh();
                }
            }
            Message::OpenSettings => return open_power_settings(),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let icon = match self
            .availability
            .as_ref()
            .and_then(Availability::charge_limit)
        {
            Some(ChargeLimit { enabled: true, .. }) => ICON_ON,
            Some(ChargeLimit { enabled: false, .. }) => ICON_OFF,
            None => ICON_UNAVAILABLE,
        };
        self.core
            .applet
            .icon_button(icon)
            .on_press_down(Message::TogglePopup)
            .into()
    }

    fn view_window(&self, _id: Id) -> Element<'_, Message> {
        let Spacing {
            space_xxs, space_s, ..
        } = theme::active().cosmic().spacing;

        let mut content =
            column![padded_control(text::heading(fl!("battery-health")))].padding([8, 0]);

        content = match self.availability {
            None => content.push(padded_control(text::body(fl!("checking")))),
            Some(Availability::Supported(limit)) => self.charge_limit_controls(content, limit),
            Some(Availability::ServiceMissing) => {
                content.push(padded_control(text::body(fl!("service-missing"))))
            }
            Some(Availability::NoBattery) => {
                content.push(padded_control(text::body(fl!("no-battery"))))
            }
            Some(Availability::Unsupported) => {
                content.push(padded_control(text::body(fl!("unsupported"))))
            }
        };

        if let Some(err) = &self.last_error {
            let message = match err.as_ref() {
                upower::Error::NotAuthorized => fl!("error-not-authorized"),
                other => fl!("error-generic", error = other.to_string()),
            };
            content = content.push(padded_control(text::caption(message)));
        }

        content = content
            .push(padded_control(divider::horizontal::default()).padding([space_xxs, space_s]))
            .push(menu_button(text::body(fl!("power-settings"))).on_press(Message::OpenSettings));

        self.core.applet.popup_container(content).into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

impl BatteryHealth {
    fn charge_limit_controls<'a>(
        &self,
        content: Column<'a, Message, cosmic::Theme>,
        limit: ChargeLimit,
    ) -> Column<'a, Message, cosmic::Theme> {
        let can_toggle = !self.pending && self.client.is_some();
        let description = match (limit.enabled, limit.start, limit.end) {
            (false, ..) => fl!("limit-off-desc"),
            (true, Some(start), Some(end)) if start < end => {
                fl!("limit-on-desc", start = start, end = end)
            }
            (true, _, Some(end)) => fl!("limit-on-desc-end", end = end),
            (true, _, None) => fl!("limit-on-desc-generic"),
        };

        content
            .push(padded_control(
                toggler(limit.enabled)
                    .on_toggle_maybe(can_toggle.then_some(Message::SetChargeLimit))
                    .label(fl!("preserve-health"))
                    .text_size(14)
                    .width(Length::Fill),
            ))
            .push(padded_control(text::caption(description)))
    }

    fn toggle_popup(&mut self) -> Task<cosmic::Action<Message>> {
        if let Some(id) = self.popup.take() {
            return destroy_popup(id);
        }
        self.last_error = None;

        surface::surface_task(surface::action::app_popup::<Self>(
            |_| surface::action::LiveSettings::default(),
            |app| {
                let id = Id::unique();
                app.popup = Some(id);
                app.core.applet.get_popup_settings(
                    app.core.main_window_id().expect("applet has a main window"),
                    id,
                    None,
                    None,
                    None,
                )
            },
            None,
        ))
    }

    fn set_charge_limit(&mut self, enabled: bool) -> Task<cosmic::Action<Message>> {
        let Some(client) = self.client.clone() else {
            return Task::none();
        };
        self.pending = true;
        self.last_error = None;
        // Optimistic: reflect the choice now; the UPower watch confirms it.
        self.availability = self.availability.map(|a| a.with_enabled(enabled));

        Task::perform(
            async move { client.set_charge_limit(enabled).await },
            |result| cosmic::Action::App(Message::ChargeLimitSet(result.map_err(Arc::new))),
        )
    }

    fn refresh(&self) -> Task<cosmic::Action<Message>> {
        let Some(client) = self.client.clone() else {
            return Task::none();
        };
        Task::perform(async move { client.availability().await }, |availability| {
            cosmic::Action::App(Message::AvailabilityChanged(availability))
        })
    }
}

/// Opens COSMIC Settings on the "Power & Battery" page.
fn open_power_settings() -> Task<cosmic::Action<Message>> {
    Task::future(async {
        let status = tokio::process::Command::new("cosmic-settings")
            .arg("power")
            .status()
            .await;
        if let Err(err) = status {
            tracing::warn!(%err, "failed to launch cosmic-settings");
        }
    })
    .discard()
}
