use std::ops::Range;

use bbs_screen::{Cell, Color, Glyph, Style};

use crate::{
    article_page::{PlacedRow, ROWS_OF_TEXT, text_of, without_a_wrap_mark},
    comment::{Comment, read_comment},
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
const ENOUGH_LINES_TO_BE_SURE: usize = 3;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommentList {
    lines: Vec<ShownLine>,
    shows_times: bool,
    lines_read: Vec<ArticleLine>,
    last_line_read: usize,
    oldest_lines: Vec<ArticleLine>,
    may_have_older: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ShownLine {
    cells: Vec<Cell>,
    length_without_the_time: usize,
}

impl ShownLine {
    fn without_a_time(cells: Vec<Cell>) -> Self {
        Self {
            length_without_the_time: cells.len(),
            cells,
        }
    }

    fn of(comment: Comment) -> Self {
        let mut line = Self::without_a_time(comment.cells_before_the_time);
        line.cells.push(Cell::BLANK);
        line.cells.extend(comment.cells_of_the_time);
        line
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ArticleLine {
    number: usize,
    is_whole: bool,
    text: String,
    is_comment: bool,
    shown: ShownLine,
}

impl ArticleLine {
    fn is_the_whole_of(&self, part: &Self) -> bool {
        self.text == part.text || (!part.is_whole && self.text.ends_with(&part.text))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    Lines(usize),
    ArticleChanged,
}

impl Gap {
    fn mark(self) -> ShownLine {
        ShownLine::without_a_time(dim_cells(&match self {
            Self::Lines(lines) => format!("略過 {lines} 列"),
            Self::ArticleChanged => "文章有變動".to_owned(),
        }))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoldedRow {
    pub line: usize,
    pub columns: Range<usize>,
}

impl CommentList {
    pub fn on_the_last_page_of(article: &LongPage) -> Self {
        let lines = article_lines(article.rows_of_comments_on_the_last_page());
        let mut list = Self::default();
        list.add(&lines);
        list.remember_the_oldest(&lines, article);
        list.remember(lines, article);
        list
    }

    pub fn may_have_older(&self) -> bool {
        self.may_have_older
    }

    pub fn has_nothing_older(&mut self) {
        self.may_have_older = false;
    }

    pub fn add_older(&mut self, article: &LongPage) -> usize {
        let lines = article_lines(article.rows_of_comments());
        let Some(older) = self.lines_older_than_the_list(&lines) else {
            self.may_have_older &= !article.has_every_comment();
            return 0;
        };
        self.lines
            .splice(..1, lines[..=older].iter().map(|line| line.shown.clone()));
        self.remember_the_oldest(&lines, article);
        older
    }

    fn lines_older_than_the_list(&self, lines: &[ArticleLine]) -> Option<usize> {
        let first = self.oldest_lines.first()?;
        let mut places = lines
            .windows(self.oldest_lines.len())
            .enumerate()
            .filter(|(_, lines)| {
                lines
                    .iter()
                    .zip(&self.oldest_lines)
                    .all(|(line, oldest)| line.is_the_whole_of(oldest))
            })
            .map(|(place, _)| place);
        let place = places.next()?;
        match places.next() {
            None => Some(place),
            Some(another) => [place, another]
                .into_iter()
                .chain(places)
                .find(|place| lines[*place].number == first.number),
        }
    }

    fn remember_the_oldest(&mut self, lines: &[ArticleLine], article: &LongPage) {
        self.oldest_lines = lines.iter().take(ROWS_OF_TEXT).cloned().collect();
        self.may_have_older = !article.has_every_comment();
    }

    pub fn has_read_nothing(&self) -> bool {
        self.last_line_read == 0
    }

    pub fn gap_before(&self, article: &LongPage) -> Option<Gap> {
        let lines = article_lines(article.rows_of_comments());
        if self.lines_known_in(&lines, article).is_some() {
            return None;
        }
        let missing = lines[0].number.saturating_sub(self.last_line_read + 1);
        Some(if missing == 0 || article.has_every_comment() {
            Gap::ArticleChanged
        } else {
            Gap::Lines(missing)
        })
    }

    pub fn go_on_with(&mut self, article: &LongPage, gap: Option<Gap>) -> usize {
        let lines = article_lines(article.rows_of_comments());
        let known = match gap {
            Some(gap) => {
                self.lines.push(gap.mark());
                0
            }
            None => self.lines_known_in(&lines, article).unwrap_or(0),
        };
        let new = &lines[known..];
        self.add(new);
        let new_comments = new.iter().filter(|line| line.is_comment).count();
        self.remember(lines, article);
        new_comments
    }

    fn add(&mut self, lines: &[ArticleLine]) {
        self.lines
            .extend(lines.iter().map(|line| line.shown.clone()));
    }

    fn remember(&mut self, lines: Vec<ArticleLine>, article: &LongPage) {
        self.lines_read = lines;
        self.last_line_read = article.last_place().line;
    }

    fn lines_known_in(&self, lines: &[ArticleLine], article: &LongPage) -> Option<usize> {
        let Some(first) = lines.first() else {
            return Some(0);
        };
        let up_to_the_last_one_read =
            || lines.partition_point(|line| line.number <= self.last_line_read);
        let mut with_the_same_number = lines
            .iter()
            .filter_map(|line| Some((line, self.line_read_at(line.number)?)))
            .peekable();
        if with_the_same_number.peek().is_some()
            && with_the_same_number.all(|(line, read)| line.text == read.text)
        {
            return Some(up_to_the_last_one_read());
        }
        let in_common = LinesInCommon::between(&self.lines_read, lines);
        if in_common.are_enough_to_be_sure(article) {
            return Some(in_common.end);
        }
        let had_no_comments = self.lines_read.is_empty();
        if had_no_comments && article.has_every_comment() {
            return Some(0);
        }
        let follows_directly = in_common.count == 0 && first.number == self.last_line_read + 1;
        (follows_directly || (had_no_comments && first.number <= self.last_line_read))
            .then(up_to_the_last_one_read)
    }

    fn line_read_at(&self, number: usize) -> Option<&ArticleLine> {
        let index = number.checked_sub(self.lines_read.first()?.number)?;
        self.lines_read.get(index)
    }

    pub fn set_shows_times(&mut self, shows_times: bool) {
        self.shows_times = shows_times;
    }

    fn shown_lines(&self) -> impl Iterator<Item = (usize, &[Cell])> {
        (0..self.lines.len()).map(|number| (number, self.shown_line(number)))
    }

    fn shown_line(&self, number: usize) -> &[Cell] {
        let line = &self.lines[number];
        if self.shows_times {
            &line.cells
        } else {
            &line.cells[..line.length_without_the_time]
        }
    }

    pub fn folded(&self, columns: usize) -> Vec<FoldedRow> {
        self.shown_lines()
            .flat_map(|(line, cells)| {
                fold(cells, columns.max(FEWEST_COLUMNS))
                    .into_iter()
                    .map(move |columns| FoldedRow { line, columns })
            })
            .collect()
    }

    pub fn cells(&self, row: &FoldedRow) -> &[Cell] {
        &self.shown_line(row.line)[row.columns.clone()]
    }

    pub fn links_on(&self, rows: &[FoldedRow]) -> Vec<WebLink> {
        let (Some(first), Some(last)) = (rows.first(), rows.last()) else {
            return Vec::new();
        };
        (first.line..=last.line)
            .map(|line| (line, self.shown_line(line)))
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

fn article_lines<'a>(rows: impl Iterator<Item = &'a PlacedRow>) -> Vec<ArticleLine> {
    let rows: Vec<&PlacedRow> = rows.collect();
    rows.chunk_by(|one, other| one.place.line == other.place.line)
        .map(|parts| {
            let comment = match parts {
                [row] => read_comment(&row.cells),
                _ => None,
            };
            ArticleLine {
                number: parts[0].place.line,
                is_whole: parts[0].place.part == 0,
                text: parts.iter().map(|part| text_of(&part.cells)).collect(),
                is_comment: comment.is_some(),
                shown: comment
                    .map_or_else(|| ShownLine::without_a_time(dimmed(parts)), ShownLine::of),
            }
        })
        .collect()
}

struct LinesInCommon {
    count: usize,
    out_of: usize,
    end: usize,
}

impl LinesInCommon {
    fn between(read: &[ArticleLine], lines: &[ArticleLine]) -> Self {
        let has_text = |line: &&ArticleLine| !line.text.is_empty();
        let read_with_text: Vec<_> = read.iter().filter(has_text).collect();
        let mut most_up_to = vec![0; read_with_text.len() + 1];
        let (mut count, mut end) = (0, 0);
        for (index, line) in lines.iter().enumerate().filter(|(_, line)| has_text(line)) {
            let mut before = 0;
            for (place, read) in read_with_text.iter().enumerate() {
                let above = most_up_to[place + 1];
                most_up_to[place + 1] = if read.text == line.text {
                    before + 1
                } else {
                    above.max(most_up_to[place])
                };
                before = above;
            }
            let now = most_up_to[read_with_text.len()];
            if now > count {
                (count, end) = (now, index + 1);
            }
        }
        let blanks = read.iter().rev().take_while(|line| !has_text(line)).count();
        let blanks_again = lines[end..]
            .iter()
            .take(blanks)
            .take_while(|line| !has_text(line))
            .count();
        Self {
            count,
            out_of: read_with_text.len(),
            end: end + blanks_again,
        }
    }

    fn are_enough_to_be_sure(&self, article: &LongPage) -> bool {
        self.count >= ENOUGH_LINES_TO_BE_SURE
            || (self.count > 0 && (self.count == self.out_of || article.has_every_comment()))
    }
}

fn dim_cells(text: &str) -> Vec<Cell> {
    text.chars()
        .flat_map(|character| {
            let glyphs = if character.is_ascii() {
                vec![Glyph::Narrow(character)]
            } else {
                vec![Glyph::WideLeft(character), Glyph::WideRight(character)]
            };
            glyphs.into_iter().map(|glyph| Cell { glyph, style: DIM })
        })
        .collect()
}

fn dimmed(parts: &[&PlacedRow]) -> Vec<Cell> {
    let mut line: Vec<Cell> = parts
        .iter()
        .flat_map(|part| without_a_wrap_mark(&part.cells, part.goes_on_below))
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
