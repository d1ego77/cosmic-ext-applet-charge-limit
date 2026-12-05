# cosmic-ext-applet-charge-limit

A **COSMIC** panel applet that turns UPower's **battery charge limit** on or off ("Preserve battery health").
It is the same switch GNOME Settings has offered since GNOME 48.

![The applet popup: a "Preserve battery health" switch with its description and a link to the power settings](docs/screenshot.png)

COSMIC's built-in battery applet can only limit charging through `system76-power`, so on most laptops and
distributions the option never appears. This applet talks to UPower directly. It works on any distribution with
a recent UPower and a laptop whose kernel driver supports charge thresholds.

- If UPower or the laptop does not support a charge limit, the applet says so and hides the switch.
- It updates live when the limit is changed elsewhere (GNOME, `busctl`, another applet), when a battery appears
  or disappears, and when the UPower service restarts.
- It does not need root. UPower guards the call with the polkit action
  `org.freedesktop.UPower.enable-charging-limit`, which active local sessions are allowed by default.
- The interface is available in English and Spanish (Fluent) and follows the desktop language.

## How GNOME does it, and how this applet does it

GNOME (`gnome-control-center/panels/power/cc-power-panel.c`):

1. Goes through the UPower devices and keeps those of type `Battery` with `PowerSupply = true`.
2. Shows the "Battery Charging" section if **any** battery has `ChargeThresholdSupported = true`. The option
   is on if **any** battery has `ChargeThresholdEnabled = true`.
3. When the option changes, calls `org.freedesktop.UPower.Device.EnableChargeThreshold(b)` on **every**
   supported battery.

This applet follows exactly the same rules (`src/upower/model.rs` and `src/upower/mod.rs`). It also shows the
start and end percentages that UPower reports (`ChargeStartThreshold` / `ChargeEndThreshold`).

> UPower does not let you choose the percentage over D-Bus; it can only turn the limit on or off. The system sets
> the values (through hwdb/udev, or UPower's defaults; on a ThinkPad they are usually 75% and 80%).

## Requirements

| Component | Version |
|---|---|
| COSMIC (panel) | Epoch 1 or later |
| UPower | ≥ 1.90.5 (charge threshold API) |
| Kernel | A driver that exposes `charge_control_end_threshold` (ThinkPad, ASUS, Dell, Huawei, LG, MSI, Framework, System76…) |
| Rust | ≥ 1.93 (required by `libcosmic`) |

To check whether your laptop is supported:

```sh
upower -i $(upower -e | grep -m1 battery) | grep charge-
```

Look for `charge-threshold-supported: yes`.

### Build dependencies

Fedora:

```sh
sudo dnf install just libxkbcommon-devel wayland-devel
```

Debian, Ubuntu or Pop!_OS:

```sh
sudo apt install just libxkbcommon-dev libwayland-dev pkg-config
```

Install Rust with [rustup](https://rustup.rs), because distribution packages are usually too old.

## Build and install

```sh
git clone https://github.com/d1ego77/cosmic-ext-applet-charge-limit
cd cosmic-ext-applet-charge-limit
just                               # release build
sudo just install                  # installs into /usr
# or, without root (needs ~/.local/bin in the session PATH):
just prefix=$HOME/.local install
```

Then open **Settings → Desktop → Panel → Configure panel applets** and add **Charge Limit**.

To uninstall, run `sudo just uninstall`, or pass the same `prefix` you installed with.

The first build takes a few minutes because `libcosmic` is a large dependency.

## Development

```sh
just check      # rustfmt --check + clippy pedantic (-D warnings) + unit tests
just run        # run the applet outside the panel, with debug logs

# Tests against the machine's real UPower. They change the charge limit and then restore it:
cargo test -- --ignored --test-threads=1
```

### Layout

```
src/
├── main.rs            # tracing, i18n and applet startup
├── app.rs             # cosmic::Application: panel icon, popup and messages
├── localize.rs        # Fluent (i18n-embed) + fl! macro
└── upower/
    ├── mod.rs         # Client (read and write) and watch(): D-Bus change stream
    ├── model.rs       # pure logic and its unit tests
    └── proxy.rs       # zbus proxies for org.freedesktop.UPower(.Device)
data/                  # applet .desktop entry, metainfo and symbolic icons
i18n/{en,es}/          # translations
```

### Design notes

- **Own zbus proxies** instead of `upower_dbus` / `upower-zbus`. In `pop-os/dbus-settings-bindings`,
  `EnableChargeThreshold` is declared as a signal instead of a method, and the applet needs only one method and
  six properties.
- **One `GetAll` call per device.** On an older UPower that lacks the `ChargeThreshold*` properties, the applet
  reports "not supported" instead of failing.
- **Filtered signals.** UPower emits `PropertiesChanged` every few seconds (percentage, energy…). The applet only
  reads the state again when a `Charge*`, `Type`, `PowerSupply` or `IsPresent` property changes.
- **Immediate feedback.** The switch flips as soon as you click it and stays locked until UPower answers. If the
  call fails (for example, polkit denies it), the applet shows the error and goes back to the real state.

## Application ID

`io.github.d1ego77.CosmicExtAppletChargeLimit`

## License

GPL-3.0-only, the same as `cosmic-applets`.
