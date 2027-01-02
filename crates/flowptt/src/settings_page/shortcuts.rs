use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, Styled, div,
    prelude::FluentBuilder,
};
use gpui_kit::component::{ActiveTheme, kbd::Kbd};

use super::{
    SettingsPage,
    controls::{Row, group},
};

type Shortcut = (&'static str, &'static [&'static str]);

const WINDOW_AND_CLIPBOARD: [Shortcut; 3] = [
    ("進出實況模式", &["Ctrl+Shift+L"]),
    ("複製選取的文字", &["Ctrl+Shift+C", "Ctrl+Insert"]),
    ("貼上", &["Ctrl+Shift+V", "Shift+Insert"]),
];
const READING_A_LONG_PAGE: [Shortcut; 4] = [
    ("往下翻頁", &["Space", "PgDn", "→"]),
    ("往上翻頁", &["PgUp"]),
    ("逐行捲動", &["↑", "↓"]),
    ("關閉放大的圖片", &["Esc"]),
];

impl SettingsPage {
    pub(super) fn shortcuts(&self, cx: &App) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(group(
                "視窗與剪貼簿",
                WINDOW_AND_CLIPBOARD.map(|shortcut| row(shortcut, cx)),
                cx,
            ))
            .child(group(
                "閱讀長頁",
                READING_A_LONG_PAGE.map(|shortcut| row(shortcut, cx)),
                cx,
            ))
            .into_any_element()
    }
}

fn row((what, alternatives): Shortcut, cx: &App) -> Row {
    let selector = format!("{what}: {}", alternatives.join(" 或 "));
    Row::new(what).control(
        div()
            .debug_selector(|| selector)
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .children(alternatives.iter().enumerate().map(|(index, keys)| {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(index > 0, |keys| {
                        keys.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("或"),
                        )
                    })
                    .child(key_caps(keys, cx))
            })),
    )
}

fn key_caps(keys: &'static str, cx: &App) -> impl IntoElement + use<> {
    div()
        .flex()
        .gap_1()
        .font_family(cx.theme().mono_font_family.clone())
        .children(keys.split('+').map(|key| Kbd::label(key).outline()))
}
