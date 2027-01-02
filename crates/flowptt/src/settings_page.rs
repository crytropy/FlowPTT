use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Pixels, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Window, div, prelude::FluentBuilder, px,
};
use gpui_kit::assets::IconName as AssetIconName;
use gpui_kit::component::{
    ActiveTheme, Icon, Selectable, Sizable, WindowExt,
    alert::Alert,
    button::{Button, ButtonVariants},
    input::InputState,
    scroll::ScrollableElement,
};

use crate::{
    dialog_buttons::{KEY_CONTEXT, let_enter_press_the_focused_one},
    font_choices::InstalledFonts,
    grid_view::GridView,
    passwords::Passwords,
    program_update::ProgramUpdate,
    settings_store::{BROKEN_FILE, Problem, SettingsStore},
    site_list::{ConnectTo, SiteList, SiteTask},
};

mod appearance;
pub(crate) mod controls;
mod grid_preview;
mod live_mode;
mod pictures;
mod program_update;
mod shortcuts;

use grid_preview::GridPreview;

pub const SETTINGS_BUTTON: &str = "settings";
pub const CHECK_FOR_UPDATES_BUTTON: &str = "check-for-updates";
pub const RELEASES_LINK: &str = "releases";
pub const UPDATE_FROM_SETTINGS_BUTTON: &str = "update-and-reopen-from-settings";
pub const RELEASE_NOTES_LINK: &str = "release-notes";
pub const PROBLEM: &str = "settings-problem";
pub const PREVIEW: &str = "grid-preview";
pub const PREVIEW_CURSOR: &str = "grid-preview-cursor";

const WIDTH: f32 = 744.0;
const TALLEST: f32 = 528.0;
const SPACE_ABOVE_AND_BELOW: f32 = 40.0;
const TITLE_AND_PADDING: f32 = 64.0;
const ROOM_FOR_THE_SCROLLBAR: Pixels = px(12.0);
const NARROWEST_WITH_PAGE_NAMES: f32 = 560.0;
const FONT_SIZES: [u16; 12] = [12, 14, 16, 18, 20, 22, 24, 28, 32, 36, 40, 48];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstShown {
    Appearance,
    Sites,
    Pictures,
    LiveMode,
    ProgramUpdate,
    Shortcuts,
}

impl FirstShown {
    const ALL: [Self; 6] = [
        Self::Appearance,
        Self::Sites,
        Self::Pictures,
        Self::LiveMode,
        Self::ProgramUpdate,
        Self::Shortcuts,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Appearance => "外觀",
            Self::Sites => "連線",
            Self::Pictures => "圖片",
            Self::LiveMode => "實況模式",
            Self::ProgramUpdate => "程式更新",
            Self::Shortcuts => "快捷鍵",
        }
    }

    fn icon(self) -> AssetIconName {
        match self {
            Self::Appearance => AssetIconName::Palette,
            Self::Sites => AssetIconName::Globe,
            Self::Pictures => AssetIconName::Image,
            Self::LiveMode => AssetIconName::Radio,
            Self::ProgramUpdate => AssetIconName::RefreshCw,
            Self::Shortcuts => AssetIconName::Keyboard,
        }
    }
}

pub type Reopen = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone)]
pub struct SettingsAccess {
    pub store: Entity<SettingsStore>,
    pub passwords: Entity<Passwords>,
    pub update: Entity<ProgramUpdate>,
    pub grid: Entity<GridView>,
    pub connect_to: Option<ConnectTo>,
    pub reopen: Option<Reopen>,
}

impl SettingsAccess {
    pub(crate) fn settings_button(&self) -> Button {
        let access = self.clone();
        Button::new(SETTINGS_BUTTON)
            .small()
            .ghost()
            .icon(Icon::new(AssetIconName::Settings))
            .accessibility_label("設定")
            .tooltip("設定…")
            .debug_selector(|| SETTINGS_BUTTON.to_owned())
            .on_click(move |_, window, cx| access.open(FirstShown::Appearance, window, cx))
    }

