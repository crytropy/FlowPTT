use gpui::{
    AnyElement, App, Div, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};
use gpui_kit::{
    assets::IconName,
    component::{ActiveTheme, Icon, Sizable, button::Button},
};

use crate::{
    grid_view::GridView, picture_address::PictureAddress, picture_element::lit,
    status_bar::StatusTone,
};

pub const NOTICE: &str = "picture-notice";
pub const TRY_AGAIN: &str = "try-picture-again";
pub const LOAD_ANYWAY: &str = "load-large-picture";
pub const FAR_TOO_LARGE: &str = "picture-far-too-large";
pub const ROWS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhyNot {
    TooLarge,
    FarTooLarge,
    Broken,
}

impl WhyNot {
    fn selector(self) -> &'static str {
        match self {
            Self::TooLarge => LOAD_ANYWAY,
            Self::FarTooLarge => FAR_TOO_LARGE,
            Self::Broken => TRY_AGAIN,
        }
    }

    fn tone(self) -> StatusTone {
        match self {
            Self::TooLarge => StatusTone::Warning,
            Self::FarTooLarge => StatusTone::Normal,
            Self::Broken => StatusTone::Danger,
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::TooLarge => IconName::TriangleAlert,
            Self::FarTooLarge => IconName::Ban,
            Self::Broken => IconName::CircleAlert,
        }
    }

    fn told(self) -> &'static str {
        match self {
            Self::TooLarge => "圖片較大，還沒下載",
            Self::FarTooLarge => "圖片太大，無法預覽",
            Self::Broken => "圖片載入失敗",
        }
    }

    fn told_in_a_post(self) -> &'static str {
        match self {
            Self::TooLarge => "圖太大，點擊下載",
            Self::FarTooLarge => "圖太大，無法預覽",
            Self::Broken => "載入失敗，點擊重試",
        }
    }

    fn way_out(self) -> Option<(IconName, &'static str)> {
        match self {
            Self::TooLarge => Some((IconName::Download, "仍要下載")),
            Self::FarTooLarge => None,
            Self::Broken => Some((IconName::RotateCw, "重試")),
        }
    }

    fn take_the_way_out(self, address: &PictureAddress, grid: &Entity<GridView>, cx: &mut App) {
        grid.update(cx, |grid, cx| match self {
            Self::TooLarge => grid.load_large_picture(address, cx),
            Self::FarTooLarge => {}
            Self::Broken => grid.try_picture_again(address, cx),
        });
    }

    pub(crate) fn across_the_grid(
        self,
        order: usize,
        address: PictureAddress,
        grid: Entity<GridView>,
        cx: &App,
    ) -> AnyElement {
        let tone = self.tone();
        let card = div()
            .id((NOTICE, order))
            .debug_selector(|| NOTICE.to_owned())
            .w_full()
            .max_w_96()
            .h_10()
            .max_h_full()
            .px_2()
            .flex()
            .items_center()
            .gap_2()
            .overflow_hidden()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(tone.border(cx))
            .bg(tone.background(cx))
            .font_family(cx.theme().font_family.clone())
            .text_sm()
            .text_color(tone.foreground(cx))
            .cursor_default()
            .block_mouse_except_scroll()
            .child(Icon::new(self.icon()).small())
            .child(div().flex_1().min_w_0().truncate().child(self.told()))
            .map(|card| match self.way_out() {
                Some((icon, label)) => card.child(
                    Button::new((self.selector(), order))
                        .debug_selector(move || self.selector().to_owned())
                        .small()
                        .icon(Icon::new(icon))
                        .label(label)
                        .on_click(move |_, _, cx| self.take_the_way_out(&address, &grid, cx)),
                ),
                None => card.debug_selector(move || self.selector().to_owned()),
            });
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(card)
            .into_any_element()
    }

    pub(crate) fn over_a_tile(
        self,
        tile: Div,
        index: usize,
        address: PictureAddress,
        grid: Entity<GridView>,
        cx: &App,
    ) -> AnyElement {
        let tone = self.tone();
        let hovered = lit(tone.background(cx), cx);
        tile.id((NOTICE, index))
            .debug_selector(move || self.selector().to_owned())
            .flex()
            .items_center()
            .justify_center()
            .gap_2()
            .bg(tone.background(cx))
            .font_family(cx.theme().font_family.clone())
            .text_xs()
            .text_color(tone.foreground(cx))
            .cursor_default()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(Icon::new(self.icon()).small())
            .child(self.told_in_a_post())
            .when(self.way_out().is_some(), |tile| {
                tile.hover(|tile| tile.bg(hovered))
            })
            .on_click(move |_, _, cx| self.take_the_way_out(&address, &grid, cx))
            .into_any_element()
    }
}
