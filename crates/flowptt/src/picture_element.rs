use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Entity, InteractiveElement, IntoElement, ParentElement,
    PathBuilder, Pixels, RenderImage, StatefulInteractiveElement, Styled, StyledImage, Window,
    anchored, canvas, deferred, div, img, point, px, rgba, svg,
};

use gpui_kit::{assets::IconName, component::tooltip::Tooltip};

use crate::{
    bundled_font,
    grid_view::GridView,
    picture_address::{PictureAddress, PicturePreview},
};

pub const PICTURE: &str = "picture";
pub const VIDEO: &str = "video";
pub const SHRUNK_TO: &str = "picture-shrunk-to";
pub const ZOOM_BUTTON: &str = "zoom-picture";
pub const TRY_AGAIN: &str = "try-picture-again";
pub const LOAD_ANYWAY: &str = "load-large-picture";
pub const FAR_TOO_LARGE: &str = "picture-far-too-large";
pub const ZOOMED_PICTURE: &str = "zoomed-picture";

const BEHIND_THE_PLAY_ICON: u32 = 0x0000_00b0;
const UNDER_THE_MOUSE: u32 = 0x3030_30ff;
const BESIDE_A_PICTURE: u32 = 0xa8a8_a8ff;
const NOTICE_BACKGROUND: u32 = 0x3030_30ff;
const AROUND_A_ZOOMED_PICTURE: u32 = 0x0000_00e0;
const TEXT: u32 = 0xffff_ffff;
const GAP: f32 = 8.0;

#[derive(Clone)]
pub enum Shown {
    Picture {
        image: Arc<RenderImage>,
        percent: u32,
    },
    Nothing,
    TooLarge,
    FarTooLarge,
    Broken,
}

pub struct PlacedPicture {
    pub order: usize,
    pub preview: PicturePreview,
    pub line_height: Pixels,
    pub bounds: Bounds<Pixels>,
    pub shown: Shown,
}

impl PlacedPicture {
    pub fn into_element(self, grid: Entity<GridView>) -> Option<AnyElement> {
        let size = self.bounds.size;
        let room = div().w(size.width).h(size.height);
        let line = self.line_height;
        let PicturePreview { address, video } = self.preview;
        let element = match self.shown {
            Shown::Nothing => return None,
            Shown::Picture { image, percent } => {
                let room = room
                    .debug_selector(|| PICTURE.to_owned())
                    .relative()
                    .child(img(image).id((PICTURE, self.order)).size_full());
                match video {
                    Some(video) => room
                        .id((VIDEO, self.order))
                        .cursor_pointer()
                        .block_mouse_except_scroll()
                        .child(play_icon(line))
                        .on_click(move |_, _, cx| cx.open_url(&video))
                        .into_any_element(),
                    None => room
                        .child(
                            div()
                                .debug_selector(|| SHRUNK_TO.to_owned())
                                .absolute()
                                .top_0()
                                .right(size.width + px(GAP))
                                .w(line * 3.0)
                                .h(line)
                                .flex()
                                .justify_end()
                                .line_height(line)
                                .text_size(line * 0.6)
                                .font_family(bundled_font::FAMILY)
                                .text_color(rgba(BESIDE_A_PICTURE))
                                .child(format!("{percent}%")),
                        )
                        .child(
                            div()
                                .id((ZOOM_BUTTON, self.order))
                                .debug_selector(|| ZOOM_BUTTON.to_owned())
                                .absolute()
                                .top_0()
                                .left(size.width + px(GAP))
                                .size(line)
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_sm()
                                .hover(|button| button.bg(rgba(UNDER_THE_MOUSE)))
                                .cursor_pointer()
                                .block_mouse_except_scroll()
                                .tooltip(|window, cx| Tooltip::new("放大").build(window, cx))
                                .child(
                                    svg()
                                        .path(IconName::ZoomIn.path())
                                        .size(line * 0.75)
                                        .text_color(rgba(BESIDE_A_PICTURE)),
                                )
                                .on_click(move |_, window, cx| {
                                    grid.update(cx, |grid, cx| grid.zoom(&address, window, cx));
                                }),
                        )
                        .into_any_element(),
                }
            }
            shown => return notice_about(&shown, self.order, &address, size.height, grid),
        };
        Some(element)
    }
}

pub(crate) fn notice_about(
    shown: &Shown,
    order: usize,
    address: &PictureAddress,
    height: Pixels,
    grid: Entity<GridView>,
) -> Option<AnyElement> {
    let address = address.clone();
    let element = match shown {
        Shown::Picture { .. } | Shown::Nothing => return None,
        Shown::FarTooLarge => notice(FAR_TOO_LARGE, order, "圖太大，開不了", height, |_, _, _| {}),
        Shown::Broken => notice(
            TRY_AGAIN,
            order,
            "開不了，點我重試",
            height,
            move |_, _, cx| grid.update(cx, |grid, cx| grid.try_picture_again(&address, cx)),
        ),
        Shown::TooLarge => notice(
            LOAD_ANYWAY,
            order,
            "圖太大，點我下載",
            height,
            move |_, _, cx| grid.update(cx, |grid, cx| grid.load_large_picture(&address, cx)),
        ),
    };
    Some(element)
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

fn notice(
    id: &'static str,
    order: usize,
    text: &'static str,
    height: Pixels,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .w_full()
        .h(height)
        .flex()
        .justify_center()
        .child(
            div()
                .id((id, order))
                .debug_selector(move || id.to_owned())
                .h(height)
                .px_2()
                .flex()
                .items_center()
                .text_size(height * 0.6)
                .line_height(height)
                .font_family(bundled_font::FAMILY)
                .text_color(rgba(TEXT))
                .bg(rgba(NOTICE_BACKGROUND))
                .cursor_pointer()
                .block_mouse_except_scroll()
                .child(text)
                .on_click(on_click),
        )
        .into_any_element()
}

pub fn zoomed_picture(
    image: Option<Arc<RenderImage>>,
    height_above: Pixels,
    grid: Entity<GridView>,
    window: &Window,
) -> impl IntoElement {
    let size = window.viewport_size();
    let mut cover = div()
        .id(ZOOMED_PICTURE)
        .debug_selector(|| ZOOMED_PICTURE.to_owned())
        .w(size.width)
        .h(size.height)
        .pt(height_above)
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(AROUND_A_ZOOMED_PICTURE))
        .occlude()
        .on_click(move |_, _, cx| grid.update(cx, |grid, cx| grid.stop_zooming(cx)));
    if let Some(image) = image {
        let drawn = image.size(0);
        let scale = window.scale_factor();
        let side = |device: gpui::DevicePixels| px(f32::from(px(i32::from(device) as f32)) / scale);
        cover = cover.child(
            img(image)
                .id("zoomed-image")
                .object_fit(gpui::ObjectFit::Contain)
                .w(side(drawn.width).min(size.width))
                .h(side(drawn.height).min(size.height - height_above)),
        );
    }
    deferred(anchored().position(point(px(0.0), px(0.0))).child(cover)).with_priority(1)
}
