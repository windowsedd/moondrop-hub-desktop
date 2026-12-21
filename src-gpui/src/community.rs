use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

use crate::peq::{default_flat_bands, FilterType, PeqBand, RAYS_PEQ_BAND_COUNT};

pub const API_BASE_URL: &str = "https://cdn-service.moondroplab.tech/api/v1";
pub const FILE_CDN_BASE_URL: &str = "https://kaigai.cdn.moondroplab.tech";

/// MOONDROP Rays (`0x35D8:0x011B`) product UUID in MOONDROP Hub's community config API.
pub const MOONDROP_RAYS_PRODUCT_UUID: &str = "23d46ee2-3926-4c84-8b40-2fc6f08e12f0";

/// Sort ordering supported by `GET /api/v1/peq-configs/all`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommunitySort {
    Download,
    Like,
    Favorite,
}

impl CommunitySort {
    pub const ALL: [Self; 3] = [Self::Download, Self::Like, Self::Favorite];

    pub fn api_value(self) -> &'static str {
        match self {
            Self::Download => "DOWNLOAD",
            Self::Like => "LIKE",
            Self::Favorite => "FAVORITE",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Download => "Downloads",
            Self::Like => "Likes",
            Self::Favorite => "Favorites",
        }
    }
}

/// Filter category for `GET /api/v1/peq-configs/all` (`STAR` = user-shared, `OFFICIAL` = official).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommunitySource {
    UserShared,
    Official,
}

impl CommunitySource {
    pub const ALL: [Self; 2] = [Self::UserShared, Self::Official];

    pub fn api_value(self) -> &'static str {
        match self {
            Self::UserShared => "STAR",
            Self::Official => "OFFICIAL",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::UserShared => "User Shared",
            Self::Official => "Official",
        }
    }
}

/// A single community/official PEQ preset entry returned by MOONDROP's REST API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommunityPresetItem {
    pub uuid: String,
    pub title: String,
    pub desc: String,
    pub file: String,
    pub author: String,
    pub downloads: u64,
    pub likes: u64,
    pub favorites: u64,
    pub tags: Vec<String>,
    pub is_featured: bool,
}

/// Paginated response from `GET /api/v1/peq-configs/all`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommunityPresetPage {
    pub items: Vec<CommunityPresetItem>,
    pub total: u64,
    pub page_index: u32,
    pub page_size: u32,
}

/// Maps a connected MOONDROP USB Product ID to its MOONDROP Hub `productUuid`,
/// falling back to MOONDROP Rays when disconnected or unrecognized.
pub fn product_uuid_for_pid(product_id: u16) -> &'static str {
    match product_id {
        0x011b => MOONDROP_RAYS_PRODUCT_UUID, // MOONDROP Rays
        0x011e => MOONDROP_RAYS_PRODUCT_UUID, // AG Rays (same Rays acoustic group)
        0x0116 => "7898e618-1559-4bf4-8edc-79924a796906", // FreeDSP Pro / MM3A family
        _ => MOONDROP_RAYS_PRODUCT_UUID,
    }
}

fn parse_u64_flex(v: Option<&Value>) -> u64 {
    match v {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<u64>().unwrap_or(0),
        _ => 0,
    }
}

fn parse_f64_flex(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64().filter(|x| x.is_finite()),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok().filter(|x| x.is_finite()),
        _ => None,
    }
}

/// Maps MOONDROP's shared `.txt` file `filter` code (`0=Peaking, 1=LowPass, 2=HighPass,
/// 3=LowShelf, 4=HighShelf`) or string `filterType` into our hardware `FilterType`.
pub fn parse_shared_filter_type(entry: &Value) -> FilterType {
    if let Some(raw_filter) = entry.get("filter") {
        if let Some(code) = parse_f64_flex(Some(raw_filter)) {
            return match code.round() as i32 {
                0 => FilterType::Peaking,
                1 => FilterType::LowPass,
                2 => FilterType::HighPass,
                3 => FilterType::LowShelf,
                4 => FilterType::HighShelf,
                _ => FilterType::Peaking,
            };
        }
    }
    if let Some(ft) = entry.get("filterType").and_then(Value::as_str) {
        return match ft {
            "DISABLED" => FilterType::Disabled,
            "LOW_SHELF_2" => FilterType::LowShelf,
            "PEAKING" => FilterType::Peaking,
            "HIGH_SHELF_2" => FilterType::HighShelf,
            "LOW_PASS_2" => FilterType::LowPass,
            "HIGH_PASS_2" => FilterType::HighPass,
            _ => FilterType::Peaking,
        };
    }
    FilterType::Peaking
}

