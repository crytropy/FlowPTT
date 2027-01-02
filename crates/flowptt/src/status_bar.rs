use gpui::{App, Hsla, IntoElement, Rems, Styled, div, rems};
use gpui_kit::component::{ActiveTheme, Colorize, status_bar::StatusBar};

pub const HEIGHT: Rems = rems(1.5);
const SURFACE_TINT: f32 = 0.16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusTone {
    Normal,
    Warning,
    Danger,
    Info,
}

impl StatusTone {
    pub fn background(self, cx: &App) -> Hsla {
        match self {
            Self::Normal => cx.theme().background,
            Self::Warning => tinted_surface(cx.theme().warning, cx),
            Self::Danger => tinted_surface(cx.theme().danger, cx),
            Self::Info => tinted_surface(cx.theme().info, cx),
        }
    }

    pub fn border(self, cx: &App) -> Hsla {
        match self {
            Self::Normal => cx.theme().status_bar_border,
            Self::Warning => cx.theme().warning.opacity(0.45),
            Self::Danger => cx.theme().danger.opacity(0.45),
            Self::Info => cx.theme().info.opacity(0.45),
        }
    }

    pub fn foreground(self, cx: &App) -> Hsla {
        match self {
            Self::Normal => cx.theme().muted_foreground,
            Self::Warning => cx.theme().warning,
            Self::Danger => cx.theme().danger,
            Self::Info => cx.theme().info,
        }
    }

    pub fn dot_color(self, is_connected: bool, cx: &App) -> Hsla {
        match self {
            Self::Normal if is_connected => cx.theme().success,
            Self::Normal => cx.theme().warning,
            tone => tone.foreground(cx),
        }
    }
}

pub(crate) fn tinted_surface(accent: Hsla, cx: &App) -> Hsla {
    accent.mix_oklab(cx.theme().background, SURFACE_TINT)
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
        .border_t_0()
        .bg(tone.background(cx))
        .text_color(tone.foreground(cx))
}

pub fn status_dot(color: Hsla, cx: &App) -> impl IntoElement + use<> {
    div()
        .size_2()
        .flex_shrink_0()
        .rounded(cx.theme().radius_full())
        .bg(color)
}
