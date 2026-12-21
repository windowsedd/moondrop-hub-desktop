use std::sync::{Arc, OnceLock};

use gpui_kit::{
    div, img, px, rgba, Image, ImageFormat, IntoElement, ObjectFit, ParentElement as _, Styled,
    StyledImage as _,
};

/// Identifiers for the 16 bundled game icon PNG assets (12 official MOONDROP games + 4 Quick-Fill games).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum GameIconId {
    DeltaForce = 0,
    Valorant = 1,
    Cs2 = 2,
    Pubg = 3,
    GameForPeace = 4,
    ArenaBreakoutInfinite = 5,
    ApexLegends = 6,
    Overwatch2 = 7,
    RainbowSixSiege = 8,
    CallOfDuty = 9,
    BattlefieldV = 10,
    Battlefield1 = 11,
    Osu = 12,
    Cyberpunk2077 = 13,
    EldenRing = 14,
    GenshinImpact = 15,
}

const RAW_ICON_PNGS: [&[u8]; 16] = [
    include_bytes!("../../assets/game-icons/delta-force.png"),
    include_bytes!("../../assets/game-icons/valorant.png"),
    include_bytes!("../../assets/game-icons/cs2.png"),
    include_bytes!("../../assets/game-icons/pubg.png"),
    include_bytes!("../../assets/game-icons/gfp.png"),
    include_bytes!("../../assets/game-icons/abi.png"),
    include_bytes!("../../assets/game-icons/apex.png"),
    include_bytes!("../../assets/game-icons/ow2.png"),
    include_bytes!("../../assets/game-icons/r6.png"),
    include_bytes!("../../assets/game-icons/cod.png"),
    include_bytes!("../../assets/game-icons/bf5.png"),
    include_bytes!("../../assets/game-icons/bf1.png"),
    include_bytes!("../../assets/game-icons/osu.png"),
    include_bytes!("../../assets/game-icons/cyberpunk.png"),
    include_bytes!("../../assets/game-icons/elden-ring.png"),
    include_bytes!("../../assets/game-icons/genshin.png"),
];

fn icon_cache() -> &'static [Arc<Image>; 16] {
    static CACHE: OnceLock<[Arc<Image>; 16]> = OnceLock::new();
    CACHE.get_or_init(|| {
        std::array::from_fn(|i| {
            Arc::new(Image::from_bytes(
                ImageFormat::Png,
                RAW_ICON_PNGS[i].to_vec(),
            ))
        })
    })
}

/// Returns the cached GPUI [`Image`] for a specific [`GameIconId`].
pub fn game_icon_image(id: GameIconId) -> Arc<Image> {
    Arc::clone(&icon_cache()[id as usize])
}

/// Resolves an official MOONDROP game preset UUID to its bundled game icon.
pub fn game_icon_id_for_preset_id(id: &str) -> Option<GameIconId> {
    match id {
        "e5fd24ef-42b3-4748-a249-45a8f044f05e" => Some(GameIconId::DeltaForce),
        "b51c5482-fb0f-4ebc-b60c-35b7bd5f6e33" => Some(GameIconId::Valorant),
        "f6d017bc-4df8-470f-9da4-3705173f3bd7" => Some(GameIconId::Cs2),
        "1dd70f4c-7573-4fd3-bc01-a1be61d5afb4" => Some(GameIconId::Pubg),
        "bf5db296-2b1b-48e2-a48d-1e2f537e1cb4" => Some(GameIconId::GameForPeace),
        "d6e53a6e-7d40-4176-9e44-050886c856c8" => Some(GameIconId::ArenaBreakoutInfinite),
        "7102aacd-e27b-48db-801f-327cd89ad434" => Some(GameIconId::ApexLegends),
        "b00442b2-a4c1-4b62-9e79-5f2a79e2d36a" => Some(GameIconId::Overwatch2),
        "2a680dc7-c693-411d-b5dc-594bbaabc1c1" => Some(GameIconId::RainbowSixSiege),
        "44505da3-9d51-4b2b-b387-41957f65972e" => Some(GameIconId::CallOfDuty),
        "74c8193d-7c2e-4f77-b1dc-b01909ab1aaf" => Some(GameIconId::BattlefieldV),
        "58605a8e-c502-43bc-ade7-504374abaafb" => Some(GameIconId::Battlefield1),
        _ => None,
    }
}

