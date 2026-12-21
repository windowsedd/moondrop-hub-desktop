use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::error::HidError;
use crate::icon::RgbaImage;

pub const TRAY_TOOLTIP: &str = "MOONDROP Hub Desktop";
const MENU_ID_OPEN: &str = "moondrop.tray.open";
const MENU_ID_BACKUP_WEB: &str = "moondrop.tray.backup_web";
const MENU_ID_QUIT: &str = "moondrop.tray.quit";

/// Commands sent from UI views to update the live system tray icon.
#[derive(Debug, Clone)]
pub enum TrayCommand {
    UpdateIcon(RgbaImage),
}

/// High-level events emitted by the native system tray icon and context menu.
#[derive(Debug, Clone, PartialEq)]
pub enum TrayEvent {
    /// User left-clicked the tray icon; toggle the compact GPUI quick-switch popover near `(x, y)` (physical pixels).
    TogglePopover { x: f64, y: f64 },
    /// User chose "Open Main Window" from the tray menu or double-clicked the tray icon.
    OpenMainWindow,
    /// User chose "Classic Web Hub (Backup)" from the tray context menu.
    OpenBackupWebView,
    /// User chose "Quit" from the tray context menu.
    Quit,
}

/// Converts a validated `RgbaImage` into a `tray_icon::Icon`.
pub fn rgba_image_to_tray_icon(img: &RgbaImage) -> Result<Icon, HidError> {
    if img.width == 0 || img.height == 0 {
        return Err(HidError::InvalidIcon(format!(
            "Tray icon dimensions must be non-zero, got {}x{}",
            img.width, img.height
        )));
    }
    let expected = img
        .width
        .checked_mul(img.height)
        .and_then(|n| n.checked_mul(4))
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| {
            HidError::InvalidIcon(format!(
                "Tray icon dimensions {}x{} overflow RGBA buffer size",
                img.width, img.height
            ))
        })?;
    if img.rgba.len() != expected {
        return Err(HidError::InvalidIcon(format!(
            "Tray icon expected {} bytes for {}x{}, got {}",
            expected,
            img.width,
            img.height,
            img.rgba.len()
        )));
    }

    Icon::from_rgba(img.rgba.clone(), img.width, img.height)
        .map_err(|err| HidError::InvalidIcon(err.to_string()))
}

/// Maps a raw `tray_icon::TrayIconEvent` to a high-level `TrayEvent`.
///
/// Both left-click and right-click toggle the sleek GPUI quick-switch popover (`MOONDROP Rays`),
/// and left double-click opens the main window directly.
pub fn map_tray_icon_event(event: &TrayIconEvent) -> Option<TrayEvent> {
    match event {
        TrayIconEvent::Click {
            button: MouseButton::Left | MouseButton::Right,
            button_state: MouseButtonState::Up,
            position,
            ..
        } => Some(TrayEvent::TogglePopover {
            x: position.x,
            y: position.y,
        }),
        TrayIconEvent::DoubleClick {
            button: MouseButton::Left,
            ..
        } => Some(TrayEvent::OpenMainWindow),
        _ => None,
    }
}

/// Maps a native tray context menu click ID to a high-level `TrayEvent`.
pub fn map_menu_event_id(
    id: &MenuId,
    open_id: &MenuId,
    backup_web_id: &MenuId,
    quit_id: &MenuId,
) -> Option<TrayEvent> {
    if id == open_id {
        Some(TrayEvent::OpenMainWindow)
    } else if id == backup_web_id {
        Some(TrayEvent::OpenBackupWebView)
    } else if id == quit_id {
        Some(TrayEvent::Quit)
    } else {
        None
    }
}

/// Owns the native system tray icon and context menu on the GPUI main thread.
///
/// Must be created and kept alive on the thread running the Windows message loop (the GPUI main thread).
pub struct TrayController {
    tray: TrayIcon,
    open_menu_id: MenuId,
    backup_web_menu_id: MenuId,
    quit_menu_id: MenuId,
}

impl TrayController {
    /// Creates the native system tray icon with `"MOONDROP Hub Desktop"` tooltip,
    /// initial RGBA icon, and right-click context menu (`Open Main Window`, `Classic Web Hub (Backup)`, `Quit`).
    pub fn new(initial_icon: &RgbaImage) -> Result<Self, HidError> {
        let icon = rgba_image_to_tray_icon(initial_icon)?;

        let open_item = MenuItem::with_id(MENU_ID_OPEN, "Open Main Window", true, None);
        let backup_web_item =
            MenuItem::with_id(MENU_ID_BACKUP_WEB, "Classic Web Hub (Backup)", true, None);
        let separator = PredefinedMenuItem::separator();
        let quit_item = MenuItem::with_id(MENU_ID_QUIT, "Quit MOONDROP Hub", true, None);
        let open_menu_id = open_item.id().clone();
        let backup_web_menu_id = backup_web_item.id().clone();
        let quit_menu_id = quit_item.id().clone();

        let menu = Menu::new();
        menu.append(&open_item)
            .map_err(|err| HidError::InvalidIcon(format!("Failed to build tray menu: {err}")))?;
        menu.append(&backup_web_item)
            .map_err(|err| HidError::InvalidIcon(format!("Failed to build tray menu: {err}")))?;
        menu.append(&separator)
            .map_err(|err| HidError::InvalidIcon(format!("Failed to build tray menu: {err}")))?;
        menu.append(&quit_item)
            .map_err(|err| HidError::InvalidIcon(format!("Failed to build tray menu: {err}")))?;

        let tray = TrayIconBuilder::new()
            .with_tooltip(TRAY_TOOLTIP)
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_menu_on_right_click(false)
            .build()
            .map_err(|err| HidError::InvalidIcon(format!("Failed to create tray icon: {err}")))?;

        Ok(Self {
            tray,
            open_menu_id,
            backup_web_menu_id,
            quit_menu_id,
        })
    }

