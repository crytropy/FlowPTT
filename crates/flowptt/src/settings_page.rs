use std::rc::Rc;

use gpui::{
    App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, TextSystem, Window, div, prelude::FluentBuilder, px,
};
use gpui_kit::assets::IconName as AssetIconName;
use gpui_kit::component::{
    Disableable, Icon, Sizable, WindowExt,
    alert::Alert,
    button::{Button, ButtonVariants},
    label::Label,
    setting::{
        NumberFieldOptions, SelectIndex, SettingField, SettingGroup, SettingItem, SettingPage,
        Settings as SettingsView,
    },
    status_bar::StatusBar,
};

use semver::Version;

use crate::{
    bundled_font,
    exe_swap::{NotSwapped, WhyNotSwapped},
    font_choices::InstalledFonts,
    long_page::Section,
    palette::Palette,
    passwords::Passwords,
    picture_size::PictureSize,
    program_update::{
        CheckFailed, DownloadFailed, NoAnswer, ProgramUpdate, Unsupported, UpdateStatus,
    },
    settings::{FontSettings, SECONDS_BETWEEN_UPDATES, Settings},
    settings_store::{BROKEN_FILE, Problem, SettingsStore},
    site_list::{ConnectTo, SiteList},
    this_build,
};

pub const SETTINGS_BUTTON: &str = "settings";
pub const CHECK_FOR_UPDATES_BUTTON: &str = "check-for-updates";
pub const RELEASES_LINK: &str = "releases";
pub const UPDATE_FROM_SETTINGS_BUTTON: &str = "update-and-reopen-from-settings";
pub const RELEASE_NOTES_LINK: &str = "release-notes";
pub const PROBLEM: &str = "settings-problem";

const RELEASES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");
const WHAT_GITHUB_SEES: &str = "開程式時和之後每 24 小時，向 GitHub Releases 檢查並下載新版，結束程式時換上。GitHub 看得到你的 IP 和檢查的時間。";
const WIDTH: f32 = 720.0;
const SHORTEST: f32 = 120.0;
const TALLEST: f32 = 460.0;
const SPACE_AROUND: f32 = 200.0;
const FOLLOWS_THE_WINDOW: &str = "window";
const FONT_SIZES: [u16; 12] = [12, 14, 16, 18, 20, 22, 24, 28, 32, 36, 40, 48];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstShown {
    Appearance,
    Sites,
    Pictures,
    LiveMode,
    ProgramUpdate,
}

pub type Reopen = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone)]
pub struct SettingsAccess {
    pub store: Entity<SettingsStore>,
    pub passwords: Entity<Passwords>,
    pub update: Entity<ProgramUpdate>,
    pub connect_to: Option<ConnectTo>,
    pub reopen: Option<Reopen>,
}

impl SettingsAccess {
    pub(crate) fn add_buttons_to(&self, bar: StatusBar) -> StatusBar {
        bar.right(self.settings_button())
    }

    pub(crate) fn settings_button(&self) -> Button {
        let access = self.clone();
        Button::new(SETTINGS_BUTTON)
            .small()
            .ghost()
            .w_6()
            .h_full()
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
        let page = cx.new(|cx| SettingsPage::new(self, first_shown, cx));
        window.open_dialog(cx, move |dialog, window, _| {
            let height =
                (f32::from(window.viewport_size().height) - SPACE_AROUND).clamp(SHORTEST, TALLEST);
            dialog
                .title("設定")
                .w(px(WIDTH))
                .on_ok(|_, _, _| false)
                .child(div().h(px(height)).child(page.clone()))
        });
    }
}

struct SettingsPage {
    store: Entity<SettingsStore>,
    installed_fonts: Option<InstalledFonts>,
    font_families: Vec<String>,
    sites: Entity<SiteList>,
    update: Entity<ProgramUpdate>,
    access: SettingsAccess,
    first_shown: FirstShown,
    _follows_the_settings: Subscription,
    _follows_the_update: Subscription,
}

