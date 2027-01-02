use std::rc::Rc;

use gpui::{
    App, AppContext, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyBinding, ParentElement, Rems, Render, SharedString, Styled, Window, div,
    prelude::FluentBuilder, rems,
};
use gpui_kit::assets::IconName as AssetIconName;
use gpui_kit::component::{
    ActiveTheme, Disableable, Icon, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    dialog::DialogId,
    status_bar::StatusBar,
};

use crate::{
    article_reader::LastPage,
    close_prompt::{Question, ask_to_close},
    comment_list_view::CommentListView,
    comment_prompt::CommentPrompt,
    comment_update::Stopped,
    first_that_fits::first_that_fits,
    floating_window::FloatingWindow,
    grid_view::GridView,
    keys::TextToSend,
    leave_out_prompt::{PASTING, ask_to_leave_out},
    live_mode::{LeftOver, LiveMode, ReadyToLeave},
    login::{
        AutomaticLogin, asks_for_the_account, asks_for_the_password, says_the_password_is_wrong,
    },
    lost_keyboard,
    passwords::{Password, Passwords, SavedPassword, StoreFailed},
    pasted_text::text_to_paste,
    program_update::ProgramUpdate,
    session::{ConnectionStatus, Session},
    settings_page::SettingsAccess,
    settings_store::{Problem, SettingsStore},
    site::Site,
    status_bar::{HEIGHT, StatusTone, status_dot, toned_status_bar},
    titled_window::{self, TITLE},
};

pub const RECONNECT_BUTTON: &str = "reconnect";
pub const RESUME_TYPING_BUTTON: &str = "resume-typing";
pub const NOT_SENT_NOTICE: &str = "not-sent";
pub const PASTE_NOTICE: &str = "pasting";
pub const SEND_PASSWORD_BUTTON: &str = "send-password";
pub const PASSWORD_NOTICE: &str = "password-not-sent";
pub const LOGIN_NOTICE: &str = "login-refused";
pub const LOGIN_STAYS_ON_NOTICE: &str = "login-refused-but-not-saved";
pub const SITE_NOT_SAVED_NOTICE: &str = "site-not-saved";
pub const STOP_PASTING_BUTTON: &str = "stop-pasting";
pub const LIVE_MODE_BUTTON: &str = "live-mode";
pub const UPDATE_BUTTON: &str = "update-and-reopen";
pub const LIVE_MODE_ENDED_NOTICE: &str = "live-mode-ended";
pub const TYPING_IS_IGNORED_NOTICE: &str = "typing-is-ignored";

const LONGEST_HOST: Rems = rems(15.0);

gpui_kit::actions!(live_window, [Paste, ToggleLiveMode]);

#[derive(Clone, Copy)]
enum RefusedLogin {
    TurnedOff,
    StillOnInTheFile,
}

struct EndOfLiveMode {
    why: Stopped,
    article_number: usize,
    keeps_unsent_text: bool,
    may_have_sent_the_comment: bool,
}

pub struct LiveWindow {
    session: Entity<Session>,
    grid: Entity<GridView>,
    live_mode: Option<Entity<LiveMode>>,
    floating: Option<FloatingWindow>,
    live_mode_ended: Option<EndOfLiveMode>,
    left_over: LeftOver,
    is_confirming_by_hand: bool,
    settings: Option<SettingsAccess>,
    last_status: ConnectionStatus,
    saved_password: SavedPassword,
    password_notice: Option<&'static str>,
    login: AutomaticLogin,
    refused_login: Option<RefusedLogin>,
    site_still_in_the_file: Option<Site>,
    paste_prompt: Option<DialogId>,
    close_prompt: Option<DialogId>,
    ask_to_reopen: Option<Box<dyn Fn()>>,
}