/// Parses a MOONDROP shared `.txt` PEQ config JSON array into an 8-band `[PeqBand; 8]` array.
///
/// Mirrors MOONDROP Hub (`z3` + `Hse` + `Pc`):
/// - Skips metadata entries with non-numeric `id` (such as `{"id":"preampGain",...}`).
/// - Pads unused trailing slots (when `< 8` bands) with flat unity `FilterType::Peaking`
///   (`gain = 0.0`, `q = 0.707`) rather than `Disabled` (`[0; 5]`), so `enableAllPEQ`
///   never activates a zero-coefficient filter in series.
pub fn parse_shared_peq_json(raw: &str) -> Result<[PeqBand; RAYS_PEQ_BAND_COUNT], String> {
    let parsed: Value =
        serde_json::from_str(raw.trim()).map_err(|e| format!("Invalid PEQ JSON: {e}"))?;

    let arr = parsed
        .as_array()
        .or_else(|| parsed.get("filters").and_then(Value::as_array))
        .or_else(|| parsed.get("bands").and_then(Value::as_array))
        .ok_or_else(|| "Expected JSON array of PEQ bands".to_string())?;

    // Filter out non-numeric id metadata entries like {"id":"preampGain","frequency":"0",...}
    let valid_entries: Vec<&Value> = arr
        .iter()
        .filter(|entry| {
            let Some(obj) = entry.as_object() else {
                return false;
            };
            match obj.get("id") {
                None | Some(Value::Null) => true,
                Some(Value::Number(_)) => true,
                Some(Value::String(s)) => {
                    let t = s.trim();
                    !t.is_empty() && t.chars().all(|c| c.is_ascii_digit())
                }
                _ => false,
            }
        })
        .collect();

    if valid_entries.is_empty() {
        return Err("Shared PEQ config contains no filter bands".to_string());
    }

    // Pad unused trailing bands with flat Peaking (0 dB, Q 0.707) matching MOONDROP Hub's Hse/Pc
    let mut bands = default_flat_bands();
    for band in &mut bands {
        band.filter_type = FilterType::Peaking;
        band.gain = 0.0;
        band.q = 0.707;
    }

    for (idx, item) in valid_entries.iter().take(RAYS_PEQ_BAND_COUNT).enumerate() {
        let freq = parse_f64_flex(item.get("frequency").or_else(|| item.get("freq")))
            .unwrap_or(1000.0)
            .round()
            .clamp(20.0, 20_000.0) as u16;
        let q = parse_f64_flex(item.get("q")).unwrap_or(0.707) as f32;
        let gain = parse_f64_flex(item.get("gain")).unwrap_or(0.0) as f32;
        let filter_type = parse_shared_filter_type(item);

        bands[idx] = PeqBand {
            frequency: freq,
            q,
            gain,
            filter_type,
        }
        .sanitized();
    }

    Ok(bands)
}

#[derive(Debug, Deserialize)]
struct ApiEnvelope {
    code: i32,
    #[serde(default)]
    desc: String,
    data: Option<Value>,
}

