use gpui::{
    App, AppContext, Context, Div, Entity, EventEmitter, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder, px,
};
use gpui_kit::assets::IconName as AssetIconName;
use gpui_kit::base::actions::Confirm;
use gpui_kit::component::{
    ActiveTheme, Disableable, Icon, Sizable,
    alert::Alert,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    label::Label,
    switch::Switch,
};

use crate::{
    dialog_buttons::KEY_CONTEXT,
    passwords::{Password, PasswordError, Passwords, SavedPassword},
    segments::{Choice, segments},
    settings_store::SettingsStore,
    site::{ConnectionKind, Encoding, LoginError, SCHEME, Site, without_a_scheme_before_another},
    site_changes::{PasswordChoice, SiteChangeError, put_site},
};

pub const ADDRESS_FIELD: &str = "site-address";
pub const PASSWORD_FIELD: &str = "site-password";
pub const SAVE_PASSWORD_BOX: &str = "save-password";
pub const ACCOUNT_FIELD: &str = "bbs-account";
pub const AUTO_LOGIN_BOX: &str = "auto-login";
pub const FORM_ERROR: &str = "site-form-error";
pub const SAVE_BUTTON: &str = "save-site";
pub const CANCEL_BUTTON: &str = "cancel-site";
pub const BACK_BUTTON: &str = "back-to-sites";

const UNREADABLE_PASSWORD: &str =
    "讀不到存的密碼。要換就重新輸入；要刪掉就關掉「自動儲存密碼」，再按「儲存」";

const ROOM_FOR_THE_FOCUS_RING: Pixels = px(4.0);

pub(crate) struct FormClosed;

impl EventEmitter<FormClosed> for SiteForm {}

pub struct SiteForm {
    store: Entity<SettingsStore>,
    passwords: Entity<Passwords>,
    replacing: Option<Site>,
    connection: ConnectionKind,
    encoding: Encoding,
    address: Entity<InputState>,
    saves_password: bool,
    password: Entity<InputState>,
    account: Entity<InputState>,
    logs_in: bool,
    error: Option<&'static str>,
    _subscriptions: [Subscription; 3],
}

fn filled_in_with(text: &str, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    cx.new(|cx| {
        let mut input = InputState::new(window, cx);
        input.set_value(text.to_owned(), window, cx);
        input
    })
}

impl SiteForm {
    pub(crate) fn new(
        replacing: Option<Site>,
        store: Entity<SettingsStore>,
        passwords: Entity<Passwords>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let shown = replacing.as_ref().map_or(SCHEME, Site::address);
        let address = filled_in_with(shown, window, cx);
        let saved = replacing.as_ref().map_or(SavedPassword::Missing, |site| {
            passwords.read(cx).look_for(site)
        });
        let (hint, error) = match saved {
            SavedPassword::Missing => ("密碼", None),
            SavedPassword::Present => ("已經存了，要換才填", None),
            SavedPassword::Unreadable => ("密碼", Some(UNREADABLE_PASSWORD)),
        };
        let password = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder(hint));
        let typed_account = replacing.as_ref().map_or("", Site::account);
        let account = filled_in_with(typed_account, window, cx);
        let subscriptions = [&address, &password, &account].map(|input| {
            cx.subscribe_in(input, window, |this, _, event, _, cx| match event {
                InputEvent::Change => this.show_error(None, cx),
                InputEvent::PressEnter { .. } | InputEvent::Blur | InputEvent::Focus => {}
            })
        });
        address.update(cx, |address, cx| address.focus(window, cx));
        Self {
            store,
            passwords,
            connection: replacing.as_ref().map(Site::connection).unwrap_or_default(),
            encoding: replacing.as_ref().map(Site::encoding).unwrap_or_default(),
            logs_in: replacing.as_ref().is_some_and(Site::logs_in),
            replacing,
            address,
            account,
            saves_password: saved != SavedPassword::Missing,
            password,
            error,
            _subscriptions: subscriptions,
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        match self.try_to_save(cx) {
            Ok(()) => cx.emit(FormClosed),
            Err(error) => self.show_error(Some(error), cx),
        }
    }

