use std::{cell::RefCell, rc::Rc, time::Duration};

use bbs_screen::{ScreenModel, Selection};
use gpui::{
    App, AppContext, Context, Entity, IntoElement, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, PlatformInput, Point, Render, Styled, Window, div,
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
    live_mode::{DockActions, DockStatus, RefusalNotice, told, under_the_comments},
    live_window::LiveWindow,
    long_page::LongPage,
    paint_plan::Visible,
    passwords::{Password, Passwords},
    passwords_in_memory::PasswordsInMemory,
    pictures_without_a_network::PicturesWithoutANetwork,
    program_update::{ProgramUpdate, UpdateStatus},
    session::Session,
    settings::Settings,
    settings_page::{FirstShown, SettingsAccess},
    settings_store::SettingsStore,
    site::Site,
    site_list::SiteTask,
    start_up,
    titled_window::{self, TITLE_BAR_HEIGHT},
    updates_without_a_network::update_at,
};

const TIME_TO_LIST_FONTS: Duration = Duration::from_secs(2);
const TIME_TO_GIVE_UP_CONNECTING: Duration = Duration::from_secs(4);
const NOBODY_LISTENS_HERE: &str = "wss://127.0.0.1:1/bbs";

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
    pub mouse: Option<Mouse>,
    pub visible: Visible,
    pub selection: Option<Selection>,
    pub scale_factor: f32,
    pub size: (u32, u32),
    pub settings: Settings,
    pub settings_page: Option<FirstShown>,
    pub update: Option<UpdateStatus>,
    pub site_dialog: Option<SiteDialog>,
    pub title_bar: bool,
    pub status_bar: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mouse {
    pub position: Point<Pixels>,
    pub clicks: bool,
}

impl Mouse {
    fn act(self, window: &mut Window, cx: &mut App) {
        window.draw(cx).clear(cx);
        let Self { position, clicks } = self;
        let moved = MouseMoveEvent {
            position,
            ..MouseMoveEvent::default()
        };
        window.dispatch_event(PlatformInput::MouseMove(moved), cx);
        if clicks {
            let pressed = MouseDownEvent {
                position,
                click_count: 1,
                ..MouseDownEvent::default()
            };
            let released = MouseUpEvent {
                position,
                click_count: 1,
                ..MouseUpEvent::default()
            };
            window.dispatch_event(PlatformInput::MouseDown(pressed), cx);
            window.dispatch_event(PlatformInput::MouseUp(released), cx);
        }
        window.draw(cx).clear(cx);
    }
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
    let first_page = pages.next().expect("there is a page to draw");
    let store = cx.new(|_| SettingsStore::unsaved(shot.settings));
    let live = shot
        .status_bar
        .then(|| window_of_an_unreachable_site(&store, shot.update.clone(), window, cx));
    let (model, grid) = match &live {
        Some((session, live)) => (
            session.read(cx).model().clone(),
            live.read(cx).grid().clone(),
        ),
        None => {
            let model = cx.new(|_| ScreenModel::new());
            let grid = cx.new(|cx| GridView::new(model.clone(), cx));
            (model, grid)
        }
    };
    model.update(cx, |model, _| *model = first_page);
    grid.update(cx, |grid, cx| {
        grid.hold_still(shot.visible);
        grid.follow_the_site(cx);
    });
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
    grid_follows(&grid, &store, true, cx);
    if let Some(first_shown) = shot.settings_page {
        let shown = grid.clone();
        window.defer(cx, move |window, cx| {
            open_dialogs(
                &store,
                shown,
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
    } else if let Some((_, live)) = live {
        root(live, shot.title_bar, window, cx)
    } else {
        root(grid, shot.title_bar, window, cx)
    }
}

fn window_of_an_unreachable_site(
    store: &Entity<SettingsStore>,
    update: Option<UpdateStatus>,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<Session>, Entity<LiveWindow>) {
    let site = Site::websocket(NOBODY_LISTENS_HERE).expect("an address of this computer");
    let session = cx.new(|cx| Session::start(&site, cx));
    let passwords = cx.new(|_| Passwords::kept_in(PasswordsInMemory::default()));
    let update = cx.new(|cx| update_or_none(update, cx));
    let live = cx.new(|cx| {
        let mut live = LiveWindow::new(session.clone(), window, cx);
        live.give_settings(store.clone(), passwords, update, cx);
        live.reopen_through(|| {}, cx);
        live
    });
    (session, live)
}

fn update_or_none(update: Option<UpdateStatus>, cx: &mut Context<ProgramUpdate>) -> ProgramUpdate {
    update.map_or_else(ProgramUpdate::default, |status| update_at(status, cx))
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
                refusal.map(|refusal| RefusalNotice {
                    text: told(refusal, most_columns),
                    on_dismiss: Rc::new(|_, _| {}),
                }),
                &self.comment_box,
                DockStatus::live(cx),
                DockActions {
                    on_leave: Rc::new(|_, _| {}),
                    settings: None,
                },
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
    grid: Entity<GridView>,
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
        update: cx.new(|cx| update_or_none(update, cx)),
        grid,
        connect_to: Some(Rc::new(|_, _, _| {})),
        reopen: Some(Rc::new(|_, _| {})),
    };
    match site_dialog {
        Some(SiteDialog::Form) => access.open_at_a_site(SiteTask::Edit(site), window, cx),
        Some(SiteDialog::Removal) => access.open_at_a_site(SiteTask::Remove(site), window, cx),
        Some(SiteDialog::List) | None => access.open(first_shown, window, cx),
    }
}

pub fn first_window_size(scale_factor: f32, title_bar: bool) -> (u32, u32) {
    let device = |length: f32| (length * scale_factor).round() as u32;
    let above_the_grid = if title_bar { TITLE_BAR_HEIGHT } else { 0.0 };
    (
        device(INITIAL_WIDTH),
        device(INITIAL_HEIGHT + above_the_grid),
    )
}
