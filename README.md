# MOONDROP Hub Desktop (Rust + GPUI)

A standalone, pure-native Rust desktop application for configuring **MOONDROP Rays** and MOONDROP USB-HID audio devices (`0x35D8`) without a browser or WebView runtime.

Built with **Rust**, **GPUI (`gpui-kit`)**, **`tray-icon`**, and a native OS-level **USB-HID backend (`hidapi`)**, featuring a dark-themed 4-view main window and a frameless **GPUI System Tray Popover** for one-click hardware EQ switching, **8-band Parametric EQ**, **Auto Game Mode**, DAC Global Gain control, and a live **Tray Icon Editor**.

---

## Key Features

- **100% Native Rust & GPUI (Zero WebView / Zero Browser)**:
  - GPU-accelerated native UI built with `gpui-kit` and direct OS USB-HID communication via `hidapi`—no Chrome, Edge, WebView2, or WebHID permission prompts.
  - Automatically parses Windows USB-HID Report Descriptors (`MI_03` vs `MI_04`) to select the bi-directional DSP/EQ control interface (`Report ID 75` / `0x4B`, 64-byte output packets) with reliable read/write framing.
- **Presets & Global Gain View**:
  - Instant hardware EQ preset switching persisted to device flash (`Default Tuning`, `Music & Rhythm`, `Triple-A Cinema`, `FPS Footsteps I`, `FPS Tactical II`, and `Custom PEQ`).
  - Live DAC Global Gain control (`-18.0 dB` to `0.0 dB` in Q8 fixed-point format) with quick-set buttons and live USB-HID device/firmware status telemetry.
- **Native 8-Band Parametric EQ View**:
  - Full 8-band PEQ editor (`Peaking`, `Low Shelf`, `High Shelf`) with per-band frequency (`20–20000 Hz`), gain (`-15.0` to `+15.0 dB`), Q factor (`0.1–20.0`), and global Pre-Gain (`-12.0` to `+12.0 dB`).
  - Real-time 96 kHz Q30 biquad IIR coefficient engine (`[b0, b1, b2, -a1, -a2]`) with a live frequency response curve plot, device readback, and flash save.
- **Auto Game Mode View**:
  - Native Win32 process & foreground-window watcher (`Toolhelp32Snapshot` + `GetForegroundWindow`) that detects when a game launches (27 built-in rules including CS2, VALORANT, Apex Legends, Overwatch 2, osu!, Cyberpunk 2077, Elden Ring, Black Myth: Wukong, etc.), automatically switches your Moondrop Rays to the mapped EQ preset, and reverts to `Default Tuning` when the game closes.
  - Supports adding/editing/removing custom `.exe` rules or picking directly from currently running processes.
- **Settings & Live Tray Icon Editor View**:
  - **Start with Windows (`--minimized`)**: One-click Registry autostart toggle (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`) so MOONDROP Hub Desktop and Auto Game Mode launch silently in the system tray at login.
  - **Lightweight Mode**: Keep MOONDROP Hub running in the system tray when closing the main window.
  - **Live 64×64 RGBA Tray Icon Editor**: Customize badge shape, glyph, and accent color with real-time system tray icon updates persisted across restarts.
- **Compact GPUI System Tray Popover**:
  - Frameless 340×480 quick-switch popover opened from the Windows system tray for instant preset switching, global gain adjustment, Auto Game Mode status, and opening the full window.

---

## Supported Hardware

- **Primary Device**: **MOONDROP Rays** (`VID: 0x35D8`, `PID: 0x011B`, `Report ID: 75` / `0x4B`)
- **All MOONDROP USB-HID Devices (`VID: 0x35D8`)**:
  - FreeDSP Pro, Dusk-SP, Marigold, Chu II DSP, Quark2, Echo-A, Echo-B, Dawn Pro 2, MoonRiver 3, Mays, Rays, Pokopoko, Pill, Old Fashioned, FreeDSP Mini, Nice Buds, Pavane, DarkSaber

---

## Project Structure

```text
├── package.json                       # Convenience Cargo scripts (dev, test, lint, build)
└── src-gpui/
    ├── Cargo.toml                     # Crate manifest (gpui-kit, tray-icon, hidapi, windows-sys, serde, thiserror)
    └── src/
        ├── main.rs                    # GPUI entry point, window lifecycle, tray polling, background game watcher
        ├── lib.rs                     # Module exports for backend and UI
        ├── state.rs                   # Thread-safe AppBackend, PresetMeta catalog, and shared state helpers
        ├── hid.rs                     # USB-HID descriptor parser, framing engine, and hardware EQ/Gain/PEQ API
        ├── peq.rs                     # 8-band 96 kHz Q30 biquad PEQ engine, curve evaluator, and HID codec
        ├── game_detector.rs           # Native Windows foreground/process watcher and game-mode-config.json store
        ├── autostart.rs               # Windows Registry Run key manager & --minimized CLI detection
        ├── icon.rs                    # Procedural 64×64 RGBA icon renderer and custom-tray-icon.rgba store
        ├── paths.rs                   # %APPDATA%\com.moondroplab.hub\ path resolution
        ├── tray.rs                    # Native Windows tray-icon wrapper and event bridge
        ├── error.rs                   # Structured HidError definitions
        └── ui/
            ├── mod.rs                 # Theme tokens, NavTab, and MoondropAppView root shell
            ├── presets_view.rs        # Presets & Global Gain view
            ├── peq_view.rs            # 8-band Parametric EQ editor and live response curve plot
            ├── game_mode_view.rs      # Auto Game Mode controls, rule list, and running-process picker
            ├── settings_view.rs       # Autostart, Lightweight Mode, and live Tray Icon Editor view
            └── tray_popover.rs        # Compact 340×480 GPUI quick-switch tray popover
```

---

## Development & Building from Source

### Prerequisites
- **Rust & Cargo** (1.100+ / edition 2021)
- **Windows 10/11 SDK** (MSVC toolchain)

### Commands

```bash
# Run in development mode
cargo run --manifest-path src-gpui/Cargo.toml

# Run all unit tests
cargo test --manifest-path src-gpui/Cargo.toml

# Run Clippy with warnings denied
cargo clippy --manifest-path src-gpui/Cargo.toml --all-targets -- -D warnings

# Build release binary (src-gpui/target/release/moondrop-hub.exe)
cargo build --manifest-path src-gpui/Cargo.toml --release
```

### Windows installer

```bash
winget install JRSoftware.InnoSetup   # once
npm run installer
```

This builds a self-contained release exe and packs it into `src-gpui/target/installer/MOONDROP-Hub-Desktop-<version>-Setup.exe`. It installs per user without administrator rights, and uninstalling keeps your presets and settings.

### Releasing an update

Installed copies look for updates in this repository's GitHub Releases. To publish one:

1. Raise `version` in `src-gpui/Cargo.toml` and run `npm run installer`.
2. Create a release tagged `v<version>` and attach `MOONDROP-Hub-Desktop-<version>-Setup.exe` without renaming it.

The app checks the download against the SHA-256 that GitHub publishes for the file. Pre-releases are ignored.

Equivalent npm wrapper scripts are also available via `package.json`: `npm run dev`, `npm test`, `npm run lint`, and `npm run build`.

---

## User Configuration Storage

Settings are persisted automatically under `%APPDATA%\com.moondroplab.hub\`:
- `game-mode-config.json` — Auto Game Mode enabled state and custom `.exe` → EQ preset rules.
- `custom-tray-icon.rgba` — Custom 64×64 RGBA tray icon created in the Tray Icon Editor.