    fn try_to_save(&self, cx: &mut App) -> Result<(), &'static str> {
        let address = self.address.read(cx).value();
        let address = without_a_scheme_before_another(&address);
        let site =
            Site::new(self.connection, self.encoding, address).map_err(|error| error.message())?;
        let site = site
            .with_login(&self.account.read(cx).value(), self.logs_in)
            .map_err(LoginError::message)?;
        let settings = self.store.read(cx).settings();
        let old = self
            .replacing
            .as_ref()
            .and_then(|old| settings.listed_as(old));
        let is_listed = settings
            .listed_sites()
            .iter()
            .filter(|listed| {
                !old.as_ref()
                    .is_some_and(|old| listed.is_the_same_connection_as(old))
            })
            .any(|listed| listed.password_name() == site.password_name());
        if is_listed {
            return Err("清單裡已經有這個位址的站台");
        }
        if self.logs_in && !self.saves_password {
            return Err("要自動登入就要開啟「自動儲存密碼」");
        }
        let choice = self.password_choice(&site, cx)?;
        put_site(
            self.replacing.as_ref(),
            site,
            choice,
            &self.store,
            &self.passwords,
            cx,
        )
        .map_err(|error| match error {
            SiteChangeError::PasswordNotSaved => {
                "Windows 認證管理員存不進這個密碼，站台沒有改。可以不存密碼再試一次"
            }
            SiteChangeError::PasswordNotDeleted => "Windows 認證管理員刪不掉原本的密碼，站台沒有改",
        })
    }

    fn password_choice(&self, site: &Site, cx: &App) -> Result<PasswordChoice, &'static str> {
        if !self.saves_password {
            return Ok(PasswordChoice::DoNotSave);
        }
        let saved_for = self
            .replacing
            .as_ref()
            .filter(|site| self.passwords.read(cx).look_for(site) != SavedPassword::Missing);
        match Password::new(&self.password.read(cx).value()) {
            Ok(password) => Ok(PasswordChoice::Save(password)),
            Err(PasswordError::NotTypeable) => Err("密碼只能用半形的英文字母、數字和符號"),
            Err(PasswordError::Empty) => match saved_for {
                Some(old) if old.password_name() == site.password_name() => {
                    Ok(PasswordChoice::LeaveAsItIs)
                }
                Some(_) => Err("位址改了，原本存的密碼不會送到新的位址。請重新輸入密碼，或不要存"),
                None => Err("請輸入要存的密碼，或不要存"),
            },
        }
    }

    fn show_error(&mut self, error: Option<&'static str>, cx: &mut Context<Self>) {
        self.error = error;
        cx.notify();
    }
}

fn labeled(name: &'static str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(Label::new(name).text_sm())
        .child(control)
}

fn switched(name: &'static str, switch: Switch) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(Label::new(name).text_sm())
        .child(switch.accessibility_label(name))
}

impl SiteForm {
    fn connection_and_encoding(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (kinds, encodings) = (cx.entity(), cx.entity());
        let connection = segments(
            "連線方式",
            ConnectionKind::ALL.map(|kind| Choice {
                value: kind,
                name: kind.name(),
                accessible_name: kind.name().into(),
                is_chosen: kind == self.connection,
            }),
            move |kind, cx| {
                kinds.update(cx, |form, cx| {
                    form.connection = kind;
                    form.show_error(None, cx);
                });
            },
            cx,
        );
        let encoding = segments(
            "編碼",
            Encoding::ALL.map(|encoding| Choice {
                value: encoding,
                name: encoding.name(),
                accessible_name: encoding.name().into(),
                is_chosen: encoding == self.encoding,
            }),
            move |encoding, cx| {
                encodings.update(cx, |form, cx| {
                    form.encoding = encoding;
                    form.show_error(None, cx);
                });
            },
            cx,
        );
        div()
            .flex()
            .flex_wrap()
            .gap_x_4()
            .gap_y_3()
            .child(labeled("連線方式", connection).flex_1().min_w_40())
            .child(labeled("編碼", encoding).flex_1().min_w_40())
    }

