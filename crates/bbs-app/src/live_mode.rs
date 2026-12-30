use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Styled, Subscription, Task, Window, div,
    prelude::FluentBuilder,
};
use gpui_kit::component::{Disableable, Sizable, button::Button};

use crate::{
    article_header::ArticleHeader,
    article_reader::LastPage,
    comment_list_view::{CommentListView, over_the_comments},
    comment_update::{CommentUpdate, Next, Stopped, Whereabouts},
    grid_view::{GridView, PATIENCE},
    session::Session,
    status_bar::status_bar,
};

pub const PAUSE_BUTTON: &str = "pause-updates";
const CONTINUE_NOTICE: &str = "continue-updates";
const LONGEST_WITHOUT_A_NEW_COMMENT: Duration = Duration::from_secs(30 * 60);

enum Phase {
    WaitingForTheLastPage,
    Resting {
        unfinished: Option<CommentUpdate>,
        may_still_get_an_answer: bool,
    },
    Updating {
        update: CommentUpdate,
        was_paused: bool,
    },
    Over,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pause {
    ByThePerson,
    WithoutNewComments,
}

pub struct LiveMode {
    session: Entity<Session>,
    grid: Entity<GridView>,
    comments: Entity<CommentListView>,
    header: Option<ArticleHeader>,
    phase: Phase,
    pause: Option<Pause>,
    is_in_sight: bool,
    newest_comment_at: Instant,
    timer: Option<Task<()>>,
    _follows: [Subscription; 3],
}

impl EventEmitter<Stopped> for LiveMode {}

impl LiveMode {
    pub fn new(
        session: Entity<Session>,
        grid: Entity<GridView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let model = session.read(cx).model().clone();
        Self {
            _follows: [
                cx.observe(&grid, |this, _, cx| {
                    this.take_over_at_the_last_page(cx);
                    cx.notify();
                }),
                cx.observe(&model, |this, _, cx| this.follow_the_site(cx)),
                cx.observe_window_visibility(window, |this, visibility, _, cx| {
                    this.follow_the_window(visibility.is_visible(), cx);
                }),
            ],
            comments: cx.new(|cx| CommentListView::new(grid.clone(), cx)),
            session,
            grid,
            header: None,
            phase: Phase::WaitingForTheLastPage,
            pause: None,
            is_in_sight: window.is_visible(),
            newest_comment_at: cx.background_executor().now(),
            timer: None,
        }
    }

    pub fn comments(&self) -> &Entity<CommentListView> {
        &self.comments
    }

    pub fn take_over_at_the_last_page(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.phase, Phase::WaitingForTheLastPage)
            || !matches!(self.grid.read(cx).last_page(), LastPage::Read(_))
        {
            return;
        }
        let may_still_get_an_answer = self.grid.read(cx).waits_for_a_page();
        self.header = self.grid.update(cx, |grid, _| grid.hand_the_site_over());
        if self.header.is_some() {
            self.rest(None, may_still_get_an_answer, cx);
        } else {
            self.stop(Stopped::NoHeader, cx);
        }
    }

