use gpui::http_client::Url;

use crate::web_address::names_only_a_host;

const HOSTS: [&str; 3] = [
    "api.github.com",
    "github.com",
    "release-assets.githubusercontent.com",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitHubAddress(Url);

impl GitHubAddress {
    pub fn listed(address: &str) -> Option<Self> {
        Self::if_listed(Url::parse(address).ok()?)
    }

    pub fn redirected_to(&self, location: &str) -> Option<Self> {
        Self::if_listed(self.0.join(location).ok()?)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    fn if_listed(url: Url) -> Option<Self> {
        let is_listed = url.scheme() == "https"
            && url.host_str().is_some_and(|host| HOSTS.contains(&host))
            && names_only_a_host(&url);
        is_listed.then_some(Self(url))
    }
}
