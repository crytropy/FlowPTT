use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use async_channel::{Receiver, Sender};
use futures::{FutureExt, future::BoxFuture};
use semver::Version;

use crate::{
    github_address::GitHubAddress,
    picture_download::Progress,
    program_update::{CheckFailed, DownloadFailed, NoAnswer, Release, UpdateSource},
};

type Answer = Result<Option<Release>, CheckFailed>;
type Ending = Result<(), DownloadFailed>;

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

    pub fn download_ends(&self, ending: Ending) {
        self.go_on_with(Step::Ending(ending));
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
        async move { answers.recv().await.unwrap_or(Err(CheckFailed::NotReached)) }.boxed()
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

pub fn made_up_release(version: Version) -> Release {
    let zip = format!(
        "https://github.com/crytropy/FlowPTT/releases/download/v{version}/FlowPTT-v{version}-windows-x64.zip"
    );
    Release {
        version,
        zip: GitHubAddress::listed(&zip).expect("github.com is listed"),
        sha256: [0; 32],
    }
}
