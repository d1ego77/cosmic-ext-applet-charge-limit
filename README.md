# cosmic-ext-applet-charge-limit

Applet para el panel de **COSMIC** que activa o desactiva el **límite de carga de la batería** de UPower
("Preservar la salud de la batería"). Es el mismo interruptor que tiene GNOME Settings desde GNOME 48 en Fedora.

![Popup del applet: interruptor "Preserve battery health" con su descripción y acceso a la configuración de energía](docs/screenshot.png)

- Si UPower o la laptop no lo soportan, el applet lo indica y no muestra el interruptor.
- Reacciona en vivo a cambios hechos desde fuera (GNOME, `busctl`, otro applet), a baterías que aparecen o
  desaparecen, y a reinicios del servicio UPower.
- No necesita root. UPower lo protege con la acción polkit `org.freedesktop.UPower.enable-charging-limit`,
  que se permite por defecto en la sesión local activa.
- Interfaz en inglés y español (Fluent), según el idioma del escritorio.

## Cómo lo hace GNOME y cómo lo hace este applet

GNOME (`gnome-control-center/panels/power/cc-power-panel.c`):

1. Recorre los dispositivos de UPower y se queda con los de tipo `Battery` que tienen `PowerSupply = true`.
2. Muestra la sección "Carga de la batería" si **alguna** batería tiene `ChargeThresholdSupported = true`.
   La opción aparece activada si **alguna** tiene `ChargeThresholdEnabled = true`.
3. Al cambiarla, llama a `org.freedesktop.UPower.Device.EnableChargeThreshold(b)` en **cada** batería compatible.

Este applet sigue exactamente esas reglas (`src/upower/model.rs` y `src/upower/mod.rs`). Muestra además los
porcentajes de inicio y fin que expone UPower (`ChargeStartThreshold` / `ChargeEndThreshold`).

> UPower no permite elegir el porcentaje por D-Bus, solo activar o desactivar el límite. Los valores los decide
> el sistema (hwdb/udev o el valor por defecto de UPower; en un ThinkPad suelen ser 75 % y 80 %).

## Requisitos

| Componente | Versión |
|---|---|
| COSMIC (panel) | Epoch 1 o posterior |
| UPower | ≥ 1.90.5 (API de umbrales de carga) |
| Kernel | Un driver que exponga `charge_control_end_threshold` (ThinkPad, ASUS, Dell, Huawei, LG, MSI, Framework, System76…) |
| Rust | ≥ 1.93 (lo exige `libcosmic`) |

Dependencias de compilación en Fedora: `sudo dnf install just libxkbcommon-devel wayland-devel`.

Para comprobar si tu equipo lo soporta:

```sh
upower -i $(upower -e | grep -m1 battery) | grep charge-
```

## Compilar e instalar

```sh
just                          # build release
sudo just install             # instala en /usr
# o, sin root:
just prefix=$HOME/.local install
```

Luego, en **Configuración → Escritorio → Panel → Configurar applets**, añade **"Límite de carga"**.

Desinstalar: `sudo just uninstall` (o con el mismo `prefix` que usaste para instalar).

## Desarrollo

```sh
just check      # rustfmt --check + clippy pedantic (-D warnings) + tests
just run        # ejecuta el applet fuera del panel con logs de debug

# Tests contra el UPower real del equipo. Cambian el límite de carga y luego lo restauran:
cargo test -- --ignored --test-threads=1
```

### Estructura

```
src/
├── main.rs            # tracing, i18n y arranque del applet
├── app.rs             # cosmic::Application: icono del panel, popup y mensajes
├── localize.rs        # Fluent (i18n-embed) + macro fl!
└── upower/
    ├── mod.rs         # Client (lectura y escritura) y watch(): stream de cambios por D-Bus
    ├── model.rs       # lógica pura y sus tests unitarios
    └── proxy.rs       # proxies zbus de org.freedesktop.UPower(.Device)
data/                  # .desktop del applet, metainfo e iconos simbólicos
i18n/{en,es}/          # traducciones
```

Decisiones:

- **Proxies zbus propios** en lugar de `upower_dbus` / `upower-zbus`. En `pop-os/dbus-settings-bindings`,
  `EnableChargeThreshold` está declarado como señal en vez de método, y además solo necesitamos 1 método y
  6 propiedades.
- **Las propiedades se leen con una sola llamada `GetAll` por dispositivo.** En un UPower antiguo, si faltan las
  propiedades `ChargeThreshold*`, el applet entiende "no soportado" en lugar de fallar.
- **Las señales se filtran:** UPower emite `PropertiesChanged` cada pocos segundos (porcentaje, energía…).
  Solo se vuelve a consultar el estado si cambia una propiedad `Charge*`, `Type`, `PowerSupply` o `IsPresent`.
- **La interfaz responde al instante:** el interruptor cambia en cuanto lo pulsas y se bloquea hasta que llega la
  respuesta. Si falla (por ejemplo, polkit lo deniega), muestra el error y vuelve al estado real.

## Identificador de la aplicación

App ID: `io.github.d1ego77.CosmicExtAppletChargeLimit`. Repositorio: <https://github.com/d1ego77/cosmic-ext-applet-charge-limit>.

## Licencia

GPL-3.0-only, la misma que `cosmic-applets`.