    /// Updates the live system tray icon image from an `RgbaImage`.
    pub fn set_icon(&self, img: &RgbaImage) -> Result<(), HidError> {
        let icon = rgba_image_to_tray_icon(img)?;
        self.tray
            .set_icon(Some(icon))
            .map_err(|err| HidError::InvalidIcon(format!("Failed to update tray icon: {err}")))
    }

    /// Applies a `TrayCommand` to the live tray icon.
    pub fn apply_command(&self, cmd: TrayCommand) -> Result<(), HidError> {
        match cmd {
            TrayCommand::UpdateIcon(img) => self.set_icon(&img),
        }
    }

    /// Drains all pending tray click and context-menu events without blocking.
    pub fn poll_events(&self) -> Vec<TrayEvent> {
        let mut events = Vec::new();

        while let Ok(raw) = TrayIconEvent::receiver().try_recv() {
            if let Some(ev) = map_tray_icon_event(&raw) {
                events.push(ev);
            }
        }

        while let Ok(menu_ev) = MenuEvent::receiver().try_recv() {
            if let Some(ev) = map_menu_event_id(
                &menu_ev.id,
                &self.open_menu_id,
                &self.backup_web_menu_id,
                &self.quit_menu_id,
            ) {
                events.push(ev);
            }
        }

        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icon::render_default_moondrop_icon;
    use tray_icon::dpi::PhysicalPosition;
    use tray_icon::{Rect, TrayIconId};

    #[test]
    fn rgba_image_to_tray_icon_validates_dimensions_and_length() {
        let valid = render_default_moondrop_icon(64);
        assert!(rgba_image_to_tray_icon(&valid).is_ok());

        let empty = RgbaImage {
            width: 0,
            height: 64,
            rgba: Vec::new(),
        };
        assert!(rgba_image_to_tray_icon(&empty).is_err());

        let mismatched = RgbaImage {
            width: 16,
            height: 16,
            rgba: vec![0u8; 10],
        };
        assert!(rgba_image_to_tray_icon(&mismatched).is_err());
    }

    #[test]
    fn map_tray_icon_and_menu_events_match_expected_actions() {
        let left_up = TrayIconEvent::Click {
            id: TrayIconId::new("tray"),
            position: PhysicalPosition::new(1820.0, 1040.0),
            rect: Rect::default(),
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
        };
        assert_eq!(
            map_tray_icon_event(&left_up),
            Some(TrayEvent::TogglePopover {
                x: 1820.0,
                y: 1040.0
            })
        );

        let left_down = TrayIconEvent::Click {
            id: TrayIconId::new("tray"),
            position: PhysicalPosition::new(1820.0, 1040.0),
            rect: Rect::default(),
            button: MouseButton::Left,
            button_state: MouseButtonState::Down,
        };
        assert_eq!(map_tray_icon_event(&left_down), None);

        let right_up = TrayIconEvent::Click {
            id: TrayIconId::new("tray"),
            position: PhysicalPosition::new(1820.0, 1040.0),
            rect: Rect::default(),
            button: MouseButton::Right,
            button_state: MouseButtonState::Up,
        };
        assert_eq!(
            map_tray_icon_event(&right_up),
            Some(TrayEvent::TogglePopover {
                x: 1820.0,
                y: 1040.0
            })
        );

        let dbl_click = TrayIconEvent::DoubleClick {
            id: TrayIconId::new("tray"),
            position: PhysicalPosition::new(1820.0, 1040.0),
            rect: Rect::default(),
            button: MouseButton::Left,
        };
        assert_eq!(
            map_tray_icon_event(&dbl_click),
            Some(TrayEvent::OpenMainWindow)
        );

        let open_id = MenuId::new(MENU_ID_OPEN);
        let backup_id = MenuId::new(MENU_ID_BACKUP_WEB);
        let quit_id = MenuId::new(MENU_ID_QUIT);
        assert_eq!(
            map_menu_event_id(&open_id, &open_id, &backup_id, &quit_id),
            Some(TrayEvent::OpenMainWindow)
        );
        assert_eq!(
            map_menu_event_id(&backup_id, &open_id, &backup_id, &quit_id),
            Some(TrayEvent::OpenBackupWebView)
        );
        assert_eq!(
            map_menu_event_id(&quit_id, &open_id, &backup_id, &quit_id),
            Some(TrayEvent::Quit)
        );
        assert_eq!(
            map_menu_event_id(&MenuId::new("other"), &open_id, &backup_id, &quit_id),
            None
        );
    }
}
