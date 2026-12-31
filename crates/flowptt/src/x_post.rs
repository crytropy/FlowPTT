use std::time::Duration;

use gpui::http_client::Url;
use jiff::{Timestamp, tz::TimeZone};
use serde_json::Value;

use crate::{
    picture_address::PictureAddress, picture_size::PixelSize, web_address::names_only_a_host,
};

pub const HOST_OF_ANSWERS: &str = "api.fxtwitter.com";
const HOSTS: [&str; 2] = ["x.com", "twitter.com"];
const SUBDOMAINS: [&str; 2] = ["www.", "mobile."];
const MOST_DIGITS: usize = 20;
const MOST_MEDIA: usize = 4;
const SIZE_NOBODY_TOLD: PixelSize = PixelSize {
    width: 16,
    height: 9,
};
const TEN_THOUSAND: u64 = 10_000;
const HUNDRED_MILLION: u64 = 100_000_000;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PostId(String);

impl PostId {
    pub fn written_in(url: &Url) -> Option<Self> {
        let host = url.host_str()?;
        let host = SUBDOMAINS
            .iter()
            .find_map(|subdomain| host.strip_prefix(subdomain))
            .unwrap_or(host);
        let is_x = matches!(url.scheme(), "http" | "https")
            && HOSTS.contains(&host)
            && names_only_a_host(url);
        if !is_x {
            return None;
        }
        let path: Vec<_> = url.path_segments()?.collect();
        let id = match path[..] {
            ["i", "web", "status", id, ..] | [_, "status", id, ..] => id,
            _ => return None,
        };
        let is_an_id =
            (1..=MOST_DIGITS).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_digit());
        is_an_id.then(|| Self(id.to_owned()))
    }

    pub fn address(&self) -> String {
        format!("https://{HOST_OF_ANSWERS}/i/status/{}/zh-tw", self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XPost {
    pub author: String,
    pub handle: String,
    pub is_verified: bool,
    pub avatar: Option<PictureAddress>,
    pub text: String,
    pub posted_at: Option<Timestamp>,
    pub views: Option<u64>,
    pub media: Vec<Media>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Media {
    pub picture: PictureAddress,
    pub size: PixelSize,
    pub kind: MediaKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Photo,
    Video { length: Option<Duration> },
}

impl XPost {
    pub fn read(answer: &[u8]) -> Option<Self> {
        let answer: Value = serde_json::from_slice(answer).ok()?;
        if answer["code"] != 200 {
            return None;
        }
        let post = &answer["tweet"];
        let author = &post["author"];
        let handle = author["screen_name"].as_str()?.to_owned();
        let text = post["translation"]["text"]
            .as_str()
            .filter(|translation| !translation.trim().is_empty())
            .or_else(|| post["text"].as_str())
            .unwrap_or_default();
        Some(Self {
            author: author["name"].as_str().unwrap_or(&handle).to_owned(),
            is_verified: author["verification"]["verified"] == true,
            avatar: author["avatar_url"]
                .as_str()
                .and_then(PictureAddress::in_a_post),
            text: text.trim().to_owned(),
            posted_at: post["created_timestamp"]
                .as_i64()
                .and_then(|seconds| Timestamp::from_second(seconds).ok()),
            views: post["views"].as_u64(),
            media: post["media"]["all"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Media::read)
                .take(MOST_MEDIA)
                .collect(),
            handle,
        })
    }
}

impl Media {
    fn read(media: &Value) -> Option<Self> {
        let (picture, kind) = match media["type"].as_str()? {
            "photo" => {
                let photo = PictureAddress::in_a_post(media["url"].as_str()?)?;
                (photo.in_its_large_size(), MediaKind::Photo)
            }
            "video" | "gif" => {
                let cover = PictureAddress::in_a_post(media["thumbnail_url"].as_str()?)?;
                let length = media["duration"]
                    .as_f64()
                    .filter(|seconds| *seconds >= 1.0)
                    .map(|seconds| Duration::from_secs(seconds as u64));
                (cover, MediaKind::Video { length })
            }
            _ => return None,
        };
        let side = |name: &str| {
            let side = u32::try_from(media[name].as_u64()?).ok()?;
            (side > 0).then_some(side)
        };
        let size = side("width")
            .zip(side("height"))
            .map_or(SIZE_NOBODY_TOLD, |(width, height)| PixelSize {
                width,
                height,
            });
        Some(Self {
            picture,
            size,
            kind,
        })
    }
}

pub fn posted_at_as_told(at: Timestamp, zone: TimeZone) -> String {
    let at = at.to_zoned_datetime(zone);
    let half = if at.hour() < 12 { "上午" } else { "下午" };
    let hour = match at.hour() % 12 {
        0 => 12,
        hour => hour,
    };
    format!(
        "{half}{hour}:{:02} · {}年{}月{}日",
        at.minute(),
        at.year(),
        at.month(),
        at.day()
    )
}

pub fn views_as_told(views: u64) -> String {
    let (unit, name) = match views {
        HUNDRED_MILLION.. => (HUNDRED_MILLION, "億"),
        TEN_THOUSAND.. => (TEN_THOUSAND, "萬"),
        _ => return with_commas(views),
    };
    let whole = with_commas(views / unit);
    match views % unit / (unit / 10) {
        0 => format!("{whole}{name}"),
        tenths => format!("{whole}.{tenths}{name}"),
    }
}

pub fn length_as_told(length: Duration) -> String {
    let seconds = length.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

fn with_commas(number: u64) -> String {
    let digits = number.to_string();
    let mut told = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            told.push(',');
        }
        told.push(digit);
    }
    told
}
