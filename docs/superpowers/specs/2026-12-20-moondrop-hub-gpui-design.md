# MOONDROP Hub Desktop (GPUI + `gpui-kit`) — Design Spec

## 1. Intent & Why
Replace the Tauri v2 + WebView2 desktop shell in `src-tauri` with a pure-native Rust desktop application built on **GPUI** and **`gpui-kit` (`1.0.0`)**. Removing Tauri and WebView2 eliminates browser runtime overhead, IPC/JS-bridge complexity, and HTML/CSS duplication between the main window and system tray popover, delivering a fast, single-binary native Rust desktop experience for MOONDROP USB-HID audio devices.

## 2. Goals, Non-Goals & Anti-Goals
- **Goals:**
  - Replace `src-tauri` with a `src-gpui` Rust crate powered by `gpui-kit = "1.0.0"` and `tray-icon`.
  - Reuse and decouple the proven native backend (`hid.rs`, `game_detector.rs`, `autostart.rs`, `error.rs`) so zero Tauri dependencies remain.
  - Preserve 100% compatibility with existing `%APPDATA%\com.moondroplab.hub\` persisted files (`game-mode-config.json`, `custom-tray-icon.rgba`) and the Windows Run-key autostart entry (`MOONDROPHubDesktop` with `--minimized`).
  - Provide a dark-themed native main window with four views:
    1. **Presets & Gain**: Live device status (product name, VID/PID, firmware version), one-click hardware EQ preset cards (`Default Tuning`, `Music & Rhythm`, `Triple-A Cinema`, `FPS Footsteps I`, `FPS Tactical II`), and DAC Global Gain slider (`-18.0` to `0.0 dB`) with `-12 / -6 / -3 / 0 dB` quick buttons.
    2. **Parametric EQ**: Direct 8-band hardware PEQ editor over USB-HID (`EQ_UPDATE` `0x09`, `EQ_COEFF` `0x0A`, `PRE_GAIN` `0x23`, `EQ_SAVE_FLASH` `0x01`) with Q30 biquad IIR coefficient generation (96 kHz), frequency/Q/gain/filter-type controls, and a live frequency response curve plot.
    3. **Auto Game Mode**: Enable/revert toggles, live detected-game pill, searchable game rule list, running-process picker, add/edit/delete rule form, and reset-to-defaults.
    4. **Settings & Tray Icon**: Start with Windows (`--minimized`), Lightweight Mode (closing main window hides to tray), and custom 64×64 RGBA tray icon generator/reset controls.
  - Provide a native Windows system tray icon (`tray-icon`) that toggles a GPUI quick-switch popover window (Presets, Auto Game status, Global Gain, Open Main Window, Quit).
- **Non-Goals:**
  - Re-implementing the dumped web app's cloud account login, Yuki AI chat, AutoEQ WASM optimizer, or `USB20` bootloader firmware flasher.
  - Embedding WebView2 / `gpui-webview`.
- **Anti-Goals:**
  - Leaving broken Tauri references, dead `src-bridge/`/`tauri.conf.json` dependencies in the build path, or regressing hardware USB-HID framing (`Report ID 75`, 64-byte output report padding, `MI_03` vs `MI_04` descriptor selection).

## 3. Approaches Considered

| Approach | Description | Trade-offs |
| :--- | :--- | :--- |
| **1. Pure-Native `gpui-kit` (Picked)** | Replace `src-tauri` with `src-gpui` using `gpui-kit = "1.0.0"` and `tray-icon`. Implement the 4-view main window (Presets & Gain, Parametric EQ, Auto Game Mode, Settings & Tray Icon) and the tray popover natively in GPUI. | Zero WebView2 overhead, unified Rust codebase, instant startup and GPU rendering. Does not include the dumped Vue app's AutoEQ WASM or cloud account features. |
| **2. Hybrid `gpui-kit` + `gpui-webview`** | Use `gpui-kit` for the shell and tray popover while embedding `dump/` inside `gpui-webview` (Wry) with a rewritten `navigator.hid` bridge. | Retains 100% of the dumped web app, but still requires WebView2, keeps the JS/WASM bundle and bridge maintenance burden, and suffers native-webview overlay z-ordering constraints. |

**Decision:** Picked **Approach 1 (Pure-Native `gpui-kit`)**, replacing `src-tauri` with `src-gpui`.

## 4. Constraints & Protocol Invariants
- **Toolchain & Core Crates:** Rust `edition = "2021"`, `gpui-kit = "1.0.0"`, `tray-icon = "0.28"`, `hidapi = "2.6"`, `windows-sys = "0.61"`, `serde = "1"`, `serde_json = "1"`, `thiserror = "2"`.
- **App Data Directory:** `%APPDATA%\com.moondroplab.hub\` (exact path compatibility with `game-mode-config.json` and `custom-tray-icon.rgba`).
- **USB-HID Framing (MOONDROP Rays `0x35D8:0x011B` & `0x35D8` devices):**
  - Report ID `75` (`0x4B`), 64-byte output report (`[report_id, ...63-byte padded payload]`), descriptor scoring prefers `MI_03` bi-directional `0x4B` over `MI_04` input-only media keys.
  - Global Gain (`DAC_OFFSET` `0x03`, `OFFSET_SAVE_FLASH` `0x04`): Q8 `i16` LE (`round(db * 256.0)`), clamped `[-18.0, 0.0]` dB.
  - Pre-Gain (`PRE_GAIN` `0x23`, `OFFSET_SAVE_FLASH` `0x04`): Q8 `i16` LE, clamped `[-12.0, 12.0]` dB.
  - Active Preset (`EQ_ACTIVE` `0x0F`, `EQ_SAVE_FLASH` `0x01`): indices `0` (Default), `1` (Music & Rhythm), `2` (Triple-A Cinema), `3` (FPS Footsteps I), `4` (FPS Tactical II), `7` (Custom PEQ on Rays).
  - Parametric EQ (`EQ_UPDATE` `0x09`, `EQ_COEFF` `0x0A`): 8 bands (`0..8`), 96 kHz biquad IIR coefficients `[b0, b1, b2, -a1, -a2]` in Q30 `i32` LE (`2^30 = 1_073_741_824`), 33-byte write payload (`[0, band_idx, 0, 0, ...20B_iir, freq_u16_le, q_q8_i16_le, gain_q8_i16_le, filter_type_u8, 0, peq_index]`), read query `[0x80, 0x09, 2, 0, band_idx]` with band parameters starting at byte offset `27`. Filter types: `0=Disabled, 1=LowShelf, 2=Peaking, 3=HighShelf, 4=LowPass, 5=HighPass`.
- **Windows Integration:** `windows_subsystem = "windows"` in release builds; `--minimized` / `-m` starts hidden in tray with Lightweight Mode enabled; closing main window in Lightweight Mode hides instead of quitting.

## 5. What's Left to the Builder
- Exact visual spacing, typography scale, and `gpui-kit` component composition details inside the four main views and tray popover.
- Packaging/build script updates in `package.json` and `README.md` to build and test `src-gpui` instead of `src-tauri`.
