use std::{sync::Arc, time::Duration};

use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, Div, Entity, FontWeight, Hsla,
    InteractiveElement, IntoElement, MouseButton, ObjectFit, ParentElement, PathBuilder, Pixels,
    RenderImage, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, canvas,
    div, img, point, prelude::FluentBuilder, px, relative, rgb, rgba, size, svg,
};
use gpui_kit::{
    assets::IconName,
    component::{ActiveTheme, Colorize},
};

use crate::{
    grid_placement::GridPlacement,
    grid_view::GridView,
    paint_plan::PixelRect,
    picture_element::{Shown, lit, outline_lit_with, play_icon},
    picture_size::PictureSize,
    x_post::{MediaKind, length_as_told, views_as_told},
    x_post_card::{Corners, FONT, Tile, XPostCard},
};

pub const POST: &str = "x-post";
pub const POST_PICTURE: &str = "x-post-picture";
pub const POST_AVATAR: &str = "x-post-avatar";
pub const LEADS_TO_THE_POST: &str = "x-post-leads-to-the-post";
pub const LENGTH_OF_A_VIDEO: &str = "x-post-video-length";

const ON_A_PICTURE: u32 = 0xff_ffff;
const OVER_A_PICTURE: u32 = 0x0000_00b0;
const SURFACE_LEFT_AT_REST: f32 = 0.5;
const NO_PICTURE_YET: f32 = 0.2;
const TIME_TO_FADE_IN: Duration = Duration::from_millis(150);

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
    pub fn into_element(
        self,
        in_sight: Bounds<Pixels>,
        grid: Entity<GridView>,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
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
        let font_size = px(card.font_size) * (length(1) / px(1.0));
        let small = font_size * 0.88;
        let theme = cx.theme();
        let under_the_mouse = theme.secondary;
        let group = SharedString::from(format!("{POST}-{order}"));
        let on_the_page = at(card.outline, placement);
        let outline = Bounds {
            origin: bounds.origin + point(length(card.outline.x), length(card.outline.y)),
            size: size(length(card.outline.width), length(card.outline.height)),
        };
        let is_under_the_mouse = !window.last_input_was_keyboard()
            && outline
                .intersect(&in_sight)
                .contains(&window.mouse_position());
        let mut content = on_the_page
            .id((POST, order))
            .debug_selector(|| POST.to_owned())
            .bg(theme
                .secondary
                .mix_oklab(theme.background, SURFACE_LEFT_AT_REST))
            .group(group.clone())
            .hover(|card| card.bg(under_the_mouse))
            .rounded(theme.radius_lg)
            .font_family(FONT)
            .text_size(font_size)
            .text_color(theme.foreground)
            .cursor_pointer()
            .block_mouse_except_scroll()
            .on_click(move |_, _, cx| cx.open_url(&address))
            .child(avatar_of(&card, avatar, placement, cx))
            .child(names_of(&card, small, placement, cx))
            .child(logo(&card, placement, theme.foreground));
        for (index, line) in card.lines.iter().enumerate() {
            let place = PixelRect {
                y: card.first_line.y + index as i32 * card.first_line.height,
                ..card.first_line
            };
            content = content.child(
                at(place, placement)
                    .line_height(length(place.height))
                    .whitespace_nowrap()
                    .child(line.clone()),
            );
        }
        let radius = match card.size {
            PictureSize::Small => theme.radius_tokens().sm,
            _ => theme.radius,
        };
        for (index, (tile, shown)) in card.tiles.iter().zip(tiles).enumerate() {
            content = content.child(tile_element(
                index, tile, shown, radius, placement, &grid, cx,
            ));
        }
        let footer = card.footer.map(|place| {
            footer(
                &card,
                at(place, placement),
                small,
                &group,
                is_under_the_mouse,
                cx,
            )
        });
        div()
            .id(("around-an-x-post", order))
            .relative()
            .w(bounds.size.width)
            .h(bounds.size.height)
            .child(
                content.children(footer).child(
                    outline_lit_with(&group, cx)
                        .border_1()
                        .rounded(theme.radius_lg),
                ),
            )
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
    cx: &App,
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
            .bg(cx.theme().muted_foreground.opacity(NO_PICTURE_YET))
            .flex()
            .items_center()
            .justify_center()
            .children(card.post.author.chars().next().map(String::from)),
    }
}

fn names_of(
    card: &XPostCard,
    small: Pixels,
    placement: GridPlacement,
    cx: &App,
) -> impl IntoElement {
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
                .bg(cx.theme().blue)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(IconName::Check.path())
                        .size(badge * 0.7)
                        .text_color(cx.theme().foreground),
                ),
        );
    }
    at(card.names, placement)
        .flex()
        .flex_col()
        .justify_center()
        .line_height(relative(1.25))
        .child(author)
        .child(
            div()
                .text_size(small)
                .text_color(cx.theme().muted_foreground)
                .whitespace_nowrap()
                .child(format!("@{}", card.post.handle)),
        )
}

