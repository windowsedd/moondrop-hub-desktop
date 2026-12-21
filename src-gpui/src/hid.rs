use std::collections::HashMap;
use std::ffi::CString;
use std::thread;
use std::time::Duration;

use hidapi::{HidApi, HidDevice};
use serde::{Deserialize, Serialize};

use crate::error::HidError;
use crate::peq::{
    build_enable_all_peq_cmd, build_eq_update_read_cmd, build_eq_update_write_cmd,
    calculate_auto_pre_gain_db, decode_eq_update_reply, default_flat_bands, PeqBand,
    RAYS_PEQ_BAND_COUNT, RAYS_PEQ_INDEX,
};

/// Moondrop USB Vendor ID (`0x35d8` / `13784`).
pub const MOONDROP_VENDOR_ID: u16 = 0x35d8;
/// Moondrop Rays USB Product ID (`0x011b` / `283`).
pub const MOONDROP_RAYS_PRODUCT_ID: u16 = 0x011b;
/// Firmware upgrade bootloader (`USB20`) Vendor ID (`0x0666` / `1638`).
pub const UPGRADE_VENDOR_ID: u16 = 0x0666;
/// Firmware upgrade bootloader (`USB20`) Product ID (`0x0888` / `2184`).
pub const UPGRADE_PRODUCT_ID: u16 = 0x0888;
/// Default HID Report ID used by Moondrop `0x35d8` devices (`75` / `0x4b`).
pub const MOONDROP_REPORT_ID: u8 = 75;
/// Standard payload length for Moondrop HID output reports (63 bytes + 1 byte report ID = 64 bytes).
pub const STANDARD_REPORT_LEN: usize = 63;

const OP_WRITE: u8 = 0x01;
const OP_READ: u8 = 0x80;

const CMD_EQ_SAVE_FLASH: u8 = 0x01;
const CMD_DAC_OFFSET: u8 = 0x03;
const CMD_OFFSET_SAVE_FLASH: u8 = 0x04;
const CMD_FIRMWARE_VERSION: u8 = 0x0C;
const CMD_EQ_ACTIVE: u8 = 0x0F;
const CMD_PRE_GAIN: u8 = 0x23;

/// Summary of an interface's HID report descriptor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DescriptorSummary {
    pub input_report_ids: Vec<u8>,
    pub output_report_ids: Vec<u8>,
}

impl DescriptorSummary {
    pub fn supports_report_pair(&self, report_id: u8) -> bool {
        self.input_report_ids.contains(&report_id) && self.output_report_ids.contains(&report_id)
    }

    pub fn has_any_output_report(&self) -> bool {
        !self.output_report_ids.is_empty()
    }
}

/// Parses a raw USB-HID Report Descriptor and extracts all Input (`0x80`) and Output (`0x90`)
/// report IDs (`0x84` Global Report ID item), mirroring Moondrop Hub's `selectBestDevice` (`ig`).
pub fn parse_report_descriptor(desc: &[u8]) -> DescriptorSummary {
    let mut summary = DescriptorSummary::default();
    let mut current_report_id: u8 = 0;
    let mut idx = 0;

    while idx < desc.len() {
        let prefix = desc[idx];
        if prefix == 0xfe {
            // Long item: [0xFE, data_len, long_tag, ...data]
            if idx + 2 >= desc.len() {
                break;
            }
            let data_len = desc[idx + 1] as usize;
            idx += 3 + data_len;
            continue;
        }

        let size_code = prefix & 0x03;
        let data_len = match size_code {
            0 => 0,
            1 => 1,
            2 => 2,
            3 => 4,
            _ => 0,
        };
        let tag_and_type = prefix & 0xfc;

        if idx + 1 + data_len > desc.len() {
            break;
        }

        match tag_and_type {
            0x84 if data_len >= 1 => {
                // Global item: Report ID (0x85 when size=1)
                current_report_id = desc[idx + 1];
            }
            0x80 if !summary.input_report_ids.contains(&current_report_id) => {
                // Main item: Input (0x81 when size=1)
                summary.input_report_ids.push(current_report_id);
            }
            0x90 if !summary.output_report_ids.contains(&current_report_id) => {
                // Main item: Output (0x91 when size=1)
                summary.output_report_ids.push(current_report_id);
            }
            _ => {}
        }

        idx += 1 + data_len;
    }

    summary
}

/// Serializable DTO representing a discovered Moondrop or USB20 HID device for the WebHID bridge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HidDeviceDto {
    pub device_key: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub product_name: String,
    pub usage_page: u16,
    pub usage: u16,
    pub interface_number: i32,
    pub report_id: u8,
    pub opened: bool,
}

/// Payload emitted to the embedded MOONDROP Hub WebView when an HID input report arrives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InputReportEventPayload {
    pub device_key: String,
    pub report_id: u8,
    pub data: Vec<u8>,
}

/// Internal candidate discovered during `hidapi` enumeration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidInterfaceCandidate {
    pub path: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub product_name: String,
    pub usage_page: u16,
    pub usage: u16,
    pub interface_number: i32,
    pub descriptor: DescriptorSummary,
}

/// Serializable live status snapshot of the primary connected Moondrop device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceStatusDto {
    pub connected: bool,
    pub device_key: Option<String>,
    pub product_name: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub firmware_version: String,
    pub active_eq_index: u8,
    pub global_gain_db: f32,
}

impl DeviceStatusDto {
    /// Returns a safe default status snapshot used when no Moondrop USB device is connected.
    pub fn disconnected() -> Self {
        Self {
            connected: false,
            device_key: None,
            product_name: String::from("No Device Connected"),
            vendor_id: 0,
            product_id: 0,
            firmware_version: String::from("—"),
            active_eq_index: 0,
            global_gain_db: 0.0,
        }
    }
}

/// Encodes a floating-point dB gain value into Moondrop's fixed-point `i16` (`round(db * 256.0)`).
pub fn encode_fixed_gain_q8(db: f32) -> i16 {
    let finite = if db.is_finite() { db } else { 0.0 };
    let clamped = finite.clamp(-18.0, 12.0);
    (clamped * 256.0).round() as i16
}

/// Clamps pre-gain into `[-12.0, 12.0]` dB (treating non-finite inputs as `0.0`) and encodes Q8 `i16`.
pub fn encode_pre_gain_q8(db: f32) -> i16 {
    let finite = if db.is_finite() { db } else { 0.0 };
    encode_fixed_gain_q8(finite.clamp(-12.0, 12.0))
}

/// Decodes Moondrop's fixed-point `i16` (`raw / 256.0`) into a 1-decimal floating-point dB value.
pub fn decode_fixed_gain_q8(raw: i16) -> f32 {
    ((raw as f32 / 256.0) * 10.0).round() / 10.0
}