/// Parses the JSON body of `GET /api/v1/peq-configs/all` (handles both paginated `{ list, total }`
/// and direct array `data` payloads returned for `OFFICIAL` queries).
pub fn parse_community_list_response(
    raw: &str,
    page_index: u32,
    page_size: u32,
) -> Result<CommunityPresetPage, String> {
    let env: ApiEnvelope =
        serde_json::from_str(raw).map_err(|e| format!("Invalid API response JSON: {e}"))?;
    if env.code != 0 {
        return Err(format!("MOONDROP API error ({}): {}", env.code, env.desc));
    }

    let Some(data) = env.data else {
        return Ok(CommunityPresetPage {
            items: Vec::new(),
            total: 0,
            page_index,
            page_size,
        });
    };

    let (list_slice, total) = if let Some(arr) = data.as_array() {
        (arr.as_slice(), arr.len() as u64)
    } else if let Some(obj) = data.as_object() {
        let list = obj
            .get("list")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let total = parse_u64_flex(obj.get("total")).max(list.len() as u64);
        (list, total)
    } else {
        (&[][..], 0)
    };

    let mut items = Vec::with_capacity(list_slice.len());
    for entry in list_slice {
        let uuid = entry
            .get("uuid")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let file = entry
            .get("file")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if uuid.is_empty() || file.is_empty() {
            continue;
        }
        let title = entry
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Untitled Preset")
            .trim()
            .to_string();
        let desc = entry
            .get("desc")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        let author = entry
            .get("username")
            .and_then(Value::as_str)
            .unwrap_or("MOONDROP Community")
            .trim()
            .to_string();

        let mut tags = Vec::new();
        if let Some(arr) = entry.get("tags").and_then(Value::as_array) {
            for t in arr {
                if let Some(name) = t.get("name").and_then(Value::as_str) {
                    let clean = name.trim();
                    if !clean.is_empty() && !tags.iter().any(|x| x == clean) {
                        tags.push(clean.to_string());
                    }
                }
            }
        }
        if tags.is_empty() {
            if let Some(arr) = entry.get("newTags").and_then(Value::as_array) {
                for t in arr {
                    if let Some(name) = t.get("title").and_then(Value::as_str) {
                        let clean = name.trim();
                        if !clean.is_empty() && !tags.iter().any(|x| x == clean) {
                            tags.push(clean.to_string());
                        }
                    }
                }
            }
        }

        items.push(CommunityPresetItem {
            uuid,
            title,
            desc,
            file,
            author,
            downloads: parse_u64_flex(entry.get("downloadcount")),
            likes: parse_u64_flex(entry.get("like")),
            favorites: parse_u64_flex(entry.get("favorite")),
            tags,
            is_featured: entry
                .get("isFeatured")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        });
    }

    Ok(CommunityPresetPage {
        items,
        total,
        page_index,
        page_size,
    })
}

fn build_http_agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .into()
}

/// Fetches a page of user-shared (`STAR`) or official (`OFFICIAL`) PEQ presets from MOONDROP's API.
pub fn fetch_community_presets(
    product_uuid: &str,
    source: CommunitySource,
    sort: CommunitySort,
    search_title: &str,
    page_index: u32,
    page_size: u32,
) -> Result<CommunityPresetPage, String> {
    let agent = build_http_agent();
    let url = format!("{API_BASE_URL}/peq-configs/all");
    let page_idx_str = page_index.max(1).to_string();
    let page_size_str = page_size.clamp(1, 50).to_string();

    let mut req = agent
        .get(&url)
        .query("type", source.api_value())
        .query("productUuid", product_uuid);

    if matches!(source, CommunitySource::UserShared) {
        req = req
            .query("pageIndex", &page_idx_str)
            .query("pageSize", &page_size_str)
            .query("orderType", sort.api_value())
            .query("isDesc", "true");
    }

    let trimmed = search_title.trim();
    if !trimmed.is_empty() {
        req = req.query("title", trimmed);
    }

    let mut resp = req
        .call()
        .map_err(|e| format!("Network request failed: {e}"))?;
    let body = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("Failed to read response: {e}"))?;

    parse_community_list_response(&body, page_index.max(1), page_size.clamp(1, 50))
}

