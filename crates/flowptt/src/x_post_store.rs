use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
    time::Duration,
};

use gpui::{AppContext, Context, Task, http_client::http::header::USER_AGENT};

use crate::{
    link_mark::LinkMark,
    picture_download::{NotOpened, Progress, download_an_answer},
    x_post::{PostId, XPost},
};

pub const MOST_BYTES: u64 = 256 * 1024;
const LONGEST: Duration = Duration::from_secs(15);
const MOST_AT_ONCE: usize = 4;
const NAME_OF_THIS_PROGRAM: &str = "flowptt";

enum State {
    Waiting,
    Loading { _task: Task<()> },
    Read(Arc<XPost>),
    Gone,
}

#[derive(Default)]
pub struct XPostStore {
    entries: HashMap<PostId, State>,
    waiting: VecDeque<PostId>,
}

impl XPostStore {
    pub fn post(&self, id: &PostId) -> Option<&Arc<XPost>> {
        match self.entries.get(id)? {
            State::Read(post) => Some(post),
            _ => None,
        }
    }

    pub fn mark(&self, id: &PostId) -> LinkMark {
        match self.entries.get(id) {
            Some(State::Read(_)) => LinkMark::Shown,
            Some(State::Waiting | State::Loading { .. }) => LinkMark::Loading(Progress::default()),
            Some(State::Gone) | None => LinkMark::Plain,
        }
    }

    pub fn want_only(&mut self, wanted: &[PostId], cx: &mut Context<Self>) {
        let only: HashSet<_> = wanted.iter().collect();
        self.entries.retain(|id, _| only.contains(id));
        self.waiting.retain(|id| only.contains(id));
        for id in wanted {
            if !self.entries.contains_key(id) {
                self.entries.insert(id.clone(), State::Waiting);
                self.waiting.push_back(id.clone());
            }
        }
        self.load_the_next(cx);
    }

    fn load_the_next(&mut self, cx: &mut Context<Self>) {
        let mut loading = self
            .entries
            .values()
            .filter(|state| matches!(state, State::Loading { .. }))
            .count();
        while loading < MOST_AT_ONCE
            && let Some(id) = self.waiting.pop_front()
        {
            loading += 1;
            let client = cx.http_client();
            let (asked_for, key) = (id.clone(), id.clone());
            let task = cx.spawn(async move |this, cx| {
                let post = cx
                    .background_spawn(async move {
                        let headers = [(USER_AGENT, NAME_OF_THIS_PROGRAM)];
                        let address = asked_for.address();
                        let answer =
                            download_an_answer(client, address, &headers, MOST_BYTES, LONGEST)
                                .await;
                        let post = XPost::read(&answer.inspect_err(log_why).ok()?);
                        if post.is_none() {
                            tracing::warn!("an answer about a post has no post in it");
                        }
                        post
                    })
                    .await;
                let _ = this.update(cx, |this, cx| this.take(id, post, cx));
            });
            self.entries.insert(key, State::Loading { _task: task });
        }
    }

    fn take(&mut self, id: PostId, post: Option<XPost>, cx: &mut Context<Self>) {
        if let Some(state) = self.entries.get_mut(&id) {
            *state = post.map_or(State::Gone, |post| State::Read(Arc::new(post)));
        }
        self.load_the_next(cx);
        cx.notify();
    }
}

fn log_why(why: &NotOpened) {
    tracing::warn!("a post was not read: {why:?}");
}
