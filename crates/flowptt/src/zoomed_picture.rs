use std::sync::Arc;

use gpui::{
    App, Entity, InteractiveElement, IntoElement, ObjectFit, ParentElement, Pixels, Rems,
    RenderImage, Size, StatefulInteractiveElement, Styled, StyledImage, Window, anchored, deferred,
    div, img, point, prelude::FluentBuilder, px, rems, size,
};
use gpui_kit::{
    assets::IconName,
    component::{
        ActiveTheme, Icon, Sizable,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        spinner::Spinner,
    },
};

use crate::{
    download::ListedAddress,
    grid_view::GridView,
    picture_address::PictureAddress,
    picture_element::{copy_address, has_room_for_an_outline},
    picture_size::PixelSize,
};

pub const ZOOMED_PICTURE: &str = "zoomed-picture";
pub const ZOOMED_IMAGE: &str = "zoomed-image";
pub const DECODING: &str = "decoding-the-zoomed-picture";
pub const ZOOMED_BAR: &str = "bar-of-the-zoomed-picture";
pub const COPY_ZOOMED_ADDRESS: &str = "copy-address-of-the-zoomed-picture";
pub const OPEN_ZOOMED_IN_BROWSER: &str = "open-zoomed-picture-in-browser";
pub const STOP_ZOOMING: &str = "close-the-zoomed-picture";

const AROUND_THE_PICTURE: Rems = rems(1.5);
const BELOW_THE_PICTURE: Rems = rems(4.5);
const ROOM_FOR_THE_LABELS: Rems = rems(30.0);
const BACKDROP_OPACITY: f32 = 0.9;
const BAR_OPACITY: f32 = 0.95;

#[derive(Clone)]
pub(crate) struct ZoomedPicture {
    pub(crate) address: PictureAddress,
    pub(crate) original: PixelSize,
    pub(crate) image: Option<Arc<RenderImage>>,
}

pub(crate) fn room_for_the_picture(height_above: Pixels, window: &Window) -> PixelSize {
    let Size { width, height } = window.viewport_size();
    let around = AROUND_THE_PICTURE.to_pixels(window.rem_size());
    let below = BELOW_THE_PICTURE.to_pixels(window.rem_size());
    let device = |length: Pixels| (f32::from(length) * window.scale_factor()).max(1.0) as u32;
    PixelSize {
        width: device(width - around * 2.0),
        height: device(height - height_above - around - below),
    }
}

impl ZoomedPicture {
    pub(crate) fn into_element(
        self,
        height_above: Pixels,
        grid: Entity<GridView>,
        window: &Window,
        cx: &App,
    ) -> impl IntoElement {
        let viewport = window.viewport_size();
        let close = grid.clone();
        let cover = div()
            .id(ZOOMED_PICTURE)
            .debug_selector(|| ZOOMED_PICTURE.to_owned())
            .relative()
            .w(viewport.width)
            .h(viewport.height - height_above)
            .pt(AROUND_THE_PICTURE)
            .pb(BELOW_THE_PICTURE)
            .px(AROUND_THE_PICTURE)
            .flex()
            .items_center()
            .justify_center()
            .bg(cx.theme().background.opacity(BACKDROP_OPACITY))
            .font_family(cx.theme().font_family.clone())
            .text_sm()
            .text_color(cx.theme().foreground)
            .cursor_default()
            .occlude()
            .on_click(move |_, _, cx| close.update(cx, |grid, cx| grid.stop_zooming(cx)));
        let cover = match self.image.clone() {
            Some(image) => cover
                .child(framed(image, height_above, window, cx))
                .child(self.bar(grid, window, cx)),
            None => cover.child(decoding(cx)),
        };
        deferred(
            anchored()
                .position(point(px(0.0), height_above))
                .child(cover),
        )
        .with_priority(1)
    }

    fn bar(&self, grid: Entity<GridView>, window: &Window, cx: &App) -> impl IntoElement + use<> {
        let told = format!("{} × {}", self.original.width, self.original.height);
        let (copied, opened) = (self.address.clone(), self.address.clone());
        let has_labels =
            window.viewport_size().width >= ROOM_FOR_THE_LABELS.to_pixels(window.rem_size());
        let close = ButtonCustomVariant::new(cx)
            .foreground(cx.theme().danger)
            .hover(cx.theme().accent)
            .active(cx.theme().accent);
        let button = |id: &'static str, icon: IconName, label: &'static str| {
            Button::new(id)
                .debug_selector(move || id.to_owned())
                .ghost()
                .small()
                .icon(Icon::new(icon))
                .map(|button| match has_labels {
                    true => button.label(label),
                    false => button.tooltip(label),
                })
        };
        let line = || div().w_px().h_4().bg(cx.theme().border);
        let bar = div()
            .id(ZOOMED_BAR)
            .debug_selector(|| ZOOMED_BAR.to_owned())
            .h_10()
            .px_2()
            .flex()
            .items_center()
            .map(|bar| if has_labels { bar.gap_2() } else { bar.gap_1() })
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover.opacity(BAR_OPACITY))
            .shadow_lg()
            .whitespace_nowrap()
            .occlude()
            .child(
                div()
                    .when(has_labels, |size| size.px_2())
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(cx.theme().muted_foreground)
                    .map(|size| {
                        let selector = told.clone();
                        size.debug_selector(move || selector).child(told)
                    }),
            )
            .child(line())
            .child(
                button(COPY_ZOOMED_ADDRESS, IconName::Copy, "複製網址")
                    .on_click(move |_, _, cx| copy_address(&copied, cx)),
            )
            .child(
                button(OPEN_ZOOMED_IN_BROWSER, IconName::ExternalLink, "瀏覽器開啟")
                    .on_click(move |_, _, cx| cx.open_url(opened.as_str())),
            )
            .child(line())
            .child(
                button(STOP_ZOOMING, IconName::Close, "關閉")
                    .custom(close)
                    .on_click(move |_, _, cx| grid.update(cx, |grid, cx| grid.stop_zooming(cx))),
            );
        div()
            .absolute()
            .left_0()
            .bottom_4()
            .w_full()
            .flex()
            .justify_center()
            .child(bar)
    }
}

fn framed(
    image: Arc<RenderImage>,
    height_above: Pixels,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    let drawn = image.size(0);
    let drawn = PixelSize {
        width: i32::from(drawn.width) as u32,
        height: i32::from(drawn.height) as u32,
    };
    let fitted = drawn.shrunk_into(room_for_the_picture(height_above, window));
    let side = |device: u32| px(device as f32 / window.scale_factor());
    let shown = size(side(fitted.width), side(fitted.height));
    let radius = cx.theme().radius;
    div()
        .id("frame-of-the-zoomed-picture")
        .debug_selector(|| ZOOMED_IMAGE.to_owned())
        .relative()
        .flex_none()
        .w(shown.width)
        .h(shown.height)
        .rounded(radius)
        .shadow_lg()
        .occlude()
        .child(
            img(image)
                .id(ZOOMED_IMAGE)
                .object_fit(ObjectFit::Contain)
                .size_full()
                .rounded(radius),
        )
        .when(has_room_for_an_outline(shown), |frame| {
            frame.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded(radius)
                    .border_1()
                    .border_color(cx.theme().border),
            )
        })
}

fn decoding(cx: &App) -> impl IntoElement {
    div()
        .debug_selector(|| DECODING.to_owned())
        .h_10()
        .px_4()
        .flex()
        .items_center()
        .gap_2()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .text_color(cx.theme().muted_foreground)
        .child(Spinner::new().small())
        .child("正在解碼原圖…")
}