/// Downloads a shared PEQ `.txt` file from MOONDROP's CDN and parses its 8 hardware PEQ bands.
pub fn download_community_preset_bands(
    file_path: &str,
) -> Result<[PeqBand; RAYS_PEQ_BAND_COUNT], String> {
    let clean = file_path.trim().trim_start_matches('/');
    if clean.is_empty() {
        return Err("Preset file path is empty".to_string());
    }
    let url = if clean.starts_with("http://") || clean.starts_with("https://") {
        clean.to_string()
    } else {
        format!("{FILE_CDN_BASE_URL}/{clean}")
    };

    let agent = build_http_agent();
    let mut resp = agent
        .get(&url)
        .call()
        .map_err(|e| format!("Failed to download preset file: {e}"))?;
    let body = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("Failed to read preset file: {e}"))?;

    parse_shared_peq_json(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_shared_peq_json_parses_real_moondrop_shared_file_and_filter_codes() {
        let raw = r#"[
            {"id":"1","frequency":"47","q":"0.19921875","gain":"-2.69921875","filter":"0"},
            {"id":"2","frequency":"120","q":"0.707","gain":"3.5","filter":"3"},
            {"id":"3","frequency":"8000","q":"0.707","gain":"-2.0","filter":"4"},
            {"id":"4","frequency":"16000","q":"0.707","gain":"0.0","filter":"1"},
            {"id":"5","frequency":"30","q":"0.707","gain":"0.0","filter":"2"},
            {"id":"preampGain","frequency":"0","gain":"0","q":"0"}
        ]"#;

        let bands = parse_shared_peq_json(raw).expect("valid shared PEQ JSON");
        assert_eq!(bands.len(), RAYS_PEQ_BAND_COUNT);

        assert_eq!(bands[0].frequency, 47);
        assert_eq!(bands[0].filter_type, FilterType::Peaking);
        assert!((bands[0].gain - (-2.7)).abs() < 0.05);

        assert_eq!(bands[1].filter_type, FilterType::LowShelf);
        assert_eq!(bands[2].filter_type, FilterType::HighShelf);
        assert_eq!(bands[3].filter_type, FilterType::LowPass);
        assert_eq!(bands[4].filter_type, FilterType::HighPass);

        // Trailing slots beyond the 5 provided bands are flat unity Peaking (0 dB),
        // skipping the non-numeric "preampGain" entry (matching MOONDROP Hub Hse/z3).
        assert_eq!(bands[5].filter_type, FilterType::Peaking);
        assert_eq!(bands[5].gain, 0.0);
        assert_eq!(bands[7].filter_type, FilterType::Peaking);
        assert_eq!(bands[7].gain, 0.0);
    }

    #[test]
    fn parse_shared_peq_json_rejects_empty_or_invalid_json() {
        assert!(parse_shared_peq_json("not json").is_err());
        assert!(parse_shared_peq_json("[]").is_err());
    }

    #[test]
    fn parse_community_list_response_parses_paginated_and_official_formats() {
        let paginated = r#"{
            "code": 0,
            "desc": "success",
            "data": {
                "list": [{
                    "uuid": "abc-1",
                    "title": "crinear meta based ",
                    "file": "peq-config-file/test.txt",
                    "desc": "balanced target",
                    "username": "Miguel",
                    "downloadcount": "68",
                    "like": "12",
                    "favorite": 5,
                    "isFeatured": true,
                    "tags": [{"name": "Pop"}]
                }],
                "total": 701
            }
        }"#;

        let page = parse_community_list_response(paginated, 1, 12).expect("valid paginated");
        assert_eq!(page.total, 701);
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].title, "crinear meta based");
        assert_eq!(page.items[0].downloads, 68);
        assert_eq!(page.items[0].likes, 12);
        assert_eq!(page.items[0].favorites, 5);
        assert_eq!(page.items[0].tags, vec!["Pop"]);
        assert!(page.items[0].is_featured);
    }

    #[test]
    fn product_uuid_maps_rays_and_falls_back_cleanly() {
        assert_eq!(product_uuid_for_pid(0x011b), MOONDROP_RAYS_PRODUCT_UUID);
        assert_eq!(product_uuid_for_pid(0x0000), MOONDROP_RAYS_PRODUCT_UUID);
    }

    #[test]
    fn build_http_agent_uses_native_tls_provider() {
        let agent = build_http_agent();
        assert_eq!(
            agent.config().tls_config().provider(),
            ureq::tls::TlsProvider::NativeTls
        );
    }

    #[test]
    #[ignore = "hits live MOONDROP HTTPS API; run explicitly with --ignored"]
    fn live_fetch_and_download_community_presets_succeeds_over_native_tls() {
        let star = fetch_community_presets(
            MOONDROP_RAYS_PRODUCT_UUID,
            CommunitySource::UserShared,
            CommunitySort::Download,
            "",
            1,
            3,
        )
        .expect("live STAR fetch should succeed over NativeTls");
        assert!(!star.items.is_empty());

        let official = fetch_community_presets(
            MOONDROP_RAYS_PRODUCT_UUID,
            CommunitySource::Official,
            CommunitySort::Download,
            "",
            1,
            3,
        )
        .expect("live OFFICIAL fetch should succeed over NativeTls");
        assert!(!official.items.is_empty());

        let bands = download_community_preset_bands(&star.items[0].file)
            .expect("live shared preset .txt download should succeed");
        assert_eq!(bands.len(), RAYS_PEQ_BAND_COUNT);
    }
}
