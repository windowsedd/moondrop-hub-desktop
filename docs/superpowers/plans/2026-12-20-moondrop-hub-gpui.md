# MOONDROP Hub Desktop (`src-tauri` → `src-gpui` with `gpui-kit`) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace `src-tauri` (Tauri v2 + WebView2) with a pure-native Rust desktop application in `src-gpui` built on `gpui-kit = "1.0.0"` and `tray-icon`, providing native Presets & Gain, 8-band Parametric EQ, Auto Game Mode, Settings & Tray Icon customization, and a GPUI quick-switch system tray popover.

**Architecture:** Extract and decouple the existing USB-HID (`hidapi`), Windows process/foreground watcher (`windows-sys`), and autostart modules from Tauri into pure Rust modules inside `src-gpui`, add a 96 kHz Q30 biquad PEQ engine and 64×64 RGBA icon renderer, and wrap them in a thread-safe `AppBackend`. Build a dark-themed 4-view GPUI main window and frameless quick-switch tray popover using `gpui-kit` components bridged to a native `tray-icon` instance.

**Tech Stack:** Rust (`edition = "2021"`, `rustc 1.100+`), `gpui-kit = "1.0.0"`, `tray-icon = "0.28"`, `hidapi = "2.6"`, `windows-sys = "0.61"`, `serde = "1"`, `serde_json = "1"`, `thiserror = "2"`.

**Spec:** `docs/superpowers/specs/2026-12-20-moondrop-hub-gpui-design.md`

## Global Constraints

