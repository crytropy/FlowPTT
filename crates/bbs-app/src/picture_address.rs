use gpui::http_client::Url;

const HOSTS: [&str; 7] = [
    "i.imgur.com",
    "imgur.com",
    "i.meee.com.tw",
    "meee.com.tw",
    "pbs.twimg.com",
    "i.urusai.cc",
    "l.urusai.cc",
];
const PICTURES: [&str; 5] = ["jpg", "jpeg", "png", "gif", "webp"];
const LENGTHS_OF_IMGUR_NAMES: [usize; 2] = [5, 7];
const SHOWN_INSTEAD_OF_A_MISSING_PICTURE: &str = "https://i.imgur.com/removed.png";
const AFTER_AN_ADDRESS: [char; 8] = ['.', ',', ';', ':', '!', '?', ')', ']'];

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PictureAddress(Url);

impl PictureAddress {
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    pub fn redirected_to(&self, location: &str) -> Option<Self> {
        let url = over_https(self.0.join(location).ok()?)?;
        (url.as_str() != SHOWN_INSTEAD_OF_A_MISSING_PICTURE && is_listed(&url)).then_some(Self(url))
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
            "pbs.twimg.com" => path.strip_prefix("media/").is_some_and(|name| {
                !name.is_empty()
                    && !name.contains('/')
                    && (!name.contains('.') || has_the_extension_of_a_picture(name))
            }),
            _ => is_a_picture,
        };
        is_shown.then_some(Self(url))
    }
}

pub fn addresses_in(text: &str, goes_on_below: bool) -> Vec<PictureAddress> {
    let text = if goes_on_below {
        text.strip_suffix('\\').unwrap_or(text)
    } else {
        text
    };
    let mut addresses = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("http") {
        rest = &rest[start..];
        let end = rest
            .find(|character: char| {
                !character.is_ascii_graphic() || matches!(character, '<' | '>' | '"' | '\\')
            })
            .unwrap_or(rest.len());
        let next = rest["http".len()..end]
            .find("http")
            .map_or(end, |at| at + "http".len());
        let is_cut = goes_on_below && next == rest.len();
        if !is_cut {
            addresses.extend(PictureAddress::written_as(
                rest[..next].trim_end_matches(AFTER_AN_ADDRESS),
            ));
        }
        rest = &rest[next..];
    }
    addresses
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