/// Decodes a null-terminated ASCII firmware string starting at offset `3` of an input report.
pub fn decode_firmware_string(data: &[u8]) -> String {
    if data.len() <= 3 {
        return String::from("Unknown");
    }
    let slice = &data[3..];
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    let s = String::from_utf8_lossy(&slice[..end]).trim().to_string();
    if s.is_empty() {
        String::from("Unknown")
    } else {
        s
    }
}

/// Returns `true` if `(vendor_id, product_id)` belongs to a Moondrop audio device (`0x35d8`)
/// or the Moondrop `USB20` firmware upgrade bootloader (`0x0666:0x0888`).
pub fn is_supported_moondrop_device(vendor_id: u16, product_id: u16) -> bool {
    vendor_id == MOONDROP_VENDOR_ID
        || (vendor_id == UPGRADE_VENDOR_ID && product_id == UPGRADE_PRODUCT_ID)
}

/// Returns the default HID report ID expected by Moondrop Hub for the given VID/PID.
pub fn default_report_id_for_device(vendor_id: u16, product_id: u16) -> u8 {
    if vendor_id == UPGRADE_VENDOR_ID && product_id == UPGRADE_PRODUCT_ID {
        1
    } else {
        MOONDROP_REPORT_ID
    }
}

/// Ranks HID interfaces on composite USB audio devices.
/// Mirrors Moondrop Hub's `selectBestDevice` (`ig`):
/// 1. Highest priority (+5000): Descriptor has BOTH Input and Output reports for `expected_report_id` (e.g. `0x4B` / `75`).
/// 2. Secondary priority (+1500): Descriptor has at least one Output report (`0x91`), meaning `WriteFile` is valid.
/// 3. Penalty (-2000): Input-only interface (e.g. `MI_04` consumer media keys with no Output report, where `WriteFile` fails with `0x00000001 Incorrect function`).
pub fn candidate_priority_score(cand: &HidInterfaceCandidate) -> i32 {
    let expected_report_id = default_report_id_for_device(cand.vendor_id, cand.product_id);
    let mut score = 0;

    if cand.descriptor.supports_report_pair(expected_report_id) {
        score += 5000;
    } else if cand.descriptor.has_any_output_report() {
        score += 1500;
    } else if !cand.descriptor.input_report_ids.is_empty() {
        // Known input-only interface (such as MI_04 volume buttons)
        score -= 2000;
    }

    if cand.usage_page >= 0xff00 {
        score += 1000;
    } else if cand.usage_page != 0x000c && cand.usage_page != 0x0001 {
        score += 200;
    }

    if cand.usage == 0x0001 {
        score += 50;
    }

    score
}

/// Legacy helper retained for unit testing usage-page-only heuristics when descriptor is empty.
pub fn interface_priority_score(usage_page: u16, usage: u16, _interface_number: i32) -> i32 {
    let dummy = HidInterfaceCandidate {
        path: String::new(),
        vendor_id: MOONDROP_VENDOR_ID,
        product_id: MOONDROP_RAYS_PRODUCT_ID,
        product_name: String::new(),
        usage_page,
        usage,
        interface_number: 0,
        descriptor: DescriptorSummary::default(),
    };
    candidate_priority_score(&dummy)
}

/// Selects the highest-priority HID interface candidate per `(vendor_id, product_id)` pair.
pub fn select_best_candidates(
    candidates: Vec<HidInterfaceCandidate>,
) -> Vec<HidInterfaceCandidate> {
    let mut best_by_vid_pid: HashMap<(u16, u16), HidInterfaceCandidate> = HashMap::new();

    for cand in candidates {
        if !is_supported_moondrop_device(cand.vendor_id, cand.product_id) {
            continue;
        }
        let key = (cand.vendor_id, cand.product_id);
        let cand_score = candidate_priority_score(&cand);

        match best_by_vid_pid.get(&key) {
            Some(existing) => {
                let existing_score = candidate_priority_score(existing);
                if cand_score > existing_score {
                    best_by_vid_pid.insert(key, cand);
                }
            }
            None => {
                best_by_vid_pid.insert(key, cand);
            }
        }
    }

    let mut result: Vec<HidInterfaceCandidate> = best_by_vid_pid.into_values().collect();
    result.sort_by_key(|c| (c.vendor_id, c.product_id));
    result
}

/// Builds a Windows-compatible HID output report packet (`[report_id, ...payload_padded]`).
/// Windows `WriteFile` on HID devices requires the buffer to be at least `report_len + 1` bytes
/// (1 byte report ID + 63-byte report body = 64 bytes).
pub fn build_output_report_packet(report_id: u8, payload: &[u8], report_len: usize) -> Vec<u8> {
    let body_len = payload.len().max(report_len);
    let mut packet = vec![0u8; body_len + 1];
    packet[0] = report_id;
    packet[1..1 + payload.len()].copy_from_slice(payload);
    packet
}

/// Normalizes a raw buffer returned by `HidDevice::read_timeout`.
/// If `raw[0] == expected_report_id`, strips the leading report ID byte.
pub fn normalize_input_report(raw: &[u8], expected_report_id: u8) -> (u8, Vec<u8>) {
    if raw.is_empty() {
        return (expected_report_id, Vec::new());
    }
    if raw[0] == expected_report_id && raw.len() > 1 {
        (raw[0], raw[1..].to_vec())
    } else {
        (expected_report_id, raw.to_vec())
    }
}

/// Returns `true` when a normalized HID input report matches the command byte (`[1]`)
/// of the outgoing Moondrop protocol command, filtering out stale ACKs or unsolicited reports.
pub fn reply_matches_command(reply: &[u8], cmd: &[u8]) -> bool {
    matches!((reply.get(1), cmd.get(1)), (Some(r), Some(c)) if r == c)
}

/// Returns `true` if a parsed HID report descriptor contains at least one input or output report ID
/// and is safe to memoize in the descriptor cache.
fn should_cache_descriptor(summary: &DescriptorSummary) -> bool {
    !summary.input_report_ids.is_empty() || !summary.output_report_ids.is_empty()
}

/// Returns `true` only when `key` is still present in `active_keys` AND its physical USB interface
/// path is unchanged from `prev_paths`, ensuring open handles are evicted if a device moves ports.
fn should_retain_open_device(
    key: &str,
    prev_paths: &HashMap<String, HidInterfaceCandidate>,
    active_keys: &HashMap<String, HidInterfaceCandidate>,
) -> bool {
    let Some(active) = active_keys.get(key) else {
        return false;
    };
    prev_paths
        .get(key)
        .is_some_and(|prev| prev.path == active.path)
}

/// Builds the two HID command payloads required to set and flash-persist PEQ pre-gain:
/// `[OP_WRITE, CMD_PRE_GAIN, 2, lo, hi]` followed by `[OP_WRITE, CMD_OFFSET_SAVE_FLASH, 0]`.
fn build_pre_gain_write_cmds(pre_gain_db: f32) -> (i16, [u8; 5], [u8; 3]) {
    let raw_i16 = encode_pre_gain_q8(pre_gain_db);
    let raw = raw_i16.to_le_bytes();
    (
        raw_i16,
        [OP_WRITE, CMD_PRE_GAIN, 2, raw[0], raw[1]],
        [OP_WRITE, CMD_OFFSET_SAVE_FLASH, 0],
    )
}