- Crate location: `src-gpui/` (replaces `src-tauri/` completely in Task 7; zero `tauri` dependencies anywhere in `src-gpui`).
- Core dependencies: `gpui-kit = "1.0.0"`, `tray-icon = "0.28"`, `hidapi = "2.6"`, `windows-sys = "0.61"`, `serde = "1"`, `serde_json = "1"`, `thiserror = "2"`.
- Persisted user data directory: `%APPDATA%\com.moondroplab.hub\` containing `game-mode-config.json` and `custom-tray-icon.rgba` (8-byte LE `width: u32, height: u32` header followed by `width * height * 4` RGBA bytes).
- Windows Registry autostart key: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value name `MOONDROPHubDesktop`, command format `"<exe_path>" --minimized`.
- USB-HID framing invariants: Vendor ID `0x35D8`, Rays PID `0x011B`, Report ID `75` (`0x4B`), 64-byte output report (`[report_id, ...63-byte padded payload]`), descriptor scoring prefers bi-directional `0x4B` (`MI_03`) over input-only consumer keys (`MI_04`).
- Hardware commands: `EQ_SAVE_FLASH = 0x01`, `DAC_OFFSET = 0x03`, `OFFSET_SAVE_FLASH = 0x04`, `EQ_UPDATE = 0x09`, `EQ_COEFF = 0x0A`, `FIRMWARE_VERSION = 0x0C`, `EQ_ACTIVE = 0x0F`, `PRE_GAIN = 0x23`; `OP_WRITE = 0x01`, `OP_READ = 0x80`.
- Preset indices: `0` (Default Tuning), `1` (Music & Rhythm), `2` (Triple-A Cinema), `3` (FPS Footsteps I), `4` (FPS Tactical II), `7` (Custom PEQ on Rays).
- Global Gain clamped to `[-18.0, 0.0]` dB (Q8 `i16` LE); Pre-Gain clamped to `[-12.0, 12.0]` dB (Q8 `i16` LE).
- PEQ bands: 8 bands (`0..8`), 96 kHz sample rate, Q30 (`2^30 = 1_073_741_824`) biquad coefficients `[b0, b1, b2, -a1, -a2]` as 5× `i32` LE (`20` bytes), 33-byte write payload, read parameters at offset `27`.
- Windows subsystem: `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` in `src-gpui/src/main.rs`; `--minimized` / `-m` starts hidden in tray with Lightweight Mode enabled.

## Review Focus

1. **Corrupted or malformed `custom-tray-icon.rgba`** (truncated `< 8` bytes, `0×0` dimensions, `u32` overflow, or mismatched RGBA byte count) -> `icon::load_custom_icon` returns `None` and falls back cleanly to default crescent icon (tested in Task 4).
2. **Invalid or extreme PEQ parameters** (`freq = 0` or `>= 48000`, `q <= 0.0`, `NaN`/`Inf`, extreme gain) -> `PeqBand::sanitized()` clamps to safe DSP bounds (`freq: 20..=20000`, `q: 0.1..=20.0`, `gain: -15.0..=15.0`) and `compute_biquad_q30` never produces NaN/overflow (tested in Task 2).
3. **No USB device connected during status/write calls** -> `HidManager::get_status` returns `connected: false` with safe defaults, and write operations return `Err(HidError::DeviceNotFound)` without panicking (tested in Task 3).
4. **Corrupted or unreadable `game-mode-config.json` and empty/path-qualified `.exe` rule inputs** -> `load_game_mode_config_from` falls back to `GameModeConfig::default()`, and empty `.exe` names are rejected cleanly while paths/mixed-case normalize to lowercase `<name>.exe` (tested in Task 4).
5. **Duplicate case-variant rules and repeated 2-second game-detector polls** -> rule upsert deduplicates case-insensitively and `GameWatcherState::evaluate_processes` returns `None` on consecutive polls for the same active game to avoid redundant flash writes (tested in Task 4).

## File Structure

- `src-gpui/Cargo.toml` — Crate manifest with `gpui-kit = "1.0.0"`, `tray-icon = "0.28"`, `hidapi = "2.6"`, `windows-sys = "0.61"`, `serde`, `serde_json`, `thiserror`.
- `src-gpui/src/lib.rs` — Module exports for backend and UI.
- `src-gpui/src/error.rs` — `HidError` enum.
- `src-gpui/src/paths.rs` — `%APPDATA%\com.moondroplab.hub\` resolution and file path helpers.
- `src-gpui/src/autostart.rs` — Windows Run-key management and `--minimized` CLI argument detection.
- `src-gpui/src/peq.rs` — PEQ types, 96 kHz Q30 biquad IIR math, response curve evaluator, and HID `EQ_UPDATE` / `EQ_COEFF` packet encode/decode.
- `src-gpui/src/hid.rs` — Pure-Rust `HidManager` (descriptor parser, interface scoring, status/preset/gain/pre-gain/PEQ HID commands).
- `src-gpui/src/game_detector.rs` — Win32 foreground/process watcher, default 27-game rule list, and `game-mode-config.json` persistence.
- `src-gpui/src/icon.rs` — Procedural 64×64 RGBA icon renderer (default crescent + custom shapes/glyphs/colors) and `custom-tray-icon.rgba` persistence.
- `src-gpui/src/state.rs` — Thread-safe `AppBackend`, `PresetMeta` catalog, and shared state mutation helpers.
- `src-gpui/src/tray.rs` — Native Windows `tray-icon` wrapper, dynamic RGBA icon updates, and click/menu event bridge.
- `src-gpui/src/ui/mod.rs` — Theme tokens, `NavTab`, and `MoondropAppView` root shell (sidebar + device status bar + active view).
- `src-gpui/src/ui/presets_view.rs` — Presets & Global Gain view.
- `src-gpui/src/ui/peq_view.rs` — 8-band Parametric EQ editor and live frequency response curve plot.
- `src-gpui/src/ui/game_mode_view.rs` — Auto Game Mode controls, rule list, running-process picker, and rule editor.
- `src-gpui/src/ui/settings_view.rs` — Start with Windows, Lightweight Mode, and live Tray Icon Editor view.
- `src-gpui/src/ui/tray_popover.rs` — Compact 340×480 GPUI quick-switch tray popover window.
- `src-gpui/src/main.rs` — GPUI application entry point, window lifecycle, tray event polling, and background game detector thread.

---

### Task 1: Scaffold `src-gpui` Crate with `gpui-kit` and Core Platform Modules

**Files:**
- Create: `src-gpui/Cargo.toml`
- Create: `src-gpui/src/lib.rs`
- Create: `src-gpui/src/error.rs`
- Create: `src-gpui/src/paths.rs`
- Create: `src-gpui/src/autostart.rs`
- Create: `src-gpui/src/main.rs` (minimal placeholder launching `gpui-kit` so the crate compiles immediately)

**Interfaces:**
- Produces:
  - `error::HidError` (variants `HidApi`, `DeviceNotFound`, `DeviceNotOpen`, `StateLockPoisoned`, `InvalidIcon`, `Io`)
  - `paths::app_data_dir() -> Option<PathBuf>`
  - `paths::game_config_path_in(base: &Path) -> PathBuf`
  - `paths::custom_icon_path_in(base: &Path) -> PathBuf`
  - `autostart::{format_autostart_command, has_minimized_arg, is_autostart_enabled, set_autostart_enabled}`

- [ ] **Step 1: Create `src-gpui/Cargo.toml` with `gpui-kit = "1.0.0"` and dependencies**

Configure package `moondrop-hub` (`version = "2.0.0"`, `edition = "2021"`), library `moondrop_hub_gpui`, binary `moondrop-hub`, and dependencies: `gpui-kit = "1.0.0"`, `tray-icon = "0.28"`, `hidapi = "2.6"`, `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `thiserror = "2"`, plus `windows-sys = "0.61"` (under `[target.'cfg(windows)'.dependencies]` with `Win32_Foundation`, `Win32_System_Diagnostics_ToolHelp`, `Win32_System_Registry`, `Win32_System_Threading`, `Win32_UI_WindowsAndMessaging`).

