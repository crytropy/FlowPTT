use flowptt::{
    fake_page::fake_page,
    grid_view::{GRID, GridView, INITIAL_HEIGHT, INITIAL_WIDTH},
    titled_window::{self, TITLE, TitleBadge, TitleBadgeTone},
};
use gpui::{AppContext, TestAppContext, VisualTestContext, px, size};

#[gpui::test]
async fn the_window_opens_with_room_for_a_full_size_grid_below_the_title_bar(
    cx: &mut TestAppContext,
) {
    let window = cx
        .update(|cx| {
            gpui_kit::init(cx);
            titled_window::open(titled_window::options(cx), cx, |_, cx| {
                let model = cx.new(|_| fake_page());
                cx.new(|cx| GridView::new(model, cx))
            })
        })
        .await
        .unwrap();
    let mut cx = VisualTestContext::from_window(window, cx);
    cx.run_until_parked();

    let grid = cx.debug_bounds(GRID).expect("the window shows the grid");

    assert_eq!(grid.size, size(px(INITIAL_WIDTH), px(INITIAL_HEIGHT)));
}

#[gpui::test]
async fn the_title_bar_shows_another_title_until_it_is_taken_back(cx: &mut TestAppContext) {
    let window = cx
        .update(|cx| {
            gpui_kit::init(cx);
            titled_window::open(titled_window::options(cx), cx, |_, cx| {
                let model = cx.new(|_| fake_page());
                cx.new(|cx| GridView::new(model, cx))
            })
        })
        .await
        .unwrap();
    let mut cx = VisualTestContext::from_window(window, cx);
    cx.run_until_parked();
    assert!(cx.debug_bounds(TITLE).is_some());

    let long = "a title that is much longer than the window is wide ".repeat(10);
    let long: &'static str = long.leak();
    cx.update(|window, cx| titled_window::show_title(long, window, cx));
    cx.run_until_parked();
    let title = cx
        .debug_bounds(long)
        .expect("the title bar shows the title");
    let width = cx.update(|window, _| window.viewport_size().width);
    assert!(title.right() <= width);
    assert_eq!(cx.window_title().as_deref(), Some(long));
    assert!(cx.debug_bounds(TITLE).is_none());

    cx.update(|window, cx| {
        titled_window::show_title_with_badge(
            "article",
            TitleBadge {
                text: "3s".into(),
                tone: TitleBadgeTone::Live,
            },
            window,
            cx,
        );
    });
    cx.run_until_parked();
    let badge = cx
        .debug_bounds("title-badge:3s")
        .expect("the title bar shows a badge");
    let article = cx
        .debug_bounds("article")
        .expect("the title bar shows the article title");
    assert!(badge.right() <= article.left());
    assert_eq!(cx.window_title().as_deref(), Some("article"));

    cx.update(|window, cx| titled_window::show_title(TITLE, window, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("title-badge:3s").is_none());
    assert!(cx.debug_bounds(TITLE).is_some());
    assert_eq!(cx.window_title().as_deref(), Some(TITLE));
}
