use std::net::Ipv4Addr;

use bbs_screen::{Cell, Color, Glyph};

use crate::article_page::{text_in, without_blanks_at_the_end};

const COLUMN_OF_THE_AUTHOR: usize = 3;
const COLOR_OF_THE_AUTHOR: Color = Color::BrightYellow;
const COLOR_OF_THE_CONTENT: Color = Color::Yellow;
const SHAPE_OF_A_TIME: &str = "00/00 00:00";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentKind {
    Push,
    Boo,
    Arrow,
}

impl CommentKind {
    pub const ALL: [Self; 3] = [Self::Push, Self::Boo, Self::Arrow];

    pub const fn mark(self) -> char {
        match self {
            Self::Push => '推',
            Self::Boo => '噓',
            Self::Arrow => '→',
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub kind: CommentKind,
    pub author: String,
    pub content: String,
    pub time: String,
    pub cells_before_the_time: Vec<Cell>,
    pub cells_of_the_time: Vec<Cell>,
}

pub fn read_comment(row: &[Cell]) -> Option<Comment> {
    let first = row.first()?.glyph;
    let kind = CommentKind::ALL
        .into_iter()
        .find(|kind| first == Glyph::WideLeft(kind.mark()))?;
    let colon = COLUMN_OF_THE_AUTHOR
        + row
            .get(COLUMN_OF_THE_AUTHOR..)?
            .iter()
            .position(|cell| cell.glyph == Glyph::Narrow(':'))?;
    let author = author_in(&row[COLUMN_OF_THE_AUTHOR..colon])?;
    let row = without_blanks_at_the_end(row);
    let start_of_the_time = row.len().checked_sub(SHAPE_OF_A_TIME.len())?;
    if start_of_the_time <= colon {
        return None;
    }
    let time = text_in(&row[start_of_the_time..]);
    if !is_a_time(&time) {
        return None;
    }
    let shown = without_an_origin(without_blanks_at_the_end(&row[..start_of_the_time]));
    Some(Comment {
        kind,
        author,
        content: text_in(shown.get(colon + 1..).unwrap_or_default())
            .trim()
            .to_owned(),
        time,
        cells_before_the_time: shown.to_vec(),
        cells_of_the_time: row[start_of_the_time..].to_vec(),
    })
}

fn author_in(cells: &[Cell]) -> Option<String> {
    let cells = without_blanks_at_the_end(cells);
    let is_a_name = cells.iter().all(|cell| {
        cell.style.visible_foreground() == COLOR_OF_THE_AUTHOR
            && matches!(cell.glyph, Glyph::Narrow(character) if character.is_ascii_alphanumeric())
    });
    (is_a_name && !cells.is_empty()).then(|| text_in(cells))
}

fn is_a_time(text: &str) -> bool {
    text.len() == SHAPE_OF_A_TIME.len()
        && text
            .chars()
            .zip(SHAPE_OF_A_TIME.chars())
            .all(|(character, shape)| match shape {
                '0' => character.is_ascii_digit(),
                _ => character == shape,
            })
}

fn without_an_origin(cells: &[Cell]) -> &[Cell] {
    let start = cells
        .iter()
        .rposition(|cell| cell.glyph == Glyph::Narrow(' '))
        .map_or(0, |blank| blank + 1);
    let last_word = &cells[start..];
    let is_an_origin = text_in(last_word).parse::<Ipv4Addr>().is_ok()
        && last_word
            .iter()
            .all(|cell| cell.style.visible_foreground() != COLOR_OF_THE_CONTENT);
    if is_an_origin {
        without_blanks_at_the_end(&cells[..start])
    } else {
        cells
    }
}