- [ ] **Step 2: Write unit tests for `paths.rs` and `autostart.rs`**

In `src-gpui/src/paths.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn resolves_moondrop_appdata_subpaths() {
        let base = resolve_app_data_dir_from(Some(Path::new(r"C:\Users\demo\AppData\Roaming")));
        assert_eq!(base, PathBuf::from(r"C:\Users\demo\AppData\Roaming\com.moondroplab.hub"));
        assert_eq!(
            game_config_path_in(&base),
            PathBuf::from(r"C:\Users\demo\AppData\Roaming\com.moondroplab.hub\game-mode-config.json")
        );
        assert_eq!(
            custom_icon_path_in(&base),
            PathBuf::from(r"C:\Users\demo\AppData\Roaming\com.moondroplab.hub\custom-tray-icon.rgba")
        );
    }
}
```
Migrate existing unit tests in `src-gpui/src/autostart.rs` (`format_autostart_command_quotes_exe_and_appends_minimized_flag`, `has_minimized_arg_detects_minimized_flags`).

- [ ] **Step 3: Implement `error.rs`, `paths.rs`, `autostart.rs`, `lib.rs`, and minimal `main.rs`**

- `error.rs`: Copy `HidError` from `src-tauri/src/error.rs` and add `Io(#[from] std::io::Error)`.
- `paths.rs`: Implement `APP_DATA_FOLDER = "com.moondroplab.hub"`, `resolve_app_data_dir_from(appdata: Option<&Path>) -> PathBuf`, `app_data_dir() -> Option<PathBuf>` (reading `APPDATA` env var on Windows, falling back to `XDG_CONFIG_HOME` / `HOME`), `game_config_path_in`, and `custom_icon_path_in`.
- `autostart.rs`: Port verbatim from `src-tauri/src/autostart.rs` (already zero Tauri deps).
- `lib.rs`: Export `pub mod autostart; pub mod error; pub mod paths;`.
- `main.rs`: Minimal entry point referencing `gpui_kit::application()` so `gpui-kit` compiles and links cleanly.

- [ ] **Step 4: Run `cargo test` to verify `gpui-kit` installs, compiles, and passes tests**

Run: `cargo test --manifest-path src-gpui/Cargo.toml`
Expected: `gpui-kit 1.0.0` resolves & compiles, all `paths` and `autostart` tests PASS.

- [ ] **Step 5: Commit**

```bash
git add -- src-gpui/Cargo.toml src-gpui/Cargo.lock src-gpui/src/
git commit -m "feat(gpui): scaffold src-gpui crate with gpui-kit and core platform modules"
```

---

### Task 2: Parametric EQ DSP Math, Response Curve & Packet Codec (`peq.rs`)

**Files:**
- Create: `src-gpui/src/peq.rs`
- Modify: `src-gpui/src/lib.rs` (export `pub mod peq;`)

**Interfaces:**
- Produces:
  - `peq::PEQ_SAMPLE_RATE_HZ: f64` (`96_000.0`)
  - `peq::RAYS_PEQ_BAND_COUNT: usize` (`8`)
  - `peq::RAYS_PEQ_INDEX: u8` (`7`)
  - `peq::FilterType` enum (`Disabled = 0`, `LowShelf = 1`, `Peaking = 2`, `HighShelf = 3`, `LowPass = 4`, `HighPass = 5`) with `from_wire(u8) -> Self`, `to_wire(self) -> u8`, `label(self) -> &'static str`
  - `peq::PeqBand { pub frequency: u16, pub q: f32, pub gain: f32, pub filter_type: FilterType }` with `PeqBand::sanitized(&self) -> Self` and `default_flat_bands() -> [PeqBand; 8]`
  - `peq::compute_biquad_q30(band: &PeqBand) -> [i32; 5]`
  - `peq::encode_biquad_bytes(band: &PeqBand) -> [u8; 20]`
  - `peq::build_eq_update_write_cmd(band_idx: u8, band: &PeqBand, peq_index: u8) -> Vec<u8>` (36 bytes: `[0x01, 0x09, 33, ...33B]`)
  - `peq::build_eq_update_read_cmd(band_idx: u8) -> [u8; 5]` (`[0x80, 0x09, 2, 0, band_idx]`)
  - `peq::decode_eq_update_reply(reply: &[u8]) -> Option<PeqBand>` (reads offset `27..34`)
  - `peq::build_enable_all_peq_cmd() -> [u8; 7]` (`[0x01, 0x0A, 4, 0, 0, 0xFF, 0xFF]`)
  - `peq::evaluate_response_curve_db(bands: &[PeqBand], pre_gain_db: f32, frequencies: &[f64]) -> Vec<f32>`

