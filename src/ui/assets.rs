use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub const ICON_MARK: &str = "icons/mark.svg";
pub const ICON_REFRESH: &str = "icons/refresh.svg";
pub const ICON_SYNC: &str = "icons/sync.svg";
pub const ICON_GEAR: &str = "icons/gear.svg";
pub const ICON_POWER: &str = "icons/power.svg";
pub const ICON_BACK: &str = "icons/back.svg";
pub const ICON_WARN: &str = "icons/warn.svg";
pub const ICON_FOLDER: &str = "icons/folder.svg";
pub const ICON_EXTERNAL: &str = "icons/external.svg";
pub const ICON_STOP: &str = "icons/stop.svg";
pub const ICON_CHEVRON_DOWN: &str = "icons/chevron-down.svg";

const EMBEDDED_FILES: &[(&str, &[u8])] = &[
    (ICON_MARK, include_bytes!("../../assets/icons/mark.svg")),
    (
        ICON_REFRESH,
        include_bytes!("../../assets/icons/refresh.svg"),
    ),
    (ICON_SYNC, include_bytes!("../../assets/icons/sync.svg")),
    (ICON_GEAR, include_bytes!("../../assets/icons/gear.svg")),
    (ICON_POWER, include_bytes!("../../assets/icons/power.svg")),
    (ICON_BACK, include_bytes!("../../assets/icons/back.svg")),
    (ICON_WARN, include_bytes!("../../assets/icons/warn.svg")),
    (ICON_FOLDER, include_bytes!("../../assets/icons/folder.svg")),
    (
        ICON_EXTERNAL,
        include_bytes!("../../assets/icons/external.svg"),
    ),
    (ICON_STOP, include_bytes!("../../assets/icons/stop.svg")),
    (
        ICON_CHEVRON_DOWN,
        include_bytes!("../../assets/icons/chevron-down.svg"),
    ),
];

pub struct EmbeddedAssets;

impl AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(EMBEDDED_FILES
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(EMBEDDED_FILES
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect())
    }
}
