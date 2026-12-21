use std::path::{Path, PathBuf};

pub const APP_DATA_FOLDER: &str = "com.moondroplab.hub";
const GAME_CONFIG_FILE: &str = "game-mode-config.json";
const CUSTOM_ICON_FILE: &str = "custom-tray-icon.rgba";
const SAVED_PRESETS_FILE: &str = "saved-presets.json";

pub fn resolve_app_data_dir_from(appdata: Option<&Path>) -> PathBuf {
    match appdata {
        Some(base) => base.join(APP_DATA_FOLDER),
        None => PathBuf::from(APP_DATA_FOLDER),
    }
}

pub fn app_data_dir() -> Option<PathBuf> {
    if let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) {
        return Some(resolve_app_data_dir_from(Some(Path::new(&appdata))));
    }

    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(resolve_app_data_dir_from(Some(Path::new(&xdg))));
    }

    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        let config_dir = PathBuf::from(home).join(".config");
        return Some(resolve_app_data_dir_from(Some(&config_dir)));
    }

    None
}

pub fn game_config_path_in(base: &Path) -> PathBuf {
    base.join(GAME_CONFIG_FILE)
}

pub fn custom_icon_path_in(base: &Path) -> PathBuf {
    base.join(CUSTOM_ICON_FILE)
}

pub fn saved_presets_path_in(base: &Path) -> PathBuf {
    base.join(SAVED_PRESETS_FILE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn resolves_moondrop_appdata_subpaths() {
        let base = resolve_app_data_dir_from(Some(Path::new(r"C:\Users\demo\AppData\Roaming")));
        assert_eq!(
            base,
            PathBuf::from(r"C:\Users\demo\AppData\Roaming\com.moondroplab.hub")
        );
        assert_eq!(
            game_config_path_in(&base),
            PathBuf::from(
                r"C:\Users\demo\AppData\Roaming\com.moondroplab.hub\game-mode-config.json"
            )
        );
        assert_eq!(
            custom_icon_path_in(&base),
            PathBuf::from(
                r"C:\Users\demo\AppData\Roaming\com.moondroplab.hub\custom-tray-icon.rgba"
            )
        );
        assert_eq!(
            saved_presets_path_in(&base),
            PathBuf::from(r"C:\Users\demo\AppData\Roaming\com.moondroplab.hub\saved-presets.json")
        );
    }

    #[test]
    fn resolves_relative_folder_when_base_is_none() {
        assert_eq!(
            resolve_app_data_dir_from(None),
            PathBuf::from(APP_DATA_FOLDER)
        );
    }
}