/// Queries firmware version, active EQ index, and global DAC gain via `query`, returning
/// `DeviceStatusDto::disconnected()` immediately if any HID query fails with `Err(_)`.
fn query_device_status_with<F>(
    key: String,
    cand: HidInterfaceCandidate,
    mut query: F,
) -> DeviceStatusDto
where
    F: FnMut(&[u8]) -> Result<Vec<u8>, HidError>,
{
    // 1. Query FIRMWARE_VERSION ([0x80, 0x0C, 0])
    let Ok(fw_reply) = query(&[OP_READ, CMD_FIRMWARE_VERSION, 0]) else {
        return DeviceStatusDto::disconnected();
    };
    let firmware_version = decode_firmware_string(&fw_reply);

    // 2. Query EQ_ACTIVE ([0x80, 0x0F, 0])
    let Ok(eq_reply) = query(&[OP_READ, CMD_EQ_ACTIVE, 0]) else {
        return DeviceStatusDto::disconnected();
    };
    let active_eq_index = eq_reply.get(3).copied().unwrap_or(0);

    // 3. Query DAC_OFFSET / Global Gain ([0x80, 0x03, 0])
    let Ok(gain_reply) = query(&[OP_READ, CMD_DAC_OFFSET, 0]) else {
        return DeviceStatusDto::disconnected();
    };
    let global_gain_db = if gain_reply.len() >= 5 {
        let raw_i16 = i16::from_le_bytes([gain_reply[3], gain_reply[4]]);
        decode_fixed_gain_q8(raw_i16)
    } else {
        0.0
    };

    DeviceStatusDto {
        connected: true,
        device_key: Some(key),
        product_name: cand.product_name,
        vendor_id: cand.vendor_id,
        product_id: cand.product_id,
        firmware_version,
        active_eq_index,
        global_gain_db,
    }
}

/// Pure-Rust USB-HID manager for Moondrop audio devices with cached synchronous `HidDevice` handles.
pub struct HidManager {
    api: HidApi,
    descriptor_cache: HashMap<String, DescriptorSummary>,
    path_by_key: HashMap<String, HidInterfaceCandidate>,
    open_devices: HashMap<String, HidDevice>,
    #[cfg(test)]
    simulate_empty_bus: bool,
}

impl HidManager {
    pub fn new() -> Result<Self, HidError> {
        let api = HidApi::new()?;
        Ok(Self {
            api,
            descriptor_cache: HashMap::new(),
            path_by_key: HashMap::new(),
            open_devices: HashMap::new(),
            #[cfg(test)]
            simulate_empty_bus: false,
        })
    }

    #[cfg(test)]
    pub(crate) fn new_with_empty_bus_for_test() -> Result<Self, HidError> {
        let mut mgr = Self::new()?;
        mgr.simulate_empty_bus = true;
        Ok(mgr)
    }

    /// Enumerates all connected supported Moondrop / USB20 HID devices, updating internal path
    /// caches and evicting handles for unplugged or moved devices.
    fn refresh_candidates(&mut self) -> Result<Vec<(String, HidInterfaceCandidate)>, HidError> {
        #[cfg(test)]
        if self.simulate_empty_bus {
            self.open_devices.clear();
            self.path_by_key.clear();
            return Ok(Vec::new());
        }

        self.api.refresh_devices()?;

        let mut raw_candidates = Vec::new();
        for info in self
            .api
            .device_list()
            .filter(|info| is_supported_moondrop_device(info.vendor_id(), info.product_id()))
        {
            let path_str = info.path().to_string_lossy().into_owned();
            let descriptor = if let Some(cached) = self.descriptor_cache.get(&path_str) {
                cached.clone()
            } else {
                let mut parsed = DescriptorSummary::default();
                let mut descriptor_read_ok = false;
                if let Ok(dev) = info.open_device(&self.api) {
                    let mut buf = [0u8; 1024];
                    if let Ok(len) = dev.get_report_descriptor(&mut buf) {
                        parsed = parse_report_descriptor(&buf[..len]);
                        descriptor_read_ok = true;
                    }
                }
                if descriptor_read_ok && should_cache_descriptor(&parsed) {
                    self.descriptor_cache
                        .insert(path_str.clone(), parsed.clone());
                }
                parsed
            };

            raw_candidates.push(HidInterfaceCandidate {
                path: path_str,
                vendor_id: info.vendor_id(),
                product_id: info.product_id(),
                product_name: info
                    .product_string()
                    .unwrap_or("MOONDROP USB Audio")
                    .to_string(),
                usage_page: info.usage_page(),
                usage: info.usage(),
                interface_number: info.interface_number(),
                descriptor,
            });
        }

        let selected = select_best_candidates(raw_candidates);
        let mut active_keys = HashMap::new();
        let mut ordered = Vec::with_capacity(selected.len());

        for cand in selected {
            let key = format!("moondrop-{:04x}-{:04x}", cand.vendor_id, cand.product_id);
            ordered.push((key.clone(), cand.clone()));
            active_keys.insert(key, cand);
        }

        let prev_paths = &self.path_by_key;
        self.open_devices
            .retain(|k, _| should_retain_open_device(k, prev_paths, &active_keys));
        self.path_by_key = active_keys;

        Ok(ordered)
    }

    /// Refreshes connected Moondrop USB-HID interfaces, drops stale handles for unplugged devices,
    /// and ensures the primary device handle is open and cached.
    fn open_primary_device(&mut self) -> Result<Option<(String, HidInterfaceCandidate)>, HidError> {
        let ordered = self.refresh_candidates()?;
        let Some((key, cand)) = ordered.into_iter().next() else {
            return Ok(None);
        };

        if !self.open_devices.contains_key(&key) {
            let c_path = CString::new(cand.path.clone())
                .map_err(|_| HidError::DeviceNotFound(cand.path.clone()))?;
            let device = self.api.open_path(c_path.as_c_str())?;
            self.open_devices.insert(key.clone(), device);
        }

        Ok(Some((key, cand)))
    }

