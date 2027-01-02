use std::sync::Arc;

use gpui::{Font, FontWeight, LineFragment, TextSystem, TruncateFrom, font, px};
use jiff::tz::TimeZone;

use crate::{
    paint_plan::{CellMetrics, PixelRect},
    picture_address::PictureAddress,
    picture_size::{PictureSize, PixelSize},
    x_post::{Media, MediaKind, XPost, posted_at_as_told},
};

#[cfg(windows)]
pub const FONT: &str = "Microsoft JhengHei UI";
#[cfg(not(windows))]
pub const FONT: &str = "PingFang TC";

const ELLIPSIS: &str = "…";
const MOST_CHARACTERS_MEASURED: usize = 2000;
const ROWS_AROUND_THE_CARD: f32 = 0.3;
const GAP: f32 = 0.31;
const BETWEEN_PICTURES: f32 = 0.08;
const AVATAR: f32 = 1.54;
const LINE: f32 = 0.92;
const TEXT: f32 = 0.66;
const BADGE: f32 = 0.7;
const LOGO: f32 = 0.75;

struct Shape {
    columns: i32,
    most_lines: usize,
    text_scale: f32,
    padding: f32,
}

impl Shape {
    fn of(size: PictureSize) -> Option<Self> {
        match size {
            PictureSize::Normal => Some(Self {
                columns: 44,
                most_lines: 10,
                text_scale: 1.0,
                padding: 0.62,
            }),
            PictureSize::Small => Some(Self {
                columns: 32,
                most_lines: 6,
                text_scale: 0.88,
                padding: 0.46,
            }),
            PictureSize::Off => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Tile {
    pub picture: PictureAddress,
    pub kind: MediaKind,
    pub place: PixelRect,
    pub room: PixelSize,
    pub corners: Corners,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Corners {
    pub top_left: bool,
    pub top_right: bool,
    pub bottom_left: bool,
    pub bottom_right: bool,
}

#[derive(Clone, Debug)]
pub struct XPostCard {
    pub post: Arc<XPost>,
    pub size: PictureSize,
    pub rows: usize,
    pub outline: PixelRect,
    pub padding: i32,
    pub avatar: PixelRect,
    pub names: PixelRect,
    pub badge: i32,
    pub logo: i32,
    pub author: String,
    pub lines: Vec<String>,
    pub first_line: PixelRect,
    pub font_size: f32,
    pub tiles: Vec<Tile>,
    pub footer: Option<PixelRect>,
    pub posted_at: Option<String>,
}

impl XPostCard {
    pub fn laid_out(
        post: &Arc<XPost>,
        size: PictureSize,
        metrics: CellMetrics,
        text_system: &Arc<TextSystem>,
    ) -> Option<Self> {
        let shape = Shape::of(size)?;
        let row = metrics.line_height as f32;
        let rows_high = |rows: f32| (rows * row).round() as i32;
        let text_high = |rows: f32| rows_high(rows * shape.text_scale);
        let width = shape.columns * metrics.cell_width;
        let (padding, gap) = (rows_high(shape.padding), rows_high(GAP));
        let inner = (width - 2 * padding).max(1);
        let (line, font_size) = (text_high(LINE), text_high(TEXT) as f32);
        let (badge, logo) = (text_high(BADGE), text_high(LOGO));

        let mut below = padding;
        let avatar = PixelRect {
            x: padding,
            y: below,
            width: text_high(AVATAR),
            height: text_high(AVATAR),
        };
        below += avatar.height + gap;
        let names = PixelRect {
            x: avatar.x + avatar.width + gap,
            width: inner - avatar.width - 2 * gap - logo,
            ..avatar
        };
        let room_for_the_author = names.width - gap - badge;
        let author = Measured::new(text_system, bold(), font_size)
            .cut(&post.author, room_for_the_author as f32);
        let lines = Measured::new(text_system, font(FONT), font_size).lines(
            &post.text,
            inner as f32,
            shape.most_lines,
        );
        let first_line = PixelRect {
            x: padding,
            y: below,
            width: inner,
            height: line,
        };
        if !lines.is_empty() {
            below += line * lines.len() as i32 + gap;
        }
        let most_height = size.most_room(metrics)?.height as i32;
        let gap_between = rows_high(BETWEEN_PICTURES).max(1);
        let mut tiles = tiles_of(&post.media, inner, most_height, gap_between);
        for tile in &mut tiles {
            tile.place.x += padding;
            tile.place.y += below;
        }
        if let Some(tile) = tiles.last() {
            below = tile.place.y + tile.place.height + gap;
        }
        let footer = PixelRect {
            x: padding,
            y: below,
            width: inner,
            height: line,
        };
        let posted_at = post
            .posted_at
            .map(|at| posted_at_as_told(at, TimeZone::system()));
        let has_a_footer = posted_at.is_some() || post.views.is_some();
        below += if has_a_footer {
            line + padding
        } else {
            padding - gap
        };

        let rows = (below as f32 / row + ROWS_AROUND_THE_CARD).ceil() as usize;
        let outline = PixelRect {
            x: (metrics.grid_width() - width) / 2,
            y: (rows as i32 * metrics.line_height - below) / 2,
            width,
            height: below,
        };
        Some(Self {
            post: post.clone(),
            size,
            rows,
            outline,
            padding,
            avatar,
            names,
            badge,
            logo,
            author,
            lines,
            first_line,
            font_size,
            tiles,
            footer: has_a_footer.then_some(footer),
            posted_at,
        })
    }

    pub fn pictures(&self) -> impl Iterator<Item = (PictureAddress, PixelSize)> + '_ {
        let avatar = self.post.avatar.clone().map(|address| {
            let side = PixelSize {
                width: self.avatar.width as u32,
                height: self.avatar.height as u32,
            };
            (address, side)
        });
        let tiles = self
            .tiles
            .iter()
            .map(|tile| (tile.picture.clone(), tile.room));
        avatar.into_iter().chain(tiles)
    }
}

pub fn bold() -> Font {
    Font {
        weight: FontWeight::BOLD,
        ..font(FONT)
    }
}

fn tiles_of(media: &[Media], width: i32, most_height: i32, gap: i32) -> Vec<Tile> {
    let tile = |media: &Media, place: PixelRect, corners| Tile {
        picture: media.picture.clone(),
        kind: media.kind,
        place,
        room: media.size.scaled_to_cover(PixelSize {
            width: place.width as u32,
            height: place.height as u32,
        }),
        corners,
    };
    if let [only] = media {
        let room = PixelSize {
            width: width as u32,
            height: most_height as u32,
        };
        let size = match only.kind {
            MediaKind::Photo => only.size.fitted_into(room),
            MediaKind::Video { .. } => {
                let whole_width = only.size.fitted_into(PixelSize {
                    height: u32::MAX,
                    ..room
                });
                PixelSize {
                    width: room.width,
                    height: whole_width.height.min(room.height),
                }
            }
        };
        let place = PixelRect {
            x: 0,
            y: 0,
            width: size.width as i32,
            height: size.height as i32,
        };
        let all = Corners {
            top_left: true,
            top_right: true,
            bottom_left: true,
            bottom_right: true,
        };
        return vec![tile(only, place, all)];
    }
    let half = (width - gap) / 2;
    let height = half * 3 / 4;
    media
        .iter()
        .enumerate()
        .map(|(index, one)| {
            let (row, is_right) = (index / 2, index % 2 == 1);
            let is_last_row = row == (media.len() - 1) / 2;
            let is_alone = is_last_row && !is_right && index + 1 == media.len();
            let place = PixelRect {
                x: if is_right { width - half } else { 0 },
                y: row as i32 * (height + gap),
                width: if is_alone { width } else { half },
                height,
            };
            let corners = Corners {
                top_left: row == 0 && !is_right,
                top_right: row == 0 && is_right,
                bottom_left: is_last_row && !is_right,
                bottom_right: is_last_row && (is_right || is_alone),
            };
            tile(one, place, corners)
        })
        .collect()
}

struct Measured<'a> {
    text_system: &'a Arc<TextSystem>,
    font: Font,
    size: f32,
}

impl<'a> Measured<'a> {
    fn new(text_system: &'a Arc<TextSystem>, font: Font, size: f32) -> Self {
        Self {
            text_system,
            font,
            size,
        }
    }

    fn cut(&self, line: &str, width: f32) -> String {
        let mut wrapper = self
            .text_system
            .line_wrapper(self.font.clone(), px(self.size));
        let cut = wrapper.truncation_range(line, px(width.max(1.0)), ELLIPSIS, TruncateFrom::End);
        match cut {
            Some(range) => format!("{}{ELLIPSIS}", &line[..range.start]),
            None => line.to_owned(),
        }
    }

    fn lines(&self, text: &str, width: f32, most: usize) -> Vec<String> {
        let measured = match text.char_indices().nth(MOST_CHARACTERS_MEASURED) {
            Some((end, _)) => &text[..end],
            None => text,
        };
        let mut wrapper = self
            .text_system
            .line_wrapper(self.font.clone(), px(self.size));
        let mut lines = Vec::new();
        for paragraph in measured.lines() {
            let fragments = [LineFragment::text(paragraph)];
            let ends: Vec<_> = wrapper
                .wrap_line(&fragments, px(width), gpui::IndentAdjustment::NoIndent)
                .map(|boundary| boundary.ix)
                .chain([paragraph.len()])
                .collect();
            let mut start = 0;
            for end in ends {
                lines.push(paragraph[start..end].trim_end().to_owned());
                start = end;
            }
            if lines.len() > most {
                break;
            }
        }
        drop(wrapper);
        if lines.len() > most {
            lines.truncate(most);
            if let Some(last) = lines.last_mut() {
                *last = self.cut(&format!("{last}{ELLIPSIS}"), width);
            }
        }
        lines
    }
}
