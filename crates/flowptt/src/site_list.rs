use std::rc::Rc;

use gpui::{
    App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use gpui_kit::assets::IconName as AssetIconName;
use gpui_kit::component::{
    ActiveTheme, Icon, Sizable,
    alert::Alert,
    button::{Button, ButtonCustomVariant, ButtonVariants},
};

use crate::{
    dialog_buttons::KEY_CONTEXT,
    passwords::{Passwords, SavedPassword},
    settings_page::controls::group_title,
    settings_store::SettingsStore,
    site::Site,
    site_changes::remove_site,
    site_form::{FormClosed, SiteForm},
    status_bar::{status_dot, tinted_surface},
};

pub const ADD_BUTTON: &str = "add-site";
pub const UNREADABLE_PASSWORD: &str = "unreadable-password";
pub const REMOVE_BUTTON: &str = "remove-site";
pub const KEEP_BUTTON: &str = "keep-site";
pub const PASSWORD_STAYS: &str = "password-stays";
pub const LAST_SITE: &str = "last-site";
pub const REMOVAL_ERROR: &str = "site-removal-error";

pub type ConnectTo = Rc<dyn Fn(Site, &mut Window, &mut App)>;

pub enum SiteTask {
    Add,
    Edit(Site),
    Remove(Site),
}

enum ConnectionView {
    List {
        removing: Option<Removal>,
    },
    Editing {
        form: Entity<SiteForm>,
        _closing: Subscription,
    },
}

struct Removal {
    site: Site,
    has_failed: bool,
}

impl ConnectionView {
    const LIST: Self = Self::List { removing: None };
}

pub struct SiteList {
    store: Entity<SettingsStore>,
    passwords: Entity<Passwords>,
    connect_to: Option<ConnectTo>,
    rows: Vec<(Site, SavedPassword)>,
    view: ConnectionView,
    focus: FocusHandle,
    keep_focus: FocusHandle,
    _subscriptions: [Subscription; 2],
}

impl SiteList {
    pub fn new(
        store: Entity<SettingsStore>,
        passwords: Entity<Passwords>,
        connect_to: Option<ConnectTo>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut list = Self {
            _subscriptions: [
                cx.observe(&store, |this, _, cx| this.look_again(cx)),
                cx.observe(&passwords, |this, _, cx| this.look_again(cx)),
            ],
            store,
            passwords,
            connect_to,
            rows: Vec::new(),
            view: ConnectionView::LIST,
            focus: cx.focus_handle(),
            keep_focus: cx.focus_handle(),
        };
        list.look_again(cx);
        list
    }

    pub fn begin(&mut self, task: SiteTask, window: &mut Window, cx: &mut Context<Self>) {
        self.view = match task {
            SiteTask::Add => self.editing(None, window, cx),
            SiteTask::Edit(site) => self.editing(Some(site), window, cx),
            SiteTask::Remove(site) => {
                window.focus(&self.keep_focus, cx);
                ConnectionView::List {
                    removing: Some(Removal {
                        site,
                        has_failed: false,
                    }),
                }
            }
        };
        cx.notify();
    }

    pub fn show_the_list(&mut self, cx: &mut Context<Self>) {
        self.view = ConnectionView::LIST;
        cx.notify();
    }

    pub fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if matches!(self.view, ConnectionView::List { removing: None }) {
            return false;
        }
        window.focus(&self.focus, cx);
        self.show_the_list(cx);
        true
    }

    fn editing(
        &self,
        replacing: Option<Site>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ConnectionView {
        let (store, passwords) = (self.store.clone(), self.passwords.clone());
        let form = cx.new(|cx| SiteForm::new(replacing, store, passwords, window, cx));
        let closing = cx.subscribe_in(&form, window, |this, _, _: &FormClosed, window, cx| {
            this.step_back(window, cx);
        });
        ConnectionView::Editing {
            form,
            _closing: closing,
        }
    }

    fn look_again(&mut self, cx: &mut Context<Self>) {
        let passwords = self.passwords.read(cx);
        let settings = self.store.read(cx).settings();
        self.rows = settings
            .listed_sites()
            .into_iter()
            .map(|site| {
                let password = passwords.look_for(&site);
                (site, password)
            })
            .collect();
        if let ConnectionView::List { removing } = &mut self.view {
            removing.take_if(|removal| settings.listed_as(&removal.site).is_none());
        }
        cx.notify();
    }

    fn remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ConnectionView::List {
            removing: Some(removal),
        } = &mut self.view
        else {
            return;
        };
        removal.has_failed = remove_site(&removal.site, &self.store, &self.passwords, cx).is_err();
        if !removal.has_failed {
            self.step_back(window, cx);
        }
        cx.notify();
    }

    fn row(
        &self,
        index: usize,
        site: &Site,
        password: SavedPassword,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let is_default = index == 0;
        let named = |what: &str| SharedString::from(format!("{what} {}", site.address()));
        let dot = if is_default { theme.blue } else { theme.border };
        let connect = self.connect_to.clone().map(|connect_to| {
            let chosen = site.clone();
            Button::new(("連線", index))
                .small()
                .label("連線")
                .accessibility_label(named("連線"))
                .map(|button| match is_default {
                    true => button.primary(),
                    false => button.secondary(),
                })
                .on_click(move |_, window, cx| connect_to(chosen.clone(), window, cx))
        });
        let red = tinted_surface(theme.danger, cx);
        let red_when_hovered = ButtonCustomVariant::new(cx)
            .color(theme.transparent)
            .foreground(theme.muted_foreground)
            .hover(red)
            .active(red)
            .hover_foreground(theme.danger);
        let (edited, removed) = (site.clone(), site.clone());
        let edit = Button::new(("編輯", index))
            .small()
            .ghost()
            .icon(Icon::new(AssetIconName::Pencil))
            .accessibility_label(named("編輯"))
            .tooltip("編輯")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.begin(SiteTask::Edit(edited.clone()), window, cx);
            }));
        let remove = Button::new(("刪除", index))
            .small()
            .custom(red_when_hovered)
            .icon(Icon::new(AssetIconName::Trash))
            .accessibility_label(named("刪除"))
            .tooltip("刪除")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.begin(SiteTask::Remove(removed.clone()), window, cx);
            }));
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_x_3()
            .gap_y_1()
            .px_3()
            .py_2()
            .when(!is_default, |row| {
                row.border_t_1().border_color(theme.border)
            })
            .child(
                div()
                    .size_4()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .rounded(theme.radius_full())
                    .when(is_default, |halo| halo.bg(tinted_surface(theme.blue, cx)))
                    .child(status_dot(dot, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_32()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .font_family(theme.mono_font_family.clone())
                            .child(site.address().to_owned()),
                    )
                    .child(facts(is_default, site, password, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_1()
                    .children(connect)
                    .child(edit)
                    .child(remove),
            )
    }

    fn list(&self, removing: Option<&Removal>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .map(|(index, (site, password))| self.row(index, site, *password, cx))
            .collect();
        let question = removing.map(|removal| self.question(removal, cx));
        let add = Button::new(ADD_BUTTON)
            .small()
            .icon(Icon::new(AssetIconName::Plus))
            .label("新增站台")
            .on_click(cx.listener(|this, _, window, cx| {
                this.begin(SiteTask::Add, window, cx);
            }));
        div()
            .id("site-list")
            .key_context(KEY_CONTEXT)
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .child(group_title("站台"))
                    .child(add),
            )
            .child(
                div()
                    .id("sites")
                    .min_h_16()
                    .overflow_y_scroll()
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded(cx.theme().radius_lg)
                    .children(rows),
            )
            .children(question)
    }

    fn question(&self, removal: &Removal, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let settings = self.store.read(cx).settings();
        let password_stays = settings.has_another_site_at_the_address_of(&removal.site);
        let is_the_last_one = settings.listed_sites().len() == 1;
        let theme = cx.theme();
        let danger = theme.danger;
        let address = removal.site.address().to_owned();
        let asked = format!("確定刪除 {address}？");
        let note = |id: &'static str, text: &'static str| {
            div()
                .debug_selector(move || id.to_owned())
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap_2()
            .px_3()
            .py_2()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(danger.opacity(0.4))
            .bg(tinted_surface(danger, cx))
            .child(
                div()
                    .debug_selector(move || asked)
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .text_sm()
                    .child(
                        div()
                            .flex_1()
                            .min_w_32()
                            .flex()
                            .child(div().flex_shrink_0().child("確定刪除\u{a0}"))
                            .child(
                                div()
                                    .truncate()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_color(danger)
                                    .child(address),
                            )
                            .child("？"),
                    )
                    .child(div().flex().flex_shrink_0().gap_2()
                    .child(
                        Button::new(KEEP_BUTTON)
                            .small()
                            .ghost()
                            .label("取消")
                            .track_focus(&self.keep_focus)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.step_back(window, cx);
                            })),
                    )
                    .child(
                        Button::new(REMOVE_BUTTON)
                            .small()
                            .danger()
                            .bg(danger)
                            .text_color(theme.background)
                            .label("刪除")
                            .on_click(cx.listener(|this, _, window, cx| this.remove(window, cx))),
                    )
),
            )
            .when(password_stays, |bar| {
                bar.child(note(
                    PASSWORD_STAYS,
                    "清單裡還有同一個位址的站台，所以存起來的密碼會留著",
                ))
            })
            .when(is_the_last_one, |bar| {
                bar.child(note(
                    LAST_SITE,
                    "這是最後一個站台，刪掉後清單會放回預設的 PTT",
                ))
            })
            .when(removal.has_failed, |bar| {
                bar.child(
                    div().debug_selector(|| REMOVAL_ERROR.to_owned()).child(
                        Alert::error(
                            "site-removal-alert",
                            "Windows 認證管理員刪不掉存的密碼，所以站台也沒有刪。再按一次刪除，或先到 Windows 的「認證管理員」→「Windows 認證」刪掉結尾是 .ptt-gpui 的那一筆",
                        )
                        .small(),
                    ),
                )
            })
    }
}

