use bbs_screen::DEFAULT_BACKGROUND;
use gpui::{
    App, Bounds, Context, CursorStyle, Div, Entity, EventEmitter, Hitbox, HitboxBehavior, Hsla,
    InteractiveElement, IntoElement, Keystroke, MouseButton, MouseDownEvent, MouseUpEvent,
    ParentElement, Pixels, Render, SharedString, Styled, Subscription, Window, canvas, div,
    relative,
};
use gpui_kit::component::{
    ActiveTheme,
    button::{Button, ButtonVariants},
};

use crate::{
    article_reader::LastPage,
    comment_list::{CommentList, FoldedRow, Gap},
    glide::Glide,
    grid_element::{Part, underline_links},
    grid_placement::{GridPlacement, Room},
    grid_view::GridView,
    keys::{DOWN, END, HOME, PAGE_DOWN, PAGE_UP, UP, bytes_for_key},
    link_mark::LinkMark,
    long_page::{LongPage, RowInSight},
    paint_plan::{PaintPlan, Visible},
    wheel::{RowsTurned, follow_the_wheel},
};

pub const COMMENT_LIST: &str = "comment-list";
pub const COMMENT_SCROLLBAR: &str = "comment-scrollbar";
pub const NEW_COMMENTS_BUTTON: &str = "new-comments";
const SMALLEST_THUMB_RATIO: f32 = 0.08;

pub struct CommentListView {
    grid: Entity<GridView>,
    list: CommentList,
    rows: Vec<FoldedRow>,
    room: Room,
    top: f64,
    stays_at_the_bottom: bool,
    new_comments_below: usize,
    glide: Glide,
    pressed_link: Option<String>,
    _follows_the_grid: Subscription,
}

pub struct HasRoomForOlder;

impl EventEmitter<HasRoomForOlder> for CommentListView {}

struct Prepared {
    part: Part,
    links: Vec<(Hitbox, String)>,
    hitbox: Hitbox,
}