    /// Performs a direct synchronous HID command/query on an open device handle.
    fn query_raw(
        &mut self,
        device_key: &str,
        report_id: u8,
        cmd: &[u8],
    ) -> Result<Vec<u8>, HidError> {
        const MAX_DRAIN_REPORTS: usize = 32;
        const MAX_REPLY_READS: usize = 8;

        let packet = build_output_report_packet(report_id, cmd, STANDARD_REPORT_LEN);
        let mut rbuf = [0u8; 256];

        for attempt in 0..3 {
            let outcome: Result<Option<Vec<u8>>, hidapi::HidError> = {
                let device = self
                    .open_devices
                    .get(device_key)
                    .ok_or_else(|| HidError::DeviceNotOpen(device_key.to_string()))?;

                // Drain any queued stale ACKs or unsolicited reports before sending the query.
                let mut drain_err = None;
                for _ in 0..MAX_DRAIN_REPORTS {
                    match device.read_timeout(&mut rbuf, 0) {
                        Ok(0) => break,
                        Ok(_) => continue,
                        Err(err) => {
                            drain_err = Some(err);
                            break;
                        }
                    }
                }
                if let Some(err) = drain_err {
                    Err(err)
                } else if let Err(err) = device.write(&packet) {
                    Err(err)
                } else {
                    let mut matched = Ok(None);
                    for _ in 0..MAX_REPLY_READS {
                        match device.read_timeout(&mut rbuf, 120) {
                            Ok(0) => break,
                            Ok(n) => {
                                let (_, data) = normalize_input_report(&rbuf[..n], report_id);
                                if reply_matches_command(&data, cmd) {
                                    matched = Ok(Some(data));
                                    break;
                                }
                            }
                            Err(err) => {
                                matched = Err(err);
                                break;
                            }
                        }
                    }
                    matched
                }
            };

            match outcome {
                Ok(Some(data)) => return Ok(data),
                Ok(None) => {
                    if attempt < 2 {
                        thread::sleep(Duration::from_millis(15));
                    }
                }
                Err(err) => {
                    self.open_devices.remove(device_key);
                    return Err(err.into());
                }
            }
        }

        Ok(Vec::new())
    }

    /// Performs a direct synchronous HID write command on an open device handle.
    fn write_raw(&mut self, device_key: &str, report_id: u8, cmd: &[u8]) -> Result<(), HidError> {
        let packet = build_output_report_packet(report_id, cmd, STANDARD_REPORT_LEN);
        let write_result = {
            let device = self
                .open_devices
                .get(device_key)
                .ok_or_else(|| HidError::DeviceNotOpen(device_key.to_string()))?;
            device.write(&packet)
        };

        if let Err(err) = write_result {
            self.open_devices.remove(device_key);
            return Err(err.into());
        }

        Ok(())
    }

    /// Queries the live status of the primary connected Moondrop device.
    pub fn get_status(&mut self) -> Result<DeviceStatusDto, HidError> {
        let Some((key, cand)) = self.open_primary_device()? else {
            return Ok(DeviceStatusDto::disconnected());
        };

        let rid = default_report_id_for_device(cand.vendor_id, cand.product_id);
        let key_for_query = key.clone();
        Ok(query_device_status_with(key, cand, |cmd| {
            self.query_raw(&key_for_query, rid, cmd)
        }))
    }

    /// Switches the active hardware EQ preset index (`0..=4` or `7` on Moondrop Rays) and persists to flash.
    pub fn set_eq_preset(&mut self, preset_index: u8) -> Result<DeviceStatusDto, HidError> {
        let Some((key, cand)) = self.open_primary_device()? else {
            return Err(HidError::DeviceNotFound(String::from(
                "No Moondrop device connected",
            )));
        };
        let rid = default_report_id_for_device(cand.vendor_id, cand.product_id);

        // OP_WRITE (0x01), EQ_ACTIVE (0x0F), len (1), preset_index
        self.write_raw(&key, rid, &[OP_WRITE, CMD_EQ_ACTIVE, 1, preset_index])?;
        thread::sleep(Duration::from_millis(150));

        // When switching back to a built-in hardware preset (0..=4), reset PEQ Pre-Gain to 0 dB
        // just like MOONDROP Hub's `writePresetSelection`, so prior PEQ attenuation doesn't linger.
        if preset_index != RAYS_PEQ_INDEX {
            let (_raw, pre_cmd, offset_flash) = build_pre_gain_write_cmds(0.0);
            let _ = self.write_raw(&key, rid, &pre_cmd);
            thread::sleep(Duration::from_millis(50));
            let _ = self.write_raw(&key, rid, &offset_flash);
            thread::sleep(Duration::from_millis(100));
        }

        // OP_WRITE (0x01), EQ_SAVE_FLASH (0x01), len (0)
        self.write_raw(&key, rid, &[OP_WRITE, CMD_EQ_SAVE_FLASH, 0])?;
        thread::sleep(Duration::from_millis(180));

        self.get_status()
    }

    /// Sets the hardware DAC global gain (`-18.0` to `0.0` dB) and persists to flash.
    pub fn set_global_gain(&mut self, gain_db: f32) -> Result<DeviceStatusDto, HidError> {
        let Some((key, cand)) = self.open_primary_device()? else {
            return Err(HidError::DeviceNotFound(String::from(
                "No Moondrop device connected",
            )));
        };
        let rid = default_report_id_for_device(cand.vendor_id, cand.product_id);

        let finite = if gain_db.is_finite() { gain_db } else { 0.0 };
        let clamped = finite.clamp(-18.0, 0.0);
        let raw = encode_fixed_gain_q8(clamped).to_le_bytes();
        // OP_WRITE (0x01), DAC_OFFSET (0x03), len (2), i16_le
        self.write_raw(&key, rid, &[OP_WRITE, CMD_DAC_OFFSET, 2, raw[0], raw[1]])?;
        thread::sleep(Duration::from_millis(50));
        // OP_WRITE (0x01), OFFSET_SAVE_FLASH (0x04), len (0)
        self.write_raw(&key, rid, &[OP_WRITE, CMD_OFFSET_SAVE_FLASH, 0])?;
        thread::sleep(Duration::from_millis(150));

        self.get_status()
    }

    /// Reads the current PEQ pre-gain (`-12.0` to `+12.0` dB) from the device.
    pub fn read_pre_gain(&mut self) -> Result<f32, HidError> {
        let Some((key, cand)) = self.open_primary_device()? else {
            return Err(HidError::DeviceNotFound(String::from(
                "No Moondrop device connected",
            )));
        };
        let rid = default_report_id_for_device(cand.vendor_id, cand.product_id);

        let reply = self.query_raw(&key, rid, &[OP_READ, CMD_PRE_GAIN, 0])?;
        if reply.len() >= 5 {
            let raw_i16 = i16::from_le_bytes([reply[3], reply[4]]);
            Ok(decode_fixed_gain_q8(raw_i16))
        } else {
            Ok(0.0)
        }
    }

    /// Sets the PEQ pre-gain (`-12.0` to `+12.0` dB) on the device and persists to flash.
    pub fn set_pre_gain(&mut self, pre_gain_db: f32) -> Result<f32, HidError> {
        let Some((key, cand)) = self.open_primary_device()? else {
            return Err(HidError::DeviceNotFound(String::from(
                "No Moondrop device connected",
            )));
        };
        let rid = default_report_id_for_device(cand.vendor_id, cand.product_id);

        let (raw_i16, write_cmd, flash_cmd) = build_pre_gain_write_cmds(pre_gain_db);
        // OP_WRITE (0x01), PRE_GAIN (0x23 / 35), len (2), i16_le
        self.write_raw(&key, rid, &write_cmd)?;
        thread::sleep(Duration::from_millis(50));
        // OP_WRITE (0x01), OFFSET_SAVE_FLASH (0x04), len (0)
        self.write_raw(&key, rid, &flash_cmd)?;
        thread::sleep(Duration::from_millis(150));

        Ok(decode_fixed_gain_q8(raw_i16))
    }

