use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla,
    InteractiveElement, IntoElement, KeystrokeEvent, ParentElement, Render, Styled, Subscription,
    Task, Window, div, prelude::FluentBuilder,
};
use gpui_kit::assets::IconName as AssetIconName;
use gpui_kit::component::{
    ActiveTheme, Colorize, Icon, Sizable,
    button::{Button, ButtonVariants},
    dialog::DialogId,
};

use crate::{
    article_header::ArticleHeader,
    article_page::{PageRead, read_page},
    article_reader::LastPage,
    comment_box::{CommentBox, EnterPressed, Unsent},
    comment_list_view::{CommentListView, HasRoomForOlder, over_the_comments},
    comment_sending::{Draft, LONGEST_NAME, Refusal, most_columns_with_a_name_of},
    comment_update::{CommentUpdate, Next, Stopped, Whereabouts},
    grid_view::{GridView, PATIENCE},
    keys::{PAGE_UP, bytes_for_key},
    leave_out_prompt::{SENDING_A_COMMENT, ask_to_leave_out},
    live_window::{LIVE_MODE_BUTTON, RECONNECT_BUTTON},
    long_page::LongPage,
    session::Session,
    settings_page::SettingsAccess,
    status_bar::status_dot,
    titled_window::{TitleBadge, TitleBadgeTone},
};

pub const DISMISS_REFUSAL_BUTTON: &str = "dismiss-refusal";
pub const LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE: Duration = Duration::from_secs(1);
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

pub struct ReadyToLeave;

#[derive(Clone, Debug, Default)]
pub struct LeftOver {
    pub not_confirmed: Option<Unsent>,
    pub in_the_box: Vec<Unsent>,
    pub most_columns: Option<usize>,
    pub may_have_been_sent: bool,
}

impl LeftOver {
    pub fn keeps_text(&self) -> bool {
        self.not_confirmed.is_some() || !self.in_the_box.is_empty()
    }
}

pub type WindowAction = Rc<dyn Fn(&mut Window, &mut App)>;

pub struct LiveMode {
    session: Entity<Session>,
    grid: Entity<GridView>,
    comments: Entity<CommentListView>,
    comment_box: Entity<CommentBox>,
    settings: Option<SettingsAccess>,
    on_reconnect: Option<WindowAction>,
    comment: Option<Draft>,
    refusal: Option<Refusal>,
    question: Option<DialogId>,
    leaves_after_the_comment: bool,
    comment_may_have_been_sent: bool,
    header: Option<ArticleHeader>,
    phase: Phase,
    is_paused_without_new_comments: bool,
    is_in_sight: bool,
    newest_comment_at: Instant,
    timer: Option<Task<()>>,
    _follows: [Subscription; 7],
}

impl EventEmitter<Stopped> for LiveMode {}

impl EventEmitter<ReadyToLeave> for LiveMode {}

