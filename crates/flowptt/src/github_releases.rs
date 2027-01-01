use std::{cmp::Ordering, io, sync::Arc, time::Duration};

use async_channel::Sender;
use futures::{FutureExt, future::BoxFuture};
use gpui::http_client::{
    AsyncBody, HttpClient, Response,
    http::{
        StatusCode,
        header::{RETRY_AFTER, USER_AGENT},
    },
};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{
    download::{NotAnswered, NotDownloaded, Progress, ask_within_the_list, read_all},
    exe_swap::ExeSwap,
    github_address::GitHubAddress,
    program_update::{CheckFailed, DownloadFailed, Kept, NoAnswer, Release, UpdateSource},
    release_zip::{self, ReleaseZip},
    this_build,
};

const REQUESTS_LEFT: &str = "x-ratelimit-remaining";
const MOST_BYTES_IN_AN_ANSWER: u64 = 1024 * 1024;
const MOST_BYTES_IN_A_ZIP: u64 = 100 * 1024 * 1024;
const LONGEST_CHECK: Duration = Duration::from_secs(15);
const LONGEST_DOWNLOAD: Duration = Duration::from_secs(10 * 60);

pub struct GitHubReleases {
    client: Arc<dyn HttpClient>,
    place: Arc<ExeSwap>,
}

impl GitHubReleases {
    pub fn asked_through(client: Arc<dyn HttpClient>, place: ExeSwap) -> Self {
        Self {
            client,
            place: Arc::new(place),
        }
    }
}

impl UpdateSource for GitHubReleases {
    fn newer_than(
        &self,
        current: &Version,
    ) -> BoxFuture<'static, Result<Option<Release>, CheckFailed>> {
        let (client, current) = (self.client.clone(), current.clone());
        async move {
            let latest = latest_release().ok_or(NoAnswer::Redirected)?;
            let response = ask(&client, latest, LONGEST_CHECK).await?;
            let (progress, _) = async_channel::bounded(1);
            let answer = read_all(response, MOST_BYTES_IN_AN_ANSWER, &progress)
                .await
                .map_err(|error| match error {
                    NotDownloaded::TooLarge => CheckFailed::Unreadable,
                    NotDownloaded::TimedOut => NoAnswer::TimedOut.into(),
                    NotDownloaded::Broken => NoAnswer::NotReached.into(),
                })?;
            newer_release_in(&answer, &current)
        }
        .boxed()
    }

    fn download(
        &self,
        release: Release,
        progress: Sender<Progress>,
    ) -> BoxFuture<'static, Result<Kept, DownloadFailed>> {
        let (client, place) = (self.client.clone(), self.place.clone());
        async move {
            if place.is_waiting(&release.version) {
                return Ok(Kept::Waiting);
            }
            if place.is_in_place(&release.version) {
                return Ok(Kept::AlreadyInPlace);
            }
            place.make_room_for(&release.version).map_err(|error| {
                tracing::warn!("the folder of this program takes no files: {error}");
                DownloadFailed::FolderNotWritable
            })?;
            let response = ask(&client, release.zip.clone(), LONGEST_DOWNLOAD).await?;
            let zip = read_all(response, MOST_BYTES_IN_A_ZIP, &progress)
                .await
                .map_err(|error| match error {
                    NotDownloaded::TooLarge => DownloadFailed::TooLarge,
                    NotDownloaded::TimedOut => NoAnswer::TimedOut.into(),
                    NotDownloaded::Broken => NoAnswer::NotReached.into(),
                })?;
            keep_the_exe_in(zip, &release, &place)?;
            Ok(Kept::Waiting)
        }
        .boxed()
    }
}

fn keep_the_exe_in(zip: Vec<u8>, release: &Release, place: &ExeSwap) -> Result<(), DownloadFailed> {
    if Sha256::digest(&zip)[..] != release.sha256 {
        return Err(DownloadFailed::Different);
    }
    let mut zip = ReleaseZip::open(zip, &release.version)?;
    let licences = zip.licences()?;
    place
        .keep_waiting(&release.version, licences, zip.exe()?)
        .map_err(|error| {
            tracing::warn!("the new version could not be kept: {error}");
            if error.kind() == io::ErrorKind::InvalidData {
                DownloadFailed::Damaged
            } else {
                DownloadFailed::NotSaved
            }
        })
}

async fn ask(
    client: &Arc<dyn HttpClient>,
    address: GitHubAddress,
    longest: Duration,
) -> Result<Response<AsyncBody>, NoAnswer> {
    let headers = [(USER_AGENT, this_build::NAME)];
    ask_within_the_list(client, address, &headers, longest)
        .await
        .map_err(|why| match why {
            NotAnswered::NotReached(NotDownloaded::TimedOut) => NoAnswer::TimedOut,
            NotAnswered::NotReached(_) => NoAnswer::NotReached,
            NotAnswered::Redirected => NoAnswer::Redirected,
            NotAnswered::Refused(response) => {
                tracing::warn!("GitHub answered with {}", response.status());
                if is_limited(&response) {
                    NoAnswer::Limited
                } else {
                    NoAnswer::Refused
                }
            }
        })
}

fn latest_release() -> Option<GitHubAddress> {
    let name = this_build::REPOSITORY.strip_prefix("https://github.com/")?;
    GitHubAddress::listed(&format!(
        "https://api.github.com/repos/{name}/releases/latest"
    ))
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
    let name = release_zip::name_of(&version);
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