fn facts(
    is_default: bool,
    site: &Site,
    password: SavedPassword,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let (told, color) = match password {
        SavedPassword::Present => ("已存密碼", theme.muted_foreground),
        SavedPassword::Missing => ("無密碼", theme.muted_foreground),
        SavedPassword::Unreadable => ("讀不到存的密碼", theme.danger),
    };
    let facts: Vec<_> = is_default
        .then_some(("預設", theme.blue))
        .into_iter()
        .chain([
            (site.connection().name(), theme.muted_foreground),
            (site.encoding().name(), theme.muted_foreground),
            (told, color),
        ])
        .collect();
    let selector = facts
        .iter()
        .map(|(fact, _)| *fact)
        .collect::<Vec<_>>()
        .join(" · ");
    let last = facts.len() - 1;
    let is_unreadable = password == SavedPassword::Unreadable;
    div()
        .debug_selector(move || selector)
        .flex()
        .flex_wrap()
        .gap_x_1()
        .text_xs()
        .text_color(theme.muted_foreground)
        .children(facts.into_iter().enumerate().map(|(index, (fact, color))| {
            div()
                .flex()
                .gap_1()
                .child(
                    div()
                        .when(is_unreadable && index == last, |fact| {
                            fact.debug_selector(|| UNREADABLE_PASSWORD.to_owned())
                        })
                        .text_color(color)
                        .child(fact),
                )
                .when(index < last, |fact| fact.child("·"))
        }))
}

impl Render for SiteList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = match &self.view {
            ConnectionView::Editing { form, .. } => form.clone().into_any_element(),
            ConnectionView::List { removing } => {
                self.list(removing.as_ref(), cx).into_any_element()
            }
        };
        div().size_full().track_focus(&self.focus).child(shown)
    }
}