impl SettingsPage {
    fn new(access: &SettingsAccess, first_shown: FirstShown, cx: &mut Context<Self>) -> Self {
        let SettingsAccess {
            store,
            passwords,
            update,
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
        Self {
            sites: cx.new(|cx| SiteList::new(store.clone(), passwords, connect_to, cx)),
            _follows_the_settings: cx.observe(&store, |_, _, cx| cx.notify()),
            _follows_the_update: cx.observe(&update, |_, _, cx| cx.notify()),
            update,
            access: access.clone(),
            store,
            installed_fonts: None,
            font_families: Vec::new(),
            first_shown,
        }
    }

    fn dropdown(
        &self,
        options: Vec<(SharedString, SharedString)>,
        value: fn(&Settings) -> SharedString,
        choose: fn(&mut Settings, &str),
    ) -> SettingField<SharedString> {
        let (shown, changed) = (self.store.clone(), self.store.clone());
        SettingField::scrollable_dropdown(
            options,
            move |cx| value(shown.read(cx).settings()),
            move |chosen, cx| {
                changed.update(cx, |store, cx| {
                    store.change(|settings| choose(settings, &chosen), cx);
                });
            },
        )
        .default_value(value(&Settings::default()))
    }

    fn appearance(&self, cx: &App) -> SettingPage {
        let font = self.store.read(cx).settings().font.clone();
        let blinking = self.switch(
            |settings| settings.cursor_blinks,
            |settings, blinks| settings.cursor_blinks = blinks,
        );
        SettingPage::new("外觀")
            .group(
                SettingGroup::new()
                    .title("字")
                    .item(
                        SettingItem::new(
                            "字型",
                            self.dropdown(
                                self.font_options(&font, cx.text_system()),
                                |settings| settings.font.family.clone().into(),
                                |settings, family| settings.font.family = family.to_owned(),
                            ),
                        )
                        .description("只列出全形剛好是半形兩倍寬的字型"),
                    )
                    .item(
                        SettingItem::new(
                            "字級",
                            self.dropdown(size_options(&font), shown_size, choose_size),
                        )
                        .description("固定字級在視窗放不下時會自動縮小"),
                    ),
            )
            .group(
                SettingGroup::new()
                    .title("顏色和游標")
                    .item(SettingItem::new(
                        "色盤",
                        self.dropdown(
                            Palette::ALL
                                .map(|palette| {
                                    (palette_name(palette).into(), palette_name(palette).into())
                                })
                                .to_vec(),
                            |settings| palette_name(settings.palette).into(),
                            |settings, name| {
                                let chosen = Palette::ALL
                                    .into_iter()
                                    .find(|palette| palette_name(*palette) == name);
                                settings.palette = chosen.unwrap_or_default();
                            },
                        ),
                    ))
                    .item(SettingItem::new("游標閃爍", blinking)),
            )
    }

    fn switch(
        &self,
        value: fn(&Settings) -> bool,
        choose: fn(&mut Settings, bool),
    ) -> SettingField<bool> {
        let (shown, changed) = (self.store.clone(), self.store.clone());
        SettingField::switch(
            move |cx| value(shown.read(cx).settings()),
            move |chosen, cx| {
                changed.update(cx, |store, cx| {
                    store.change(|settings| choose(settings, chosen), cx);
                });
            },
        )
        .default_value(value(&Settings::default()))
    }

    fn pictures(&self) -> SettingPage {
        let sizes = || {
            PictureSize::ALL
                .map(|size| {
                    (
                        picture_size_name(size).into(),
                        picture_size_name(size).into(),
                    )
                })
                .to_vec()
        };
        SettingPage::new("圖片")
            .group(
                SettingGroup::new()
                    .title("文章裡的圖")
                    .item(SettingItem::new(
                        "本文",
                        self.dropdown(
                            sizes(),
                            |settings| shown_picture_size(settings, Section::Body),
                            |settings, name| settings.pictures.body = picture_size_named(name),
                        ),
                    ))
                    .item(SettingItem::new(
                        "簽名檔",
                        self.dropdown(
                            sizes(),
                            |settings| shown_picture_size(settings, Section::Signature),
                            |settings, name| {
                                settings.pictures.signature = picture_size_named(name);
                            },
                        ),
                    ))
                    .item(SettingItem::new(
                        "推文",
                        self.dropdown(
                            sizes(),
                            |settings| shown_picture_size(settings, Section::Comments),
                            |settings, name| {
                                settings.pictures.comments = picture_size_named(name);
                            },
                        ),
                    )),
            )
            .group(
                SettingGroup::new().title("動畫").item(
                    SettingItem::new(
                        "GIF 自動播放",
                        self.switch(
                            |settings| settings.pictures.animate,
                            |settings, animate| settings.pictures.animate = animate,
                        ),
                    )
                    .description("關掉就只顯示第一格"),
                ),
            )
            .group(
                SettingGroup::new().title("X").item(
                    SettingItem::new(
                        "X 貼文預覽",
                        self.switch(
                            |settings| settings.pictures.posts_on_x,
                            |settings, shows| settings.pictures.posts_on_x = shows,
                        ),
                    )
                    .description("內容由 FxTwitter 提供，它會看到你的 IP 和開了哪則貼文"),
                ),
            )
    }

    fn live_mode(&self, cx: &App) -> SettingPage {
        let font_size = self.store.read(cx).settings().live.font_size;
        SettingPage::new("實況")
            .group(SettingGroup::new().title("更新").item(
                SettingItem::new("更新間隔", self.seconds_between_updates()).description(format!(
                    "幾秒讀一次，{} 到 {}。讀取太快可能會被站方限速",
                    SECONDS_BETWEEN_UPDATES.start(),
                    SECONDS_BETWEEN_UPDATES.end()
                )),
            ))
            .group(
                SettingGroup::new()
                    .title("推文清單")
                    .item(
                        SettingItem::new(
                            "字級",
                            self.dropdown(
                                fixed_sizes(Some(font_size)),
                                |settings| settings.live.font_size.to_string().into(),
                                |settings, size| {
                                    if let Ok(size) = size.parse() {
                                        settings.live.font_size = size;
                                    }
                                },
                            ),
                        )
                        .description("跟「外觀」的字級分開"),
                    )
                    .item(SettingItem::new(
                        "顯示時間",
                        self.switch(
                            |settings| settings.live.shows_times,
                            |settings, shows| settings.live.shows_times = shows,
                        ),
                    )),
            )
    }

    fn program_update(&self, cx: &App) -> SettingPage {
        let update = self.update.read(cx);
        let version = SettingGroup::new().title("版本").item(SettingItem::new(
            "目前版本",
            SettingField::render(|_, _, _| Label::new(format!("v{}", this_build::VERSION))),
        ));
        let version = if update.unsupported() == Some(Unsupported::DevelopmentBuild) {
            version.description("開發版本，不會自己更新")
        } else {
            version
        };
        let (can_check, checked) = (update.can_check(), self.update.clone());
        let button = SettingField::render(move |_, _, _| {
            let checked = checked.clone();
            Button::new(CHECK_FOR_UPDATES_BUTTON)
                .small()
                .label("檢查更新")
                .disabled(!can_check)
                .on_click(move |_, _, cx| checked.update(cx, |update, cx| update.check(cx)))
        });
        let automatic = self.switch(
            |settings| settings.app_update.automatic,
            |settings, automatic| settings.app_update.automatic = automatic,
        );
        let mut newer = SettingGroup::new()
            .title("新版")
            .item(SettingItem::new("自動檢查並下載新版", automatic).description(WHAT_GITHUB_SEES))
            .item(SettingItem::new(
                update_status(update, self.access.reopen.is_some()),
                button,
            ));
        if let Some(version) = update.waiting() {
            newer = self.offer(version, newer);
        }
        if let Some(NotSwapped { version, why }) = update.not_swapped() {
            newer = newer.item(
                SettingItem::new(
                    format!("這次沒有換上 v{version}：{}", why_it_was_not_swapped(*why)),
                    SettingField::render(|_, _, _| div()),
                )
                .description("下次開程式會再試一次"),
            );
        }
        let failed = matches!(
            update.status(),
            UpdateStatus::CheckFailed(_) | UpdateStatus::DownloadFailed(..)
        );
        if failed || update.not_swapped().is_some() {
            newer = newer.item(SettingItem::new(
                "可以自己下載新版",
                SettingField::render(|_, _, _| {
                    Button::new(RELEASES_LINK)
                        .small()
                        .link()
                        .label("GitHub Releases")
                        .on_click(|_, _, cx| cx.open_url(RELEASES))
                }),
            ));
        }
        SettingPage::new("程式更新").group(version).group(newer)
    }

    fn offer(&self, version: &Version, mut newer: SettingGroup) -> SettingGroup {
        if self.access.reopen.is_some() {
            let access = self.access.clone();
            newer = newer.item(
                SettingItem::new(
                    "現在就換上新版",
                    SettingField::render(move |_, _, cx| {
                        div().children(access.update_button(UPDATE_FROM_SETTINGS_BUTTON, cx))
                    }),
                )
                .description("會關掉程式再重新開啟"),
            );
        }
        let notes = SharedString::from(format!("{RELEASES}/tag/v{version}"));
        newer.item(SettingItem::new(
            "這一版改了什麼",
            SettingField::render(move |_, _, _| {
                let notes = notes.clone();
                Button::new(RELEASE_NOTES_LINK)
                    .small()
                    .link()
                    .label("更新說明")
                    .on_click(move |_, _, cx| cx.open_url(&notes))
            }),
        ))
    }

    fn seconds_between_updates(&self) -> SettingField<f64> {
        let (shown, changed) = (self.store.clone(), self.store.clone());
        let seconds = |settings: &Settings| f64::from(settings.live.seconds_between_updates);
        SettingField::number_input(
            NumberFieldOptions {
                min: (*SECONDS_BETWEEN_UPDATES.start()).into(),
                max: (*SECONDS_BETWEEN_UPDATES.end()).into(),
                step: 1.0,
            },
            move |cx| seconds(shown.read(cx).settings()),
            move |chosen, cx| {
                changed.update(cx, |store, cx| {
                    let chosen = chosen.round() as u16;
                    store.change(
                        |settings| settings.live.seconds_between_updates = chosen,
                        cx,
                    );
                });
            },
        )
        .default_value(seconds(&Settings::default()))
    }

    fn font_options(
        &self,
        font: &FontSettings,
        text_system: &TextSystem,
    ) -> Vec<(SharedString, SharedString)> {
        let mut families = vec![bundled_font::FAMILY];
        families.extend(self.font_families.iter().map(String::as_str));
        families.push(&font.family);
        let mut options: Vec<(SharedString, SharedString)> = Vec::new();
        for family in families {
            if options.iter().all(|(listed, _)| listed != family) {
                let name = if family == bundled_font::FAMILY {
                    "更紗等寬黑體 TC（內附）".into()
                } else if self.is_known_to_be_missing(family, text_system) {
                    format!("{family}（沒有安裝，現在用內附的）").into()
                } else {
                    SharedString::from(family.to_owned())
                };
                options.push((family.to_owned().into(), name));
            }
        }
        options
    }

    fn is_known_to_be_missing(&self, family: &str, text_system: &TextSystem) -> bool {
        self.installed_fonts
            .as_ref()
            .is_some_and(|installed| !installed.has(family, text_system))
    }

    fn connection(&self) -> SettingPage {
        let sites = self.sites.clone();
        SettingPage::new("連線").group(
            SettingGroup::new()
                .title("站台")
                .item(SettingItem::render(move |_, _, _| sites.clone())),
        )
    }
}

impl Render for SettingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let problem = self.store.read(cx).problem();
        let pages = [
            (FirstShown::Appearance, self.appearance(cx)),
            (FirstShown::Sites, self.connection()),
            (FirstShown::Pictures, self.pictures()),
            (FirstShown::LiveMode, self.live_mode(cx)),
            (FirstShown::ProgramUpdate, self.program_update(cx)),
        ];
        let first_shown = pages.iter().position(|(page, _)| *page == self.first_shown);
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .when_some(problem, |page, problem| {
                page.child(
                    div()
                        .debug_selector(|| PROBLEM.to_owned())
                        .child(Alert::warning("problem-alert", problem_text(problem))),
                )
            })
            .child(
                div().flex_1().min_h_0().child(
                    SettingsView::new("settings-view")
                        .searchable(false)
                        .sidebar_width(px(160.0))
                        .default_selected_index(SelectIndex {
                            page_ix: first_shown.unwrap_or_default(),
                            group_ix: None,
                        })
                        .pages(pages.map(|(_, page)| page)),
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

fn update_status(update: &ProgramUpdate, swaps_when_it_ends: bool) -> String {
    match update.unsupported() {
        Some(Unsupported::DevelopmentBuild) => return "開發版本不支援檢查更新".to_owned(),
        Some(Unsupported::StartedByAgentOrCi) => {
            return "由 agent 或 CI 開啟，不支援檢查更新".to_owned();
        }
        Some(Unsupported::NowhereToKeep) => {
            return "找不到放新版的地方，不支援檢查更新".to_owned();
        }
        None => {}
    }
    match update.status() {
        UpdateStatus::NotChecked => "尚未檢查".to_owned(),
        UpdateStatus::Checking => "檢查中…".to_owned(),
        UpdateStatus::UpToDate => "已是最新版".to_owned(),
        UpdateStatus::Downloading {
            version,
            percent: Some(percent),
        } => format!("正在下載 v{version}（{percent}%）"),
        UpdateStatus::Downloading {
            version,
            percent: None,
        } => format!("正在下載 v{version}…"),
        UpdateStatus::Downloaded(version) if swaps_when_it_ends => {
            format!("已下載 v{version}，結束程式時換上")
        }
        UpdateStatus::Downloaded(version) => {
            format!("已下載 v{version}，下次開啟連線的 FlowPTT 時換上")
        }
        UpdateStatus::AlreadyInPlace(version) => {
            format!("v{version} 已經換好，下次開程式就是這一版")
        }
        UpdateStatus::CannotSwapIn(version) => format!("找到 v{version}，但這次換不上"),
        UpdateStatus::CheckFailed(why) => format!("檢查失敗：{}", why_the_check_failed(*why)),
        UpdateStatus::DownloadFailed(version, why) => {
            format!("下載 v{version} 失敗：{}", why_the_download_failed(*why))
        }
    }
}

fn why_the_check_failed(why: CheckFailed) -> &'static str {
    match why {
        CheckFailed::NoAnswer(why) => why_there_was_no_answer(why),
        CheckFailed::Unreadable => "看不懂 GitHub 給的版本資料",
        CheckFailed::NoZip => "新版沒有附上可以下載的 zip",
        CheckFailed::NoDigest => "新版的 zip 沒有 SHA-256",
    }
}

fn why_there_was_no_answer(why: NoAnswer) -> &'static str {
    match why {
        NoAnswer::NotReached => "連不到 GitHub，或連到一半斷線",
        NoAnswer::TimedOut => "等太久了",
        NoAnswer::Limited => "問 GitHub 太多次，請晚一點再試",
        NoAnswer::Refused => "GitHub 沒有給資料",
        NoAnswer::Redirected => "GitHub 轉到不認得的網址，所以沒有連過去",
    }
}

fn why_it_was_not_swapped(why: WhyNotSwapped) -> &'static str {
    match why {
        WhyNotSwapped::NotRenamed => "程式的檔案改不了名，資料夾可能不能寫入",
        WhyNotSwapped::DidNotStart => "新版開不起來",
    }
}

