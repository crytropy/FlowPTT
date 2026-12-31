use std::{cell::RefCell, rc::Rc, time::Duration};

use bbs_screen::{ScreenModel, Selection};
use gpui::{
    App, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div,
};
use gpui_kit::base::{ReduceMotionPreference, Root, set_reduce_motion_preference};

use crate::{
    article_page::{PageRead, read_page},
    article_reader::LastPage,
    comment_box::CommentBox,
    comment_list_view::CommentListView,
    comment_sending::Refusal,
    following_settings::grid_follows,
    grid_view::{GridView, INITIAL_HEIGHT, INITIAL_WIDTH},
    live_mode::{pause_button, told, under_the_comments},
    long_page::LongPage,
    paint_plan::Visible,
    passwords::{Password, Passwords},
    passwords_in_memory::PasswordsInMemory,
    pictures_without_a_network::PicturesWithoutANetwork,
    program_update::{ProgramUpdate, UpdateStatus},
    settings::Settings,
    settings_page::{FirstShown, SettingsAccess},
    settings_store::SettingsStore,
    site_form, site_removal, start_up,
    titled_window::{self, TITLE_BAR_HEIGHT},
    updates_without_a_network::{UpdatesWithoutANetwork, made_up_release},
};

const TIME_TO_LIST_FONTS: Duration = Duration::from_secs(2);

#[cfg(windows)]
mod hidden_window;
#[cfg(not(windows))]
mod off_screen;

#[cfg(windows)]
pub use hidden_window::capture;
#[cfg(not(windows))]
pub use off_screen::capture;

pub struct Shot {
    pub pages_before: Vec<ScreenModel>,
    pub model: ScreenModel,
    pub rows_to_scroll: f64,
    pub in_live_mode: bool,
    pub with_comment_box: bool,
    pub refusal: Option<String>,
    pub picture: Option<Vec<u8>>,
    pub visible: Visible,
    pub selection: Option<Selection>,
    pub scale_factor: f32,
    pub size: (u32, u32),
    pub settings: Settings,
    pub settings_page: Option<FirstShown>,
    pub update: Option<UpdateStatus>,
    pub site_dialog: Option<SiteDialog>,
    pub title_bar: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteDialog {
    List,
    Form,
    Removal,
}

fn prepare(shot: &Shot, cx: &mut App) -> gpui::Result<()> {
    start_up::set_up(cx)?;
    if let Some(picture) = &shot.picture {
        cx.set_http_client(PicturesWithoutANetwork::always(picture.clone()));
    }
    set_reduce_motion_preference(ReduceMotionPreference::Reduce, cx);
    Ok(())
}

type OnceLaidOut = Rc<RefCell<Option<Box<dyn FnOnce(&mut App)>>>>;

fn act_once_laid_out(act: &OnceLaidOut, window: &mut Window, cx: &mut App) {
    if let Some(act) = act.take() {
        window.draw(cx).clear(cx);
        act(cx);
    }
}

fn window_content(
    shot: Shot,
    once_laid_out: &OnceLaidOut,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Root> {
    let mut pages = shot.pages_before.into_iter().chain([shot.model]);
    let model = cx.new(|_| pages.next().expect("there is a page to draw"));
    let grid = cx.new(|cx| GridView::new(model.clone(), cx).still(shot.visible));
    let scrolls_the_comments = shot.in_live_mode && shot.rows_to_scroll != 0.0;
    while !(scrolls_the_comments && matches!(grid.read(cx).last_page(), LastPage::Read(_)))
        && let Some(page) = pages.next()
    {
        model.update(cx, |model, _| *model = page);
        grid.update(cx, |grid, cx| grid.follow_the_site(cx));
    }
    if !shot.in_live_mode && shot.rows_to_scroll != 0.0 {
        grid.update(cx, |grid, cx| grid.scroll_exactly(shot.rows_to_scroll, cx));
    }
    if let Some(selection) = shot.selection {
        grid.update(cx, |grid, cx| grid.select_in_sight(selection, cx));
    }
    let store = cx.new(|_| SettingsStore::unsaved(shot.settings));
    grid_follows(&grid, &store, true, cx);
    if let Some(first_shown) = shot.settings_page {
        window.defer(cx, move |window, cx| {
            open_dialogs(
                &store,
                first_shown,
                shot.site_dialog,
                shot.update,
                window,
                cx,
            );
        });
    }
    if shot.in_live_mode {
        let comments = cx.new(|cx| CommentListView::new(grid, cx));
        if scrolls_the_comments {
            let read_after_that: Vec<LongPage> = pages
                .filter_map(|page| match read_page(&page) {
                    PageRead::Article(article) if article.is_the_end => {
                        Some(LongPage::starting_with(article))
                    }
                    _ => None,
                })
                .collect();
            let comments = comments.clone();
            once_laid_out.replace(Some(Box::new(move |cx| {
                comments.update(cx, |comments, cx| {
                    comments.scroll_exactly(shot.rows_to_scroll, cx);
                    for article in read_after_that {
                        let gap = comments.list().gap_before(&article);
                        comments.go_on_with(&article, gap, cx);
                    }
                });
            })));
        }
        if shot.with_comment_box {
            let comment_box = cx.new(|cx| CommentBox::new(window, cx));
            let both = cx.new(|_| CommentsAndTheBox {
                comments,
                comment_box,
                refusal: shot.refusal.map(|why| Refusal::BySite { why: Some(why) }),
            });
            root(both, shot.title_bar, window, cx)
        } else {
            root(comments, shot.title_bar, window, cx)
        }
    } else {
        root(grid, shot.title_bar, window, cx)
    }
}

struct CommentsAndTheBox {
    comments: Entity<CommentListView>,
    comment_box: Entity<CommentBox>,
    refusal: Option<Refusal>,
}

impl Render for CommentsAndTheBox {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let most_columns = self.comment_box.read(cx).most_columns();
        let refusal = self.refusal.as_ref();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h_0().child(self.comments.clone()))
            .child(under_the_comments(
                refusal.map(|refusal| told(refusal, most_columns)),
                &self.comment_box,
                None,
                pause_button(false),
                cx,
            ))
    }
}

