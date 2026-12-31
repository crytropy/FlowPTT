use gpui::http_client::Url;

use crate::{web_address::addresses_in_text, x_post::PostId};

const HOST_OF_THUMBNAILS: &str = "i.ytimg.com";
const HOST_OF_PICTURES_ON_X: &str = "pbs.twimg.com";
const HOSTS: [&str; 11] = [
    HOST_OF_THUMBNAILS,
    "i.imgur.com",
    "imgur.com",
    "i.meee.com.tw",
    "meee.com.tw",
    HOST_OF_PICTURES_ON_X,
    "i.urusai.cc",
    "l.urusai.cc",
    "imgpoi.com",
    "i.verb.tw",
    "i.mopix.cc",
];
const PICTURES: [&str; 5] = ["jpg", "jpeg", "png", "gif", "webp"];
const LARGE_THUMBNAIL: &str = "hq720.jpg";
const THUMBNAIL_OF_EVERY_VIDEO: &str = "mqdefault.jpg";
const LENGTH_OF_THE_NAME_OF_A_VIDEO: usize = 11;
const FOLDERS_IN_A_POST: [&str; 5] = [
    "/media/",
    "/profile_images/",
    "/amplify_video_thumb/",
    "/ext_tw_video_thumb/",
    "/tweet_video_thumb/",
];
const LENGTHS_OF_IMGUR_NAMES: [usize; 2] = [5, 7];
const SHOWN_INSTEAD_OF_A_MISSING_PICTURE: &str = "https://i.imgur.com/removed.png";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PictureAddress(Url);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Preview {
    Picture(PicturePreview),
    Post(PostPreview),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PicturePreview {
    pub address: PictureAddress,
    pub video: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PostPreview {
    pub id: PostId,
    pub address: String,
}

impl Preview {
    pub fn of(text: &str) -> Option<Self> {
        let written = Url::parse(text).ok()?;
        if let Some(id) = PostId::written_in(&written) {
            return Some(Self::Post(PostPreview {
                id,
                address: written.into(),
            }));
        }
        if let Some(name) = name_of_a_video(&written) {
            return Some(Self::Picture(PicturePreview {
                address: PictureAddress::thumbnail_of(&name)?,
                video: Some(written.into()),
            }));
        }
        Some(Self::Picture(PicturePreview {
            address: PictureAddress::written_as(text)?,
            video: None,
        }))
    }

    pub fn picture(&self) -> Option<&PicturePreview> {
        match self {
            Self::Picture(picture) => Some(picture),
            Self::Post(_) => None,
        }
    }

    pub fn post(&self) -> Option<&PostPreview> {
        match self {
            Self::Picture(_) => None,
            Self::Post(post) => Some(post),
        }
    }
}

impl PictureAddress {
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    pub fn redirected_to(&self, location: &str) -> Option<Self> {
        let url = over_https(self.0.join(location).ok()?)?;
        (url.as_str() != SHOWN_INSTEAD_OF_A_MISSING_PICTURE && is_listed(&url)).then_some(Self(url))
    }

    pub fn instead_of_a_missing_one(&self) -> Option<Self> {
        let is_a_large_thumbnail = self.0.host_str() == Some(HOST_OF_THUMBNAILS)
            && self.0.path().ends_with(&format!("/{LARGE_THUMBNAIL}"));
        is_a_large_thumbnail
            .then(|| self.0.join(THUMBNAIL_OF_EVERY_VIDEO).ok())
            .flatten()
            .map(Self)
    }

    pub fn in_a_post(address: &str) -> Option<Self> {
        let url = Url::parse(address).ok()?;
        let is_in_a_post = is_listed(&url)
            && url.host_str() == Some(HOST_OF_PICTURES_ON_X)
            && FOLDERS_IN_A_POST
                .iter()
                .any(|folder| url.path().starts_with(folder));
        is_in_a_post.then_some(Self(url))
    }

    pub fn no_larger_than_needed(mut self) -> Self {
        self.0.set_query(Some("name=large"));
        self
    }

    fn thumbnail_of(video: &str) -> Option<Self> {
        let address = format!("https://{HOST_OF_THUMBNAILS}/vi/{video}/{LARGE_THUMBNAIL}");
        Url::parse(&address).ok().map(Self)
    }

    fn written_as(text: &str) -> Option<Self> {
        let mut url = over_https(Url::parse(text).ok()?)?;
        if !is_listed(&url) {
            return None;
        }
        let path = url.path().strip_prefix('/')?.to_owned();
        let is_a_picture = has_the_extension_of_a_picture(&path) && !path.contains('/');
        let is_shown = match url.host_str()? {
            "imgur.com" if is_the_name_of_a_picture_on_imgur(&path) => {
                url = Url::parse(&format!("https://i.imgur.com/{path}.jpg")).ok()?;
                true
            }
            "i.imgur.com" if is_the_name_of_a_picture_on_imgur(&path) => {
                url.set_path(&format!("{path}.jpg"));
                true
            }
            HOST_OF_PICTURES_ON_X => path.strip_prefix("media/").is_some_and(|name| {
                !name.is_empty()
                    && !name.contains('/')
                    && (!name.contains('.') || has_the_extension_of_a_picture(name))
            }),
            "imgpoi.com" => path
                .strip_prefix("i/")
                .is_some_and(|name| !name.contains('/') && has_the_extension_of_a_picture(name)),
            _ => is_a_picture,
        };
        is_shown.then_some(Self(url))
    }
}

pub fn previews_in(text: &str, goes_on_below: bool) -> Vec<Preview> {
    let text = if goes_on_below {
        text.strip_suffix('\\').unwrap_or(text)
    } else {
        text
    };
    addresses_in_text(text)
        .into_iter()
        .filter(|address| !(goes_on_below && address.end == text.len()))
        .filter_map(|address| Preview::of(&text[address]))
        .collect()
}

fn name_of_a_video(url: &Url) -> Option<String> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let mut path = url.path_segments()?;
    let name = match url.host_str()? {
        "youtu.be" => path.next()?.to_owned(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" => {
            match path.next()? {
                "watch" => url
                    .query_pairs()
                    .find(|(key, _)| key == "v")?
                    .1
                    .into_owned(),
                "shorts" | "live" | "embed" => path.next()?.to_owned(),
                _ => return None,
            }
        }
        _ => return None,
    };
    let is_a_name = name.len() == LENGTH_OF_THE_NAME_OF_A_VIDEO
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
    is_a_name.then_some(name)
}

fn over_https(mut url: Url) -> Option<Url> {
    if url.scheme() == "http" {
        url.set_scheme("https").ok()?;
    }
    Some(url)
}

fn is_listed(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|host| HOSTS.contains(&host))
}

fn has_the_extension_of_a_picture(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(name, extension)| {
        !name.is_empty()
            && PICTURES
                .iter()
                .any(|picture| extension.eq_ignore_ascii_case(picture))
    })
}

fn is_the_name_of_a_picture_on_imgur(path: &str) -> bool {
    LENGTHS_OF_IMGUR_NAMES.contains(&path.len())
        && path.bytes().all(|byte| byte.is_ascii_alphanumeric())
}
