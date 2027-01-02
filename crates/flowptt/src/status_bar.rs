use gpui::{App, Hsla, IntoElement, Rems, Styled, div, rems};
use gpui_kit::component::{ActiveTheme, Colorize, status_bar::StatusBar};

pub const HEIGHT: Rems = rems(1.5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusTone {
    Normal,
    Warning,
    Danger,
    Info,
}

impl StatusTone {
    fn background(self, cx: &App) -> Hsla {
        let base = cx.theme().background;
        match self {
            Self::Normal => base,
            Self::Warning => cx.theme().warning.mix_oklab(base, 0.16),
            Self::Danger => cx.theme().danger.mix_oklab(base, 0.16),
            Self::Info => cx.theme().info.mix_oklab(base, 0.16),
        }
    }

    fn border(self, cx: &App) -> Hsla {
        match self {
            Self::Normal => cx.theme().status_bar_border,
            Self::Warning => cx.theme().warning.opacity(0.45),
            Self::Danger => cx.theme().danger.opacity(0.45),
            Self::Info => cx.theme().info.opacity(0.45),
        }
    }

    fn foreground(self, cx: &App) -> Hsla {
        match self {
            Self::Normal => cx.theme().muted_foreground,
            Self::Warning => cx.theme().warning,
            Self::Danger => cx.theme().danger,
            Self::Info => cx.theme().info,
        }
    }
}

pub fn status_bar(text: impl IntoElement) -> StatusBar {
    StatusBar::new()
        .w_full()
        .h(HEIGHT)
        .py_0()
        .px_2()
        .flex_shrink_0()
        .left(text)
}

pub fn toned_status_bar(tone: StatusTone, text: impl IntoElement, cx: &App) -> StatusBar {
    status_bar(text)
        .bg(tone.background(cx))
        .border_t_1()
        .border_color(tone.border(cx))
        .text_color(tone.foreground(cx))
}

pub fn status_dot(color: Hsla, cx: &App) -> impl IntoElement + use<> {
    div()
        .size_2()
        .flex_shrink_0()
        .rounded(cx.theme().radius_full())
        .bg(color)
}