fn root<V: Render>(
    content: Entity<V>,
    title_bar: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Root> {
    if title_bar {
        titled_window::root(content, window, cx)
    } else {
        cx.new(|cx| Root::new(content, window, cx))
    }
}

fn open_dialogs(
    store: &Entity<SettingsStore>,
    first_shown: FirstShown,
    site_dialog: Option<SiteDialog>,
    update: Option<UpdateStatus>,
    window: &mut Window,
    cx: &mut App,
) {
    let site = store.read(cx).settings().site();
    let passwords = Passwords::kept_in(PasswordsInMemory::default());
    if let Ok(password) = Password::new("made up") {
        let _ = passwords.save(&site, &password);
    }
    let access = SettingsAccess {
        store: store.clone(),
        passwords: cx.new(|_| passwords),
        update: cx
            .new(|cx| update.map_or_else(ProgramUpdate::default, |status| update_at(status, cx))),
        connect_to: Some(Rc::new(|_, _, _| {})),
    };
    access.open(first_shown, window, cx);
    match site_dialog {
        Some(SiteDialog::Form) => {
            site_form::open(Some(site), store, &access.passwords, window, cx);
        }
        Some(SiteDialog::Removal) => {
            site_removal::ask(site, store, &access.passwords, window, cx);
        }
        Some(SiteDialog::List) | None => {}
    }
}

fn update_at(status: UpdateStatus, cx: &mut Context<ProgramUpdate>) -> ProgramUpdate {
    let source = UpdatesWithoutANetwork::default();
    let mut update = ProgramUpdate::found_through(source.clone());
    if status != UpdateStatus::NotChecked {
        update.check(cx);
    }
    let find = |version| source.answer(Ok(Some(made_up_release(version))));
    match status {
        UpdateStatus::NotChecked | UpdateStatus::Checking => {}
        UpdateStatus::UpToDate => source.answer(Ok(None)),
        UpdateStatus::CheckFailed(why) => source.answer(Err(why)),
        UpdateStatus::Downloading { version, percent } => {
            find(version);
            if let Some(percent) = percent {
                source.download_reaches(percent.into(), Some(100));
            }
        }
        UpdateStatus::Downloaded(version) => {
            find(version);
            source.download_ends(Ok(()));
        }
        UpdateStatus::DownloadFailed(version, why) => {
            find(version);
            source.download_ends(Err(why));
        }
    }
    update
}

pub fn first_window_size(scale_factor: f32, title_bar: bool) -> (u32, u32) {
    let device = |length: f32| (length * scale_factor).round() as u32;
    let above_the_grid = if title_bar { TITLE_BAR_HEIGHT } else { 0.0 };
    (
        device(INITIAL_WIDTH),
        device(INITIAL_HEIGHT + above_the_grid),
    )
}
