use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Div, Entity, Hsla, InteractiveElement, IntoElement,
    MouseButton, ParentElement, PathBuilder, Pixels, Rems, RenderImage, SharedString, Size,
    StatefulInteractiveElement, Styled, Window, canvas, div, img, point, prelude::FluentBuilder,
    px, rems, rgba,
};
use gpui_kit::{
    assets::IconName,
    component::{
        ActiveTheme, Colorize, Icon, Sizable,
        button::{Button, ButtonVariants},
    },
};

use crate::{
    download::ListedAddress,
    grid_view::GridView,
    picture_address::{PictureAddress, PicturePreview},
    picture_notice::WhyNot,
};

pub const PICTURE: &str = "picture";
pub const COPY_ADDRESS: &str = "copy-picture-address";
pub const OPEN_IN_BROWSER: &str = "open-picture-in-browser";

const BEHIND_THE_PLAY_ICON: u32 = 0x0000_00b0;
const TEXT: u32 = 0xffff_ffff;
const BUTTONS_OPACITY: f32 = 0.92;
const SMALLEST_SIDE_WITH_AN_OUTLINE: Pixels = px(8.0);
const BORDER_LEFT_WHEN_LIT: f32 = 0.7;
const ROOM_FOR_THE_BUTTONS: Size<Rems> = Size {
    width: rems(4.5),
    height: rems(3.0),
};

#[derive(Clone)]
pub enum Shown {
    Picture(Arc<RenderImage>),
    Nothing,
    Notice(WhyNot),
}

pub struct PlacedPicture {
    pub order: usize,
    pub preview: PicturePreview,
    pub line_height: Pixels,
    pub bounds: Bounds<Pixels>,
    pub shown: Shown,
}

impl PlacedPicture {
    pub fn into_element(
        self,
        grid: Entity<GridView>,
        window: &Window,
        cx: &App,
    ) -> Option<AnyElement> {
        let size = self.bounds.size;
        let PicturePreview { address, video } = self.preview;
        let image = match self.shown {
            Shown::Nothing => return None,
            Shown::Picture(image) => image,
            Shown::Notice(why) => {
                return Some(why.across_the_grid(self.order, address, size, grid, window, cx));
            }
        };
        let group = SharedString::from(format!("{PICTURE}-{}", self.order));
        let radius = cx.theme().radius;
        let picture = div()
            .id((PICTURE, self.order))
            .debug_selector(|| PICTURE.to_owned())
            .group(group.clone())
            .relative()
            .w(size.width)
            .h(size.height)
            .rounded(radius)
            .overflow_hidden()
            .block_mouse_except_scroll()
            .child(
                img(image)
                    .id(("image", self.order))
                    .size_full()
                    .rounded(radius),
            );
        let outline = has_room_for_an_outline(size)
            .then(|| outline_lit_with(&group, cx).border_1().rounded(radius));
        let element = match video {
            Some(video) => picture
                .cursor_pointer()
                .child(play_icon(self.line_height))
                .children(outline)
                .on_click(move |_, _, cx| cx.open_url(&video)),
            None => {
                let room = ROOM_FOR_THE_BUTTONS.map(|side| side.to_pixels(window.rem_size()));
                let has_room = size.width >= room.width && size.height >= room.height;
                picture
                    .cursor_default()
                    .children(outline)
                    .when(has_room, |picture| {
                        picture.child(buttons_over_a_picture(&address, &group, cx))
                    })
                    .on_click(move |_, window, cx| {
                        grid.update(cx, |grid, cx| grid.zoom(&address, window, cx));
                    })
            }
        };
        Some(element.into_any_element())
    }
}

pub(crate) fn has_room_for_an_outline(size: Size<Pixels>) -> bool {
    size.width.min(size.height) >= SMALLEST_SIDE_WITH_AN_OUTLINE
}

pub(crate) fn lit(color: Hsla, cx: &App) -> Hsla {
    color.mix_oklab(cx.theme().foreground, BORDER_LEFT_WHEN_LIT)
}

pub(crate) fn outline_lit_with(group: &SharedString, cx: &App) -> Div {
    let color = lit(cx.theme().border, cx);
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .border_color(cx.theme().border)
        .group_hover(group.clone(), |outline| outline.border_color(color))
}

fn buttons_over_a_picture(
    address: &PictureAddress,
    group: &SharedString,
    cx: &App,
) -> impl IntoElement {
    let radius = cx.theme().radius_tokens().sm;
    let button = |id: &'static str, icon: IconName, tooltip: &'static str| {
        Button::new(id)
            .debug_selector(move || id.to_owned())
            .ghost()
            .small()
            .rounded(radius)
            .icon(Icon::new(icon))
            .tooltip(tooltip)
    };
    let (copied, opened) = (address.clone(), address.clone());
    div()
        .absolute()
        .top_2()
        .right_2()
        .flex()
        .gap_0p5()
        .p_0p5()
        .rounded(radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover.opacity(BUTTONS_OPACITY))
        .invisible()
        .group_hover(group.clone(), |buttons| buttons.visible())
        .cursor_default()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            button(COPY_ADDRESS, IconName::Copy, "複製圖片網址")
                .on_click(move |_, _, cx| copy_address(&copied, cx)),
        )
        .child(
            button(OPEN_IN_BROWSER, IconName::ExternalLink, "在瀏覽器開啟")
                .on_click(move |_, _, cx| cx.open_url(opened.as_str())),
        )
}

pub(crate) fn copy_address(address: &PictureAddress, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(address.as_str().to_owned()));
}

pub(crate) fn play_icon(line: Pixels) -> impl IntoElement {
    let triangle = canvas(
        |_, _, _| (),
        |bounds, (), window, _| {
            let mut path = PathBuilder::fill();
            path.move_to(bounds.origin);
            path.line_to(point(bounds.right(), bounds.center().y));
            path.line_to(bounds.bottom_left());
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, rgba(TEXT));
            }
        },
    );
    div()
        .absolute()
        .size_full()
        .top_0()
        .left_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(line * 2.5)
                .h(line * 1.8)
                .rounded(line * 0.4)
                .bg(rgba(BEHIND_THE_PLAY_ICON))
                .flex()
                .items_center()
                .justify_center()
                .child(triangle.w(line * 0.7).h(line * 0.8)),
        )
}
