use std::ops::Range;

use bbs_screen::{Cell, Color, Glyph, Style};

use crate::{
    article_page::{PlacedRow, has_a_wrap_mark, without_blanks_at_the_end},
    comment::read_comment,
    long_page::LongPage,
    web_address::{RowOfALine, WebLink, links_in_a_line},
};

const DIM: Style = Style {
    foreground: Color::BrightBlack,
    background: Color::Black,
    bold: false,
    reverse: false,
    blink: false,
};
const FEWEST_COLUMNS: usize = 2;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommentList {
    lines: Vec<Vec<Cell>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoldedRow {
    pub line: usize,
    pub columns: Range<usize>,
}

impl CommentList {
    pub fn on_the_last_page_of(article: &LongPage) -> Self {
        let rows: Vec<&PlacedRow> = article.rows_of_comments_on_the_last_page().collect();
        let lines = rows
            .chunk_by(|one, other| one.place.line == other.place.line)
            .map(|parts| match parts {
                [row] => match read_comment(&row.cells) {
                    Some(comment) => comment.cells_before_the_time,
                    None => dimmed(parts),
                },
                _ => dimmed(parts),
            })
            .collect();
        Self { lines }
    }

    pub fn folded(&self, columns: usize) -> Vec<FoldedRow> {
        self.lines
            .iter()
            .enumerate()
            .flat_map(|(line, cells)| {
                fold(cells, columns.max(FEWEST_COLUMNS))
                    .into_iter()
                    .map(move |columns| FoldedRow { line, columns })
            })
            .collect()
    }

    pub fn cells(&self, row: &FoldedRow) -> &[Cell] {
        &self.lines[row.line][row.columns.clone()]
    }

    pub fn links_on(&self, rows: &[FoldedRow]) -> Vec<WebLink> {
        self.lines
            .iter()
            .enumerate()
            .flat_map(|(line, cells)| {
                links_in_a_line(&[RowOfALine {
                    number: line,
                    cells,
                    goes_on_below: false,
                }])
            })
            .map(|link| WebLink {
                places: link
                    .places
                    .iter()
                    .flat_map(|(line, columns)| places_on(rows, *line, columns))
                    .collect(),
                ..link
            })
            .collect()
    }
}

fn places_on(
    rows: &[FoldedRow],
    line: usize,
    columns: &Range<usize>,
) -> impl Iterator<Item = (usize, Range<usize>)> {
    rows.iter()
        .enumerate()
        .filter(move |(_, row)| row.line == line)
        .filter_map(move |(number, row)| {
            let start = columns.start.max(row.columns.start);
            let end = columns.end.min(row.columns.end);
            (start < end).then(|| {
                let first = row.columns.start;
                (number, start - first..end - first)
            })
        })
}

fn dimmed(parts: &[&PlacedRow]) -> Vec<Cell> {
    let mut line: Vec<Cell> = parts
        .iter()
        .flat_map(|part| {
            let cells = without_blanks_at_the_end(&part.cells);
            if part.goes_on_below && has_a_wrap_mark(cells) {
                &cells[..cells.len() - 1]
            } else {
                cells
            }
        })
        .copied()
        .collect();
    for cell in &mut line {
        cell.style = DIM;
    }
    line
}

fn fold(cells: &[Cell], columns: usize) -> Vec<Range<usize>> {
    let mut rows = Vec::new();
    let mut start = 0;
    while cells.len() - start > columns {
        let end = start + columns;
        let end = match cells[end].glyph {
            Glyph::WideRight(_) => end - 1,
            _ => end,
        };
        rows.push(start..end);
        start = end;
    }
    rows.push(start..cells.len());
    rows
}