impl LiveMode {
    pub fn new(
        session: Entity<Session>,
        grid: Entity<GridView>,
        left_over: LeftOver,
        settings: Option<SettingsAccess>,
        on_reconnect: Option<WindowAction>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let model = session.read(cx).model().clone();
        let most_columns = left_over.most_columns.unwrap_or_else(|| {
            let account = session.read(cx).site().account();
            most_columns_with_a_name_of(if account.is_empty() {
                LONGEST_NAME
            } else {
                account.len()
            })
        });
        let comment_box = cx.new(|cx| {
            let mut comment_box = CommentBox::new(window, cx);
            comment_box.set_most_columns(most_columns, cx);
            for unsent in left_over
                .not_confirmed
                .into_iter()
                .chain(left_over.in_the_box)
            {
                comment_box.put_back(unsent, cx);
            }
            comment_box
        });
        let comments = cx.new(|cx| CommentListView::new(grid.clone(), cx));
        let this = cx.weak_entity();
        Self {
            _follows: [
                cx.subscribe(&comments, |this, _, _: &HasRoomForOlder, cx| {
                    this.fill_the_window(cx);
                }),
                cx.observe(&grid, |this, _, cx| {
                    this.take_over_at_the_last_page(cx);
                    cx.notify();
                }),
                cx.observe(&model, |this, _, cx| this.follow_the_site(cx)),
                cx.observe_window_visibility(window, |this, visibility, _, cx| {
                    this.follow_the_window(visibility.is_visible(), cx);
                }),
                cx.subscribe_in(
                    &comment_box,
                    window,
                    |this, _, _: &EnterPressed, window, cx| {
                        this.send_the_comment(window, cx);
                    },
                ),
                cx.observe(&comment_box, |this, comment_box, cx| {
                    if comment_box.read(cx).is_empty() {
                        this.refusal = None;
                    }
                    cx.notify();
                }),
                cx.intercept_keystrokes(move |event, window, cx| {
                    let _ = this.update(cx, |this, cx| this.take_key(event, window, cx));
                }),
            ],
            comment_box,
            settings,
            on_reconnect,
            comment: None,
            refusal: None,
            question: None,
            leaves_after_the_comment: false,
            comment_may_have_been_sent: false,
            comments,
            session,
            grid,
            header: None,
            phase: Phase::WaitingForTheLastPage,
            is_paused_without_new_comments: false,
            is_in_sight: window.is_visible(),
            newest_comment_at: cx.background_executor().now(),
            timer: None,
        }
    }

    pub fn is_updating(&self) -> bool {
        !self.is_held()
            && matches!(
                self.phase,
                Phase::WaitingForTheLastPage | Phase::Updating { .. }
            )
    }

    pub fn comments(&self) -> &Entity<CommentListView> {
        &self.comments
    }

    pub fn comment_box(&self) -> &Entity<CommentBox> {
        &self.comment_box
    }

    fn take_key(&mut self, event: &KeystrokeEvent, window: &Window, cx: &mut Context<Self>) {
        let comment_box = self.comment_box.read(cx);
        if !comment_box.has_the_keyboard(window, cx) {
            return;
        }
        let stops_here = if comment_box.is_composing(cx) {
            bytes_for_key(&event.keystroke).is_some()
        } else {
            let scrolls = self.comments.update(cx, |comments, cx| {
                comments.scrolls_with(&event.keystroke, cx)
            });
            scrolls || event.keystroke.key == "tab"
        };
        if stops_here {
            cx.stop_propagation();
        }
    }