    pub fn end(&mut self) -> Option<&'static [u8]> {
        self.timer = None;
        match std::mem::replace(&mut self.phase, Phase::Over) {
            Phase::Updating { update, .. }
            | Phase::Resting {
                unfinished: Some(update),
                ..
            } => Some(update.unanswered_key()),
            _ => None,
        }
    }

    fn stop(&mut self, why: Stopped, cx: &mut Context<Self>) {
        tracing::warn!("live mode ends: {why:?}");
        self.timer = None;
        self.phase = Phase::Over;
        cx.emit(why);
    }

    fn rest(
        &mut self,
        unfinished: Option<CommentUpdate>,
        may_still_get_an_answer: bool,
        cx: &mut Context<Self>,
    ) {
        self.phase = Phase::Resting {
            unfinished,
            may_still_get_an_answer,
        };
        let interval = Duration::from_secs(self.seconds_between_updates(cx).into());
        self.timer = (!self.is_paused()).then(|| Self::after(interval, Self::start_an_update, cx));
        cx.notify();
    }

    fn after(
        time: Duration,
        act: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(time).await;
            let _ = this.update(cx, act);
        })
    }

    fn start_an_update(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        if now.duration_since(self.newest_comment_at) >= LONGEST_WITHOUT_A_NEW_COMMENT {
            self.pause = Some(Pause::WithoutNewComments);
            self.hold_still(cx);
            return;
        }
        if let Phase::Resting { unfinished, .. } = &mut self.phase
            && let Some(update) = unfinished.take()
        {
            self.phase = Phase::Updating {
                update,
                was_paused: false,
            };
            self.wait_for_an_answer(cx);
            self.go_on_with_the_update(cx);
            cx.notify();
            return;
        }
        let Some(header) = &self.header else {
            return;
        };
        match CommentUpdate::start(self.session.read(cx).model().read(cx), header) {
            Ok((update, key)) => {
                self.phase = Phase::Updating {
                    update,
                    was_paused: false,
                };
                self.send(key, cx);
                cx.notify();
            }
            Err(why) => self.stop(why, cx),
        }
    }

    fn send(&mut self, key: &[u8], cx: &mut Context<Self>) {
        self.session
            .update(cx, |session, _| session.send(key.to_vec()));
        self.wait_for_an_answer(cx);
    }

    fn wait_for_an_answer(&mut self, cx: &mut Context<Self>) {
        self.timer = Some(Self::after(PATIENCE, Self::stop_waiting_for_an_answer, cx));
    }

    fn stop_waiting_for_an_answer(&mut self, cx: &mut Context<Self>) {
        match self.whereabouts(cx) {
            Ok(_) => {
                tracing::warn!("the site did not answer, so this update is skipped");
                let unfinished = match std::mem::replace(&mut self.phase, Phase::Over) {
                    Phase::Updating { update, .. } => Some(update),
                    _ => None,
                };
                self.rest(unfinished, true, cx);
            }
            Err(why) => self.stop(why, cx),
        }
    }

    fn whereabouts(&self, cx: &App) -> Result<Whereabouts, Stopped> {
        let header = self.header.as_ref().ok_or(Stopped::NoHeader)?;
        Whereabouts::on(self.session.read(cx).model().read(cx), header)
    }

    fn follow_the_site(&mut self, cx: &mut Context<Self>) {
        match self.phase {
            Phase::Updating { .. } if !self.is_paused() => self.go_on_with_the_update(cx),
            Phase::Resting {
                may_still_get_an_answer: false,
                ..
            } => {
                if let Err(why) = self.whereabouts(cx) {
                    self.stop(why, cx);
                }
            }
            _ => {}
        }
    }

    fn go_on_with_the_update(&mut self, cx: &mut Context<Self>) {
        let Phase::Updating { update, was_paused } = &mut self.phase else {
            return;
        };
        let was_paused = *was_paused;
        let page = self.session.read(cx).model().read(cx);
        match update.follow(page, self.comments.read(cx).list()) {
            Next::Waits => {}
            Next::Sends(key) => self.send(key, cx),
            Next::HasRead { article, gap } => {
                let new_comments = self
                    .comments
                    .update(cx, |comments, cx| comments.go_on_with(&article, gap, cx));
                if new_comments > 0 {
                    self.newest_comment_at = cx.background_executor().now();
                }
                self.finish_the_update(was_paused, cx);
            }
            Next::GivesUp => self.finish_the_update(was_paused, cx),
            Next::Stops(why) => self.stop(why, cx),
        }
    }

    fn finish_the_update(&mut self, was_paused: bool, cx: &mut Context<Self>) {
        self.rest(None, false, cx);
        if was_paused {
            self.start_an_update(cx);
        }
    }

    fn pause_or_go_on(&mut self, cx: &mut Context<Self>) {
        if self.pause.take().is_none() {
            self.pause = Some(Pause::ByThePerson);
            self.hold_still(cx);
        } else {
            self.update_at_once(cx);
        }
    }

    fn is_paused(&self) -> bool {
        self.pause.is_some() || !self.is_in_sight
    }

    fn follow_the_window(&mut self, is_in_sight: bool, cx: &mut Context<Self>) {
        self.is_in_sight = is_in_sight;
        if !is_in_sight {
            self.hold_still(cx);
        } else if self.pause != Some(Pause::ByThePerson) {
            self.pause = None;
            self.update_at_once(cx);
        }
    }

    fn hold_still(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        self.timer = None;
        if let Phase::Updating { was_paused, .. } = &mut self.phase {
            *was_paused = true;
        }
    }

    fn update_at_once(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        self.newest_comment_at = cx.background_executor().now();
        match self.phase {
            Phase::Updating { .. } => {
                self.wait_for_an_answer(cx);
                self.go_on_with_the_update(cx);
            }
            Phase::Resting { .. } => self.start_an_update(cx),
            Phase::WaitingForTheLastPage | Phase::Over => {}
        }
    }

    fn continue_notice(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let button = Button::new(CONTINUE_NOTICE)
            .on_click(cx.listener(|this, _, _, cx| this.pause_or_go_on(cx)));
        over_the_comments(button, "已暫停，按一下繼續").top_2()
    }

    fn seconds_between_updates(&self, cx: &App) -> u16 {
        self.grid.read(cx).live_settings().seconds_between_updates
    }

    fn status(&self, cx: &App) -> String {
        match self.phase {
            _ if self.is_paused() => "已暫停".to_owned(),
            Phase::Resting { .. } => format!("每 {} 秒更新", self.seconds_between_updates(cx)),
            _ => "更新中".to_owned(),
        }
    }
}

impl Focusable for LiveMode {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.comments.focus_handle(cx)
    }
}

impl Render for LiveMode {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.status(cx);
        let selector = status.clone();
        let pause = Button::new(PAUSE_BUTTON)
            .small()
            .label(if self.pause.is_some() {
                "繼續"
            } else {
                "暫停"
            })
            .disabled(matches!(self.phase, Phase::WaitingForTheLastPage))
            .debug_selector(|| PAUSE_BUTTON.to_owned())
            .on_click(cx.listener(|this, _, _, cx| this.pause_or_go_on(cx)));
        let is_without_new_comments = self.pause == Some(Pause::WithoutNewComments);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.comments.clone())
                    .when(is_without_new_comments, |list| {
                        list.child(self.continue_notice(cx))
                    }),
            )
            .child(status_bar(div().debug_selector(move || selector).child(status)).right(pause))
    }
}
