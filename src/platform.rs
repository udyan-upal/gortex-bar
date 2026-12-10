use crate::settings;
use gpui::{Bounds, DisplayId, Pixels, Point, Size, point, px, size};
use std::fs::{self, File, OpenOptions};
use std::os::fd::AsRawFd;
use std::process::Command;

pub const POPOVER_WIDTH: f32 = 340.0;
pub const POPOVER_HEIGHT: f32 = 480.0;

/// Advisory file lock ensuring only one instance of gortex-bar runs at a time.
pub struct SingleInstanceLock {
    _file: File,
}

impl SingleInstanceLock {
    pub fn acquire() -> Option<Self> {
        let dir = settings::app_data_dir();
        let lock_path = if fs::create_dir_all(&dir).is_ok() {
            dir.join("gortex-bar.lock")
        } else {
            std::env::temp_dir().join("gortex-bar.lock")
        };

        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)
            .ok()?;

        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc == 0 {
            Some(Self { _file: file })
        } else {
            None
        }
    }
}

/// Hide the Dock icon and app switcher presence on macOS (`NSApplicationActivationPolicyAccessory`).
pub fn hide_dock_icon() {
    #[cfg(target_os = "macos")]
    {
        use objc2::MainThreadMarker;
        use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
        if let Some(mtm) = MainThreadMarker::new() {
            let app = NSApplication::sharedApplication(mtm);
            app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        }
    }
}

/// Bring the accessory app's popover window to the front so it receives focus and blur events.
pub fn activate_app() {
    #[cfg(target_os = "macos")]
    {
        use objc2::MainThreadMarker;
        use objc2_app_kit::NSApplication;
        if let Some(mtm) = MainThreadMarker::new() {
            let app = NSApplication::sharedApplication(mtm);
            #[allow(deprecated)]
            app.activateIgnoringOtherApps(true);
        }
    }
}

/// Open a URL in the system default browser.
pub fn open_url(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://127.0.0.1")) {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("/usr/bin/open").arg(url).spawn();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

/// Open a file in the default text editor (`open -t <path>`).
pub fn open_in_text_editor(path: &std::path::Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("/usr/bin/open").arg("-t").arg(path).spawn();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = Command::new("xdg-open").arg(path).spawn();
    }
}

/// Reveal a file or directory in Finder (`open -R <path>`).
pub fn reveal_in_finder(path: &str) {
    if path.is_empty() {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("/usr/bin/open").arg("-R").arg(path).spawn();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = Command::new("xdg-open").arg(path).spawn();
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PopoverPlacement {
    pub bounds: Bounds<Pixels>,
    pub display_id: Option<DisplayId>,
}

/// Compute top-left popover coordinates centered beneath the tray icon, clamped to the work area.
pub fn compute_clamped_origin(
    tray_x: f32,
    tray_bottom: f32,
    tray_w: f32,
    area_x: f32,
    area_y: f32,
    area_w: f32,
    area_h: f32,
    width: f32,
    height: f32,
) -> Point<Pixels> {
    let raw_x = (tray_x + tray_w / 2.0 - width / 2.0).round();
    let min_x = area_x + 8.0;
    let max_x = (area_x + area_w - width - 8.0).max(min_x);
    let x = raw_x.clamp(min_x, max_x);

    let raw_y = (tray_bottom + 4.0).round();
    let max_y = (area_y + area_h - height - 8.0).max(area_y);
    let y = raw_y.min(max_y);

    point(px(x), px(y))
}

/// Determine the popover bounds anchored directly beneath the macOS menu bar status item.
pub fn popover_placement(
    tray: &tray_icon::TrayIcon,
    cx: &gpui::App,
) -> PopoverPlacement {
    let pop_size: Size<Pixels> = size(px(POPOVER_WIDTH), px(POPOVER_HEIGHT));

    #[cfg(target_os = "macos")]
    {
        use objc2::MainThreadMarker;
        use objc2_app_kit::NSScreen;
        use objc2_foundation::NSString;

        if let Some(mtm) = MainThreadMarker::new()
            && let Some(status_item) = tray.ns_status_item()
            && let Some(button) = status_item.button(mtm)
            && let Some(button_win) = button.window()
        {
            let tray_frame = button_win.frame();
            let screen = button_win
                .screen()
                .or_else(|| NSScreen::mainScreen(mtm));

            if let Some(screen) = screen {
                let s_frame = screen.frame();
                let v_frame = screen.visibleFrame();

                // Convert AppKit bottom-left coordinates into display-local top-left coordinates.
                let tray_x = (tray_frame.origin.x - s_frame.origin.x) as f32;
                let tray_top = ((s_frame.origin.y + s_frame.size.height)
                    - (tray_frame.origin.y + tray_frame.size.height)) as f32;
                let tray_bottom = tray_top + tray_frame.size.height as f32;
                let tray_w = tray_frame.size.width as f32;

                let area_x = (v_frame.origin.x - s_frame.origin.x) as f32;
                let area_y = ((s_frame.origin.y + s_frame.size.height)
                    - (v_frame.origin.y + v_frame.size.height)) as f32;
                let area_w = v_frame.size.width as f32;
                let area_h = v_frame.size.height as f32;

                let origin = compute_clamped_origin(
                    tray_x,
                    tray_bottom,
                    tray_w,
                    area_x,
                    area_y,
                    area_w,
                    area_h,
                    POPOVER_WIDTH,
                    POPOVER_HEIGHT,
                );

                // Match the NSScreen's CGDirectDisplayID against GPUI's displays.
                let screen_num_key = NSString::from_str("NSScreenNumber");
                let desc = screen.deviceDescription();
                let target_screen_num: Option<u32> = desc.objectForKey(&screen_num_key).map(|obj| {
                    let num: u32 = unsafe { objc2::msg_send![&obj, unsignedIntValue] };
                    num
                });

                let display_id = target_screen_num.and_then(|cg_id| {
                    cx.displays()
                        .into_iter()
                        .find(|d| u32::from(d.id()) == cg_id)
                        .map(|d| d.id())
                });

                return PopoverPlacement {
                    bounds: Bounds::new(origin, pop_size),
                    display_id,
                };
            }
        }
    }

    // Fallback: top-right of primary display.
    let display = cx.primary_display();
    let display_id = display.as_ref().map(|d| d.id());
    let (w, _h) = display
        .map(|d| {
            let b = d.bounds();
            (f32::from(b.size.width), f32::from(b.size.height))
        })
        .unwrap_or((1440.0, 900.0));
    let origin = point(px((w - POPOVER_WIDTH - 12.0).max(8.0)), px(28.0));
    PopoverPlacement {
        bounds: Bounds::new(origin, pop_size),
        display_id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_clamped_origin_centers_and_clamps() {
        let p = compute_clamped_origin(1000.0, 24.0, 24.0, 0.0, 24.0, 1440.0, 876.0, 340.0, 480.0);
        assert_eq!(f32::from(p.x), 842.0);
        assert_eq!(f32::from(p.y), 28.0);

        // Near right edge clamps to area_w - width - 8
        let right = compute_clamped_origin(1400.0, 24.0, 24.0, 0.0, 24.0, 1440.0, 876.0, 340.0, 480.0);
        assert_eq!(f32::from(right.x), 1440.0 - 340.0 - 8.0);

        // Near left edge clamps to area_x + 8
        let left = compute_clamped_origin(10.0, 24.0, 24.0, 0.0, 24.0, 1440.0, 876.0, 340.0, 480.0);
        assert_eq!(f32::from(left.x), 8.0);
    }
}
