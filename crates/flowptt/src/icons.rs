use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};
use gpui_kit::assets::{Assets, icon_assets};

icon_assets!(
    IconsMissingFromTheDefaults,
    [Ban, Download, Image, Keyboard, LogOut, Pencil, Radio, Trash]
);

#[derive(Clone, Copy, Debug, Default)]
pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match IconsMissingFromTheDefaults.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut icons = Assets.list(path)?;
        icons.extend(IconsMissingFromTheDefaults.list(path)?);
        Ok(icons)
    }
}
