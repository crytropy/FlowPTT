use gpui::{
    AnyView, AnyWindowHandle, App, AppContext, Bounds, Context, Entity, Hsla, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, Styled, Task, TitlebarOptions, Window,
    WindowBounds, WindowOptions, deferred, div, prelude::FluentBuilder, px, size,
};
use gpui_kit::component::{ActiveTheme, Root, TitleBar};

use crate::{
    grid_view::{INITIAL_HEIGHT, INITIAL_WIDTH},
    window_place::SMALLEST_SIZE,
};

pub const TITLE: &str = "FlowPTT";
const TITLE_BADGE: &str = "title-badge";
pub const TITLE_BAR_HEIGHT: f32 = 32.0;
const ABOVE_EVERY_DIALOG: usize = usize::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleBadgeTone {
    Live,
    Paused,
}

impl TitleBadgeTone {
    fn color(self, cx: &App) -> Hsla {
        match self {
            Self::Live => cx.theme().success,
            Self::Paused => cx.theme().warning,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleBadge {
    pub text: SharedString,
    pub tone: TitleBadgeTone,
}

pub struct TitledWindow {
    title: SharedString,
    badge: Option<TitleBadge>,
    content: AnyView,
}

pub fn options(cx: &App) -> WindowOptions {
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(TITLE.into()),
            ..TitleBar::title_bar_options()
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(INITIAL_WIDTH), px(INITIAL_HEIGHT + TITLE_BAR_HEIGHT)),
            cx,
        ))),
        window_min_size: Some(SMALLEST_SIZE),
        ..TitleBar::window_options()
    }
}

pub fn open<V: Render>(
    options: WindowOptions,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> Task<gpui::Result<AnyWindowHandle>> {
    let opening = cx.open_window(options, |window, cx| {
        let content = build(window, cx);
        root(content, window, cx)
    });
    cx.spawn(async move |_| Ok(opening.await?.into()))
}

impl TitledWindow {
    pub fn new<V: Render>(content: Entity<V>) -> Self {
        Self {
            title: TITLE.into(),
            badge: None,
            content: content.into(),
        }
    }
}

pub fn root<V: Render>(content: Entity<V>, window: &mut Window, cx: &mut App) -> Entity<Root> {
    let titled = cx.new(|_| TitledWindow::new(content));
    cx.new(|cx| Root::new(titled, window, cx))
}

pub fn show_title(title: &str, window: &mut Window, cx: &mut App) {
    set_title(title, None, window, cx);
}

pub fn show_title_with_badge(title: &str, badge: TitleBadge, window: &mut Window, cx: &mut App) {
    set_title(title, Some(badge), window, cx);
}

fn set_title(title: &str, badge: Option<TitleBadge>, window: &mut Window, cx: &mut App) {
    let titled = window
        .root::<Root>()
        .flatten()
        .and_then(|root| root.read(cx).view().clone().downcast::<TitledWindow>().ok());
    let next_title = SharedString::new(title);
    if let Some(titled) = titled {
        let changed = titled.update(cx, |titled, cx| {
            if titled.title == next_title && titled.badge == badge {
                return false;
            }
            titled.title = next_title;
            titled.badge = badge;
            cx.notify();
            true
        });
        if !changed {
            return;
        }
    }
    window.set_window_title(title);
}

#[cfg(windows)]
fn with_the_system_menu(bar: TitleBar) -> TitleBar {
    bar.child(
        div()
            .absolute()
            .size_full()
            .on_mouse_up(gpui::MouseButton::Right, |_, window, cx| {
                crate::system_menu::show_where_the_mouse_was_released(window, cx)
            }),
    )
}

#[cfg(not(windows))]
fn with_the_system_menu(bar: TitleBar) -> TitleBar {
    bar
}

impl Render for TitledWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let selector = self.title.clone();
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .flex_grow(1.0)
            .w_0()
            .min_w_0()
            .pl_2()
            .when_some(self.badge.clone(), |header, badge| {
                let badge_selector = format!("{TITLE_BADGE}:{}", badge.text);
                let color = badge.tone.color(cx);
                header.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .flex_shrink_0()
                        .px_1p5()
                        .py_0p5()
                        .rounded(cx.theme().radius_full())
                        .bg(color.opacity(0.16))
                        .text_xs()
                        .text_color(color)
                        .debug_selector(move || badge_selector)
                        .child(div().size_1p5().rounded(cx.theme().radius_full()).bg(color))
                        .child(badge.text),
                )
            })
            .child(
                div()
                    .flex_1()
                    .w_0()
                    .min_w_0()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .debug_selector(move || selector.to_string())
                    .child(self.title.clone()),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                deferred(
                    div().occlude().child(
                        TitleBar::new()
                            .h(px(TITLE_BAR_HEIGHT))
                            .bg(cx.theme().background)
                            .border_b_0()
                            .when(cfg!(windows), |bar| bar.pl_0())
                            .child(header)
                            .map(with_the_system_menu),
                    ),
                )
                .with_priority(ABOVE_EVERY_DIALOG),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.content.clone()),
            )
    }
}