fn logo(card: &XPostCard, placement: GridPlacement, color: Hsla) -> impl IntoElement {
    let place = PixelRect {
        x: card.outline.width - card.padding - card.logo,
        y: card.padding,
        width: card.logo,
        height: card.logo,
    };
    let shapes = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let scale = bounds.size.width / LOGO_SIDE;
            let corner =
                |(x, y): (f32, f32)| point(bounds.left() + scale * x, bounds.top() + scale * y);
            let mut path = PathBuilder::fill();
            let outside = LOGO_OUTSIDE.iter().chain([&LOGO_LAST_CORNER]);
            path.add_polygon(&outside.copied().map(corner).collect::<Vec<_>>(), true);
            path.add_polygon(&LOGO_INSIDE.map(corner), true);
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    );
    at(place, placement).child(shapes.size_full())
}

fn tile_element(
    index: usize,
    tile: &Tile,
    shown: Shown,
    radius: Pixels,
    placement: GridPlacement,
    grid: &Entity<GridView>,
    cx: &App,
) -> AnyElement {
    let row = placement.length(placement.metrics.line_height);
    let place = rounded(at(tile.place, placement), tile.corners, radius)
        .bg(cx.theme().muted_foreground.opacity(NO_PICTURE_YET))
        .overflow_hidden();
    let group = SharedString::from(format!("{POST_PICTURE}-{index}"));
    let outline = rounded(outline_lit_with(&group, cx), tile.corners, radius);
    let outline = edges_outside(outline, tile.corners);
    let lit_outline = lit(cx.theme().border, cx);
    let outline = outline.group_hover(group.clone(), |outline| {
        outline.border_1().border_color(lit_outline)
    });
    let image = match shown {
        Shown::Notice(why) => {
            let place = place.group(group).child(outline);
            return why.over_a_tile(place, index, tile.picture.clone(), grid.clone(), cx);
        }
        Shown::Picture(image) => Some(image),
        Shown::Nothing => None,
    };
    let place = place
        .id((POST_PICTURE, index))
        .debug_selector(|| POST_PICTURE.to_owned())
        .group(group)
        .children(image.map(|image| {
            let picture = img(image)
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .object_fit(ObjectFit::Cover);
            rounded(picture, tile.corners, radius)
        }));
    match tile.kind {
        MediaKind::Photo => {
            let (address, grid) = (tile.picture.clone(), grid.clone());
            place
                .cursor_default()
                .child(outline)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| {
                    grid.update(cx, |grid, cx| grid.zoom(&address, window, cx));
                })
        }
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
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(rgb(ON_A_PICTURE))
                    .text_size(row * 0.55)
                    .line_height(row * 0.8)
                    .child(length_as_told(length))
            }))
            .child(outline),
    }
    .into_any_element()
}

fn edges_outside(outline: Div, corners: Corners) -> Div {
    let Corners {
        top_left,
        top_right,
        bottom_left,
        bottom_right,
    } = corners;
    outline
        .when(top_left || top_right, |outline| outline.border_t_1())
        .when(bottom_left || bottom_right, |outline| outline.border_b_1())
        .when(top_left || bottom_left, |outline| outline.border_l_1())
        .when(top_right || bottom_right, |outline| outline.border_r_1())
}

fn rounded<E: Styled>(element: E, corners: Corners, radius: Pixels) -> E {
    let side = |is_rounded: bool| if is_rounded { radius } else { px(0.0) };
    element
        .rounded_tl(side(corners.top_left))
        .rounded_tr(side(corners.top_right))
        .rounded_bl(side(corners.bottom_left))
        .rounded_br(side(corners.bottom_right))
}

fn footer(
    card: &XPostCard,
    place: Div,
    small: Pixels,
    group: &SharedString,
    is_under_the_mouse: bool,
    cx: &App,
) -> impl IntoElement {
    let mut told = div()
        .flex_none()
        .flex()
        .items_center()
        .children(card.posted_at.clone());
    if let Some(views) = card.post.views {
        if card.posted_at.is_some() {
            told = told.child(div().px(small * 0.3).child("·"));
        }
        told = told
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_color(cx.theme().foreground)
                    .child(views_as_told(views)),
            )
            .child(div().pl(small * 0.3).child("瀏覽"));
    }
    place
        .flex()
        .items_center()
        .gap_2()
        .text_size(small)
        .text_color(cx.theme().muted_foreground)
        .whitespace_nowrap()
        .child(told)
        .when(is_under_the_mouse, |footer| {
            footer.child(
                div()
                    .debug_selector(|| LEADS_TO_THE_POST.to_owned())
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .justify_end()
                    .invisible()
                    .group_hover(group.clone(), |told| told.visible())
                    .text_color(cx.theme().foreground)
                    .child("在 X 開啟 ↗")
                    .with_animation(
                        LEADS_TO_THE_POST,
                        Animation::new(TIME_TO_FADE_IN),
                        |told, shown| told.opacity(shown),
                    ),
            )
        })
}