/// Resolves a preset title (e.g. Community EQ / Saved / Official) to a matching game icon.
pub fn game_icon_id_for_title(title: &str) -> Option<GameIconId> {
    let lower = title.to_ascii_lowercase();
    if lower.contains("delta force") || title.contains("三角洲") {
        Some(GameIconId::DeltaForce)
    } else if lower.contains("valorant") || title.contains("无畏契约") || title.contains("瓦罗兰特")
    {
        Some(GameIconId::Valorant)
    } else if lower.contains("cs2")
        || lower.contains("csgo")
        || lower.contains("counter-strike")
        || title.contains("反恐精英")
    {
        Some(GameIconId::Cs2)
    } else if lower.contains("pubg") || title.contains("绝地求生") {
        Some(GameIconId::Pubg)
    } else if lower.contains("game for peace") || title.contains("和平精英") {
        Some(GameIconId::GameForPeace)
    } else if lower.contains("arena breakout") || title.contains("暗区突围") {
        Some(GameIconId::ArenaBreakoutInfinite)
    } else if lower.contains("apex") {
        Some(GameIconId::ApexLegends)
    } else if lower.contains("overwatch") || title.contains("守望先锋") {
        Some(GameIconId::Overwatch2)
    } else if lower.contains("rainbow six")
        || lower.contains("r6")
        || title.contains("彩虹六号")
        || title.contains("彩六")
    {
        Some(GameIconId::RainbowSixSiege)
    } else if lower.contains("call of duty")
        || lower.contains("warzone")
        || lower.contains("cod")
        || title.contains("使命召唤")
    {
        Some(GameIconId::CallOfDuty)
    } else if lower.contains("battlefield v")
        || lower.contains("battlefield 5")
        || lower.contains("bf5")
        || lower.contains("bfv")
        || title.contains("战地5")
    {
        Some(GameIconId::BattlefieldV)
    } else if lower.contains("battlefield 1") || lower.contains("bf1") || title.contains("战地1")
    {
        Some(GameIconId::Battlefield1)
    } else if lower.contains("osu!")
        || lower == "osu"
        || lower.starts_with("osu ")
        || lower.ends_with(" osu")
        || lower.contains(" osu ")
    {
        Some(GameIconId::Osu)
    } else if lower.contains("cyberpunk") || title.contains("赛博朋克") {
        Some(GameIconId::Cyberpunk2077)
    } else if lower.contains("elden ring") || title.contains("艾尔登法环") {
        Some(GameIconId::EldenRing)
    } else if lower.contains("genshin") || title.contains("原神") {
        Some(GameIconId::GenshinImpact)
    } else {
        None
    }
}

/// Resolves a Windows game executable name (e.g. `cs2.exe`, `valorant-win64-shipping.exe`)
/// to its matching bundled game icon.
pub fn game_icon_id_for_exe(exe_name: &str) -> Option<GameIconId> {
    let lower = exe_name.trim().to_ascii_lowercase();
    match lower.as_str() {
        "deltaforceclient-win64-shipping.exe" | "deltaforce.exe" | "df_launcher.exe" => {
            Some(GameIconId::DeltaForce)
        }
        "valorant-win64-shipping.exe" | "valorant.exe" => Some(GameIconId::Valorant),
        "cs2.exe" | "csgo.exe" => Some(GameIconId::Cs2),
        "tslgame.exe" | "pubg.exe" => Some(GameIconId::Pubg),
        "uagame.exe" | "ab_infinite.exe" | "arenabreakoutinfinite.exe" => {
            Some(GameIconId::ArenaBreakoutInfinite)
        }
        "r5apex.exe" | "r5apex_dx12.exe" => Some(GameIconId::ApexLegends),
        "overwatch.exe" => Some(GameIconId::Overwatch2),
        "rainbowsix.exe" | "rainbowsix_vulkan.exe" | "rainbowsix_be.exe" => {
            Some(GameIconId::RainbowSixSiege)
        }
        "cod.exe" | "modernwarfare.exe" => Some(GameIconId::CallOfDuty),
        "bfv.exe" => Some(GameIconId::BattlefieldV),
        "bf1.exe" => Some(GameIconId::Battlefield1),
        "osu!.exe" | "osu.exe" | "osulazer.exe" => Some(GameIconId::Osu),
        "cyberpunk2077.exe" => Some(GameIconId::Cyberpunk2077),
        "eldenring.exe" => Some(GameIconId::EldenRing),
        "genshinimpact.exe" | "yuanshen.exe" => Some(GameIconId::GenshinImpact),
        _ => None,
    }
}

/// Looks up the cached GPUI [`Image`] for a Windows executable name (e.g. `cs2.exe`).
pub fn game_icon_for_exe(exe_name: &str) -> Option<Arc<Image>> {
    game_icon_id_for_exe(exe_name).map(game_icon_image)
}

/// Looks up the cached GPUI [`Image`] for a preset by exact UUID first, then by title keywords.
pub fn game_icon_for_preset(id: &str, title: &str) -> Option<Arc<Image>> {
    game_icon_id_for_preset_id(id)
        .or_else(|| game_icon_id_for_title(title))
        .map(game_icon_image)
}