- [ ] **Step 1: Write failing unit tests in `src-gpui/src/peq.rs`**

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_filter_produces_zero_q30_coefficients() {
        let band = PeqBand { frequency: 1000, q: 1.0, gain: 3.0, filter_type: FilterType::Disabled };
        assert_eq!(compute_biquad_q30(&band), [0, 0, 0, 0, 0]);
    }

    #[test]
    fn peaking_zero_gain_is_unity_passthrough_in_q30() {
        let band = PeqBand { frequency: 1000, q: 1.0, gain: 0.0, filter_type: FilterType::Peaking };
        let c = compute_biquad_q30(&band);
        // At 0 dB gain, b0 == 1.0 (Q30 = 1_073_741_824), b1 == -a1, b2 == -a2
        assert_eq!(c[0], 1_073_741_824);
        assert_eq!(c[1], -c[3]);
        assert_eq!(c[2], -c[4]);
    }

    #[test]
    fn eq_update_write_cmd_round_trips_through_reply_decoder() {
        let band = PeqBand { frequency: 2500, q: 1.4, gain: -3.5, filter_type: FilterType::Peaking };
        let cmd = build_eq_update_write_cmd(3, &band, RAYS_PEQ_INDEX);
        assert_eq!(cmd.len(), 36);
        assert_eq!(&cmd[0..5], &[0x01, 0x09, 33, 0, 3]);
        assert_eq!(cmd[35], RAYS_PEQ_INDEX);
        // Reply layout mirrors write payload starting at byte 27
        let decoded = decode_eq_update_reply(&cmd).expect("valid reply");
        assert_eq!(decoded.frequency, 2500);
        assert!((decoded.q - 1.4).abs() <= 0.1);
        assert!((decoded.gain - (-3.5)).abs() <= 0.1);
        assert_eq!(decoded.filter_type, FilterType::Peaking);
    }

    #[test]
    fn sanitized_clamps_invalid_and_nan_band_parameters() {
        let bad = PeqBand { frequency: 0, q: f32::NAN, gain: f32::INFINITY, filter_type: FilterType::Peaking };
        let clean = bad.sanitized();
        assert_eq!(clean.frequency, 20);
        assert!((clean.q - 0.7).abs() < 0.01);
        assert_eq!(clean.gain, 0.0);
        let coeffs = compute_biquad_q30(&bad);
        assert!(coeffs.iter().any(|&v| v != 0));
    }

    #[test]
    fn response_curve_peaks_at_band_center_frequency() {
        let bands = [PeqBand { frequency: 1000, q: 2.0, gain: 6.0, filter_type: FilterType::Peaking }];
        let curve = evaluate_response_curve_db(&bands, -1.0, &[100.0, 1000.0, 10000.0]);
        assert!((curve[0] - (-1.0)).abs() < 0.25);
        assert!((curve[1] - 5.0).abs() < 0.25);
        assert!((curve[2] - (-1.0)).abs() < 0.25);
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --manifest-path src-gpui/Cargo.toml peq`
Expected: FAIL (module/functions not yet implemented).

- [ ] **Step 3: Implement `src-gpui/src/peq.rs` and export in `src-gpui/src/lib.rs`**

Implement RBJ biquad equations at `96_000.0` Hz matching Moondrop Hub's `ZG`/`JG`/`ej`/`tj`/`nj`/`sj`/`rj` (`[b0, b1, b2, -a1, -a2]` scaled by `1_073_741_824.0`), `PeqBand::sanitized()` clamping `frequency` to `20..=20_000`, `q` (non-finite -> `0.7`) to `0.1..=20.0`, `gain` (non-finite -> `0.0`) to `-15.0..=15.0`, `EQ_UPDATE` 33-byte command encoder + offset-27 decoder (using Q8 `round(val * 256.0)` `i16` LE), `EQ_COEFF` enable-all command, and complex transfer function `|H(e^{jω})|` evaluation in dB for `evaluate_response_curve_db`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --manifest-path src-gpui/Cargo.toml peq`
Expected: All 5 `peq` tests PASS.

- [ ] **Step 5: Commit**

```bash
git add -- src-gpui/src/peq.rs src-gpui/src/lib.rs
git commit -m "feat(gpui): add 96kHz Q30 parametric EQ engine and packet codec"
```

---

### Task 3: Decoupled Native USB-HID Backend (`hid.rs`)

**Files:**
- Create: `src-gpui/src/hid.rs`
- Modify: `src-gpui/src/lib.rs` (export `pub mod hid;`)

**Interfaces:**
- Consumes: `error::HidError`, `peq::{PeqBand, RAYS_PEQ_BAND_COUNT, RAYS_PEQ_INDEX, build_enable_all_peq_cmd, build_eq_update_read_cmd, build_eq_update_write_cmd, decode_eq_update_reply}`
- Produces:
  - `hid::{MOONDROP_VENDOR_ID, MOONDROP_RAYS_PRODUCT_ID, MOONDROP_REPORT_ID, STANDARD_REPORT_LEN}`
  - `hid::{DescriptorSummary, HidInterfaceCandidate, DeviceStatusDto, HidManager}`
  - `hid::{parse_report_descriptor, candidate_priority_score, select_best_candidates, build_output_report_packet, normalize_input_report, encode_fixed_gain_q8, decode_fixed_gain_q8, decode_firmware_string}`
  - `HidManager` methods (zero Tauri params):
    - `HidManager::new() -> Result<Self, HidError>`
    - `get_status(&mut self) -> Result<DeviceStatusDto, HidError>`
    - `set_eq_preset(&mut self, preset_index: u8) -> Result<DeviceStatusDto, HidError>`
    - `set_global_gain(&mut self, gain_db: f32) -> Result<DeviceStatusDto, HidError>`
    - `read_pre_gain(&mut self) -> Result<f32, HidError>`
    - `set_pre_gain(&mut self, pre_gain_db: f32) -> Result<f32, HidError>`
    - `read_peq_bands(&mut self) -> Result<Vec<PeqBand>, HidError>`
    - `write_peq_bands(&mut self, bands: &[PeqBand], save_flash: bool) -> Result<(), HidError>`

- [ ] **Step 1: Write unit tests in `src-gpui/src/hid.rs`**

Port all descriptor/scoring/packet/gain/firmware unit tests from `src-tauri/src/hid.rs`, plus add a disconnected-status test:
```rust
#[test]
fn disconnected_status_has_safe_defaults() {
    let status = DeviceStatusDto::disconnected();
    assert!(!status.connected);
    assert_eq!(status.product_name, "No Device Connected");
    assert_eq!(status.firmware_version, "—");
    assert_eq!(status.global_gain_db, 0.0);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --manifest-path src-gpui/Cargo.toml hid`
Expected: FAIL (`hid` module not yet implemented).

- [ ] **Step 3: Implement `src-gpui/src/hid.rs` and export in `src-gpui/src/lib.rs`**

Migrate `HidManager` from `src-tauri/src/hid.rs`, removing all `tauri::{AppHandle, Manager, WebviewWindow}` imports and WebHID JS `eval` streaming. Replace `open_device(&key, webview)` with direct synchronous `open_primary_device(&mut self) -> Result<Option<(String, HidInterfaceCandidate)>, HidError>` caching an open `HidDevice` handle per `device_key`, dropping stale handles when unplugged. Implement `get_status`, `set_eq_preset` (`0x01, 15, 1, idx` + 150ms + `0x01, 1, 0` + 180ms), `set_global_gain` (`0x01, 3, 2, lo, hi` + 50ms + `0x01, 4, 0` + 150ms), `read_pre_gain`/`set_pre_gain` (`PRE_GAIN = 35` clamped `[-12.0, 12.0]`), `read_peq_bands` (8× `build_eq_update_read_cmd` with 50ms spacing), and `write_peq_bands` (switch to `RAYS_PEQ_INDEX`, write bands with 25ms spacing, `build_enable_all_peq_cmd`, optional `EQ_SAVE_FLASH`).

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --manifest-path src-gpui/Cargo.toml hid`
Expected: All `hid` unit tests PASS.

- [ ] **Step 5: Commit**

```bash
git add -- src-gpui/src/hid.rs src-gpui/src/lib.rs
git commit -m "feat(gpui): add decoupled USB-HID backend with PEQ and gain support"
```

---

### Task 4: Auto Game Mode, Custom Tray Icon Renderer & `AppBackend` (`game_detector.rs`, `icon.rs`, `state.rs`)

**Files:**
- Create: `src-gpui/src/game_detector.rs`
- Create: `src-gpui/src/icon.rs`
- Create: `src-gpui/src/state.rs`
- Modify: `src-gpui/src/lib.rs` (export `game_detector`, `icon`, `state`)

**Interfaces:**
- Consumes: `paths`, `hid::{HidManager, DeviceStatusDto}`, `peq::PeqBand`, `autostart`, `error::HidError`
- Produces:
  - `game_detector::{GameRule, GameModeConfig, GameModeStatusDto, GameWatcherState, default_game_rules, normalize_exe_name, load_game_mode_config_from, save_game_mode_config_to, get_foreground_exe_name, list_running_exe_names}`
  - `icon::{IconShape, IconGlyph, IconSpec, RgbaImage, render_default_moondrop_icon, render_custom_icon, decode_icon_blob, encode_icon_blob, load_saved_icon_from, save_icon_to, reset_saved_icon_in}`
  - `state::{PresetMeta, PRESETS, preset_short_name, AppBackend}`

- [ ] **Step 1: Write unit tests for `game_detector.rs`, `icon.rs`, and `state.rs`**

Cover Review Focus #1, #4, and #5:
- In `game_detector.rs`: existing normalize + launch/revert/no-duplicate-poll tests, plus `load_game_mode_config_from_corrupt_json_falls_back_to_default`, and `upsert_rule_deduplicates_case_variants_and_ignores_empty_exe`.
- In `icon.rs`:
  ```rust
  #[test]
  fn icon_blob_round_trips_and_rejects_corrupt_data() {
      let img = render_default_moondrop_icon(64);
      assert_eq!(img.rgba.len(), 64 * 64 * 4);
      let blob = encode_icon_blob(&img);
      assert_eq!(decode_icon_blob(&blob), Some(img));
      assert_eq!(decode_icon_blob(&[1, 2, 3]), None); // truncated header
      assert_eq!(decode_icon_blob(&[0, 0, 0, 0, 64, 0, 0, 0]), None); // 0 width
      assert_eq!(decode_icon_blob(&[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]), None); // overflow
  }
  ```
- In `state.rs`: verify `PRESETS` contains all 5 preset indices (`0, 3, 4, 1, 2`) matching `tray.html` and `AppBackend::upsert_game_rule` updates config cleanly.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --manifest-path src-gpui/Cargo.toml`
Expected: FAIL (new modules not yet implemented).

- [ ] **Step 3: Implement `game_detector.rs`, `icon.rs`, and `state.rs`**

- `game_detector.rs`: Port from `src-tauri/src/game_detector.rs`, replacing `AppHandle` path resolution with `paths::game_config_path_in` and adding `GameWatcherState::upsert_rule(&mut self, exe_name, display_name, preset_index, enabled)` and `remove_rule(&mut self, exe_name)`.
- `icon.rs`: Implement pure-Rust 64×64 RGBA rasterizer (`render_default_moondrop_icon` matching the dark slate + amber crescent from `prepare-frontend.mjs`, plus `render_custom_icon(&IconSpec, size)` supporting `Circle`/`Squircle`/`None` badge, `Headphone`/`Bolt`/`Wave`/`Text` glyphs with 5×7 bitmap font for up to 3-char text, and hex/RGB accent color) and exact `[width_u32_le, height_u32_le, ...rgba]` persistence.
- `state.rs`: Implement `Arc`-shareable `AppBackend` holding `Mutex<HidManager>`, `Mutex<GameWatcherState>`, `AtomicBool` `lightweight_mode`, `Option<PathBuf>` `data_dir`, and methods used by both main views, tray popover, and the background game watcher.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --manifest-path src-gpui/Cargo.toml`
Expected: All `paths`, `autostart`, `peq`, `hid`, `game_detector`, `icon`, and `state` tests PASS.

- [ ] **Step 5: Commit**

```bash
git add -- src-gpui/src/game_detector.rs src-gpui/src/icon.rs src-gpui/src/state.rs src-gpui/src/lib.rs
git commit -m "feat(gpui): add decoupled game detector, RGBA icon renderer, and AppBackend"
```

---

### Task 5: GPUI Main Window Shell, Presets & Gain View, and Parametric EQ View

**Files:**
- Create: `src-gpui/src/ui/mod.rs`
- Create: `src-gpui/src/ui/presets_view.rs`
- Create: `src-gpui/src/ui/peq_view.rs`
- Modify: `src-gpui/src/lib.rs` (export `pub mod ui;`)

**Interfaces:**
- Consumes: `state::{AppBackend, PRESETS, preset_short_name}`, `hid::DeviceStatusDto`, `peq::{FilterType, PeqBand, default_flat_bands, evaluate_response_curve_db}`
- Produces:
  - `ui::NavTab` (`Presets`, `Peq`, `GameMode`, `Settings`)
  - `ui::MoondropAppView` (`impl Render`) with `MoondropAppView::new(backend: Arc<AppBackend>, tray_tx: ..., window: &mut Window, cx: &mut Context<Self>) -> Self`
  - `ui::presets_view::render_presets_view(...)`
  - `ui::peq_view::render_peq_view(...)`

- [ ] **Step 1: Verify `gpui-kit 1.0.0` component APIs used by the views**

Check exact exports in `gpui_kit::component` (e.g., `Root`, `Theme`, `ThemeMode`, `button::Button`, `slider::{Slider, SliderState, SliderEvent}`, `switch::Switch`, `input::{Input, InputState}`) via `cargo doc --no-deps` or inspecting the downloaded crate source in `%USERPROFILE%\.cargo\registry\src\`.

- [ ] **Step 2: Implement `ui/mod.rs` dark shell and navigation**

Build `MoondropAppView` wrapped in `gpui_kit::component::Root`:
- Configure dark theme (`Theme::change(ThemeMode::Dark, ...)` with `#16171b` / `#1c1d21` surfaces and `#5ba6ff` accent).
- Left sidebar (`220px`) with MOONDROP Hub branding, 4 navigation items (`Presets & Gain`, `Parametric EQ`, `Auto Game Mode`, `Settings & Icon`), live active-game indicator pill when a game is detected, and connection status footer.
- Top status header displaying connected product name, VID:PID, firmware version, active preset badge, and a Refresh button (all USB-HID calls run off the UI thread via `cx.background_executor()` / spawned thread + state update so the 120fps UI never stalls).

- [ ] **Step 3: Implement `ui/presets_view.rs`**

Render:
- Device telemetry summary banner (Device Name, Connection `USB-HID Direct` / `Disconnected`, Firmware, VID:PID).
- 5 interactive hardware EQ preset cards (`Default Tuning`, `FPS Footsteps I`, `FPS Tactical II`, `Music & Rhythm`, `Triple-A Cinema`) with active highlight border/badge and click handler calling `backend.set_eq_preset(idx)`.
- DAC Global Gain card with live dB readout (`-18.0` to `0.0 dB`), `gpui-kit` `Slider`, and quick-set buttons (`-12 dB`, `-6 dB`, `-3 dB`, `0 dB`).

- [ ] **Step 4: Implement `ui/peq_view.rs`**

Render:
- Frequency response curve plot (20 Hz–20 kHz log-spaced 64-point bar/polyline canvas rendered via `gpui` elements/canvas using `peq::evaluate_response_curve_db`, showing 0 dB centerline and ±12 dB scale).
- Pre-Gain control (`-12.0` to `+12.0 dB` stepper/slider) + toolbar buttons: `Read from Device`, `Apply & Save to Flash`, `Reset Flat`.
- 8-band PEQ table (`Band 1..8`) where each row controls Filter Type cycle (`Peaking`, `Low Shelf`, `High Shelf`, `Low Pass`, `High Pass`, `Disabled`), Frequency (`Hz` steppers/presets), Q factor (`±0.1`), and Gain (`±0.5 dB`), updating the live curve immediately on every edit.

- [ ] **Step 5: Verify compilation and tests**

Run: `cargo test --manifest-path src-gpui/Cargo.toml`
Expected: Compiles cleanly with zero warnings and all tests PASS.

- [ ] **Step 6: Commit**

```bash
git add -- src-gpui/src/ui/ src-gpui/src/lib.rs
git commit -m "feat(gpui): implement main window shell, Presets & Gain, and Parametric EQ views"
```

---

### Task 6: Auto Game Mode View, Settings & Tray Icon View, System Tray & Popover (`main.rs`, `tray.rs`, remaining UI)

**Files:**
- Create: `src-gpui/src/ui/game_mode_view.rs`
- Create: `src-gpui/src/ui/settings_view.rs`
- Create: `src-gpui/src/ui/tray_popover.rs`
- Create: `src-gpui/src/tray.rs`
- Modify: `src-gpui/src/ui/mod.rs` (wire Game Mode and Settings tabs)
- Modify: `src-gpui/src/lib.rs` (export `pub mod tray;`)
- Modify: `src-gpui/src/main.rs` (full application bootstrap, tray icon, popover window, background game watcher, `--minimized` & Lightweight Mode lifecycle)

**Interfaces:**
- Consumes: `state::AppBackend`, `icon::{IconShape, IconGlyph, IconSpec, RgbaImage}`, `autostart`, `ui::MoondropAppView`
- Produces:
  - `tray::{TrayCommand, TrayEvent, TrayController}` (creates native Windows `tray_icon::TrayIcon`, updates icon from `RgbaImage`, exposes click events + context menu `Open Main Window` / `Quit`)
  - `ui::tray_popover::TrayPopoverView` (340×480 quick-switch GPUI popover: Presets list, Auto Game pill/toggle, Global Gain quick buttons, Open Main Window, Quit)

- [ ] **Step 1: Implement `ui/game_mode_view.rs`**

Render:
- Master `Auto-Detect Game Mode` switch, `Revert to Default on Exit` switch, and live `Active Game` status pill.
- Add / Map Game form: `.exe` input (`gpui-kit` `Input`), Preset selector buttons (`FPS 1`, `FPS 2`, `Music`, `3A Cinema`, `Default`), `Add / Update` button, and expandable `Running .exe` process picker populated via `game_detector::list_running_exe_names()`.
- Searchable scrollable rule list showing display name, `.exe` name, mapped preset pill, enable/disable toggle, and delete button, plus `Reset Defaults`.

- [ ] **Step 2: Implement `ui/settings_view.rs`**

Render:
- Behavior card: `Start with Windows (Minimized)` toggle (calls `autostart::set_autostart_enabled`) and `Lightweight Mode` toggle (closing main window hides to tray).
- Live Tray Icon Editor card: 64×64 preview rendered directly from `icon::render_custom_icon`, Shape selector (`Circle`, `Squircle`, `Clear`), Glyph selector (`IEM`, `Bolt`, `EQ`, `Text`), up-to-3-char Badge Text input, 7 accent color swatches, `Apply to Tray` (persists `custom-tray-icon.rgba` and updates live `TrayController` icon), and `Reset Default`.

- [ ] **Step 3: Implement `tray.rs` and `ui/tray_popover.rs`**

- `tray.rs`: Build `tray_icon::TrayIconBuilder` with tooltip `"MOONDROP Hub Desktop"`, initial RGBA icon (restoring `custom-tray-icon.rgba` if present, else `render_default_moondrop_icon(64)`), and expose a command channel (`UpdateIcon(RgbaImage)`) plus non-blocking poll for `TrayIconEvent::Click` (Left/Right click up -> toggle `TrayPopoverView` window near cursor).
- `ui/tray_popover.rs`: Frameless `340×480` GPUI popup window displaying quick EQ preset switcher, Auto Game live indicator + toggle, Global Gain quick buttons (`-12 / -6 / -3 / 0 dB`), `Open Main Window`, and `Quit`.

- [ ] **Step 4: Wire full application lifecycle in `src-gpui/src/main.rs`**

- Apply `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`.
- Parse `autostart::has_minimized_arg(std::env::args())`: if true, enable `Lightweight Mode` and skip opening/showing the main window on boot (staying resident in tray).
- Spawn the 2-second background game detector thread (`get_foreground_exe_name` + `list_running_exe_names` -> `evaluate_processes` -> `set_eq_preset` when needed).
- Hook main window close handler: when Lightweight Mode is enabled, hide/minimize instead of exiting the GPUI app; when disabled, exit cleanly.
- Poll `TrayController` events on a lightweight GPUI foreground timer (`50ms`) to toggle the quick-switch popover, focus/reopen the main window, or quit the application.

- [ ] **Step 5: Run tests and check build**

Run: `cargo test --manifest-path src-gpui/Cargo.toml` and `cargo build --manifest-path src-gpui/Cargo.toml`
Expected: Full binary compiles cleanly and all unit tests PASS.

- [ ] **Step 6: Commit**

```bash
git add -- src-gpui/src/
git commit -m "feat(gpui): add Game Mode, Settings/Icon views, system tray, and popover"
```

---

### Task 7: Replace `src-tauri`, Update Build Scripts & Docs, and Final Verification

**Files:**
- Delete: `src-tauri/` (entire directory)
- Delete: `src-bridge/` (obsolete Tauri WebHID bridge and HTML tray popover)
- Delete: `scripts/prepare-frontend.mjs` (obsolete Tauri frontend prep script)
- Delete: `tests/prepare-frontend.test.mjs` (obsolete Tauri bridge test)
- Modify: `package.json` (update `dev`, `test`, `lint`, `build` scripts to target `src-gpui/Cargo.toml`)
- Modify: `.gitignore` (ensure `/src-gpui/target` is ignored and remove obsolete Tauri/dist entries if unused)
- Modify: `README.md` (document the GPUI + `gpui-kit` architecture, views, build/test commands, and updated project structure)

**Interfaces:**
- Consumes: Completed `src-gpui` crate from Tasks 1–6.

- [ ] **Step 1: Remove obsolete Tauri files and directories**

Remove `src-tauri/`, `src-bridge/`, `scripts/prepare-frontend.mjs`, and `tests/prepare-frontend.test.mjs`.

- [ ] **Step 2: Update `package.json`, `.gitignore`, and `README.md`**

- `package.json`:
  - `"dev": "cargo run --manifest-path src-gpui/Cargo.toml"`
  - `"test": "cargo test --manifest-path src-gpui/Cargo.toml"`
  - `"lint": "cargo clippy --manifest-path src-gpui/Cargo.toml --all-targets -- -D warnings"`
  - `"build": "cargo build --manifest-path src-gpui/Cargo.toml --release"`
- `.gitignore`: ignore `src-gpui/target/` (and `target/`).
- `README.md`: update title, feature list (including native 8-band Parametric EQ), project structure (`src-gpui/`), and dev/build commands.

- [ ] **Step 3: Run full verification suite**

Run:
1. `cargo test --manifest-path src-gpui/Cargo.toml`
2. `cargo clippy --manifest-path src-gpui/Cargo.toml --all-targets -- -D warnings`
3. `cargo build --manifest-path src-gpui/Cargo.toml --release`
Expected: All unit tests PASS, zero Clippy warnings, release binary `src-gpui/target/release/moondrop-hub.exe` builds cleanly.

- [ ] **Step 4: Commit**

```bash
git add -A
git commit -m "refactor: replace src-tauri with native src-gpui application"
```
