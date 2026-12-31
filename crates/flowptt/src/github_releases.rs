use std::{cmp::Ordering, sync::Arc, time::Duration};

use futures::{FutureExt, future::BoxFuture};
use gpui::http_client::{
    AsyncBody, HttpClient, Response,
    http::{
        StatusCode,
        header::{LOCATION, RETRY_AFTER, USER_AGENT},
    },
};
use semver::Version;
use serde::Deserialize;

use crate::{
    github_address::GitHubAddress,
    picture_download::{NotOpened, ask_for, read_all},
    program_update::{CheckFailed, Release, UpdateSource},
    this_build,
};

const LATEST_RELEASE: &str = "https://api.github.com/repos/crytropy/FlowPTT/releases/latest";
const REQUESTS_LEFT: &str = "x-ratelimit-remaining";
const MOST_REDIRECTS: usize = 5;
const MOST_BYTES_IN_AN_ANSWER: u64 = 1024 * 1024;
const LONGEST: Duration = Duration::from_secs(15);

pub struct GitHubReleases {
    client: Arc<dyn HttpClient>,
}

impl GitHubReleases {
    pub fn asked_through(client: Arc<dyn HttpClient>) -> Self {
        Self { client }
    }
}

impl UpdateSource for GitHubReleases {
    fn newer_than(
        &self,
        current: &Version,
    ) -> BoxFuture<'static, Result<Option<Release>, CheckFailed>> {
        let (client, current) = (self.client.clone(), current.clone());
        async move {
            let latest = GitHubAddress::listed(LATEST_RELEASE).ok_or(CheckFailed::Redirected)?;
            let response = ask(&client, latest, LONGEST).await?;
            let (progress, _) = async_channel::bounded(1);
            let answer = read_all(response, MOST_BYTES_IN_AN_ANSWER, &progress)
                .await
                .map_err(|error| match error {
                    NotOpened::TooLarge => CheckFailed::Unreadable,
                    NotOpened::Broken => CheckFailed::NotReached,
                })?;
            newer_release_in(&answer, &current)
        }
        .boxed()
    }
}

async fn ask(
    client: &Arc<dyn HttpClient>,
    mut address: GitHubAddress,
    longest: Duration,
) -> Result<Response<AsyncBody>, CheckFailed> {
    let headers = [(USER_AGENT, this_build::NAME)];
    for _ in 0..=MOST_REDIRECTS {
        let response = ask_for(client, address.as_str(), &headers, longest)
            .await
            .map_err(|_| CheckFailed::NotReached)?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let location = response.headers().get(LOCATION);
        let Some(location) = location.filter(|_| status.is_redirection()) else {
            tracing::warn!("GitHub answered with {status}");
            return Err(if is_limited(&response) {
                CheckFailed::Limited
            } else {
                CheckFailed::Refused
            });
        };
        address = location
            .to_str()
            .ok()
            .and_then(|location| address.redirected_to(location))
            .ok_or(CheckFailed::Redirected)?;
    }
    Err(CheckFailed::Redirected)
}

fn is_limited(response: &Response<AsyncBody>) -> bool {
    let headers = response.headers();
    match response.status() {
        StatusCode::TOO_MANY_REQUESTS => true,
        StatusCode::FORBIDDEN => {
            headers.contains_key(RETRY_AFTER)
                || headers.get(REQUESTS_LEFT).is_some_and(|left| left == "0")
        }
        _ => false,
    }
}

#[derive(Deserialize)]
struct LatestRelease {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

fn newer_release_in(answer: &[u8], current: &Version) -> Result<Option<Release>, CheckFailed> {
    let latest: LatestRelease =
        serde_json::from_slice(answer).map_err(|_| CheckFailed::Unreadable)?;
    let version = latest
        .tag_name
        .strip_prefix('v')
        .and_then(|version| Version::parse(version).ok())
        .ok_or(CheckFailed::Unreadable)?;
    if version.cmp_precedence(current) != Ordering::Greater {
        return Ok(None);
    }
    let name = format!("FlowPTT-v{version}-windows-x64.zip");
    let asset = latest.assets.iter().find(|asset| asset.name == name);
    let asset = asset.ok_or(CheckFailed::NoZip)?;
    let zip = GitHubAddress::listed(&asset.browser_download_url).ok_or(CheckFailed::NoZip)?;
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(sha256_in)
        .ok_or(CheckFailed::NoDigest)?;
    Ok(Some(Release {
        version,
        zip,
        sha256,
    }))
}

fn sha256_in(digest: &str) -> Option<[u8; 32]> {
    let digits = digest.strip_prefix("sha256:")?;
    let values: Option<Vec<u8>> = digits
        .chars()
        .map(|digit| u8::try_from(digit.to_digit(16)?).ok())
        .collect();
    let (pairs, []) = values.as_deref()?.as_chunks::<2>() else {
        return None;
    };
    let bytes: Vec<u8> = pairs.iter().map(|[high, low]| high << 4 | low).collect();
    bytes.try_into().ok()
}