    fn password_and_login(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let can_save_passwords = self.passwords.read(cx).can_be_saved();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .pt_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(switched(
                "自動儲存密碼",
                Switch::new(SAVE_PASSWORD_BOX)
                    .checked(self.saves_password)
                    .disabled(!can_save_passwords)
                    .on_change(cx.listener(|this, saves: &bool, _, cx| {
                        this.saves_password = *saves;
                        this.show_error(None, cx);
                    })),
            ))
            .when(!can_save_passwords, |fields| {
                fields.child(
                    Label::new("這台電腦沒有 Windows 認證管理員，不能存密碼")
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                )
            })
            .when(self.saves_password, |fields| {
                fields.child(
                    Input::new(&self.password)
                        .id(PASSWORD_FIELD)
                        .aria_label("密碼"),
                )
            })
            .child(switched(
                "自動登入",
                Switch::new(AUTO_LOGIN_BOX)
                    .checked(self.logs_in)
                    .on_change(cx.listener(|this, logs_in: &bool, _, cx| {
                        this.logs_in = *logs_in;
                        this.show_error(None, cx);
                    })),
            ))
    }

    fn breadcrumb(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = if self.replacing.is_some() {
            "編輯站台"
        } else {
            "新增站台"
        };
        div()
            .key_context(KEY_CONTEXT)
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .text_sm()
            .child(
                Button::new(BACK_BUTTON)
                    .small()
                    .ghost()
                    .icon(Icon::new(AssetIconName::ArrowLeft))
                    .label("站台")
                    .accessibility_label("回到站台清單")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(FormClosed))),
            )
            .child(div().text_color(cx.theme().muted_foreground).child("/"))
            .child(
                div()
                    .debug_selector(|| title.to_owned())
                    .pl_1()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(title),
            )
    }

    fn buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context(KEY_CONTEXT)
            .flex()
            .flex_shrink_0()
            .justify_end()
            .gap_2()
            .pt_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                Button::new(CANCEL_BUTTON)
                    .label("取消")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(FormClosed))),
            )
            .child(
                Button::new(SAVE_BUTTON)
                    .primary()
                    .label("儲存")
                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
            )
    }
}

impl Render for SiteForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mono = cx.theme().mono_font_family.clone();
        let address = Input::new(&self.address)
            .id(ADDRESS_FIELD)
            .aria_label("位址")
            .font_family(mono.clone());
        let account = Input::new(&self.account)
            .id(ACCOUNT_FIELD)
            .aria_label("帳號")
            .font_family(mono);
        div()
            .id("site-page")
            .mx(-ROOM_FOR_THE_FOCUS_RING)
            .px(ROOM_FOR_THE_FOCUS_RING)
            .h_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .child(self.breadcrumb(cx))
            .child(
                div()
                    .id("site-form")
                    .mx(-ROOM_FOR_THE_FOCUS_RING)
                    .px(ROOM_FOR_THE_FOCUS_RING)
                    .flex_1()
                    .min_h_24()
                    .overflow_y_scroll()
                    .on_action(cx.listener(|this, _: &Confirm, _, cx| this.save(cx)))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(labeled("位址", address))
                    .child(self.connection_and_encoding(cx))
                    .child(labeled("帳號", account))
                    .child(self.password_and_login(cx)),
            )
            .when_some(self.error, |form, error| {
                form.child(
                    div()
                        .flex_shrink_0()
                        .debug_selector(|| FORM_ERROR.to_owned())
                        .child(Alert::error("site-form-alert", error).small()),
                )
            })
            .child(self.buttons(cx))
    }
}