    /// Reads all 8 parametric EQ bands from the device.
    pub fn read_peq_bands(&mut self) -> Result<Vec<PeqBand>, HidError> {
        let Some((key, cand)) = self.open_primary_device()? else {
            return Err(HidError::DeviceNotFound(String::from(
                "No Moondrop device connected",
            )));
        };
        let rid = default_report_id_for_device(cand.vendor_id, cand.product_id);
        let defaults = default_flat_bands();
        let mut bands = Vec::with_capacity(RAYS_PEQ_BAND_COUNT);

        for (idx, default_band) in defaults.iter().enumerate() {
            let cmd = build_eq_update_read_cmd(idx as u8);
            let reply = self.query_raw(&key, rid, &cmd)?;
            let band = decode_eq_update_reply(&reply).unwrap_or(*default_band);
            bands.push(band);
            thread::sleep(Duration::from_millis(50));
        }

        Ok(bands)
    }

    /// Writes up to 8 parametric EQ bands to Custom PEQ (`RAYS_PEQ_INDEX = 7`), enables all bands,
    /// and optionally commits to flash.
    pub fn write_peq_bands(&mut self, bands: &[PeqBand], save_flash: bool) -> Result<(), HidError> {
        let Some((key, cand)) = self.open_primary_device()? else {
            return Err(HidError::DeviceNotFound(String::from(
                "No Moondrop device connected",
            )));
        };
        let rid = default_report_id_for_device(cand.vendor_id, cand.product_id);

        // Switch active EQ slot to Custom PEQ (7)
        self.write_raw(&key, rid, &[OP_WRITE, CMD_EQ_ACTIVE, 1, RAYS_PEQ_INDEX])?;
        thread::sleep(Duration::from_millis(50));

        // Write each band's Q30 biquad coefficients and metadata
        for (idx, band) in bands.iter().take(RAYS_PEQ_BAND_COUNT).enumerate() {
            let cmd = build_eq_update_write_cmd(idx as u8, band, RAYS_PEQ_INDEX);
            self.write_raw(&key, rid, &cmd)?;
            thread::sleep(Duration::from_millis(25));
        }

        // Enable all PEQ bands
        let enable_cmd = build_enable_all_peq_cmd();
        self.write_raw(&key, rid, &enable_cmd)?;
        thread::sleep(Duration::from_millis(50));

        if save_flash {
            self.write_raw(&key, rid, &[OP_WRITE, CMD_EQ_SAVE_FLASH, 0])?;
            thread::sleep(Duration::from_millis(200));
        }

        Ok(())
    }

    /// Writes up to 8 PEQ bands to Custom PEQ (`Slot 7`), automatically computes and applies
    /// anti-clipping negative `PRE_GAIN` (matching MOONDROP Hub's `writeParameters` + `preGain:"auto"`),
    /// and commits both EQ and offset tables to flash. Returns the applied pre-gain in dB.
    pub fn write_peq_bands_with_auto_pre_gain(
        &mut self,
        bands: &[PeqBand],
        save_flash: bool,
    ) -> Result<f32, HidError> {
        let auto_pre_gain = calculate_auto_pre_gain_db(bands);
        self.write_peq_bands(bands, false)?;

        let Some((key, cand)) = self.open_primary_device()? else {
            return Err(HidError::DeviceNotFound(String::from(
                "No Moondrop device connected",
            )));
        };
        let rid = default_report_id_for_device(cand.vendor_id, cand.product_id);
        let (_raw, pre_cmd, offset_flash) = build_pre_gain_write_cmds(auto_pre_gain);
        self.write_raw(&key, rid, &pre_cmd)?;
        thread::sleep(Duration::from_millis(50));

        if save_flash {
            self.write_raw(&key, rid, &[OP_WRITE, CMD_EQ_SAVE_FLASH, 0])?;
            thread::sleep(Duration::from_millis(200));
            self.write_raw(&key, rid, &offset_flash)?;
            thread::sleep(Duration::from_millis(150));
        }

        Ok(auto_pre_gain)
    }

    /// Writes 8 PEQ bands and explicit `pre_gain_db` to live DSP RAM without flash wear
    /// (used by A/B Quick Compare so users can audition Custom vs Flat immediately).
    pub fn write_peq_preview(
        &mut self,
        bands: &[PeqBand],
        pre_gain_db: f32,
    ) -> Result<f32, HidError> {
        self.write_peq_bands(bands, false)?;

        let Some((key, cand)) = self.open_primary_device()? else {
            return Err(HidError::DeviceNotFound(String::from(
                "No Moondrop device connected",
            )));
        };
        let rid = default_report_id_for_device(cand.vendor_id, cand.product_id);
        let (raw_i16, pre_cmd, _) = build_pre_gain_write_cmds(pre_gain_db);
        self.write_raw(&key, rid, &pre_cmd)?;
        thread::sleep(Duration::from_millis(30));

        Ok(decode_fixed_gain_q8(raw_i16))
    }

    // --- WebHID bridge methods (for embedded MOONDROP Hub WebView) ---

    /// Lists all connected supported Moondrop / USB20 HID devices for the WebHID bridge.
    pub fn list_devices(&mut self) -> Result<Vec<HidDeviceDto>, HidError> {
        let ordered = self.refresh_candidates()?;
        Ok(ordered
            .into_iter()
            .map(|(key, cand)| {
                let opened = self.open_devices.contains_key(&key);
                let report_id = default_report_id_for_device(cand.vendor_id, cand.product_id);
                HidDeviceDto {
                    device_key: key,
                    vendor_id: cand.vendor_id,
                    product_id: cand.product_id,
                    product_name: cand.product_name,
                    usage_page: cand.usage_page,
                    usage: cand.usage,
                    interface_number: cand.interface_number,
                    report_id,
                    opened,
                }
            })
            .collect())
    }

    /// Opens (or reuses) an OS HID handle for the specified `device_key`.
    pub fn open_device_by_key(&mut self, device_key: &str) -> Result<HidDeviceDto, HidError> {
        if !self.path_by_key.contains_key(device_key) {
            let _ = self.refresh_candidates()?;
        }
        let cand = self
            .path_by_key
            .get(device_key)
            .cloned()
            .ok_or_else(|| HidError::DeviceNotFound(device_key.to_string()))?;

        if !self.open_devices.contains_key(device_key) {
            let c_path = CString::new(cand.path.clone())
                .map_err(|_| HidError::DeviceNotFound(cand.path.clone()))?;
            let device = self.api.open_path(c_path.as_c_str())?;
            self.open_devices.insert(device_key.to_string(), device);
        }

        let report_id = default_report_id_for_device(cand.vendor_id, cand.product_id);
        Ok(HidDeviceDto {
            device_key: device_key.to_string(),
            vendor_id: cand.vendor_id,
            product_id: cand.product_id,
            product_name: cand.product_name,
            usage_page: cand.usage_page,
            usage: cand.usage,
            interface_number: cand.interface_number,
            report_id,
            opened: true,
        })
    }