impl CommentListView {
    pub fn new(grid: Entity<GridView>, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            _follows_the_grid: cx.observe(&grid, |this, _, cx| this.follow_the_grid(cx)),
            grid,
            list: CommentList::default(),
            rows: Vec::new(),
            room: Room {
                columns: 0,
                rows: 0.0,
            },
            top: 0.0,
            stays_at_the_bottom: true,
            new_comments_below: 0,
            glide: Glide::default(),
            pressed_link: None,
        };
        view.follow_the_grid(cx);
        view
    }

    pub fn list(&self) -> &CommentList {
        &self.list
    }

    pub fn rows_in_sight(&self, cx: &App) -> impl Iterator<Item = (usize, &FoldedRow)> {
        let first = self.shown_top(cx).floor() as usize;
        let most = self.room.rows.ceil() as usize + 1;
        self.rows.iter().skip(first).take(most).enumerate()
    }

    fn follow_the_grid(&mut self, cx: &mut Context<Self>) {
        if self.list.has_read_nothing()
            && let LastPage::Read(article) = self.grid.read(cx).last_page()
        {
            self.list = CommentList::on_the_last_page_of(article);
        }
        let shows_times = self.grid.read(cx).live_settings().shows_times;
        self.list.set_shows_times(shows_times);
        self.fold();
        cx.notify();
    }

    pub fn go_on_with(
        &mut self,
        article: &LongPage,
        gap: Option<Gap>,
        cx: &mut Context<Self>,
    ) -> usize {
        let new_comments = self.list.go_on_with(article, gap);
        self.new_comments_below += new_comments;
        self.fold();
        cx.notify();
        new_comments
    }

    pub fn wants_older(&self) -> bool {
        self.room.columns > 0 && self.blank_rows() > 0.0 && self.list.may_have_older()
    }

    pub fn add_older(&mut self, article: &LongPage, cx: &mut Context<Self>) {
        let older = self.list.add_older(article);
        self.fold_below(older);
        cx.notify();
    }

    pub fn has_nothing_older(&mut self) {
        self.list.has_nothing_older();
    }

    fn blank_rows(&self) -> f64 {
        (self.room.rows - self.rows.len() as f64).max(0.0)
    }

    fn has_room_for(&mut self, room: Room) {
        let folds_differently = self.room.columns != room.columns;
        self.room = room;
        if folds_differently {
            self.fold();
        } else {
            self.settle(self.top);
        }
    }

    fn fold(&mut self) {
        self.fold_below(0);
    }

    fn fold_below(&mut self, lines_added_above: usize) {
        let place = |row: &FoldedRow| (row.line, row.columns.start);
        let kept = self
            .rows
            .get(self.top as usize)
            .map(|row| (row.line + lines_added_above, row.columns.start));
        self.rows = self.list.folded(self.room.columns);
        let row = kept.map_or(0, |kept| {
            self.rows
                .partition_point(|row| place(row) <= kept)
                .saturating_sub(1)
        });
        self.settle(row as f64 + self.top.fract());
    }

    fn settle(&mut self, top: f64) {
        let lowest = self.lowest_top();
        self.stays_at_the_bottom |= top >= lowest;
        if self.stays_at_the_bottom {
            self.new_comments_below = 0;
        }
        self.top = if self.stays_at_the_bottom {
            lowest
        } else {
            top.clamp(0.0, lowest)
        };
    }

    fn lowest_top(&self) -> f64 {
        (self.rows.len() as f64 - self.room.rows).max(0.0)
    }

    fn shown_top(&self, cx: &App) -> f64 {
        let behind = self.glide.rows_behind(cx.background_executor().now());
        (self.top + behind).clamp(0.0, self.lowest_top())
    }

    fn scroll_to(&mut self, top: f64, cx: &mut Context<Self>) {
        self.glide.stop();
        self.stays_at_the_bottom = top.max(0.0) >= self.lowest_top();
        self.settle(top);
        cx.notify();
    }

    pub fn scroll_exactly(&mut self, rows: f64, cx: &mut Context<Self>) {
        self.scroll_to(self.top + rows, cx);
    }

    fn scroll_smoothly(&mut self, rows: f64, cx: &mut Context<Self>) {
        let before = self.shown_top(cx);
        self.scroll_to(self.top + rows, cx);
        self.glide
            .add(before - self.top, cx.background_executor().now());
    }

    pub fn scroll_to_the_bottom(&mut self, cx: &mut Context<Self>) {
        self.scroll_to(self.lowest_top(), cx);
    }

    pub fn scrolls_with(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(bytes) = bytes_for_key(keystroke) else {
            return false;
        };
        let page = (self.room.rows.floor() - 1.0).max(1.0);
        let row = self.top.round();
        let top = match bytes.as_slice() {
            UP => row - 1.0,
            DOWN => row + 1.0,
            PAGE_UP => row - page,
            PAGE_DOWN => row + page,
            HOME => 0.0,
            END => self.lowest_top(),
            _ => return false,
        };
        self.scroll_to(top, cx);
        true
    }

    fn new_comments_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let label = format!("↓ {} 則新推文", self.new_comments_below);
        let button = Button::new(NEW_COMMENTS_BUTTON)
            .debug_selector(|| NEW_COMMENTS_BUTTON.to_owned())
            .on_click(cx.listener(|this, _, _, cx| this.scroll_to_the_bottom(cx)));
        over_the_comments(button, label, cx.theme().info, cx).bottom_2()
    }

    fn scrollbar(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let lowest = self.lowest_top();
        if self.stays_at_the_bottom || lowest <= 0.0 {
            return None;
        }
        let total = self.rows.len() as f32;
        let thumb_ratio = ((self.room.rows as f32) / total).clamp(SMALLEST_THUMB_RATIO, 1.0);
        let progress = (self.shown_top(cx) / lowest).clamp(0.0, 1.0) as f32;
        let top_ratio = progress * (1.0 - thumb_ratio);
        Some(
            div()
                .debug_selector(|| COMMENT_SCROLLBAR.to_owned())
                .absolute()
                .top_1()
                .bottom_1()
                .right_0p5()
                .w_1()
                .child(
                    div()
                        .absolute()
                        .w_full()
                        .top(relative(top_ratio))
                        .h(relative(thumb_ratio))
                        .rounded(cx.theme().radius_full())
                        .bg(cx.theme().scrollbar_thumb),
                ),
        )
    }

    fn prepare(
        view: &Entity<Self>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Prepared {
        let font_size = view.read(cx).grid.read(cx).live_settings().font_size;
        let (placement, room) = GridPlacement::filling(font_size, bounds, window.scale_factor());
        view.update(cx, |view, cx| {
            view.has_room_for(room);
            if view.wants_older() {
                cx.emit(HasRoomForOlder);
            }
        });
        let view = view.read(cx);
        let metrics = placement.metrics;
        let top = view.shown_top(cx);
        let hidden = ((top.fract() - view.blank_rows()) * f64::from(metrics.line_height)).round();
        let placement = placement.moved_up(hidden as i32);
        let rows = || {
            view.rows_in_sight(cx)
                .map(|(on_screen, row)| (on_screen, view.list.cells(row)))
        };
        let mut plan = PaintPlan::of_rows(rows(), metrics, Visible::EVERYTHING);
        let in_sight: Vec<FoldedRow> = view.rows_in_sight(cx).map(|(_, row)| row.clone()).collect();
        let links = view.list.links_on(&in_sight);
        let numbered: Vec<RowInSight> = view
            .rows_in_sight(cx)
            .map(|(on_screen, _)| RowInSight {
                on_screen,
                number: on_screen,
            })
            .collect();
        let links = underline_links(&mut plan, &numbered, &links, placement, |_| LinkMark::Plain)
            .into_iter()
            .map(|(area, link)| (area.intersect(&bounds), link.address.clone()))
            .collect::<Vec<_>>();
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        Prepared {
            part: Part {
                placement,
                visible_in: Some(bounds),
                plan,
                highlight: vec![],
            },
            links: links
                .into_iter()
                .map(|(area, address)| {
                    (window.insert_hitbox(area, HitboxBehavior::Normal), address)
                })
                .collect(),
            hitbox,
        }
    }

    fn paint(view: &Entity<Self>, prepared: Prepared, window: &mut Window, cx: &mut App) {
        let Prepared {
            part,
            links,
            hitbox,
        } = prepared;
        for (area, _) in &links {
            window.set_cursor_style(CursorStyle::PointingHand, area);
        }
        let look = view.read(cx).grid.read(cx).look().clone();
        part.paint(&look, window);
        open_clicked_links(view, links, window);
        let view = view.clone();
        follow_the_wheel(part.placement, hitbox, window, move |rows, cx| {
            view.update(cx, |view, cx| match rows {
                RowsTurned::Smoothly(rows) => view.scroll_smoothly(rows, cx),
                RowsTurned::Exactly(rows) => view.scroll_exactly(rows, cx),
            });
        });
    }
}

