use bbs_screen::Color;
use gpui::{
    Context, Div, Entity, InteractiveElement, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div, prelude::FluentBuilder, rems,
};
use gpui_kit::component::ActiveTheme;

use super::{PREVIEW, PREVIEW_CURSOR};
use crate::{grid_view::GridView, look::Look};

pub(super) struct GridPreview {
    grid: Entity<GridView>,
    _follows_the_grid: Subscription,
}

impl GridPreview {
    pub fn of(grid: Entity<GridView>, cx: &mut Context<Self>) -> Self {
        Self {
            _follows_the_grid: cx.observe(&grid, |_, _, cx| cx.notify()),
            grid,
        }
    }
}

fn row_of(look: &Look, texts: &[(Color, &'static str)]) -> Div {
    div().flex().whitespace_nowrap().children(
        texts
            .iter()
            .map(|(color, text)| div().text_color(look.hsla(*color)).child(*text)),
    )
}

impl Render for GridPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let grid = self.grid.read(cx);
        let look = grid.look();
        let cursor_is_shown = grid.visible().cursor;
        div()
            .debug_selector(|| PREVIEW.to_owned())
            .flex_shrink_0()
            .overflow_hidden()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(look.hsla(Color::Black))
            .font(look.font())
            .text_sm()
            .line_height(rems(1.5))
            .py_1()
            .child(
                row_of(
                    look,
                    &[
                        (Color::BrightYellow, "【板主: somebody】"),
                        (Color::BrightYellow, "看板《Test》"),
                    ],
                )
                .justify_between()
                .px_3()
                .bg(look.hsla(Color::Blue)),
            )
            .child(
                row_of(
                    look,
                    &[
                        (Color::BrightWhite, "推 "),
                        (Color::BrightYellow, "somebody"),
                        (Color::Yellow, ": 這個配色看起來很舒服"),
                    ],
                )
                .px_3(),
            )
            .child(
                row_of(
                    look,
                    &[
                        (Color::BrightRed, "噓 "),
                        (Color::BrightYellow, "anotherone"),
                        (Color::Yellow, ": "),
                    ],
                )
                .px_3()
                .child(
                    div()
                        .text_color(look.hsla(Color::BrightCyan))
                        .underline()
                        .child("https://www.ptt.cc/"),
                )
                .child(div().w_2().ml_1().when(cursor_is_shown, |cursor| {
                    cursor
                        .debug_selector(|| PREVIEW_CURSOR.to_owned())
                        .bg(look.hsla(Color::White))
                })),
            )
    }
}