impl LiveWindow {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.bind_keys(["ctrl-shift-v", "shift-insert"].map(|key| KeyBinding::new(key, Paste, None)));
        cx.bind_keys([KeyBinding::new("ctrl-shift-l", ToggleLiveMode, None)]);
        cx.observe_in(&session, window, |this, _, window, cx| {
            this.follow_the_connection(window, cx);
        })
        .detach();
        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |this, cx| this.may_close(window, cx))
                .unwrap_or(true)
        });
        let model = session.read(cx).model().clone();
        cx.observe(&model, |this, _, cx| {
            this.follow_the_login(cx);
            this.forget_a_comment_confirmed_by_hand(cx);
        })
        .detach();
        let grid = cx.new(|cx| {
            let typed_to = session.clone();
            let asked = session.clone();
            GridView::new(model, cx)
                .on_typed(move |bytes, cx| typed_to.update(cx, |session, _| session.send(bytes)))
                .encoding_from(move |cx| asked.read(cx).site().encoding())
        });
        cx.observe_in(&grid, window, |this, _, window, cx| {
            this.follow_the_login(cx);
            this.leave_live_mode_without_an_article(window, cx);
            this.sync_title(window, cx);
            cx.notify();
        })
        .detach();
        window.focus(&grid.focus_handle(cx), cx);
        lost_keyboard::goes_to(Self::receiver_of_keys, window, cx);
        Self {
            last_status: session.read(cx).status(),
            session,
            grid,
            live_mode: None,
            floating: None,
            live_mode_ended: None,
            left_over: LeftOver::default(),
            is_confirming_by_hand: false,
            settings: None,
            saved_password: SavedPassword::Missing,
            password_notice: None,
            login: AutomaticLogin::Over,
            refused_login: None,
            site_still_in_the_file: None,
            paste_prompt: None,
            close_prompt: None,
            ask_to_reopen: None,
        }
    }

    pub fn give_settings(
        &mut self,
        store: Entity<SettingsStore>,
        passwords: Entity<Passwords>,
        update: Entity<ProgramUpdate>,
        cx: &mut Context<Self>,
    ) {
        cx.observe(&passwords, |this, _, cx| this.look_for_the_password(cx))
            .detach();
        cx.observe(&store, |this, _, cx| {
            this.correct_the_refusal_notice(cx);
            this.correct_the_site_notice(cx);
        })
        .detach();
        cx.observe(&update, |_, _, cx| cx.notify()).detach();
        let this = cx.weak_entity();
        self.settings = Some(SettingsAccess {
            store,
            passwords,
            update,
            grid: self.grid.clone(),
            connect_to: Some(Rc::new(move |site, window, cx| {
                let _ = this.update(cx, |this, cx| this.connect_to(&site, window, cx));
            })),
            reopen: None,
        });
        self.look_for_the_password(cx);
    }

    pub fn reopen_through(&mut self, ask: impl Fn() + 'static, cx: &mut Context<Self>) {
        self.ask_to_reopen = Some(Box::new(ask));
        let this = cx.weak_entity();
        if let Some(settings) = &mut self.settings {
            settings.reopen = Some(Rc::new(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.may_reopen(window, cx));
            }));
        }
        cx.notify();
    }

    pub fn log_in_once(&mut self, cx: &mut Context<Self>) {
        self.login = AutomaticLogin::WaitingForTheConnection {
            password_name: self.session.read(cx).site().password_name(),
        };
        self.follow_the_login(cx);
    }

    pub fn grid(&self) -> &Entity<GridView> {
        &self.grid
    }

    pub fn comments_in_live_mode<'a>(&self, cx: &'a App) -> Option<&'a Entity<CommentListView>> {
        self.live_mode.as_ref().map(|live| live.read(cx).comments())
    }

    pub fn live_mode(&self) -> Option<&Entity<LiveMode>> {
        self.live_mode.as_ref()
    }

    fn receiver_of_keys(&self, cx: &App) -> FocusHandle {
        match &self.live_mode {
            Some(live) => live.focus_handle(cx),
            None => self.grid.focus_handle(cx),
        }
    }

    fn can_enter_live_mode(&self, cx: &App) -> bool {
        self.can_send(cx)
            && !self.session.read(cx).is_pasting()
            && self.grid.read(cx).can_go_to_the_end()
    }

    fn toggle_live_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(live) = &self.live_mode {
            live.update(cx, |live, cx| live.leave_once_the_comment_is_sent(cx));
        } else if self.can_enter_live_mode(cx) {
            self.grid.update(cx, |grid, cx| {
                grid.listen_to_typing(cx);
                grid.go_to_the_end(cx);
            });
            let left_over = std::mem::take(&mut self.left_over);
            let settings = self.settings.clone();
            let live = cx.new(|cx| {
                LiveMode::new(
                    self.session.clone(),
                    self.grid.clone(),
                    left_over,
                    settings,
                    window,
                    cx,
                )
            });
            cx.subscribe_in(&live, window, |this, _, why: &Stopped, window, cx| {
                this.end_live_mode(*why, window, cx);
            })
            .detach();
            cx.subscribe_in(&live, window, |this, _, _: &ReadyToLeave, window, cx| {
                this.leave_live_mode(window, cx);
            })
            .detach();
            cx.observe_in(&live, window, |this, _, window, cx| {
                this.sync_title(window, cx);
            })
            .detach();
            window.focus(&live.focus_handle(cx), cx);
            live.update(cx, |live, cx| live.take_over_at_the_last_page(cx));
            self.live_mode = Some(live);
            self.live_mode_ended = None;
            self.float(window, cx);
            self.sync_title(window, cx);
            cx.notify();
        }
    }

    fn leave_live_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(live) = self.live_mode.take() else {
            return;
        };
        self.left_over = live.update(cx, |live, cx| live.take_what_is_left_over(cx));
        if let Some(question) = live.update(cx, |live, _| live.take_the_question()) {
            window.close_dialog_by_id(question, cx);
        }
        let is_connected = self.session.read(cx).status() == ConnectionStatus::Connected;
        let unanswered_key = live
            .update(cx, |live, cx| live.end(cx))
            .filter(|_| is_connected);
        let was_composing = live.read(cx).comment_box().read(cx).is_composing(cx);
        self.grid.update(cx, |grid, cx| {
            if was_composing {
                grid.reset_the_input_method(window, cx);
            }
            grid.stay_unless_the_key_to_the_end_was_sent();
            grid.take_the_site_back(unanswered_key, cx);
        });
        self.sink(window, cx);
        if !window.has_active_dialog(cx) {
            window.focus(&self.grid.focus_handle(cx), cx);
        }
        cx.notify();
    }

    fn float(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.settings.as_ref().map(|settings| &settings.store);
        let remembered = store.and_then(|store| store.read(cx).settings().live.window);
        self.floating = Some(FloatingWindow::float(remembered, window, cx));
    }

    fn sink(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_the_place(window, cx);
        if let Some(floating) = self.floating.take() {
            floating.sink(window, cx);
        }
        self.sync_title(window, cx);
    }

    fn sync_title(&self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.live_mode {
            Some(live) => {
                let title = self
                    .grid
                    .read(cx)
                    .article_title()
                    .unwrap_or(TITLE)
                    .to_owned();
                let badge = live.read(cx).title_badge(cx);
                titled_window::show_title_with_badge(&title, badge, window, cx);
            }
            None => {
                let title = match self.grid.read(cx).article_title() {
                    Some(title) => format!("{TITLE} — {title}"),
                    None => TITLE.to_owned(),
                };
                titled_window::show_title(&title, window, cx);
            }
        }
    }

    fn save_the_place(&self, window: &Window, cx: &mut Context<Self>) {
        if let Some(settings) = &self.settings
            && let Some(floating) = &self.floating
            && let Some(place) = floating.place(window)
        {
            settings.store.update(cx, |store, cx| {
                store.change(|settings| settings.live.window = Some(place), cx);
            });
        }
    }

    fn end_live_mode(&mut self, why: Stopped, window: &mut Window, cx: &mut Context<Self>) {
        if self.live_mode.is_some() {
            self.leave_live_mode(window, cx);
            self.grid.update(cx, |grid, cx| grid.ignore_typing(cx));
            self.live_mode_ended = Some(EndOfLiveMode {
                why,
                article_number: self.grid.read(cx).article_number(),
                keeps_unsent_text: self.left_over.keeps_text(),
                may_have_sent_the_comment: self.left_over.may_have_been_sent,
            });
        }
    }

    fn leave_live_mode_without_an_article(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.grid.read(cx).last_page(), LastPage::OutOfReach) {
            self.end_live_mode(Stopped::NoLastPage, window, cx);
        }
    }

    fn why_live_mode_ended(&self, cx: &App) -> Option<String> {
        let ended = self.live_mode_ended.as_ref()?;
        let grid = self.grid.read(cx);
        if !grid.ignores_typing() && ended.article_number != grid.article_number() {
            return None;
        }
        let why = match ended.why {
            Stopped::NoLastPage => "讀不到文章的最後一頁",
            Stopped::NoHeader => "讀不到文章的作者和標題，沒辦法自動更新",
            Stopped::UnknownPage => "PTT 換到認不出的頁面",
            Stopped::AnotherArticle => "列表的游標不在這篇文章上",
            Stopped::AnotherComment => "PTT 收到的推文跟打的不一樣",
        };
        let and_the_comment = if ended.may_have_sent_the_comment {
            "，推文可能已經送出"
        } else {
            ""
        };
        let and_the_text = if ended.keeps_unsent_text {
            "，沒送出的字留到下次"
        } else {
            ""
        };
        Some(format!(
            "已離開實況模式：{why}{and_the_comment}{and_the_text}"
        ))
    }

    fn forget_a_comment_confirmed_by_hand(&mut self, cx: &App) {
        let Some(comment) = &self.left_over.not_confirmed else {
            return;
        };
        let prompt = CommentPrompt::on(self.session.read(cx).model().read(cx));
        if let Some(CommentPrompt::ToConfirm { content, says_yes }) = prompt {
            self.is_confirming_by_hand = says_yes && comment.starts_like(&content);
        } else if std::mem::take(&mut self.is_confirming_by_hand) {
            self.left_over.not_confirmed = None;
        }
    }

    pub fn connect_to(&mut self, site: &Site, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(SettingsAccess { store, .. }) = &self.settings {
            let (before, problem) = store.update(cx, |store, cx| {
                let before = store.settings().site();
                store.change(|settings| settings.connect_first_to(site), cx);
                (before, store.problem())
            });
            if problem == Some(Problem::NotSaved) {
                self.site_still_in_the_file.get_or_insert(before);
            } else {
                self.site_still_in_the_file = None;
            }
        }
        window.close_all_dialogs(cx);
        self.start_over(window, cx);
        if self.session.read(cx).site().password_name() == site.password_name() {
            self.left_over.most_columns = None;
        } else {
            self.left_over = LeftOver::default();
        }
        self.session
            .update(cx, |session, cx| session.connect_to(site, cx));
        window.focus(&self.grid.focus_handle(cx), cx);
    }

    fn start_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(live) = &self.live_mode {
            live.update(cx, |live, cx| live.end(cx));
        }
        self.leave_live_mode(window, cx);
        self.live_mode_ended = None;
        self.password_notice = None;
        self.refused_login = None;
        self.grid.update(cx, |grid, cx| grid.start_over(window, cx));
    }

    fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.session.read(cx).status().is_over() {
            return true;
        }
        if !window.is_window_active() {
            window.activate_window();
        }
        self.ask_before_closing(Question::to_close(), Self::save_the_place, window, cx);
        false
    }

    fn ask_before_closing(
        &mut self,
        question: Question,
        before_closing: fn(&Self, &Window, &mut Context<Self>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.close_prompt.is_some() {
            return;
        }
        let this = cx.weak_entity();
        let closing = this.clone();
        self.close_prompt = Some(ask_to_close(
            question,
            move |cx| {
                let _ = this.update(cx, |this, _| this.close_prompt = None);
            },
            move |window, cx| {
                let _ = closing.update(cx, |this, cx| before_closing(this, window, cx));
            },
            window,
            cx,
        ));
    }

    fn may_reopen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else {
            return;
        };
        let Some(version) = settings.update.read(cx).waiting() else {
            return;
        };
        if self.session.read(cx).status().is_over() {
            self.get_ready_to_reopen(window, cx);
            window.remove_window();
        } else {
            let question = Question::to_update_to(version);
            self.ask_before_closing(question, Self::get_ready_to_reopen, window, cx);
        }
    }

    fn get_ready_to_reopen(&self, window: &Window, cx: &mut Context<Self>) {
        self.save_the_place(window, cx);
        if let Some(ask) = &self.ask_to_reopen {
            ask();
        }
    }

    fn can_send(&self, cx: &App) -> bool {
        self.session.read(cx).status() == ConnectionStatus::Connected
            && self.live_mode.is_none()
            && !self.grid.read(cx).is_composing()
            && !self.grid.read(cx).is_zoomed()
            && !self.grid.read(cx).holds_keys()
    }

    fn follow_the_connection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_the_paste_prompt_without_a_connection(window, cx);
        let status = self.session.read(cx).status();
        if self.last_status != status {
            self.last_status = status;
            if status != ConnectionStatus::Connected {
                self.leave_live_mode(window, cx);
            }
            self.look_for_the_password(cx);
        }
        self.follow_the_login(cx);
        cx.notify();
    }

    fn follow_the_login(&mut self, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let is_connected = session.status() == ConnectionStatus::Connected;
        if let AutomaticLogin::WaitingForTheConnection { password_name } = &self.login {
            if *password_name != session.site().password_name() {
                self.login = AutomaticLogin::Over;
            } else if is_connected {
                self.login = match self.account_to_log_in_with(cx) {
                    Some(_) => AutomaticLogin::SendingTheAccount,
                    None => AutomaticLogin::Over,
                };
            } else {
                return;
            }
        }
        if !is_connected || session.person_has_sent() {
            self.login = AutomaticLogin::Over;
        }
        let page = session.model().read(cx);
        let is_composing = self.grid.read(cx).is_composing();
        match self.login {
            AutomaticLogin::SendingTheAccount | AutomaticLogin::SendingThePassword
                if is_composing =>
            {
                self.login = AutomaticLogin::Over;
            }
            AutomaticLogin::SendingTheAccount if asks_for_the_account(page) => {
                self.log_in_with_the_account(cx);
            }
            AutomaticLogin::SendingThePassword if asks_for_the_password(page) => {
                self.log_in_with_the_password(cx);
            }
            AutomaticLogin::WatchingForARefusal if says_the_password_is_wrong(page) => {
                self.turn_the_automatic_login_off(cx);
            }
            _ => {}
        }
    }

    fn account_to_log_in_with(&self, cx: &App) -> Option<String> {
        let settings = self.settings.as_ref()?;
        if self.saved_password != SavedPassword::Present {
            return None;
        }
        let name = self.session.read(cx).site().password_name();
        let site = settings.store.read(cx).settings().site_logging_in_at(&name);
        site.map(|site| site.account().to_owned())
    }

    fn log_in_with_the_account(&mut self, cx: &mut Context<Self>) {
        self.login = AutomaticLogin::Over;
        if let Some(account) = self.account_to_log_in_with(cx) {
            self.session
                .update(cx, |session, _| session.log_in_as(&account));
            self.login = AutomaticLogin::SendingThePassword;
        }
    }

    fn log_in_with_the_password(&mut self, cx: &mut Context<Self>) {
        self.login = AutomaticLogin::Over;
        if self.account_to_log_in_with(cx).is_some()
            && let Some(password) = self.read_the_password(cx)
        {
            self.session
                .update(cx, |session, cx| session.log_in_with(&password, cx));
            self.login = AutomaticLogin::WatchingForARefusal;
        }
        cx.notify();
    }

    fn turn_the_automatic_login_off(&mut self, cx: &mut Context<Self>) {
        self.login = AutomaticLogin::Over;
        let name = self.session.read(cx).site().password_name();
        if let Some(settings) = &self.settings {
            let problem = settings.store.update(cx, |store, cx| {
                store.change(|settings| settings.stop_logging_in_at(&name), cx);
                store.problem()
            });
            self.refused_login = Some(match problem {
                Some(Problem::NotSaved) => RefusedLogin::StillOnInTheFile,
                _ => RefusedLogin::TurnedOff,
            });
        }
        cx.notify();
    }

    fn correct_the_refusal_notice(&mut self, cx: &mut Context<Self>) {
        let (Some(settings), Some(RefusedLogin::StillOnInTheFile)) =
            (&self.settings, self.refused_login)
        else {
            return;
        };
        let store = settings.store.read(cx);
        let name = self.session.read(cx).site().password_name();
        if store.problem() != Some(Problem::NotSaved)
            && store.settings().site_logging_in_at(&name).is_none()
        {
            self.refused_login = Some(RefusedLogin::TurnedOff);
            cx.notify();
        }
    }

    fn correct_the_site_notice(&mut self, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else {
            return;
        };
        if self.site_still_in_the_file.is_some()
            && settings.store.read(cx).problem() != Some(Problem::NotSaved)
        {
            self.site_still_in_the_file = None;
            cx.notify();
        }
    }

    fn starts_at_another_site_next_time(&self, cx: &App) -> bool {
        match (&self.settings, &self.site_still_in_the_file) {
            (Some(settings), Some(in_the_file)) => {
                settings.store.read(cx).settings().site() != *in_the_file
            }
            _ => false,
        }
    }

    fn look_for_the_password(&mut self, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        self.saved_password = match &self.settings {
            Some(settings) if session.status() == ConnectionStatus::Connected => {
                settings.passwords.read(cx).look_for(session.site())
            }
            _ => SavedPassword::Missing,
        };
        self.password_notice =
            (self.saved_password == SavedPassword::Unreadable).then_some("讀不到存的密碼");
        cx.notify();
    }

    fn offers_the_password(&self, cx: &App) -> bool {
        self.saved_password != SavedPassword::Missing
            && self.live_mode.is_none()
            && !self.session.read(cx).password_was_sent()
    }

    fn send_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_send(cx) {
            return;
        }
        if let Some(password) = self.read_the_password(cx) {
            self.grid.update(cx, |grid, cx| grid.site_gets(&[], cx));
            self.session
                .update(cx, |session, cx| session.send_password(&password, cx));
        }
        window.focus(&self.grid.focus_handle(cx), cx);
        cx.notify();
    }

    fn read_the_password(&mut self, cx: &App) -> Option<Password> {
        let passwords = self.settings.as_ref()?.passwords.read(cx);
        let password = passwords.read(self.session.read(cx).site());
        self.password_notice = match password {
            Ok(Some(_)) => None,
            Ok(None) => {
                self.saved_password = SavedPassword::Missing;
                Some("認證管理員裡已經沒有這個站台的密碼")
            }
            Err(StoreFailed) => Some("讀不到存的密碼，沒有送出"),
        };
        password.ok().flatten()
    }

    pub fn reconnect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_over(window, cx);
        self.session.update(cx, |session, cx| session.reconnect(cx));
        window.focus(&self.grid.focus_handle(cx), cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_send(cx) || self.grid.read(cx).ignores_typing() {
            return;
        }
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        let TextToSend {
            bytes,
            without_code,
        } = text_to_paste(&text, self.session.read(cx).site().encoding());
        let session = self.session.clone();
        let grid = self.grid.clone();
        let paste = move |_: &mut Window, cx: &mut App| {
            grid.update(cx, |grid, cx| grid.site_gets(&bytes, cx));
            session.update(cx, |session, cx| session.paste(&bytes, cx));
        };
        if without_code.is_empty() {
            paste(window, cx);
        } else {
            if !matches!(self.login, AutomaticLogin::WatchingForARefusal) {
                self.login = AutomaticLogin::Over;
            }
            let grid = self.grid.focus_handle(cx);
            self.paste_prompt = Some(ask_to_leave_out(
                &without_code,
                &PASTING,
                grid,
                paste,
                window,
                cx,
            ));
        }
    }

    fn close_the_paste_prompt_without_a_connection(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.session.read(cx).status() != ConnectionStatus::Connected
            && let Some(prompt) = self.paste_prompt.take()
        {
            window.close_dialog_by_id(prompt, cx);
        }
    }

    fn status_tone(&self, cx: &App) -> StatusTone {
        let session = self.session.read(cx);
        let grid = self.grid.read(cx);
        let has_warning = grid.ignores_typing()
            || self.why_live_mode_ended(cx).is_some()
            || self.refused_login.is_some()
            || self.starts_at_another_site_next_time(cx)
            || self.password_notice.is_some()
            || grid.not_sent_notice().is_some();
        if session.status().is_over() {
            StatusTone::Danger
        } else if session.is_pasting() {
            StatusTone::Info
        } else if has_warning {
            StatusTone::Warning
        } else {
            StatusTone::Normal
        }
    }

    fn live_mode_tooltip(&self, cx: &App) -> &'static str {
        let session = self.session.read(cx);
        if self.can_enter_live_mode(cx) {
            "開啟實況模式 (Ctrl+Shift+L)"
        } else if session.status() != ConnectionStatus::Connected {
            "連線後才能開啟實況模式"
        } else if session.is_pasting() {
            "貼上完成後才能開啟實況模式"
        } else {
            "在文章頁面才能開啟實況模式"
        }
    }

    fn status_bar_with_what_fits(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tone = self.status_tone(cx);
        let offer = self
            .settings
            .as_ref()
            .filter(|_| self.live_mode.is_none())
            .and_then(|settings| settings.update_button(UPDATE_BUTTON, cx));
        let with_the_offer =
            offer.map(|offer| self.status_bar(tone, Some(offer), cx).into_any_element());
        let without_it = self.status_bar(tone, None, cx).into_any_element();
        div()
            .w_full()
            .border_t_1()
            .border_color(tone.border(cx))
            .child(first_that_fits(
                HEIGHT,
                with_the_offer.into_iter().chain([without_it]),
            ))
    }

    fn status_bar(
        &self,
        tone: StatusTone,
        offer: Option<Button>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let bar = self.status_bar_left(tone, cx);
        self.status_bar_right(bar, offer, cx)
    }

    fn status_bar_left(&self, tone: StatusTone, cx: &mut Context<Self>) -> StatusBar {
        let session = self.session.read(cx);
        let (status, is_pasting) = (session.status(), session.is_pasting());
        let grid = self.grid.read(cx);
        let (notice, is_composing, ignores_typing) = (
            grid.not_sent_notice(),
            grid.is_composing(),
            grid.ignores_typing(),
        );
        let hovered_link = grid.hovered_link().map(str::to_owned);
        let host = session.site().host().to_owned();
        let why_ended = self.why_live_mode_ended(cx);
        let dot_color = tone.dot_color(status == ConnectionStatus::Connected, cx);
        let mono = cx.theme().mono_font_family.clone();
        match hovered_link {
            Some(url) => {
                toned_status_bar(tone, named(url).font_family(mono).min_w_0().truncate(), cx)
            }
            None => toned_status_bar(tone, status_dot(dot_color, cx), cx)
                .left(named(status_text(status)).flex_shrink_0())
                .left(named(host).font_family(mono).max_w(LONGEST_HOST).truncate())
                .when(self.offers_the_password(cx), |bar| {
                    bar.left(
                        Button::new(SEND_PASSWORD_BUTTON)
                            .xsmall()
                            .label("送出密碼")
                            .disabled(is_pasting || is_composing)
                            .debug_selector(|| SEND_PASSWORD_BUTTON.to_owned())
                            .on_click(
                                cx.listener(|this, _, window, cx| this.send_password(window, cx)),
                            ),
                    )
                })
                .when_some(self.password_notice, |bar, notice| {
                    bar.left(
                        div()
                            .debug_selector(|| PASSWORD_NOTICE.to_owned())
                            .child(notice),
                    )
                })
                .when_some(self.refused_login, |bar, login| {
                    let (selector, notice) = match login {
                        RefusedLogin::TurnedOff => {
                            (LOGIN_NOTICE, "密碼不對，已關掉這個站台的自動登入")
                        }
                        RefusedLogin::StillOnInTheFile => (
                            LOGIN_STAYS_ON_NOTICE,
                            "密碼不對，但設定存不進檔案，下次開程式還會自動登入",
                        ),
                    };
                    bar.left(
                        div()
                            .debug_selector(move || selector.to_owned())
                            .child(notice),
                    )
                })
                .when(self.starts_at_another_site_next_time(cx), |bar| {
                    bar.left(
                        div()
                            .debug_selector(|| SITE_NOT_SAVED_NOTICE.to_owned())
                            .child("設定存不進檔案，下次開程式還是連原本的站台"),
                    )
                })
                .when_some(notice, |bar, notice| {
                    bar.left(
                        div()
                            .debug_selector(|| NOT_SENT_NOTICE.to_owned())
                            .child(notice),
                    )
                })
                .when(ignores_typing, |bar| {
                    bar.left(
                        div()
                            .debug_selector(|| TYPING_IS_IGNORED_NOTICE.to_owned())
                            .flex_shrink_0()
                            .child("現在打的字不會送出，按 Esc 或點畫面繼續。"),
                    )
                })
                .when_some(why_ended, |bar, notice| {
                    bar.left(
                        div()
                            .debug_selector(|| LIVE_MODE_ENDED_NOTICE.to_owned())
                            .min_w_0()
                            .truncate()
                            .child(notice),
                    )
                })
                .when(is_pasting, |bar| {
                    bar.left(
                        div()
                            .debug_selector(|| PASTE_NOTICE.to_owned())
                            .child("貼上中…現在打的字貼完才送"),
                    )
                }),
        }
    }

    fn status_bar_right(
        &self,
        bar: StatusBar,
        offer: Option<Button>,
        cx: &mut Context<Self>,
    ) -> StatusBar {
        let session = self.session.read(cx);
        let (status, is_pasting) = (session.status(), session.is_pasting());
        let ignores_typing = self.grid.read(cx).ignores_typing();
        let can_enter_live = self.can_enter_live_mode(cx);
        let live_tooltip = self.live_mode_tooltip(cx);
        bar.when(ignores_typing, |bar| {
            bar.right(
                Button::new(RESUME_TYPING_BUTTON)
                    .xsmall()
                    .warning()
                    .label("繼續輸入")
                    .debug_selector(|| RESUME_TYPING_BUTTON.to_owned())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.grid.update(cx, |grid, cx| grid.listen_to_typing(cx));
                        window.focus(&this.grid.focus_handle(cx), cx);
                    })),
            )
        })
        .when(is_pasting, |bar| {
            bar.right(
                Button::new(STOP_PASTING_BUTTON)
                    .xsmall()
                    .info()
                    .label("停止貼上")
                    .debug_selector(|| STOP_PASTING_BUTTON.to_owned())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.session
                            .update(cx, |session, cx| session.stop_pasting(cx));
                    })),
            )
        })
        .when(status.is_over(), |bar| {
            bar.right(
                Button::new(RECONNECT_BUTTON)
                    .xsmall()
                    .danger()
                    .label("重新連線")
                    .debug_selector(|| RECONNECT_BUTTON.to_owned())
                    .on_click(cx.listener(|this, _, window, cx| this.reconnect(window, cx))),
            )
        })
        .when_some(offer, |bar, offer| bar.right(offer))
        .right(
            Button::new(LIVE_MODE_BUTTON)
                .small()
                .ghost()
                .icon(Icon::new(AssetIconName::Radio))
                .accessibility_label("開啟實況模式")
                .tooltip(live_tooltip)
                .disabled(!can_enter_live)
                .debug_selector(|| LIVE_MODE_BUTTON.to_owned())
                .on_click(cx.listener(|this, _, window, cx| this.toggle_live_mode(window, cx))),
        )
        .when_some(self.settings.as_ref(), |bar, settings| {
            bar.right(settings.settings_button())
        })
    }
}

impl Render for LiveWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(|this, _: &ToggleLiveMode, window, cx| {
                this.toggle_live_mode(window, cx);
            }))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .map(|area| match &self.live_mode {
                        Some(live) => area.child(live.clone()),
                        None => area.child(self.grid.clone()),
                    }),
            )
            .when(self.live_mode.is_none(), |window| {
                window.child(self.status_bar_with_what_fits(cx))
            })
    }
}

fn named(text: impl Into<SharedString>) -> Div {
    let text = text.into();
    let name = text.clone();
    div().debug_selector(move || name.to_string()).child(text)
}

fn status_text(status: ConnectionStatus) -> &'static str {
    match status {
        ConnectionStatus::Connecting => "連線中…",
        ConnectionStatus::Connected => "已連線",
        ConnectionStatus::Unreachable => "連不上站台",
        ConnectionStatus::Disconnected => "已斷線",
    }
}