/// Looks up the cached GPUI [`Image`] for an Auto Game Mode rule by linked preset ID,
/// executable name, or display name.
pub fn game_icon_for_rule(
    saved_preset_id: Option<&str>,
    exe_name: &str,
    display_name: &str,
) -> Option<Arc<Image>> {
    saved_preset_id
        .and_then(game_icon_id_for_preset_id)
        .or_else(|| game_icon_id_for_exe(exe_name))
        .or_else(|| game_icon_id_for_title(display_name))
        .map(game_icon_image)
}

/// Renders a crisp rounded-square game icon frame with `ObjectFit::Cover` and subtle border.
pub fn render_game_icon(
    icon: Arc<Image>,
    size_px: f32,
    radius_px: f32,
    border_rgba: u32,
) -> impl IntoElement {
    div()
        .size(px(size_px))
        .flex_shrink_0()
        .rounded(px(radius_px))
        .overflow_hidden()
        .border_1()
        .border_color(rgba(border_rgba))
        .bg(rgba(0x18181bff))
        .child(
            img(icon)
                .size_full()
                .rounded(px((radius_px - 1.0).max(0.0)))
                .object_fit(ObjectFit::Cover),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saved_presets::official_game_presets;

    #[test]
    fn all_12_official_presets_have_valid_png_game_icons() {
        let presets = official_game_presets();
        assert_eq!(presets.len(), 12);
        for preset in &presets {
            let icon = game_icon_for_preset(&preset.id, &preset.title).unwrap_or_else(|| {
                panic!("Missing game icon for {} ({})", preset.title, preset.id)
            });
            assert_eq!(icon.format, ImageFormat::Png);
            assert!(
                icon.bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]),
                "Invalid PNG header for {}",
                preset.title
            );
            assert!(
                icon.bytes.len() > 500,
                "Icon too small for {}",
                preset.title
            );
        }
    }

    #[test]
    fn exe_and_title_lookups_match_expected_games() {
        assert_eq!(game_icon_id_for_exe("cs2.exe"), Some(GameIconId::Cs2));
        assert_eq!(
            game_icon_id_for_exe("VALORANT-Win64-Shipping.exe"),
            Some(GameIconId::Valorant)
        );
        assert_eq!(
            game_icon_id_for_exe("DeltaForceClient-Win64-Shipping.exe"),
            Some(GameIconId::DeltaForce)
        );
        assert_eq!(
            game_icon_id_for_exe("r5apex_dx12.exe"),
            Some(GameIconId::ApexLegends)
        );
        assert_eq!(
            game_icon_id_for_exe("Overwatch.exe"),
            Some(GameIconId::Overwatch2)
        );
        assert_eq!(
            game_icon_id_for_exe("RainbowSix.exe"),
            Some(GameIconId::RainbowSixSiege)
        );
        assert_eq!(
            game_icon_id_for_exe("cod.exe"),
            Some(GameIconId::CallOfDuty)
        );
        assert_eq!(game_icon_id_for_exe("TslGame.exe"), Some(GameIconId::Pubg));
        assert_eq!(game_icon_id_for_exe("osu!.exe"), Some(GameIconId::Osu));
        assert_eq!(
            game_icon_id_for_exe("cyberpunk2077.exe"),
            Some(GameIconId::Cyberpunk2077)
        );
        assert_eq!(
            game_icon_id_for_exe("eldenring.exe"),
            Some(GameIconId::EldenRing)
        );
        assert_eq!(
            game_icon_id_for_exe("GenshinImpact.exe"),
            Some(GameIconId::GenshinImpact)
        );
        assert_eq!(game_icon_id_for_exe("notepad.exe"), None);

        assert_eq!(
            game_icon_id_for_title("三角洲行动 脚步声加强"),
            Some(GameIconId::DeltaForce)
        );
        assert_eq!(
            game_icon_id_for_title("Valorant Pro Footsteps"),
            Some(GameIconId::Valorant)
        );
        assert_eq!(
            game_icon_id_for_title("osu! Hitsounds"),
            Some(GameIconId::Osu)
        );
        assert_eq!(game_icon_id_for_title("Harman 2019 Music"), None);

        // Every game in KNOWN_GAME_CATALOG has a valid PNG game icon
        for &(exe, title) in crate::game_detector::KNOWN_GAME_CATALOG {
            let icon = game_icon_for_exe(exe)
                .unwrap_or_else(|| panic!("Missing icon for catalog game {title} ({exe})"));
            assert!(icon.bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]));
        }
    }

    #[test]
    fn icon_cache_returns_same_arc_pointer() {
        let a = game_icon_image(GameIconId::Valorant);
        let b = game_icon_image(GameIconId::Valorant);
        assert!(Arc::ptr_eq(&a, &b));
    }
}
