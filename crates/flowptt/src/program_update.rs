use futures::future::BoxFuture;
use semver::Version;

use crate::github_address::GitHubAddress;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub zip: GitHubAddress,
    pub sha256: [u8; 32],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckFailed {
    NotReached,
    Limited,
    Refused,
    Redirected,
    Unreadable,
    NoZip,
    NoDigest,
}

pub trait UpdateSource {
    fn newer_than(
        &self,
        current: &Version,
    ) -> BoxFuture<'static, Result<Option<Release>, CheckFailed>>;
}