    /// Closes an open HID device handle by key.
    pub fn close_device_by_key(&mut self, device_key: &str) -> Result<(), HidError> {
        self.open_devices.remove(device_key);
        Ok(())
    }

    /// Sends a WebHID output report and, for read queries (`OP_READ` / upgrade `report_id == 1`),
    /// synchronously reads and returns the device's reply as an `InputReportEventPayload`.
    pub fn send_report_with_reply(
        &mut self,
        device_key: &str,
        report_id: u8,
        data: &[u8],
    ) -> Result<Option<InputReportEventPayload>, HidError> {
        if !self.open_devices.contains_key(device_key) {
            let _ = self.open_device_by_key(device_key)?;
        }

        let expects_immediate_reply = data.first().copied() == Some(OP_READ) || report_id == 1;
        let packet = build_output_report_packet(report_id, data, STANDARD_REPORT_LEN);

        if expects_immediate_reply {
            let expected_read_rid = if report_id == 1 { 2 } else { report_id };
            let mut rbuf = [0u8; 256];
            for attempt in 0..3 {
                let outcome: Result<Option<(u8, Vec<u8>)>, hidapi::HidError> = {
                    let device = self
                        .open_devices
                        .get(device_key)
                        .ok_or_else(|| HidError::DeviceNotOpen(device_key.to_string()))?;

                    let mut drain_err = None;
                    for _ in 0..16 {
                        match device.read_timeout(&mut rbuf, 0) {
                            Ok(0) => break,
                            Ok(_) => continue,
                            Err(err) => {
                                drain_err = Some(err);
                                break;
                            }
                        }
                    }
                    if let Some(err) = drain_err {
                        Err(err)
                    } else if let Err(err) = device.write(&packet) {
                        Err(err)
                    } else {
                        match device.read_timeout(&mut rbuf, 120) {
                            Ok(n) if n > 0 => {
                                Ok(Some(normalize_input_report(&rbuf[..n], expected_read_rid)))
                            }
                            Ok(_) => Ok(None),
                            Err(err) => Err(err),
                        }
                    }
                };

                match outcome {
                    Ok(Some((actual_rid, reply_data))) => {
                        return Ok(Some(InputReportEventPayload {
                            device_key: device_key.to_string(),
                            report_id: actual_rid,
                            data: reply_data,
                        }));
                    }
                    Ok(None) if attempt < 2 => {
                        thread::sleep(Duration::from_millis(15));
                    }
                    Ok(None) => return Ok(None),
                    Err(err) => {
                        self.open_devices.remove(device_key);
                        return Err(err.into());
                    }
                }
            }
            Ok(None)
        } else {
            let res = {
                let device = self
                    .open_devices
                    .get(device_key)
                    .ok_or_else(|| HidError::DeviceNotOpen(device_key.to_string()))?;
                device.write(&packet)
            };
            if let Err(err) = res {
                self.open_devices.remove(device_key);
                return Err(err.into());
            }
            Ok(None)
        }
    }

    /// Sends a WebHID feature report (used by `USB20` firmware upgrade bootloader).
    pub fn send_feature_report(
        &mut self,
        device_key: &str,
        report_id: u8,
        data: &[u8],
    ) -> Result<(), HidError> {
        if !self.open_devices.contains_key(device_key) {
            let _ = self.open_device_by_key(device_key)?;
        }
        let packet = build_output_report_packet(report_id, data, data.len());
        let res = {
            let device = self
                .open_devices
                .get(device_key)
                .ok_or_else(|| HidError::DeviceNotOpen(device_key.to_string()))?;
            device.send_feature_report(&packet)
        };
        if let Err(err) = res {
            self.open_devices.remove(device_key);
            return Err(err.into());
        }
        Ok(())
    }

    /// Receives a WebHID feature report.
    pub fn receive_feature_report(
        &mut self,
        device_key: &str,
        report_id: u8,
    ) -> Result<Vec<u8>, HidError> {
        if !self.open_devices.contains_key(device_key) {
            let _ = self.open_device_by_key(device_key)?;
        }
        let mut buf = vec![0u8; STANDARD_REPORT_LEN + 1];
        buf[0] = report_id;
        let res = {
            let device = self
                .open_devices
                .get(device_key)
                .ok_or_else(|| HidError::DeviceNotOpen(device_key.to_string()))?;
            device.get_feature_report(&mut buf)
        };
        match res {
            Ok(n) => {
                let (_, payload) = normalize_input_report(&buf[..n], report_id);
                Ok(payload)
            }
            Err(err) => {
                self.open_devices.remove(device_key);
                Err(err.into())
            }
        }
    }