    fn send_the_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.comment.is_some() {
            return;
        }
        let encoding = self.session.read(cx).site().encoding();
        let without_code = self.comment_box.read(cx).without_code(encoding, cx);
        if !without_code.is_empty() {
            self.ask_to_leave_out(without_code, window, cx);
            return;
        }
        self.comment = self
            .comment_box
            .update(cx, |comment_box, cx| comment_box.take(encoding, window, cx));
        if self.comment.is_some() {
            self.refusal = None;
            self.is_paused_without_new_comments = false;
            self.update_at_once(cx);
        }
    }

    fn ask_to_leave_out(
        &mut self,
        without_code: Vec<char>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = cx.weak_entity();
        let left_out = without_code.clone();
        let send_the_rest = move |window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                this.comment_box.update(cx, |comment_box, cx| {
                    comment_box.leave_out(&left_out, window, cx);
                });
                this.send_the_comment(window, cx);
            });
        };
        self.question = Some(ask_to_leave_out(
            &without_code,
            &SENDING_A_COMMENT,
            self.comment_box.focus_handle(cx),
            send_the_rest,
            window,
            cx,
        ));
    }

    pub fn take_the_question(&mut self) -> Option<DialogId> {
        self.question.take()
    }

    pub fn take_what_is_left_over(&mut self, cx: &App) -> LeftOver {
        self.forget_a_confirmed_comment();
        let comment_box = self.comment_box.read(cx);
        LeftOver {
            not_confirmed: self.comment.take().map(Unsent::from),
            in_the_box: comment_box.unsent().collect(),
            most_columns: Some(comment_box.most_columns()),
            may_have_been_sent: self.comment_may_have_been_sent,
        }
    }

    fn forget_a_confirmed_comment(&mut self) {
        if let Phase::Updating { update, .. } = &self.phase
            && update.has_confirmed_the_comment()
        {
            self.comment = None;
            self.comment_may_have_been_sent = true;
        }
    }

    pub fn leave_once_the_comment_is_sent(&mut self, cx: &mut Context<Self>) {
        let is_asked_again = std::mem::replace(&mut self.leaves_after_the_comment, true);
        if self.comment.is_none() || is_asked_again {
            cx.emit(ReadyToLeave);
        }
        cx.notify();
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

    pub fn end(&mut self, cx: &App) -> Option<&'static [u8]> {
        self.forget_a_confirmed_comment();
        self.timer = None;
        match std::mem::replace(&mut self.phase, Phase::Over) {
            Phase::Updating { update, .. }
            | Phase::Resting {
                unfinished: Some(update),
                ..
            } => update.unanswered_key(),
            Phase::Resting {
                may_still_get_an_answer: false,
                ..
            } if self.site_is_above_the_last_page(cx) => Some(PAGE_UP),
            _ => None,
        }
    }

    fn site_is_above_the_last_page(&self, cx: &App) -> bool {
        matches!(
            read_page(self.session.read(cx).model().read(cx)),
            PageRead::Article(page) if !page.is_the_end
        )
    }

    fn stop(&mut self, why: Stopped, cx: &mut Context<Self>) {
        tracing::warn!("live mode ends: {why:?}");
        self.forget_a_confirmed_comment();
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
        self.timer = (!self.is_held()).then(|| Self::after(interval, Self::start_an_update, cx));
        cx.notify();
        if self.comment.is_some() {
            self.start_an_update(cx);
        }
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
            self.is_paused_without_new_comments = true;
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
        match CommentUpdate::start(
            self.session.read(cx).model().read(cx),
            header,
            self.comment.clone(),
        ) {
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

    fn fill_the_window(&mut self, cx: &mut Context<Self>) {
        let is_at_rest = matches!(
            self.phase,
            Phase::Resting {
                unfinished: None,
                may_still_get_an_answer: false,
            }
        );
        if !is_at_rest || self.is_held() || !self.comments.read(cx).wants_older() {
            return;
        }
        let page = self.session.read(cx).model().read(cx);
        if let Some(header) = &self.header
            && let Some((update, key)) = CommentUpdate::fill_the_window(page, header)
        {
            self.phase = Phase::Updating {
                update,
                was_paused: false,
            };
            self.send(key, cx);
            cx.notify();
        }
    }

    fn add_older(&mut self, article: &LongPage, cx: &mut Context<Self>) {
        let Phase::Updating { update, was_paused } = &mut self.phase else {
            return;
        };
        let was_paused = *was_paused;
        let wants_more = self.comments.update(cx, |comments, cx| {
            comments.add_older(article, cx);
            comments.wants_older()
        });
        if !wants_more {
            self.finish_the_update(was_paused, cx);
        } else if let Some(key) = update.key_to_an_older_page() {
            self.send(key, cx);
        } else {
            self.stop_filling_the_window(was_paused, cx);
        }
    }

    fn stop_filling_the_window(&mut self, was_paused: bool, cx: &mut Context<Self>) {
        self.comments
            .update(cx, |comments, _| comments.has_nothing_older());
        self.finish_the_update(was_paused, cx);
    }

    fn send(&mut self, key: &[u8], cx: &mut Context<Self>) {
        self.session
            .update(cx, |session, _| session.send(key.to_vec()));
        self.wait_for_an_answer(cx);
    }

    fn wait_for_an_answer(&mut self, cx: &mut Context<Self>) {
        self.timer = Some(Self::after(PATIENCE, Self::stop_waiting_for_an_answer, cx));
    }

    fn wait_for_the_rest_of_the_page(&mut self, cx: &mut Context<Self>) {
        self.timer = Some(Self::after(
            LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE,
            |this, cx| {
                if !this.takes_the_page_as_the_answer(cx) {
                    this.wait_for_an_answer(cx);
                }
            },
            cx,
        ));
    }

    fn takes_the_page_as_the_answer(&mut self, cx: &mut Context<Self>) -> bool {
        let Phase::Updating { update, .. } = &mut self.phase else {
            return false;
        };
        let next = update.take_as_the_answer(self.session.read(cx).model().read(cx));
        let is_an_answer = !matches!(next, Next::Waits);
        self.act_on(next, cx);
        is_an_answer
    }

    fn stop_waiting_for_an_answer(&mut self, cx: &mut Context<Self>) {
        if self.takes_the_page_as_the_answer(cx) {
            return;
        }
        let Phase::Updating { update, .. } = &self.phase else {
            return;
        };
        match update.recognises(self.session.read(cx).model().read(cx)) {
            Ok(()) if self.comment.is_some() && self.leaves_after_the_comment => {
                cx.emit(ReadyToLeave);
            }
            Ok(()) if self.comment.is_some() => self.wait_for_an_answer(cx),
            Ok(()) => {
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
            Phase::Updating { .. } if !self.is_held() => self.go_on_with_the_update(cx),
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
        let Phase::Updating { update, .. } = &mut self.phase else {
            return;
        };
        let page = self.session.read(cx).model().read(cx);
        let next = update.follow(page, self.comments.read(cx).list());
        self.act_on(next, cx);
    }

    fn act_on(&mut self, next: Next, cx: &mut Context<Self>) {
        let Phase::Updating { update, was_paused } = &self.phase else {
            return;
        };
        let was_paused = *was_paused;
        let has_sent_a_comment = update.has_sent_the_comment();
        if let Some(columns) = update.most_columns() {
            self.comment_box.update(cx, |comment_box, cx| {
                comment_box.set_most_columns(columns, cx)
            });
        }
        match next {
            Next::Waits => {}
            Next::WaitsForTheRest => self.wait_for_the_rest_of_the_page(cx),
            Next::WaitsAgain => self.wait_for_an_answer(cx),
            Next::Sends(keys) => self.send(&keys, cx),
            Next::HasSentTheComment { next_key } => {
                self.comment = None;
                self.send(next_key, cx);
                if self.leaves_after_the_comment {
                    cx.emit(ReadyToLeave);
                }
                cx.notify();
            }
            Next::CommentWasRefused { refusal, next_key } => {
                if let Some(draft) = self.comment.take() {
                    self.comment_box
                        .update(cx, |comment_box, cx| comment_box.put_back(draft.into(), cx));
                }
                self.refusal = Some(refusal);
                self.leaves_after_the_comment = false;
                self.send(next_key, cx);
                cx.notify();
            }
            Next::HasRead { article, gap } => {
                let new_comments = self.comments.update(cx, |comments, cx| {
                    let new_comments = comments.go_on_with(&article, gap, cx);
                    if has_sent_a_comment {
                        comments.scroll_to_the_bottom(cx);
                    }
                    new_comments
                });
                if new_comments > 0 {
                    self.newest_comment_at = cx.background_executor().now();
                }
                self.finish_the_update(was_paused, cx);
            }
            Next::HasReadOlder(article) => self.add_older(&article, cx),
            Next::HasNothingOlder => self.stop_filling_the_window(was_paused, cx),
            Next::GivesUp => self.finish_the_update(was_paused, cx),
            Next::Stops(why) => self.stop(why, cx),
        }
    }

    fn finish_the_update(&mut self, was_paused: bool, cx: &mut Context<Self>) {
        self.rest(None, false, cx);
        if was_paused && matches!(self.phase, Phase::Resting { .. }) {
            self.start_an_update(cx);
        }
    }

    fn resume_after_inactivity(&mut self, cx: &mut Context<Self>) {
        self.is_paused_without_new_comments = false;
        self.update_at_once(cx);
    }

    fn is_paused(&self) -> bool {
        self.is_paused_without_new_comments || !self.is_in_sight
    }

    fn is_held(&self) -> bool {
        let is_busy_with_a_comment = self.comment.is_some()
            || matches!(&self.phase, Phase::Updating { update, .. } if update.is_for_a_comment());
        self.is_paused() && !is_busy_with_a_comment
    }

    fn follow_the_window(&mut self, is_in_sight: bool, cx: &mut Context<Self>) {
        self.is_in_sight = is_in_sight;
        if !is_in_sight {
            self.hold_still(cx);
        } else {
            self.is_paused_without_new_comments = false;
            self.update_at_once(cx);
        }
    }

    fn hold_still(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if !self.is_held() {
            return;
        }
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
            .on_click(cx.listener(|this, _, _, cx| this.resume_after_inactivity(cx)));
        over_the_comments(button, "已暫停更新 · 點擊繼續", cx.theme().warning, cx).top_2()
    }

    fn notice_of_the_refusal(&self, cx: &App) -> Option<String> {
        let comment_box = self.comment_box.read(cx);
        let notice = told(self.refusal.as_ref()?, comment_box.most_columns());
        Some(if comment_box.holds_text_back() {
            format!("{notice}（輸入框清空後，沒送出的字會放回來）")
        } else {
            notice
        })
    }

    pub(crate) fn title_badge(&self, cx: &App) -> TitleBadge {
        if self.session.read(cx).status().is_over() {
            TitleBadge {
                text: "已斷線".into(),
                tone: TitleBadgeTone::Disconnected,
            }
        } else if self.is_held() {
            TitleBadge {
                text: "暫停".into(),
                tone: TitleBadgeTone::Paused,
            }
        } else {
            TitleBadge {
                text: format!("{}s", self.seconds_between_updates(cx)).into(),
                tone: TitleBadgeTone::Live,
            }
        }
    }

    fn seconds_between_updates(&self, cx: &App) -> u16 {
        self.grid.read(cx).live_settings().seconds_between_updates
    }

    fn dock_status(&self, cx: &App) -> DockStatus {
        if self.session.read(cx).status().is_over() {
            DockStatus {
                text: "已斷線",
                dot: cx.theme().danger,
                text_color: cx.theme().danger,
            }
        } else if self.comment.is_some() && self.leaves_after_the_comment {
            DockStatus {
                text: "送出中，送完就離開",
                dot: cx.theme().info,
                text_color: cx.theme().info,
            }
        } else if self.comment.is_some() {
            DockStatus {
                text: "送出中",
                dot: cx.theme().info,
                text_color: cx.theme().info,
            }
        } else if self.is_held() {
            DockStatus {
                text: "暫停",
                dot: cx.theme().warning,
                text_color: cx.theme().warning,
            }
        } else {
            DockStatus::live(cx)
        }
    }
}

impl Focusable for LiveMode {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.comment_box.focus_handle(cx)
    }
}

impl Render for LiveMode {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_without_new_comments = self.is_paused_without_new_comments;
        let is_disconnected = self.session.read(cx).status().is_over();
        let refusal = self.notice_of_the_refusal(cx).map(|text| {
            let this = cx.entity();
            let focus = self.comment_box.focus_handle(cx);
            RefusalNotice {
                text,
                on_dismiss: Some(Rc::new(move |window, cx| {
                    this.update(cx, |this, cx| {
                        this.refusal = None;
                        cx.notify();
                    });
                    window.focus(&focus, cx);
                })),
            }
        });
        let this = cx.entity();
        let actions = DockActions {
            on_leave: Some(Rc::new(move |_, cx| {
                this.update(cx, |this, cx| this.leave_once_the_comment_is_sent(cx));
            })),
            settings: self.settings.clone(),
            on_reconnect: is_disconnected.then(|| self.on_reconnect.clone()).flatten(),
        };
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
            .child(under_the_comments(
                refusal,
                &self.comment_box,
                self.dock_status(cx),
                actions,
                cx,
            ))
    }
}

pub(crate) struct DockStatus {
    pub text: &'static str,
    pub dot: Hsla,
    pub text_color: Hsla,
}

impl DockStatus {
    pub(crate) fn live(cx: &App) -> Self {
        Self {
            text: "實況模式",
            dot: cx.theme().success,
            text_color: cx.theme().muted_foreground,
        }
    }
}

pub(crate) struct RefusalNotice {
    pub text: String,
    pub on_dismiss: Option<WindowAction>,
}

#[derive(Default)]
pub(crate) struct DockActions {
    pub on_leave: Option<WindowAction>,
    pub settings: Option<SettingsAccess>,
    pub on_reconnect: Option<WindowAction>,
}

pub(crate) fn told(refusal: &Refusal, most_columns: usize) -> String {
    match refusal {
        Refusal::BySite { why: Some(why) } => format!("推文送不出去：{why}"),
        Refusal::BySite { why: None } => "推文送不出去，PTT 沒有說原因".to_owned(),
        Refusal::TooLong => format!("太長了，還沒送出：這裡一則最多 {most_columns} 欄"),
    }
}

pub(crate) fn under_the_comments(
    refusal: Option<RefusalNotice>,
    comment_box: &Entity<CommentBox>,
    status: DockStatus,
    actions: DockActions,
    cx: &App,
) -> impl IntoElement + use<> {
    let status_selector = status.text;
    let leave = Button::new(LIVE_MODE_BUTTON)
        .small()
        .ghost()
        .icon(Icon::new(AssetIconName::LogOut))
        .accessibility_label("離開實況模式")
        .tooltip("離開實況模式 (Ctrl+Shift+L)")
        .debug_selector(|| LIVE_MODE_BUTTON.to_owned())
        .when_some(actions.on_leave, |button, on_leave| {
            button.on_click(move |_, window, cx| on_leave(window, cx))
        });
    div()
        .w_full()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .p_2()
        .gap_2()
        .bg(cx.theme().background)
        .border_t_1()
        .border_color(cx.theme().border)
        .when_some(refusal, |dock, refusal| {
            let selector = refusal.text.clone();
            dock.child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().danger.mix_oklab(cx.theme().background, 0.16))
                    .border_1()
                    .border_color(cx.theme().danger.opacity(0.4))
                    .text_xs()
                    .text_color(cx.theme().danger)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .debug_selector(move || selector)
                            .child(refusal.text),
                    )
                    .when_some(refusal.on_dismiss, |strip, on_dismiss| {
                        strip.child(
                            Button::new(DISMISS_REFUSAL_BUTTON)
                                .xsmall()
                                .ghost()
                                .icon(Icon::new(AssetIconName::Close))
                                .accessibility_label("關閉提示")
                                .debug_selector(|| DISMISS_REFUSAL_BUTTON.to_owned())
                                .on_click(move |_, window, cx| on_dismiss(window, cx)),
                        )
                    }),
            )
        })
        .child(comment_box.clone())
        .child(
            div()
                .h_6()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .text_xs()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .min_w_0()
                        .child(status_dot(status.dot, cx))
                        .child(
                            div()
                                .truncate()
                                .text_color(status.text_color)
                                .debug_selector(move || status_selector.to_owned())
                                .child(status.text),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .flex_shrink_0()
                        .when_some(actions.on_reconnect, |right, on_reconnect| {
                            right.child(
                                Button::new(RECONNECT_BUTTON)
                                    .xsmall()
                                    .danger()
                                    .label("重新連線")
                                    .debug_selector(|| RECONNECT_BUTTON.to_owned())
                                    .on_click(move |_, window, cx| on_reconnect(window, cx)),
                            )
                        })
                        .child(leave)
                        .when_some(actions.settings, |right, settings| {
                            right.child(settings.settings_button())
                        }),
                ),
        )
}
