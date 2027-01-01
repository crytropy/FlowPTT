use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use async_channel::{Receiver, Sender};
use futures::{FutureExt, future::BoxFuture};
use gpui::Context;
use semver::Version;

use crate::{
    download::Progress,
    exe_swap::{NotSwapped, WhyNotSwapped},
    github_address::GitHubAddress,
    program_update::{
        CheckFailed, DownloadFailed, Kept, NoAnswer, ProgramUpdate, Release, UpdateSource,
        UpdateStatus,
    },
    release_zip, this_build,
};

pub const DOWNLOADED_VERSION: &str = "FLOWPTT_TEST_DOWNLOADED_VERSION";

type Answer = Result<Option<Release>, CheckFailed>;
type Ending = Result<Kept, DownloadFailed>;

enum Step {
    Progress(Progress),
    Ending(Ending),
}

#[derive(Clone)]
pub struct UpdatesWithoutANetwork {
    answers: Sender<Answer>,
    not_given_yet: Receiver<Answer>,
    times_asked: Arc<AtomicUsize>,
    steps: Sender<Step>,
    not_taken_yet: Receiver<Step>,
    downloads: Arc<Mutex<Vec<Version>>>,
}

impl Default for UpdatesWithoutANetwork {
    fn default() -> Self {
        let (answers, not_given_yet) = async_channel::unbounded();
        let (steps, not_taken_yet) = async_channel::unbounded();
        Self {
            answers,
            not_given_yet,
            times_asked: Arc::default(),
            steps,
            not_taken_yet,
            downloads: Arc::default(),
        }
    }
}

impl UpdatesWithoutANetwork {
    pub fn answer(&self, answer: Answer) {
        self.answers.try_send(answer).expect("both ends are open");
    }

    pub fn times_asked(&self) -> usize {
        self.times_asked.load(Ordering::SeqCst)
    }

    pub fn download_reaches(&self, read: u64, whole: Option<u64>) {
        self.go_on_with(Step::Progress(Progress { read, whole }));
    }

    pub fn download_ends(&self, ending: Result<(), DownloadFailed>) {
        self.go_on_with(Step::Ending(ending.map(|()| Kept::Waiting)));
    }

    pub fn is_already_in_place(&self) {
        self.go_on_with(Step::Ending(Ok(Kept::AlreadyInPlace)));
    }

    pub fn downloads(&self) -> Vec<Version> {
        self.downloads.lock().expect("nothing panicked").clone()
    }

    fn go_on_with(&self, step: Step) {
        self.steps.try_send(step).expect("both ends are open");
    }
}

impl UpdateSource for UpdatesWithoutANetwork {
    fn newer_than(&self, _: &Version) -> BoxFuture<'static, Answer> {
        self.times_asked.fetch_add(1, Ordering::SeqCst);
        let answers = self.not_given_yet.clone();
        async move {
            answers
                .recv()
                .await
                .unwrap_or(Err(NoAnswer::NotReached.into()))
        }
        .boxed()
    }

    fn download(&self, release: Release, progress: Sender<Progress>) -> BoxFuture<'static, Ending> {
        self.downloads
            .lock()
            .expect("nothing panicked")
            .push(release.version);
        let steps = self.not_taken_yet.clone();
        async move {
            while let Ok(step) = steps.recv().await {
                match step {
                    Step::Progress(reached) => {
                        let _ = progress.force_send(reached);
                    }
                    Step::Ending(ending) => return ending,
                }
            }
            Err(NoAnswer::NotReached.into())
        }
        .boxed()
    }
}

pub fn downloaded_for_a_test(cx: &mut Context<ProgramUpdate>) -> Option<ProgramUpdate> {
    let version = std::env::var(DOWNLOADED_VERSION).ok()?.parse().ok()?;
    Some(update_at(UpdateStatus::Downloaded(version), cx))
}

pub fn update_at(status: UpdateStatus, cx: &mut Context<ProgramUpdate>) -> ProgramUpdate {
    let source = UpdatesWithoutANetwork::default();
    let mut update = ProgramUpdate::found_through(source.clone());
    if status != UpdateStatus::NotChecked {
        update.check(cx);
    }
    let find = |version| source.answer(Ok(Some(made_up_release(version))));
    match status {
        UpdateStatus::NotChecked | UpdateStatus::Checking => {}
        UpdateStatus::UpToDate => source.answer(Ok(None)),
        UpdateStatus::CheckFailed(why) => source.answer(Err(why)),
        UpdateStatus::Downloading { version, percent } => {
            find(version);
            if let Some(percent) = percent {
                source.download_reaches(percent.into(), Some(100));
            }
        }
        UpdateStatus::Downloaded(version) => {
            find(version);
            source.download_ends(Ok(()));
        }
        UpdateStatus::AlreadyInPlace(version) => {
            find(version);
            source.is_already_in_place();
        }
        UpdateStatus::CannotSwapIn(version) => {
            let why = WhyNotSwapped::DidNotStart;
            update = update.after_not_swapping(Some(NotSwapped {
                version: version.clone(),
                why,
            }));
            find(version);
        }
        UpdateStatus::DownloadFailed(version, why) => {
            find(version);
            source.download_ends(Err(why));
        }
    }
    update
}

pub fn made_up_release(version: Version) -> Release {
    let zip = format!(
        "{}/releases/download/v{version}/{}",
        this_build::REPOSITORY,
        release_zip::name_of(&version)
    );
    Release {
        version,
        zip: GitHubAddress::listed(&zip).expect("github.com is listed"),
        sha256: [0; 32],
    }
}