fn why_the_download_failed(why: DownloadFailed) -> &'static str {
    match why {
        DownloadFailed::FolderNotWritable => "程式所在的資料夾不能寫入",
        DownloadFailed::NoAnswer(why) => why_there_was_no_answer(why),
        DownloadFailed::TooLarge => "檔案太大",
        DownloadFailed::Different => "下載的檔案跟 GitHub 給的 SHA-256 不合",
        DownloadFailed::Damaged => "下載的 zip 壞了，解不開",
        DownloadFailed::NoExe => "下載的 zip 裡沒有 flowptt.exe",
        DownloadFailed::NotSaved => "新版存不進程式所在的資料夾",
    }
}

fn size_options(font: &FontSettings) -> Vec<(SharedString, SharedString)> {
    std::iter::once((FOLLOWS_THE_WINDOW.into(), "跟著視窗大小".into()))
        .chain(fixed_sizes(font.size))
        .collect()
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

fn shown_size(settings: &Settings) -> SharedString {
    match settings.font.size {
        Some(size) => size.to_string().into(),
        None => FOLLOWS_THE_WINDOW.into(),
    }
}

fn choose_size(settings: &mut Settings, chosen: &str) {
    settings.font.size = chosen.parse().ok();
}

fn shown_picture_size(settings: &Settings, section: Section) -> SharedString {
    picture_size_name(settings.pictures.size_in(section)).into()
}

fn picture_size_named(name: &str) -> PictureSize {
    PictureSize::ALL
        .into_iter()
        .find(|size| picture_size_name(*size) == name)
        .unwrap_or(PictureSize::Off)
}

fn picture_size_name(size: PictureSize) -> &'static str {
    match size {
        PictureSize::Normal => "一般",
        PictureSize::Small => "迷你",
        PictureSize::Off => "不開",
    }
}

fn palette_name(palette: Palette) -> &'static str {
    match palette {
        Palette::Pcman => "PCMan",
        Palette::Vga => "VGA",
        Palette::Campbell => "Campbell（Windows 終端機）",
    }
}
