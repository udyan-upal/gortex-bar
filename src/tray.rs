use crate::format;
use crate::gortex::models::Snapshot;
use anyhow::Result;
use tray_icon::menu::accelerator::{Accelerator, Code, Modifiers};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const TRAY_ICON_2X_PNG: &[u8] = include_bytes!("../assets/trayTemplate@2x.png");

pub const MENU_SHOW: &str = "gx.show";
pub const MENU_OPEN_DASHBOARD: &str = "gx.open_dashboard";
pub const MENU_STOP_DASHBOARD: &str = "gx.stop_dashboard";
pub const MENU_REFRESH: &str = "gx.refresh";
pub const MENU_SYNC: &str = "gx.sync";
pub const MENU_DAEMON_START: &str = "gx.daemon_start";
pub const MENU_DAEMON_STOP: &str = "gx.daemon_stop";
pub const MENU_SETTINGS: &str = "gx.settings";
pub const MENU_DOCS: &str = "gx.docs";
pub const MENU_QUIT: &str = "gx.quit";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    TogglePopover,
    ShowPopover,
    OpenDashboard,
    StopDashboard,
    Refresh,
    Sync,
    DaemonStart,
    DaemonStop,
    OpenSettings,
    OpenDocs,
    Quit,
}

pub fn tooltip_for(snapshot: Option<&Snapshot>) -> String {
    let Some(snapshot) = snapshot else {
        return "gortex".to_string();
    };
    let mut parts = Vec::new();
    match &snapshot.daemon {
        Some(d) => parts.push(format!("gortex {}", d.version)),
        None => parts.push("gortex (daemon offline)".to_string()),
    }
    if let Some(ref savings) = snapshot.savings {
        parts.push(format!(
            "{} tokens saved · 7d",
            format::compact(savings.buckets.week.saved)
        ));
    }
    if !snapshot.repos.is_empty() {
        parts.push(format!("{} repos", snapshot.repos.len()));
    }
    parts.join("\n")
}

fn load_tray_icon() -> Icon {
    if let Ok(img) = image::load_from_memory(TRAY_ICON_2X_PNG) {
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        if let Ok(icon) = Icon::from_rgba_with_scale(rgba.into_raw(), w, h, 2.0) {
            return icon;
        }
    }
    // Last-resort 18px fallback so the tray icon is never invisible.
    Icon::from_rgba(vec![0u8; 18 * 18 * 4], 18, 18).expect("valid fallback tray icon")
}

pub struct TrayController {
    tray_icon: TrayIcon,
    stop_dashboard_item: MenuItem,
    _menu: Menu,
}

impl TrayController {
    pub fn create(tx: async_channel::Sender<TrayCommand>) -> Result<Self> {
        let menu = Menu::new();
        let item_show = MenuItem::with_id(MENU_SHOW, "Show gortex", true, None);
        let item_open_dash = MenuItem::with_id(MENU_OPEN_DASHBOARD, "Open Dashboard", true, None);
        let item_stop_dash = MenuItem::with_id(MENU_STOP_DASHBOARD, "Stop Dashboard", false, None);
        let item_refresh = MenuItem::with_id(MENU_REFRESH, "Refresh now", true, None);
        let item_sync = MenuItem::with_id(MENU_SYNC, "Sync", true, None);
        let item_start = MenuItem::with_id(MENU_DAEMON_START, "Start daemon", true, None);
        let item_stop = MenuItem::with_id(MENU_DAEMON_STOP, "Stop daemon", true, None);
        let item_settings = MenuItem::with_id(MENU_SETTINGS, "Settings…", true, None);
        let item_docs = MenuItem::with_id(MENU_DOCS, "Open gortex docs", true, None);
        let item_quit = MenuItem::with_id(
            MENU_QUIT,
            "Quit gortex-bar",
            true,
            Some(Accelerator::new(Modifiers::META, Code::KeyQ)),
        );

        menu.append_items(&[
            &item_show,
            &item_open_dash,
            &item_stop_dash,
            &item_refresh,
            &item_sync,
            &PredefinedMenuItem::separator(),
            &item_start,
            &item_stop,
            &PredefinedMenuItem::separator(),
            &item_settings,
            &item_docs,
            &PredefinedMenuItem::separator(),
            &item_quit,
        ])?;

        let icon = load_tray_icon();
        let tray_icon = TrayIconBuilder::new()
            .with_icon_templated(icon)
            .with_tooltip("gortex")
            .with_menu(Box::new(menu.clone()))
            .with_menu_on_left_click(false)
            .build()?;

        let tx_click = tx.clone();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = tx_click.try_send(TrayCommand::TogglePopover);
            }
        }));

        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
            if let Some(cmd) = command_for_menu_id(&event.id) {
                let _ = tx.try_send(cmd);
            }
        })));

        Ok(Self {
            tray_icon,
            stop_dashboard_item: item_stop_dash,
            _menu: menu,
        })
    }

    pub fn raw(&self) -> &TrayIcon {
        &self.tray_icon
    }

    pub fn update_tooltip(&self, snapshot: Option<&Snapshot>) {
        let tip = tooltip_for(snapshot);
        let _ = self.tray_icon.set_tooltip(Some(tip));
    }

    pub fn set_dashboard_running(&self, running: bool) {
        self.stop_dashboard_item.set_enabled(running);
    }
}

pub fn command_for_menu_id(id: &MenuId) -> Option<TrayCommand> {
    match id.0.as_str() {
        MENU_SHOW => Some(TrayCommand::ShowPopover),
        MENU_OPEN_DASHBOARD => Some(TrayCommand::OpenDashboard),
        MENU_STOP_DASHBOARD => Some(TrayCommand::StopDashboard),
        MENU_REFRESH => Some(TrayCommand::Refresh),
        MENU_SYNC => Some(TrayCommand::Sync),
        MENU_DAEMON_START => Some(TrayCommand::DaemonStart),
        MENU_DAEMON_STOP => Some(TrayCommand::DaemonStop),
        MENU_SETTINGS => Some(TrayCommand::OpenSettings),
        MENU_DOCS => Some(TrayCommand::OpenDocs),
        MENU_QUIT => Some(TrayCommand::Quit),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gortex::models::{DaemonInfo, RepoRow, SavingsBucket, SavingsBuckets, SavingsInfo};

    #[test]
    fn tooltip_formats_online_and_offline() {
        assert_eq!(tooltip_for(None), "gortex");

        let offline = Snapshot::default();
        assert_eq!(tooltip_for(Some(&offline)), "gortex (daemon offline)");

        let online = Snapshot {
            daemon: Some(DaemonInfo {
                version: "v0.64.12".into(),
                ..Default::default()
            }),
            savings: Some(SavingsInfo {
                buckets: SavingsBuckets {
                    week: SavingsBucket {
                        saved: 1_250_000.0,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                ..Default::default()
            }),
            repos: vec![RepoRow::default(), RepoRow::default()],
            ..Default::default()
        };
        assert_eq!(
            tooltip_for(Some(&online)),
            "gortex v0.64.12\n1.25M tokens saved · 7d\n2 repos"
        );
    }
}
