use std::{convert::Infallible, pin::pin, sync::Arc};

use async_channel::{Receiver, Sender};
use bbs_net::started_by_agent_or_ci;
use futures::future::{BoxFuture, Either, select};
use gpui::{App, AppContext, Context, Task, http_client::HttpClient};
use semver::Version;

use crate::{
    download::Progress,
    exe_swap::{ExeSwap, NotSwapped},
    github_address::GitHubAddress,
    github_releases::GitHubReleases,
    this_build,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub zip: GitHubAddress,
    pub sha256: [u8; 32],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoAnswer {
    NotReached,
    TimedOut,
    Limited,
    Refused,
    Redirected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckFailed {
    NoAnswer(NoAnswer),
    Unreadable,
    NoZip,
    NoDigest,
}

impl From<NoAnswer> for CheckFailed {
    fn from(why: NoAnswer) -> Self {
        Self::NoAnswer(why)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadFailed {
    FolderNotWritable,
    NoAnswer(NoAnswer),
    TooLarge,
    Different,
    Damaged,
    NoExe,
    NotSaved,
}

impl From<NoAnswer> for DownloadFailed {
    fn from(why: NoAnswer) -> Self {
        Self::NoAnswer(why)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    Waiting,
    AlreadyInPlace,
}

pub trait UpdateSource {
    fn newer_than(
        &self,
        current: &Version,
    ) -> BoxFuture<'static, Result<Option<Release>, CheckFailed>>;

    fn download(
        &self,
        release: Release,
        progress: Sender<Progress>,
    ) -> BoxFuture<'static, Result<Kept, DownloadFailed>>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsupported {
    DevelopmentBuild,
    StartedByAgentOrCi,
    NowhereToKeep,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateStatus {
    NotChecked,
    Checking,
    UpToDate,
    Downloading {
        version: Version,
        percent: Option<u8>,
    },
    Downloaded(Version),
    AlreadyInPlace(Version),
    CannotSwapIn(Version),
    CheckFailed(CheckFailed),
    DownloadFailed(Version, DownloadFailed),
}

pub struct ProgramUpdate {
    source: Result<Box<dyn UpdateSource>, Unsupported>,
    status: UpdateStatus,
    waiting: Option<Version>,
    not_swapped: Option<NotSwapped>,
    going_on: Option<GoingOn>,
}

struct GoingOn {
    until: Sender<Infallible>,
    _task: Task<()>,
}

struct Download {
    version: Version,
    progress: Receiver<Progress>,
    ended: Task<Option<Result<Kept, DownloadFailed>>>,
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
            ExeSwap::of_this_program(),
        )
    }

    pub fn of_a_build(
        is_published: bool,
        by_agent_or_ci: bool,
        client: Arc<dyn HttpClient>,
        place: Option<ExeSwap>,
    ) -> Self {
        if !is_published {
            Self::not_supported(Unsupported::DevelopmentBuild)
        } else if by_agent_or_ci {
            Self::not_supported(Unsupported::StartedByAgentOrCi)
        } else if let Some(place) = place {
            Self::found_through(GitHubReleases::asked_through(client, place))
        } else {
            Self::not_supported(Unsupported::NowhereToKeep)
        }
    }

    fn with(source: Result<Box<dyn UpdateSource>, Unsupported>) -> Self {
        Self {
            source,
            status: UpdateStatus::NotChecked,
            waiting: None,
            not_swapped: None,
            going_on: None,
        }
    }

    pub fn unsupported(&self) -> Option<Unsupported> {
        self.source.as_ref().err().copied()
    }

    pub fn status(&self) -> &UpdateStatus {
        &self.status
    }

    pub fn waiting(&self) -> Option<&Version> {
        self.waiting.as_ref()
    }

    pub fn after_not_swapping(mut self, not_swapped: Option<NotSwapped>) -> Self {
        self.not_swapped = not_swapped;
        self
    }

    pub fn not_swapped(&self) -> Option<&NotSwapped> {
        self.not_swapped.as_ref()
    }

    pub fn can_check(&self) -> bool {
        self.source.is_ok() && self.going_on.is_none()
    }

    pub fn check(&mut self, cx: &mut Context<Self>) {
        let (Ok(source), None) = (&self.source, &self.going_on) else {
            return;
        };
        let (until, stopped) = async_channel::bounded(1);
        let answer = cx.background_spawn(unless_stopped(
            stopped.clone(),
            source.newer_than(&this_build::version()),
        ));
        self.status = UpdateStatus::Checking;
        let task = cx.spawn(async move |this, cx| {
            let answer = answer.await;
            let Ok(Some(download)) =
                this.update(cx, |this, cx| this.take_the_answer(answer, stopped, cx))
            else {
                return;
            };
            while let Ok(progress) = download.progress.recv().await {
                let _ = this.update(cx, |this, cx| this.show(progress, cx));
            }
            let ended = download.ended.await;
            let _ = this.update(cx, |this, cx| this.finish(download.version, ended, cx));
        });
        self.going_on = Some(GoingOn { until, _task: task });
        cx.notify();
    }

    pub fn stop(&mut self) {
        if let Some(going_on) = &self.going_on {
            going_on.until.close();
        }
    }

    fn take_the_answer(
        &mut self,
        answer: Option<Result<Option<Release>, CheckFailed>>,
        stopped: Receiver<Infallible>,
        cx: &mut Context<Self>,
    ) -> Option<Download> {
        if let Some(Ok(Some(Release { version, .. }))) = &answer
            && self
                .not_swapped()
                .is_some_and(|not| not.version == *version)
        {
            self.rest(UpdateStatus::CannotSwapIn(version.clone()), cx);
            return None;
        }
        if let (Some(Ok(Some(release))), Ok(source)) = (&answer, &self.source) {
            let version = release.version.clone();
            let (sender, progress) = async_channel::bounded(1);
            let ended = cx.background_spawn(unless_stopped(
                stopped,
                source.download(release.clone(), sender),
            ));
            self.status = UpdateStatus::Downloading {
                version: version.clone(),
                percent: None,
            };
            cx.notify();
            return Some(Download {
                version,
                progress,
                ended,
            });
        }
        let status = match answer {
            Some(Ok(_)) => self.unless_one_is_waiting(UpdateStatus::UpToDate),
            Some(Err(why)) => {
                tracing::warn!("could not check for a new version: {why:?}");
                UpdateStatus::CheckFailed(why)
            }
            None => self.unless_one_is_waiting(UpdateStatus::NotChecked),
        };
        self.rest(status, cx);
        None
    }

    fn show(&mut self, progress: Progress, cx: &mut Context<Self>) {
        let UpdateStatus::Downloading { percent, .. } = &mut self.status else {
            return;
        };
        let now = percent_of(progress);
        if *percent != now {
            *percent = now;
            cx.notify();
        }
    }

    fn finish(
        &mut self,
        version: Version,
        ended: Option<Result<Kept, DownloadFailed>>,
        cx: &mut Context<Self>,
    ) {
        let status = match ended {
            Some(Ok(Kept::AlreadyInPlace)) => UpdateStatus::AlreadyInPlace(version),
            Some(Ok(Kept::Waiting)) => {
                tracing::info!("{version} waits for this program to end");
                self.waiting = Some(version.clone());
                UpdateStatus::Downloaded(version)
            }
            Some(Err(why)) => {
                tracing::warn!("could not download {version}: {why:?}");
                self.waiting.take_if(|waiting| *waiting == version);
                UpdateStatus::DownloadFailed(version, why)
            }
            None => self.unless_one_is_waiting(UpdateStatus::NotChecked),
        };
        self.rest(status, cx);
    }

    fn unless_one_is_waiting(&self, status: UpdateStatus) -> UpdateStatus {
        self.waiting
            .clone()
            .map_or(status, UpdateStatus::Downloaded)
    }

    fn rest(&mut self, status: UpdateStatus, cx: &mut Context<Self>) {
        self.status = status;
        self.going_on = None;
        cx.notify();
    }
}

async fn unless_stopped<T>(
    stopped: Receiver<Infallible>,
    work: impl Future<Output = T>,
) -> Option<T> {
    match select(pin!(stopped.recv()), pin!(work)).await {
        Either::Left(_) => None,
        Either::Right((done, _)) => Some(done),
    }
}

fn percent_of(progress: Progress) -> Option<u8> {
    let whole = progress.whole.filter(|whole| *whole > 0)?;
    u8::try_from(progress.read.min(whole) * 100 / whole).ok()
}
