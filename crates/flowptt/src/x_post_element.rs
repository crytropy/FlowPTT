use std::sync::Arc;

use gpui::{
    AnyElement, Bounds, Div, Entity, FontWeight, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, PathBuilder, Pixels, RenderImage, StatefulInteractiveElement, Styled,
    StyledImage, canvas, div, img, point, px, relative, rgb, rgba, svg,
};
use gpui_kit::assets::IconName;

use crate::{
    grid_placement::GridPlacement,
    grid_view::GridView,
    paint_plan::PixelRect,
    picture_address::PictureAddress,
    picture_element::{Shown, ZOOM_BUTTON, notice_about, play_icon},
    x_post::{MediaKind, length_as_told, views_as_told},
    x_post_card::{Corners, FONT, Tile, XPostCard},
};

pub const POST: &str = "x-post";
pub const POST_LINE: &str = "x-post-line";
pub const POST_PICTURE: &str = "x-post-picture";
pub const POST_AVATAR: &str = "x-post-avatar";
pub const LENGTH_OF_A_VIDEO: &str = "x-post-video-length";

const BACKGROUND: u32 = 0x00_0000;
const UNDER_THE_MOUSE: u32 = 0x0b_0c0d;
const OUTLINE: u32 = 0x2f_3336;
const TEXT: u32 = 0xe7_e9ea;
const DIM: u32 = 0x71_767b;
const BLUE: u32 = 0x1d_9bf0;
const NO_PICTURE_YET: u32 = 0x16_181c;
const OVER_A_PICTURE: u32 = 0x0000_00b0;
const ROUNDING: f32 = 0.6;

const LOGO_SIDE: f32 = 24.0;
const LOGO_OUTSIDE: [(f32, f32); 11] = [
    (18.244, 2.25),
    (21.552, 2.25),
    (14.325, 10.51),
    (22.827, 21.75),
    (16.17, 21.75),
    (10.956, 14.933),
    (4.99, 21.75),
    (1.68, 21.75),
    (9.41, 12.915),
    (1.254, 2.25),
    (8.08, 2.25),
];
const LOGO_LAST_CORNER: (f32, f32) = (12.793, 8.481);
const LOGO_INSIDE: [(f32, f32); 4] = [
    (17.083, 19.77),
    (18.916, 19.77),
    (7.084, 4.126),
    (5.117, 4.126),
];

pub struct PlacedPost {
    pub order: usize,
    pub address: String,
    pub card: Arc<XPostCard>,
    pub placement: GridPlacement,
    pub bounds: Bounds<Pixels>,
    pub avatar: Option<Arc<RenderImage>>,
    pub tiles: Vec<Shown>,
}

impl PlacedPost {
    pub fn into_element(self, grid: Entity<GridView>) -> AnyElement {
        let Self {
            order,
            address,
            card,
            placement,
            bounds,
            avatar,
            tiles,
        } = self;
        let length = |device: i32| placement.length(device);
        let row = length(placement.metrics.line_height);
        let font_size = px(card.font_size) * (length(1) / px(1.0));
        let small = font_size * 0.88;
        let mut content = at(card.outline, placement)
            .id((POST, order))
            .debug_selector(|| POST.to_owned())
            .bg(rgb(BACKGROUND))
            .hover(|card| card.bg(rgb(UNDER_THE_MOUSE)))
            .border_1()
            .border_color(rgb(OUTLINE))
            .rounded(row * ROUNDING)
            .font_family(FONT)
            .text_size(font_size)
            .text_color(rgb(TEXT))
            .cursor_pointer()
            .block_mouse_except_scroll()
            .on_click(move |_, _, cx| cx.open_url(&address))
            .child(avatar_of(&card, avatar, placement))
            .child(names_of(&card, small, placement))
            .child(logo(&card, placement));
        for (index, line) in card.lines.iter().enumerate() {
            let place = PixelRect {
                y: card.first_line.y + index as i32 * card.first_line.height,
                ..card.first_line
            };
            content = content.child(
                at(place, placement)
                    .debug_selector(|| POST_LINE.to_owned())
                    .line_height(length(place.height))
                    .whitespace_nowrap()
                    .child(line.clone()),
            );
        }
        for (index, (tile, shown)) in card.tiles.iter().zip(tiles).enumerate() {
            content = content.child(tile_element(index, tile, shown, placement, &grid));
        }
        div()
            .id(("around-an-x-post", order))
            .relative()
            .w(bounds.size.width)
            .h(bounds.size.height)
            .child(content.child(footer(&card, small, placement)))
            .into_any_element()
    }
}

fn at(place: PixelRect, placement: GridPlacement) -> Div {
    div()
        .absolute()
        .left(placement.length(place.x))
        .top(placement.length(place.y))
        .w(placement.length(place.width))
        .h(placement.length(place.height))
}

fn avatar_of(
    card: &XPostCard,
    avatar: Option<Arc<RenderImage>>,
    placement: GridPlacement,
) -> impl IntoElement {
    let place = at(card.avatar, placement)
        .debug_selector(|| POST_AVATAR.to_owned())
        .rounded_full()
        .overflow_hidden();
    match avatar {
        Some(avatar) => place.child(
            img(avatar)
                .size_full()
                .rounded_full()
                .object_fit(ObjectFit::Cover),
        ),
        None => place
            .bg(rgb(OUTLINE))
            .flex()
            .items_center()
            .justify_center()
            .children(card.post.author.chars().next().map(String::from)),
    }
}

