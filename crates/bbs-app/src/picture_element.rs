use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Entity, InteractiveElement, IntoElement, ParentElement,
    Pixels, RenderImage, StatefulInteractiveElement, Styled, StyledImage, Window, anchored,
    deferred, div, img, point, px, rgba,
};

use crate::{bundled_font, grid_view::GridView, picture_address::PictureAddress};

pub const PICTURE: &str = "picture";
pub const ZOOM_BUTTON: &str = "zoom-picture";
pub const TRY_AGAIN: &str = "try-picture-again";
pub const LOAD_ANYWAY: &str = "load-large-picture";
pub const FAR_TOO_LARGE: &str = "picture-far-too-large";
pub const ZOOMED_PICTURE: &str = "zoomed-picture";

const ON_A_PICTURE: u32 = 0x0000_00b0;
const NOTICE_BACKGROUND: u32 = 0x3030_30ff;
const AROUND_A_ZOOMED_PICTURE: u32 = 0x0000_00e0;
const TEXT: u32 = 0xffff_ffff;
const SMALL_TEXT: f32 = 12.0;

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
    pub address: PictureAddress,
    pub bounds: Bounds<Pixels>,
    pub shown: Shown,
}

impl PlacedPicture {
    pub fn into_element(self, grid: Entity<GridView>) -> Option<AnyElement> {
        let size = self.bounds.size;
        let room = div().w(size.width).h(size.height);
        let address = self.address;
        let element = match self.shown {
            Shown::Nothing => return None,
            Shown::Picture { image, percent } => room
                .debug_selector(|| PICTURE.to_owned())
                .relative()
                .text_size(px(SMALL_TEXT))
                .font_family(bundled_font::FAMILY)
                .text_color(rgba(TEXT))
                .child(img(image).id((PICTURE, self.order)).size_full())
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .px_1()
                        .bg(rgba(ON_A_PICTURE))
                        .child(format!("{percent}%")),
                )
                .child(
                    div()
                        .id((ZOOM_BUTTON, self.order))
                        .debug_selector(|| ZOOM_BUTTON.to_owned())
                        .absolute()
                        .top_0()
                        .right_0()
                        .px_1()
                        .bg(rgba(ON_A_PICTURE))
                        .cursor_pointer()
                        .block_mouse_except_scroll()
                        .child("放大")
                        .on_click(move |_, window, cx| {
                            grid.update(cx, |grid, cx| grid.zoom(&address, window, cx));
                        }),
                )
                .into_any_element(),
            Shown::FarTooLarge => notice(
                FAR_TOO_LARGE,
                self.order,
                "圖太大，開不了",
                size.height,
                |_, _, _| {},
            ),
            Shown::Broken => notice(
                TRY_AGAIN,
                self.order,
                "開不了，點我重試",
                size.height,
                {
                    move |_, _, cx| grid.update(cx, |grid, cx| grid.try_picture_again(&address, cx))
                },
            ),
            Shown::TooLarge => notice(
                LOAD_ANYWAY,
                self.order,
                "圖太大，點我下載",
                size.height,
                {
                    move |_, _, cx| {
                        grid.update(cx, |grid, cx| grid.load_large_picture(&address, cx))
                    }
                },
            ),
        };
        Some(element)
    }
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