    pub(crate) fn update_button(&self, id: &'static str, cx: &App) -> Option<Button> {
        let reopen = self.reopen.clone()?;
        let version = self.update.read(cx).waiting()?;
        Some(
            Button::new(id)
                .xsmall()
                .ghost()
                .label(format!("更新至 v{version}"))
                .debug_selector(|| id.to_owned())
                .on_click(move |_, window, cx| reopen(window, cx)),
        )
    }

    pub fn open(&self, first_shown: FirstShown, window: &mut Window, cx: &mut App) {
        self.open_page(first_shown, window, cx);
    }

    pub fn open_at_a_site(&self, task: SiteTask, window: &mut Window, cx: &mut App) {
        let sites = self
            .open_page(FirstShown::Sites, window, cx)
            .read(cx)
            .sites
            .clone();
        sites.update(cx, |sites, cx| sites.begin(task, window, cx));
    }

    fn open_page(
        &self,
        first_shown: FirstShown,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<SettingsPage> {
        let_enter_press_the_focused_one(cx);
        let page = cx.new(|cx| SettingsPage::new(self, first_shown, window, cx));
        let opened = page.clone();
        window.open_dialog(cx, move |dialog, window, _| {
            let editing = page.clone();
            let room = f32::from(window.viewport_size().height);
            let height = (room - 2.0 * SPACE_ABOVE_AND_BELOW).clamp(TITLE_AND_PADDING, TALLEST);
            dialog
                .title("設定")
                .w(px(WIDTH))
                .margin_top(px((room - height) / 2.0))
                .rounded(px(12.0))
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, window, cx| {
                    !editing.update(cx, |page, cx| {
                        window.last_input_was_keyboard()
                            && page.last_key_was_escape
                            && page.step_back(window, cx)
                    })
                })
                .child(div().h(px(height - TITLE_AND_PADDING)).child(page.clone()))
        });
        opened
    }
}

struct SettingsPage {
    store: Entity<SettingsStore>,
    installed_fonts: Option<InstalledFonts>,
    font_families: Vec<String>,
    preview: Entity<GridPreview>,
    seconds: Entity<InputState>,
    sites: Entity<SiteList>,
    update: Entity<ProgramUpdate>,
    access: SettingsAccess,
    shown: FirstShown,
    scrolled: ScrollHandle,
    last_key_was_escape: bool,
    _sees_every_key: Subscription,
    _follows_the_settings: Subscription,
    _follows_the_update: Subscription,
}

impl SettingsPage {
    fn new(
        access: &SettingsAccess,
        shown: FirstShown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let SettingsAccess {
            store,
            passwords,
            update,
            grid,
            connect_to,
            ..
        } = access.clone();
        let text_system = cx.text_system().clone();
        cx.spawn(async move |this, cx| {
            let (installed, aligned) = cx
                .background_spawn(async move {
                    let installed = InstalledFonts::listed_by(&text_system);
                    let aligned = installed.aligned_besides_the_bundled_one(&text_system);
                    (installed, aligned)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.font_families = aligned;
                this.installed_fonts = Some(installed);
                cx.notify();
            });
        })
        .detach();
        let this = cx.weak_entity();
        let seconds = store.read(cx).settings().live.seconds_between_updates;
        Self {
            _sees_every_key: cx.intercept_keystrokes(move |event, _, cx| {
                let is_escape = event.keystroke.key == "escape";
                let _ = this.update(cx, |page, _| page.last_key_was_escape = is_escape);
            }),
            last_key_was_escape: false,
            preview: cx.new(|cx| GridPreview::of(grid, cx)),
            seconds: live_mode::seconds_input(seconds, window, cx),
            sites: cx.new(|cx| SiteList::new(store.clone(), passwords, connect_to, cx)),
            _follows_the_settings: cx.observe_in(&store, window, |page, _, window, cx| {
                page.show_the_saved_seconds(window, cx);
                cx.notify();
            }),
            _follows_the_update: cx.observe(&update, |_, _, cx| cx.notify()),
            update,
            access: access.clone(),
            store,
            installed_fonts: None,
            font_families: Vec::new(),
            shown,
            scrolled: ScrollHandle::new(),
        }
    }

    fn show(&mut self, page: FirstShown, cx: &mut Context<Self>) {
        self.shown = page;
        self.scrolled = ScrollHandle::new();
        self.sites.update(cx, |sites, cx| sites.show_the_list(cx));
        cx.notify();
    }