fn names_of(card: &XPostCard, small: Pixels, placement: GridPlacement) -> impl IntoElement {
    let badge = placement.length(card.badge);
    let gap = badge * 0.3;
    let mut author = div()
        .flex()
        .items_center()
        .gap(gap)
        .whitespace_nowrap()
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .child(card.author.clone()),
        );
    if card.post.is_verified {
        author = author.child(
            div()
                .flex_none()
                .size(badge)
                .rounded_full()
                .bg(rgb(BLUE))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(IconName::Check.path())
                        .size(badge * 0.7)
                        .text_color(rgb(0xff_ffff)),
                ),
        );
    }
    let left = card.avatar.x + card.avatar.width + card.padding * 3 / 5;
    let place = PixelRect {
        x: left,
        width: card.outline.width - left - card.padding,
        ..card.avatar
    };
    at(place, placement)
        .flex()
        .flex_col()
        .justify_center()
        .line_height(relative(1.25))
        .child(author)
        .child(
            div()
                .text_size(small)
                .text_color(rgb(DIM))
                .whitespace_nowrap()
                .child(format!("@{}", card.post.handle)),
        )
}

fn logo(card: &XPostCard, placement: GridPlacement) -> impl IntoElement {
    let place = PixelRect {
        x: card.outline.width - card.padding - card.logo,
        y: card.padding,
        width: card.logo,
        height: card.logo,
    };
    let shapes = canvas(
        |_, _, _| (),
        |bounds, (), window, _| {
            let scale = bounds.size.width / LOGO_SIDE;
            let corner =
                |(x, y): (f32, f32)| point(bounds.left() + scale * x, bounds.top() + scale * y);
            let outside = LOGO_OUTSIDE.iter().chain([&LOGO_LAST_CORNER]);
            let shapes: [(Vec<_>, u32); 2] = [
                (outside.copied().map(corner).collect(), TEXT),
                (LOGO_INSIDE.map(corner).to_vec(), BACKGROUND),
            ];
            for (corners, color) in shapes {
                let mut path = PathBuilder::fill();
                path.move_to(corners[0]);
                for corner in &corners[1..] {
                    path.line_to(*corner);
                }
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, rgb(color));
                }
            }
        },
    );
    at(place, placement).child(shapes.size_full())
}

fn tile_element(
    index: usize,
    tile: &Tile,
    shown: Shown,
    placement: GridPlacement,
    grid: &Entity<GridView>,
) -> AnyElement {
    let row = placement.length(placement.metrics.line_height);
    let place = rounded(at(tile.place, placement), tile.corners, row * ROUNDING)
        .debug_selector(|| POST_PICTURE.to_owned())
        .bg(rgb(NO_PICTURE_YET))
        .overflow_hidden();
    let is_a_photo = tile.kind == MediaKind::Photo;
    let place = match shown {
        Shown::Picture { image, .. } => {
            let picture = img(image)
                .absolute()
                .top_0()
                .left_0()
                .w(placement.length(tile.place.width))
                .h(placement.length(tile.place.height))
                .object_fit(ObjectFit::Cover);
            let place = place.child(rounded(picture, tile.corners, row * ROUNDING));
            if is_a_photo {
                place.child(zoom_button(index, &tile.picture, row, grid))
            } else {
                place
            }
        }
        Shown::Nothing => place,
        other => {
            let told = notice_about(&other, index, &tile.picture, row, grid.clone());
            place.flex().items_center().children(told)
        }
    };
    match tile.kind {
        MediaKind::Photo => place
            .id(("x-post-photo", index))
            .cursor_default()
            .block_mouse_except_scroll()
            .into_any_element(),
        MediaKind::Video { length } => place
            .child(play_icon(row))
            .children(length.map(|length| {
                div()
                    .debug_selector(|| LENGTH_OF_A_VIDEO.to_owned())
                    .absolute()
                    .right(row * 0.25)
                    .bottom(row * 0.25)
                    .px(row * 0.2)
                    .rounded(row * 0.15)
                    .bg(rgba(OVER_A_PICTURE))
                    .text_size(row * 0.55)
                    .line_height(row * 0.8)
                    .child(length_as_told(length))
            }))
            .into_any_element(),
    }
}

fn zoom_button(
    index: usize,
    address: &PictureAddress,
    row: Pixels,
    grid: &Entity<GridView>,
) -> impl IntoElement {
    let (address, grid) = (address.clone(), grid.clone());
    div()
        .id((ZOOM_BUTTON, index))
        .debug_selector(|| ZOOM_BUTTON.to_owned())
        .absolute()
        .top(row * 0.25)
        .right(row * 0.25)
        .size(row)
        .rounded_full()
        .bg(rgba(OVER_A_PICTURE))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .block_mouse_except_scroll()
        .child(
            svg()
                .path(IconName::ZoomIn.path())
                .size(row * 0.65)
                .text_color(rgb(0xff_ffff)),
        )
        .on_click(move |_, window, cx| {
            grid.update(cx, |grid, cx| grid.zoom(&address, window, cx));
        })
}

fn rounded<E: Styled>(element: E, corners: Corners, radius: Pixels) -> E {
    let side = |is_rounded: bool| if is_rounded { radius } else { px(0.0) };
    element
        .rounded_tl(side(corners.top_left))
        .rounded_tr(side(corners.top_right))
        .rounded_bl(side(corners.bottom_left))
        .rounded_br(side(corners.bottom_right))
}

fn footer(card: &XPostCard, small: Pixels, placement: GridPlacement) -> impl IntoElement {
    let mut footer = at(card.footer, placement)
        .flex()
        .items_center()
        .text_size(small)
        .text_color(rgb(DIM))
        .whitespace_nowrap()
        .children(card.posted_at.clone());
    if let Some(views) = card.post.views {
        if card.posted_at.is_some() {
            footer = footer.child(div().px(small * 0.3).child("·"));
        }
        footer = footer
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(TEXT))
                    .child(views_as_told(views)),
            )
            .child(div().pl(small * 0.3).child("瀏覽"));
    }
    footer
}
