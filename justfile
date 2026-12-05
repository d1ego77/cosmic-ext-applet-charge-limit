name := 'cosmic-ext-applet-charge-limit'
appid := 'io.github.d1ego77.CosmicExtAppletChargeLimit'

rootdir := ''
prefix := '/usr'
base-dir := absolute_path(clean(rootdir / prefix))
bin-dst := base-dir / 'bin' / name
desktop-dst := base-dir / 'share' / 'applications' / appid + '.desktop'
metainfo-dst := base-dir / 'share' / 'metainfo' / appid + '.metainfo.xml'
icons-dst := base-dir / 'share' / 'icons' / 'hicolor' / 'scalable'
targetdir := env('CARGO_TARGET_DIR', 'target')

default: build-release

# Compile with the debug profile
build-debug *args:
    cargo build {{ args }}

# Compile with the release profile
build-release *args: (build-debug '--release' args)

# Format check, clippy (pedantic) and unit tests
check:
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test

# Run the applet outside the panel, with debug logs
run *args:
    RUST_LOG=cosmic_ext_applet_charge_limit=debug cargo run {{ args }}

# Install into the system (`sudo just install`, or `just prefix=$HOME/.local install`)
install:
    install -Dm0755 {{ targetdir }}/release/{{ name }} {{ bin-dst }}
    install -Dm0644 data/{{ appid }}.desktop {{ desktop-dst }}
    install -Dm0644 data/{{ appid }}.metainfo.xml {{ metainfo-dst }}
    install -Dm0644 data/icons/scalable/apps/{{ appid }}.svg {{ icons-dst }}/apps/{{ appid }}.svg
    install -Dm0644 data/icons/scalable/apps/{{ appid }}-symbolic.svg {{ icons-dst }}/apps/{{ appid }}-symbolic.svg
    install -Dm0644 data/icons/scalable/status/{{ appid }}-on-symbolic.svg {{ icons-dst }}/status/{{ appid }}-on-symbolic.svg
    install -Dm0644 data/icons/scalable/status/{{ appid }}-off-symbolic.svg {{ icons-dst }}/status/{{ appid }}-off-symbolic.svg

# Remove everything `install` put in place
uninstall:
    rm -f {{ bin-dst }} {{ desktop-dst }} {{ metainfo-dst }}
    rm -f {{ icons-dst }}/apps/{{ appid }}.svg {{ icons-dst }}/apps/{{ appid }}-symbolic.svg
    rm -f {{ icons-dst }}/status/{{ appid }}-on-symbolic.svg {{ icons-dst }}/status/{{ appid }}-off-symbolic.svg

clean:
    cargo clean