    fn step_back(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.sites
            .update(cx, |sites, cx| sites.step_back(window, cx))
    }

    fn sidebar(&self, has_room_for_names: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let buttons = FirstShown::ALL.map(|page| {
            let is_shown = page == self.shown;
            let button = Button::new(page.name())
                .ghost()
                .selected(is_shown)
                .icon(Icon::new(page.icon()).size_4())
                .accessibility_label(page.name())
                .aria_selected(is_shown)
                .on_click(cx.listener(move |this, _, _, cx| this.show(page, cx)));
            let button = if has_room_for_names {
                button
                    .w_full()
                    .justify_start()
                    .child(div().flex_1().text_sm().child(page.name()))
            } else {
                button.tooltip(page.name())
            };
            div()
                .flex_shrink_0()
                .when(page == FirstShown::Shortcuts, |place| {
                    place
                        .mt_1()
                        .pt_2()
                        .border_t_1()
                        .border_color(cx.theme().border)
                })
                .child(button)
        });
        div()
            .id("pages")
            .key_context(KEY_CONTEXT)
            .h_full()
            .overflow_y_scroll()
            .flex_shrink_0()
            .when(has_room_for_names, |sidebar| sidebar.w(px(160.0)))
            .pr_3()
            .border_r_1()
            .border_color(cx.theme().border)
            .flex()
            .flex_col()
            .gap_1()
            .children(buttons)
    }

    fn page(&self, cx: &App) -> AnyElement {
        let page = match self.shown {
            FirstShown::Appearance => self.appearance(cx),
            FirstShown::Sites => return self.sites.clone().into_any_element(),
            FirstShown::Pictures => self.pictures(cx),
            FirstShown::LiveMode => self.live_mode(cx),
            FirstShown::ProgramUpdate => self.program_update(cx),
            FirstShown::Shortcuts => self.shortcuts(cx),
        };
        div()
            .relative()
            .h_full()
            .mr(-ROOM_FOR_THE_SCROLLBAR)
            .child(
                div()
                    .id(self.shown.name())
                    .when(self.shown != FirstShown::LiveMode, |page| {
                        page.key_context(KEY_CONTEXT)
                    })
                    .size_full()
                    .track_scroll(&self.scrolled)
                    .overflow_y_scroll()
                    .pr(ROOM_FOR_THE_SCROLLBAR)
                    .child(page),
            )
            .vertical_scrollbar(&self.scrolled)
            .into_any_element()
    }
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let problem = self.store.read(cx).problem();
        let has_room_for_names = window.viewport_size().width >= px(NARROWEST_WITH_PAGE_NAMES);
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_3()
            .when_some(problem, |page, problem| {
                page.child(
                    div()
                        .debug_selector(|| PROBLEM.to_owned())
                        .child(Alert::warning("problem-alert", problem_text(problem)).small()),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.sidebar(has_room_for_names, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .pl_4()
                            .child(self.page(cx)),
                    ),
            )
    }
}

fn problem_text(problem: Problem) -> String {
    match problem {
        Problem::Unreadable { line } => {
            let place = line.map_or(String::new(), |line| format!("（第 {line} 行）"));
            format!(
                "設定檔讀不懂{place}，現在用的是預設值。下次改設定時，原本的檔案會改名成 {BROKEN_FILE}"
            )
        }
        Problem::UnusableSites { first_line, count } => format!(
            "設定檔裡有 {count} 筆站台不能用（第一筆在第 {first_line} 行），所以沒有列在清單裡。它們會照原樣留在設定檔，要改就自己改檔案"
        ),
        Problem::NotSaved => "設定存不進檔案，關掉程式就會不見".to_owned(),
        Problem::NowhereToSave => "找不到 %APPDATA%，設定只在這次有效".to_owned(),
    }
}

fn fixed_sizes(chosen: Option<u16>) -> Vec<(SharedString, SharedString)> {
    let mut sizes = FONT_SIZES.to_vec();
    sizes.extend(chosen);
    sizes.sort_unstable();
    sizes.dedup();
    sizes
        .into_iter()
        .map(|size| (size.to_string().into(), size.to_string().into()))
        .collect()
}