    /// Non-blocking poll for any unsolicited HID input reports (e.g. hardware volume buttons).
    pub fn poll_unsolicited_input_reports(&mut self) -> Vec<InputReportEventPayload> {
        let mut events = Vec::new();
        let mut dead_keys = Vec::new();
        let mut rbuf = [0u8; 256];

        for (key, device) in &self.open_devices {
            let expected_rid = self
                .path_by_key
                .get(key)
                .map(|c| default_report_id_for_device(c.vendor_id, c.product_id))
                .unwrap_or(MOONDROP_REPORT_ID);

            for _ in 0..8 {
                match device.read_timeout(&mut rbuf, 0) {
                    Ok(n) if n > 0 => {
                        let (actual_rid, data) = normalize_input_report(&rbuf[..n], expected_rid);
                        events.push(InputReportEventPayload {
                            device_key: key.clone(),
                            report_id: actual_rid,
                            data,
                        });
                    }
                    Ok(_) => break,
                    Err(_) => {
                        dead_keys.push(key.clone());
                        break;
                    }
                }
            }
        }

        for k in dead_keys {
            self.open_devices.remove(&k);
        }

        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_supported_moondrop_device_recognizes_rays_and_usb20() {
        assert!(is_supported_moondrop_device(0x35d8, 0x011b)); // Moondrop Rays
        assert!(is_supported_moondrop_device(0x35d8, 0x011e)); // AG Rays
        assert!(is_supported_moondrop_device(0x0666, 0x0888)); // USB20 bootloader
        assert!(!is_supported_moondrop_device(0x046d, 0xc52b)); // Unrelated mouse
    }

    #[test]
    fn interface_priority_score_prefers_vendor_defined_usage_page() {
        let vendor_score = interface_priority_score(0xff00, 0x0001, 3);
        let consumer_score = interface_priority_score(0x000c, 0x0001, 2);
        let keyboard_score = interface_priority_score(0x0001, 0x0006, 1);

        assert!(vendor_score > consumer_score);
        assert!(vendor_score > keyboard_score);
    }

    #[test]
    fn select_best_candidates_picks_rays_mi03_with_report_75_over_mi04_consumer_keys() {
        let mi04_desc = [
            0x05, 0x0c, 0x09, 0x01, 0xa1, 0x01, 0x85, 0x03, 0x09, 0xe9, 0x09, 0xea, 0x09, 0xcd,
            0x09, 0xcf, 0x09, 0xb6, 0x09, 0xb5, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x06,
            0x81, 0x02, 0x75, 0x02, 0x95, 0x01, 0x81, 0x03, 0xc0,
        ];
        let mi03_desc = [
            0x05, 0x0c, 0x09, 0x01, 0xa1, 0x01, 0x85, 0x4b, 0x09, 0x01, 0x15, 0x00, 0x25, 0x00,
            0x75, 0x08, 0x95, 0x3f, 0x81, 0x03, 0x85, 0x54, 0x09, 0x03, 0x15, 0x00, 0x25, 0x00,
            0x75, 0x08, 0x95, 0x3f, 0x81, 0x03, 0x85, 0x4b, 0x09, 0x02, 0x15, 0x00, 0x25, 0x00,
            0x75, 0x08, 0x95, 0x3f, 0x91, 0x02, 0x85, 0x54, 0x09, 0x04, 0x15, 0x00, 0x25, 0x00,
            0x75, 0x08, 0x95, 0x3f, 0x91, 0x02, 0xc0,
        ];

        let parsed_mi04 = parse_report_descriptor(&mi04_desc);
        assert_eq!(parsed_mi04.input_report_ids, vec![3]);
        assert!(parsed_mi04.output_report_ids.is_empty());

        let parsed_mi03 = parse_report_descriptor(&mi03_desc);
        assert_eq!(parsed_mi03.input_report_ids, vec![75, 84]);
        assert_eq!(parsed_mi03.output_report_ids, vec![75, 84]);
        assert!(parsed_mi03.supports_report_pair(75));

        let candidates = vec![
            HidInterfaceCandidate {
                path: "\\\\?\\HID#VID_35D8&PID_011B&MI_04".to_string(),
                vendor_id: 0x35d8,
                product_id: 0x011b,
                product_name: "MOONDROP Rays".to_string(),
                usage_page: 0x000c,
                usage: 0x0001,
                interface_number: 4,
                descriptor: parsed_mi04,
            },
            HidInterfaceCandidate {
                path: "\\\\?\\HID#VID_35D8&PID_011B&MI_03".to_string(),
                vendor_id: 0x35d8,
                product_id: 0x011b,
                product_name: "MOONDROP Rays".to_string(),
                usage_page: 0x000c,
                usage: 0x0001,
                interface_number: 3,
                descriptor: parsed_mi03,
            },
        ];

        let selected = select_best_candidates(candidates);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].interface_number, 3);
        assert!(selected[0].path.contains("MI_03"));
    }

    #[test]
    fn build_output_report_packet_pads_short_payload_to_64_bytes() {
        let payload = [0x80, 0x0c, 0x00]; // OP_READ, FIRMWARE_VERSION, len 0
        let packet = build_output_report_packet(75, &payload, STANDARD_REPORT_LEN);

        assert_eq!(packet.len(), 64);
        assert_eq!(packet[0], 75);
        assert_eq!(&packet[1..4], &[0x80, 0x0c, 0x00]);
        assert!(packet[4..].iter().all(|&b| b == 0));
    }

    #[test]
    fn normalize_input_report_strips_leading_report_id_when_present() {
        let raw_with_id = [75u8, 0x80, 0x0c, 0x05, b'1', b'.', b'0', b'.', b'0'];
        let (rid1, data1) = normalize_input_report(&raw_with_id, 75);
        assert_eq!(rid1, 75);
        assert_eq!(data1, vec![0x80, 0x0c, 0x05, b'1', b'.', b'0', b'.', b'0']);

        let raw_without_id = [0x80u8, 0x0c, 0x05, b'1', b'.', b'0', b'.', b'0'];
        let (rid2, data2) = normalize_input_report(&raw_without_id, 75);
        assert_eq!(rid2, 75);
        assert_eq!(data2, vec![0x80, 0x0c, 0x05, b'1', b'.', b'0', b'.', b'0']);
    }

    #[test]
    fn encode_and_decode_fixed_gain_q8_roundtrips_cleanly() {
        assert_eq!(encode_fixed_gain_q8(0.0), 0);
        assert_eq!(encode_fixed_gain_q8(-3.5), -896);
        assert_eq!(decode_fixed_gain_q8(-896), -3.5);
        assert_eq!(decode_fixed_gain_q8(0), 0.0);
        assert_eq!(encode_fixed_gain_q8(f32::NAN), 0);
    }

    #[test]
    fn pre_gain_clamping_and_encoding_enforces_range() {
        assert_eq!(encode_pre_gain_q8(-20.0), -12 * 256);
        assert_eq!(encode_pre_gain_q8(20.0), 12 * 256);
        assert_eq!(encode_pre_gain_q8(0.0), 0);
        assert_eq!(encode_pre_gain_q8(-4.5), -1152);
        assert_eq!(encode_pre_gain_q8(3.5), 896);
        assert_eq!(encode_pre_gain_q8(f32::NAN), 0);
        assert_eq!(encode_pre_gain_q8(f32::INFINITY), 0);
        assert_eq!(decode_fixed_gain_q8(encode_pre_gain_q8(-4.5)), -4.5);
        assert_eq!(decode_fixed_gain_q8(encode_pre_gain_q8(3.5)), 3.5);
    }

    #[test]
    fn decode_firmware_string_extracts_clean_ascii_version() {
        let pkt = [0x80, 0x0c, 0x00, b'0', b'.', b'6', 0x00, 0x00];
        assert_eq!(decode_firmware_string(&pkt), "0.6");
        assert_eq!(decode_firmware_string(&[0x80, 0x0c]), "Unknown");
        assert_eq!(decode_firmware_string(&[0x80, 0x0c, 0x00, 0x00]), "Unknown");
    }

    #[test]
    fn disconnected_status_has_safe_defaults() {
        let status = DeviceStatusDto::disconnected();
        assert!(!status.connected);
        assert!(status.device_key.is_none());
        assert_eq!(status.product_name, "No Device Connected");
        assert_eq!(status.vendor_id, 0);
        assert_eq!(status.product_id, 0);
        assert_eq!(status.firmware_version, "—");
        assert_eq!(status.active_eq_index, 0);
        assert_eq!(status.global_gain_db, 0.0);
    }

    #[test]
    fn reply_matches_command_validates_command_byte_and_rejects_mismatched_or_short_packets() {
        let fw_cmd = [OP_READ, CMD_FIRMWARE_VERSION, 0x00];
        let fw_reply = [0x80, CMD_FIRMWARE_VERSION, 0x03, b'0', b'.', b'6'];
        let unsolicited_volume = [0x00, 0x24, 0x01, 0x50];
        let stale_eq_ack = [0x01, CMD_EQ_ACTIVE, 0x00];

        assert!(reply_matches_command(&fw_reply, &fw_cmd));
        assert!(!reply_matches_command(&unsolicited_volume, &fw_cmd));
        assert!(!reply_matches_command(&stale_eq_ack, &fw_cmd));
        assert!(!reply_matches_command(&[], &fw_cmd));
        assert!(!reply_matches_command(&[0x80], &fw_cmd));
        assert!(!reply_matches_command(&fw_reply, &[]));
        assert!(!reply_matches_command(&fw_reply, &[0x80]));
    }

    #[test]
    fn no_device_connected_returns_safe_status_and_device_not_found_on_writes() {
        let mut mgr = HidManager::new_with_empty_bus_for_test().expect("hidapi init");
        let status = mgr
            .get_status()
            .expect("status should not error when disconnected");
        assert_eq!(status, DeviceStatusDto::disconnected());

        assert!(matches!(
            mgr.set_eq_preset(0),
            Err(HidError::DeviceNotFound(_))
        ));
        assert!(matches!(
            mgr.set_global_gain(-3.0),
            Err(HidError::DeviceNotFound(_))
        ));
        assert!(matches!(
            mgr.read_pre_gain(),
            Err(HidError::DeviceNotFound(_))
        ));
        assert!(matches!(
            mgr.set_pre_gain(1.5),
            Err(HidError::DeviceNotFound(_))
        ));
        assert!(matches!(
            mgr.read_peq_bands(),
            Err(HidError::DeviceNotFound(_))
        ));
        assert!(matches!(
            mgr.write_peq_bands(&default_flat_bands(), true),
            Err(HidError::DeviceNotFound(_))
        ));
    }

    fn sample_candidate(path: &str) -> HidInterfaceCandidate {
        HidInterfaceCandidate {
            path: path.to_string(),
            vendor_id: MOONDROP_VENDOR_ID,
            product_id: MOONDROP_RAYS_PRODUCT_ID,
            product_name: "MOONDROP Rays".to_string(),
            usage_page: 0xff00,
            usage: 0x0001,
            interface_number: 3,
            descriptor: DescriptorSummary {
                input_report_ids: vec![MOONDROP_REPORT_ID],
                output_report_ids: vec![MOONDROP_REPORT_ID],
            },
        }
    }

    #[test]
    fn build_pre_gain_write_cmds_includes_offset_save_flash_command() {
        let (raw_i16, write_cmd, flash_cmd) = build_pre_gain_write_cmds(-4.5);
        assert_eq!(raw_i16, -1152);
        let le = raw_i16.to_le_bytes();
        assert_eq!(write_cmd, [OP_WRITE, CMD_PRE_GAIN, 2, le[0], le[1]]);
        assert_eq!(flash_cmd, [OP_WRITE, CMD_OFFSET_SAVE_FLASH, 0]);
    }

    #[test]
    fn query_device_status_returns_disconnected_on_mid_query_error() {
        let cand = sample_candidate(r"\\?\HID#VID_35D8&PID_011B&MI_03#port1");

        // Error on 1st query (FIRMWARE_VERSION) short-circuits immediately
        let mut calls = 0;
        let status1 = query_device_status_with("k".to_string(), cand.clone(), |_| {
            calls += 1;
            Err(HidError::DeviceNotOpen("k".to_string()))
        });
        assert_eq!(status1, DeviceStatusDto::disconnected());
        assert_eq!(calls, 1);

        // Error on 2nd query (EQ_ACTIVE) short-circuits and reports disconnected
        let mut calls2 = 0;
        let status2 = query_device_status_with("k".to_string(), cand.clone(), |cmd| {
            calls2 += 1;
            if cmd[1] == CMD_FIRMWARE_VERSION {
                Ok(vec![0x80, CMD_FIRMWARE_VERSION, 3, b'0', b'.', b'6', 0])
            } else {
                Err(HidError::DeviceNotOpen("k".to_string()))
            }
        });
        assert_eq!(status2, DeviceStatusDto::disconnected());
        assert_eq!(calls2, 2);

        // Error on 3rd query (DAC_OFFSET) reports disconnected
        let status3 = query_device_status_with("k".to_string(), cand.clone(), |cmd| match cmd[1] {
            CMD_FIRMWARE_VERSION => Ok(vec![0x80, CMD_FIRMWARE_VERSION, 3, b'0', b'.', b'6', 0]),
            CMD_EQ_ACTIVE => Ok(vec![0x80, CMD_EQ_ACTIVE, 1, 3]),
            _ => Err(HidError::DeviceNotOpen("k".to_string())),
        });
        assert_eq!(status3, DeviceStatusDto::disconnected());

        // Empty Ok(vec![]) on an optional query still succeeds gracefully as connected
        let status_partial = query_device_status_with("k".to_string(), cand, |cmd| match cmd[1] {
            CMD_FIRMWARE_VERSION => Ok(vec![0x80, CMD_FIRMWARE_VERSION, 3, b'0', b'.', b'6', 0]),
            CMD_EQ_ACTIVE => Ok(vec![]),
            _ => Ok(vec![0x80, CMD_DAC_OFFSET, 2, 0x00, 0xfe]), // -2.0 dB
        });
        assert!(status_partial.connected);
        assert_eq!(status_partial.firmware_version, "0.6");
        assert_eq!(status_partial.active_eq_index, 0);
        assert_eq!(status_partial.global_gain_db, -2.0);
    }

    #[test]
    fn should_cache_descriptor_rejects_empty_and_accepts_non_empty() {
        assert!(!should_cache_descriptor(&DescriptorSummary::default()));
        assert!(should_cache_descriptor(&DescriptorSummary {
            input_report_ids: vec![3],
            output_report_ids: vec![],
        }));
        assert!(should_cache_descriptor(&DescriptorSummary {
            input_report_ids: vec![],
            output_report_ids: vec![75],
        }));
    }

    #[test]
    fn should_retain_open_device_invalidates_on_unplug_or_usb_port_path_change() {
        let key = "moondrop-35d8-011b";
        let mut prev = HashMap::new();
        prev.insert(
            key.to_string(),
            sample_candidate(r"\\?\HID#VID_35D8&PID_011B&MI_03#portA"),
        );

        // Same path -> retain
        let mut active_same = HashMap::new();
        active_same.insert(
            key.to_string(),
            sample_candidate(r"\\?\HID#VID_35D8&PID_011B&MI_03#portA"),
        );
        assert!(should_retain_open_device(key, &prev, &active_same));

        // Different USB port path -> evict open handle so new path is opened
        let mut active_moved = HashMap::new();
        active_moved.insert(
            key.to_string(),
            sample_candidate(r"\\?\HID#VID_35D8&PID_011B&MI_03#portB"),
        );
        assert!(!should_retain_open_device(key, &prev, &active_moved));

        // Device unplugged -> evict
        let active_empty = HashMap::new();
        assert!(!should_retain_open_device(key, &prev, &active_empty));
    }
}
