use bbs_screen::{COLUMNS, Cell, Color, Glyph, Position, ROWS, Row, ScreenModel};

pub const ROWS_OF_TEXT: usize = ROWS - 1;

const STATUS_ROW: usize = ROWS - 1;
const CURSOR_WHEN_THE_PAGE_IS_COMPLETE: Position = Position {
    row: STATUS_ROW,
    column: COLUMNS - 1,
};
const LONGEST_HEADER: usize = 5;
const FIRST_COLUMN_OF_A_WRAP_MARK: usize = 70;
const LAST_COLUMN_OF_A_FULL_ROW: usize = 76;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub line: usize,
    pub part: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedRow {
    pub place: Place,
    pub cells: Row,
    pub goes_on_below: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArticlePage {
    pub rows: Vec<PlacedRow>,
    pub is_the_end: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PageRead {
    SomethingElse,
    ArticleThatCannotBePlaced,
    Article(ArticlePage),
}

#[derive(Clone, Copy)]
struct Status {
    percent: usize,
    first_line: usize,
    last_line: usize,
}

pub fn read_page(page: &ScreenModel) -> PageRead {
    if page.cursor() != CURSOR_WHEN_THE_PAGE_IS_COMPLETE {
        return PageRead::SomethingElse;
    }
    let rows = page.rows();
    let Some(status) = read_status(&text_of(&rows[STATUS_ROW])) else {
        return PageRead::SomethingElse;
    };
    let text = &rows[..STATUS_ROW];
    let is_the_end = status.percent == 100;
    [|row: &Row| has_a_wrap_mark(row), is_full]
        .into_iter()
        .find_map(|wraps| places(text, status, wraps))
        .filter(|places| is_the_end || places.len() == text.len())
        .map_or(PageRead::ArticleThatCannotBePlaced, |places| {
            PageRead::Article(ArticlePage {
                rows: places
                    .into_iter()
                    .zip(text)
                    .map(|((place, goes_on_below), cells)| PlacedRow {
                        place,
                        cells: *cells,
                        goes_on_below,
                    })
                    .collect(),
                is_the_end,
            })
        })
}

pub fn text_of(row: &Row) -> String {
    text_in(row).trim_end().to_owned()
}

pub fn text_in(cells: &[Cell]) -> String {
    cells
        .iter()
        .filter_map(|cell| match cell.glyph {
            Glyph::Narrow(character) | Glyph::WideLeft(character) => Some(character),
            Glyph::WideRight(_) => None,
        })
        .collect()
}

pub fn without_blanks_at_the_end(cells: &[Cell]) -> &[Cell] {
    let end = cells
        .iter()
        .rposition(|cell| cell.glyph != Glyph::Narrow(' '))
        .map_or(0, |last| last + 1);
    &cells[..end]
}

pub fn has_an_article_status(page: &ScreenModel) -> bool {
    read_status(&text_of(&page.rows()[STATUS_ROW])).is_some()
}

fn read_status(text: &str) -> Option<Status> {
    let (_, rest) = text.trim_start().strip_prefix("瀏覽 第")?.split_once('(')?;
    let (percent, rest) = rest.split_once("%)")?;
    let (_, rest) = rest.split_once("目前顯示: 第 ")?;
    let (first_line, rest) = rest.split_once('~')?;
    let (last_line, _) = rest.split_once(" 行")?;
    let number = |text: &str| text.trim().parse().ok();
    let status = Status {
        percent: number(percent)?,
        first_line: number(first_line)?,
        last_line: number(last_line)?,
    };
    (1..=status.last_line)
        .contains(&status.first_line)
        .then_some(status)
}

fn places(rows: &[Row], status: Status, wraps: fn(&Row) -> bool) -> Option<Vec<(Place, bool)>> {
    let mut next = Place {
        line: status.first_line,
        part: 0,
    };
    let mut places = Vec::with_capacity(rows.len());
    for row in rows {
        if next.line > status.last_line {
            if !text_of(row).is_empty() {
                return None;
            }
            continue;
        }
        let goes_on_below = wraps(row);
        places.push((next, goes_on_below));
        next = if goes_on_below || is_the_line_under_the_header(row, next) {
            Place {
                part: next.part + 1,
                ..next
            }
        } else {
            Place {
                line: next.line + 1,
                part: 0,
            }
        };
    }
    let has_every_line =
        next.line > status.last_line || (next.line == status.last_line && next.part > 0);
    has_every_line.then_some(places)
}

fn is_the_line_under_the_header(row: &Row, place: Place) -> bool {
    place.line <= LONGEST_HEADER
        && place.part == 0
        && row[..LAST_COLUMN_OF_A_FULL_ROW].iter().all(|cell| {
            matches!(cell.glyph, Glyph::WideLeft('─') | Glyph::WideRight('─'))
                && cell.style.foreground == Color::Cyan
        })
}

pub fn has_a_wrap_mark(row: &[Cell]) -> bool {
    last_character(row).is_some_and(|(column, cell)| {
        column >= FIRST_COLUMN_OF_A_WRAP_MARK
            && cell.glyph == Glyph::Narrow('\\')
            && cell.style.visible_foreground() == Color::BrightWhite
    })
}

pub fn without_a_wrap_mark(cells: &[Cell], goes_on_below: bool) -> &[Cell] {
    let cells = without_blanks_at_the_end(cells);
    match cells.split_last() {
        Some((_, before)) if goes_on_below && has_a_wrap_mark(cells) => before,
        _ => cells,
    }
}

fn is_full(row: &Row) -> bool {
    last_character(row).is_some_and(|(column, _)| column >= LAST_COLUMN_OF_A_FULL_ROW)
}

fn last_character(row: &[Cell]) -> Option<(usize, Cell)> {
    row.iter()
        .copied()
        .enumerate()
        .rfind(|(_, cell)| cell.glyph != Glyph::Narrow(' '))
}
