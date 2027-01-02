use std::ops::RangeInclusive;

use serde::{Deserialize, Deserializer, Serialize};

use crate::{
    bundled_font, long_page::Section, palette::Palette, picture_size::PictureSize, site::Site,
    window_place::WindowPlace,
};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub cursor_blinks: bool,
    pub palette: Palette,
    pub font: FontSettings,
    pub pictures: PictureSettings,
    pub live: LiveSettings,
    pub app_update: AppUpdateSettings,
    #[serde(deserialize_with = "usable_sites")]
    pub sites: Vec<Site>,
}

fn usable_sites<'de, D: Deserializer<'de>>(listed: D) -> Result<Vec<Site>, D::Error> {
    let listed = Vec::<toml::Value>::deserialize(listed)?;
    Ok(listed
        .into_iter()
        .filter_map(|site| site.try_into().ok())
        .collect())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FontSettings {
    pub family: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PictureSettings {
    pub body: PictureSize,
    pub signature: PictureSize,
    pub comments: PictureSize,
    pub animate: bool,
    pub posts_on_x: bool,
}

impl Default for PictureSettings {
    fn default() -> Self {
        Self {
            body: PictureSize::Normal,
            signature: PictureSize::Off,
            comments: PictureSize::Small,
            animate: true,
            posts_on_x: true,
        }
    }
}

impl PictureSettings {
    pub fn size_in(&self, section: Section) -> PictureSize {
        match section {
            Section::Body => self.body,
            Section::Signature => self.signature,
            Section::Comments => self.comments,
        }
    }

    pub fn set_size_in(&mut self, section: Section, size: PictureSize) {
        match section {
            Section::Body => self.body = size,
            Section::Signature => self.signature = size,
            Section::Comments => self.comments = size,
        }
    }
}

pub const SECONDS_BETWEEN_UPDATES: RangeInclusive<u16> = 1..=60;
const LIVE_FONT_SIZES: RangeInclusive<u16> = 8..=96;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LiveSettings {
    #[serde(deserialize_with = "seconds_between_updates")]
    pub seconds_between_updates: u16,
    #[serde(deserialize_with = "live_font_size")]
    pub font_size: u16,
    pub shows_times: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowPlace>,
}

impl Default for LiveSettings {
    fn default() -> Self {
        Self {
            seconds_between_updates: 3,
            font_size: 16,
            shows_times: false,
            window: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppUpdateSettings {
    pub automatic: bool,
}

impl Default for AppUpdateSettings {
    fn default() -> Self {
        Self { automatic: true }
    }
}

fn seconds_between_updates<'de, D: Deserializer<'de>>(written: D) -> Result<u16, D::Error> {
    brought_into(SECONDS_BETWEEN_UPDATES, written)
}

fn live_font_size<'de, D: Deserializer<'de>>(written: D) -> Result<u16, D::Error> {
    brought_into(LIVE_FONT_SIZES, written)
}

fn brought_into<'de, D: Deserializer<'de>>(
    range: RangeInclusive<u16>,
    written: D,
) -> Result<u16, D::Error> {
    let (least, most) = range.into_inner();
    let within = i64::deserialize(written)?.clamp(least.into(), most.into());
    Ok(u16::try_from(within).unwrap_or(most))
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cursor_blinks: true,
            palette: Palette::default(),
            font: FontSettings::default(),
            pictures: PictureSettings::default(),
            live: LiveSettings::default(),
            app_update: AppUpdateSettings::default(),
            sites: default_sites(),
        }
    }
}

fn default_sites() -> Vec<Site> {
    vec![Site::ptt(), Site::ptt_ssh()]
}

impl Default for FontSettings {
    fn default() -> Self {
        Self {
            family: bundled_font::FAMILY.to_owned(),
            size: None,
        }
    }
}

impl Settings {
    pub fn site(&self) -> Site {
        self.sites.first().cloned().unwrap_or_else(Site::ptt)
    }

    pub fn listed_sites(&self) -> Vec<Site> {
        if self.sites.is_empty() {
            default_sites()
        } else {
            self.sites.clone()
        }
    }

    pub fn listed_as(&self, site: &Site) -> Option<Site> {
        let sites = self.listed_sites();
        let same = sites
            .iter()
            .find(|listed| listed.is_the_same_connection_as(site));
        let mut at_its_address = sites
            .iter()
            .filter(|listed| listed.password_name() == site.password_name());
        let only = at_its_address
            .next()
            .filter(|_| at_its_address.next().is_none());
        same.or(only).cloned()
    }

    pub fn has_another_site_at_the_address_of(&self, site: &Site) -> bool {
        let one = self.listed_as(site);
        let one = one.as_ref().unwrap_or(site);
        self.listed_sites().iter().any(|listed| {
            listed.password_name() == site.password_name() && !listed.is_the_same_connection_as(one)
        })
    }

    pub fn put_site(&mut self, replacing: Option<&Site>, site: Site) {
        let replaced = replacing.and_then(|old| self.listed_as(old));
        self.sites = self.listed_sites();
        let is_replaced = |listed: &Site| {
            listed.password_name() == site.password_name()
                || replaced
                    .as_ref()
                    .is_some_and(|old| listed.is_the_same_connection_as(old))
        };
        let place = self.sites.iter().position(is_replaced);
        self.sites.retain(|listed| !is_replaced(listed));
        self.sites.insert(place.unwrap_or(self.sites.len()), site);
    }

    pub fn remove_site(&mut self, site: &Site) {
        if let Some(removed) = self.listed_as(site) {
            self.sites = self.listed_sites();
            self.sites
                .retain(|listed| !listed.is_the_same_connection_as(&removed));
            self.sites = self.listed_sites();
        }
    }

    pub fn connect_first_to(&mut self, site: &Site) {
        self.sites = self.listed_sites();
        let is_chosen = |listed: &Site| listed.is_the_same_connection_as(site);
        if let Some(index) = self.sites.iter().position(is_chosen) {
            self.sites[..=index].rotate_right(1);
        }
    }

    pub fn site_logging_in_at(&self, password_name: &str) -> Option<&Site> {
        self.sites
            .iter()
            .find(|listed| listed.password_name() == password_name)
            .filter(|listed| listed.logs_in())
    }

    pub fn stop_logging_in_at(&mut self, password_name: &str) {
        self.sites
            .iter_mut()
            .filter(|listed| listed.password_name() == password_name)
            .for_each(Site::stop_logging_in);
    }
}