pub(crate) fn over_the_comments(
    button: Button,
    label: impl Into<SharedString>,
    accent: Hsla,
    cx: &App,
) -> Div {
    let label = label.into();
    let selector = label.clone();
    let radius = cx.theme().radius_full();
    div().absolute().w_full().flex().justify_center().child(
        div()
            .block_mouse_except_scroll()
            .debug_selector(move || selector.to_string())
            .rounded(radius)
            .overflow_hidden()
            .bg(cx.theme().popover.opacity(0.92))
            .border_1()
            .border_color(accent.opacity(0.45))
            .child(
                button
                    .ghost()
                    .h_8()
                    .px_3()
                    .rounded(radius)
                    .text_xs()
                    .text_color(cx.theme().popover_foreground)
                    .label(label),
            ),
    )
}

fn open_clicked_links(
    view: &Entity<CommentListView>,
    links: Vec<(Hitbox, String)>,
    window: &mut Window,
) {
    let link_under_the_mouse = std::rc::Rc::new(move |window: &Window| {
        links
            .iter()
            .find(|(area, _)| area.is_hovered(window))
            .map(|(_, address)| address.clone())
    });
    window.on_mouse_event({
        let (view, link) = (view.clone(), link_under_the_mouse.clone());
        move |event: &MouseDownEvent, phase, window, cx| {
            if phase.bubble() && event.button == MouseButton::Left {
                view.update(cx, |view, _| view.pressed_link = link(window));
            }
        }
    });
    window.on_mouse_event({
        let view = view.clone();
        move |event: &MouseUpEvent, phase, window, cx| {
            if phase.capture() && event.button == MouseButton::Left {
                let pressed = view.update(cx, |view, _| view.pressed_link.take());
                if let Some(address) = pressed
                    && link_under_the_mouse(window).as_ref() == Some(&address)
                {
                    cx.open_url(&address);
                }
            }
        }
    });
}

impl Render for CommentListView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.glide.is_over(cx.background_executor().now()) {
            window.request_animation_frame();
        }
        let (prepared, painted) = (cx.entity(), cx.entity());
        let new_comments = (self.new_comments_below > 0).then(|| self.new_comments_button(cx));
        let scrollbar = self.scrollbar(cx);
        div()
            .relative()
            .debug_selector(|| COMMENT_LIST.to_owned())
            .size_full()
            .bg(self.grid.read(cx).look().hsla(DEFAULT_BACKGROUND))
            .child(
                canvas(
                    move |bounds, window, cx| Self::prepare(&prepared, bounds, window, cx),
                    move |_, prepared, window, cx| Self::paint(&painted, prepared, window, cx),
                )
                .size_full(),
            )
            .children(scrollbar)
            .children(new_comments)
    }
}
