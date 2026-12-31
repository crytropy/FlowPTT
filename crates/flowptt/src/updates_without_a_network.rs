use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use async_channel::{Receiver, Sender};
use futures::{FutureExt, future::BoxFuture};
use semver::Version;

use crate::{
    github_address::GitHubAddress,
    program_update::{CheckFailed, Release, UpdateSource},
};

type Answer = Result<Option<Release>, CheckFailed>;

#[derive(Clone)]
pub struct UpdatesWithoutANetwork {
    answers: Sender<Answer>,
    not_given_yet: Receiver<Answer>,
    times_asked: Arc<AtomicUsize>,
}

impl Default for UpdatesWithoutANetwork {
    fn default() -> Self {
        let (answers, not_given_yet) = async_channel::unbounded();
        Self {
            answers,
            not_given_yet,
            times_asked: Arc::default(),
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
}

impl UpdateSource for UpdatesWithoutANetwork {
    fn newer_than(&self, _: &Version) -> BoxFuture<'static, Answer> {
        self.times_asked.fetch_add(1, Ordering::SeqCst);
        let answers = self.not_given_yet.clone();
        async move { answers.recv().await.unwrap_or(Err(CheckFailed::NotReached)) }.boxed()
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
