use std::sync::Arc;

use bbs_net::started_by_agent_or_ci;
use futures::future::BoxFuture;
use gpui::{App, AppContext, Context, Task, http_client::HttpClient};
use semver::Version;

use crate::{github_address::GitHubAddress, github_releases::GitHubReleases, this_build};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsupported {
    DevelopmentBuild,
    StartedByAgentOrCi,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateStatus {
    NotChecked,
    Checking,
    UpToDate,
    Found(Version),
    Failed(CheckFailed),
}

pub struct ProgramUpdate {
    source: Result<Box<dyn UpdateSource>, Unsupported>,
    status: UpdateStatus,
    _checking: Option<Task<()>>,
}

impl Default for ProgramUpdate {
    fn default() -> Self {
        Self::not_supported(Unsupported::DevelopmentBuild)
    }
}

impl ProgramUpdate {
    pub fn found_through(source: impl UpdateSource + 'static) -> Self {
        Self::with(Ok(Box::new(source)))
    }

    fn not_supported(why: Unsupported) -> Self {
        Self::with(Err(why))
    }

    pub fn of_this_build(cx: &App) -> Self {
        Self::of_a_build(
            this_build::is_published(),
            started_by_agent_or_ci(),
            cx.http_client(),
        )
    }

    pub fn of_a_build(
        is_published: bool,
        by_agent_or_ci: bool,
        client: Arc<dyn HttpClient>,
    ) -> Self {
        if !is_published {
            Self::not_supported(Unsupported::DevelopmentBuild)
        } else if by_agent_or_ci {
            Self::not_supported(Unsupported::StartedByAgentOrCi)
        } else {
            Self::found_through(GitHubReleases::asked_through(client))
        }
    }

    fn with(source: Result<Box<dyn UpdateSource>, Unsupported>) -> Self {
        Self {
            source,
            status: UpdateStatus::NotChecked,
            _checking: None,
        }
    }

    pub fn unsupported(&self) -> Option<Unsupported> {
        self.source.as_ref().err().copied()
    }

    pub fn status(&self) -> &UpdateStatus {
        &self.status
    }

    pub fn can_check(&self) -> bool {
        self.source.is_ok() && self.status != UpdateStatus::Checking
    }

    pub fn check(&mut self, cx: &mut Context<Self>) {
        let Ok(source) = &self.source else {
            return;
        };
        if self.status == UpdateStatus::Checking {
            return;
        }
        let answer = cx.background_spawn(source.newer_than(&this_build::version()));
        self.status = UpdateStatus::Checking;
        self._checking = Some(cx.spawn(async move |this, cx| {
            let answer = answer.await;
            let _ = this.update(cx, |this, cx| this.take(answer, cx));
        }));
        cx.notify();
    }

    fn take(&mut self, answer: Result<Option<Release>, CheckFailed>, cx: &mut Context<Self>) {
        self.status = match answer {
            Ok(Some(release)) => UpdateStatus::Found(release.version),
            Ok(None) => UpdateStatus::UpToDate,
            Err(why) => {
                tracing::warn!("could not check for a new version: {why:?}");
                UpdateStatus::Failed(why)
            }
        };
        cx.notify();
    }
}
