use std::collections::{BTreeMap, VecDeque};

use bbs_screen::{Cell, Cells, Position, Row};

use crate::article_page::{ArticlePage, Place, PlacedRow, ROWS_OF_TEXT, text_of};
use crate::comment::read_comment;
use crate::picture_address::{PictureAddress, addresses_in};
use crate::web_address::{RowOfALine, WebLink, links_in_a_line};

const NUMBER_OF_THE_FIRST_ROW: usize = 1 << 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joining {
    Joined,
    NothingInCommon,
    DifferentText,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expected {
    TheSameText,
    SomeChangedLines,
}

const SIGNATURE_STARTS_BELOW: &str = "--";
const COMMENTS_START_BELOW: &str = "※ 發信站";
const ADDRESS_OF_THE_ARTICLE: &str = "※ 文章網址:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Body,
    Signature,
    Comments,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub row: usize,
    pub section: Section,
    pub address: PictureAddress,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowInSight {
    pub on_screen: usize,
    pub number: usize,
}

#[derive(Clone, Debug)]
pub struct LongPage {
    rows: VecDeque<PlacedRow>,
    first_number: usize,
    reaches_the_end: bool,
    rows_of_pictures_below: BTreeMap<usize, usize>,
}

impl LongPage {
    pub fn starting_with(page: ArticlePage) -> Self {
        assert!(!page.rows.is_empty(), "a status row names at least a line");
        Self {
            rows: page.rows.into(),
            first_number: NUMBER_OF_THE_FIRST_ROW,
            reaches_the_end: page.is_the_end,
            rows_of_pictures_below: BTreeMap::new(),
        }
    }

    pub fn join(&mut self, page: &ArticlePage, expected: Expected) -> Joining {
        let (first, last) = (self.first_place(), self.last_place());
        let shared: Vec<(usize, &PlacedRow)> = page
            .rows
            .iter()
            .filter_map(|row| Some((self.index_of(row.place)?, row)))
            .collect();
        if shared.is_empty() {
            return Joining::NothingInCommon;
        }
        let inside = page
            .rows
            .iter()
            .filter(|row| (first..=last).contains(&row.place))
            .count();
        let texts: Vec<(String, String)> = shared
            .iter()
            .map(|(index, row)| (text_of(&self.rows[*index].cells), text_of(&row.cells)))
            .filter(|(old, new)| !old.is_empty() || !new.is_empty())
            .collect();
        let same = texts.iter().filter(|(old, new)| old == new).count();
        let is_the_same_article = match expected {
            Expected::TheSameText => same == texts.len() && inside == shared.len(),
            Expected::SomeChangedLines => same * 2 > texts.len() && inside == shared.len(),
        };
        if !is_the_same_article {
            return Joining::DifferentText;
        }
        for (index, row) in shared {
            self.rows[index] = row.clone();
        }
        for row in page.rows.iter().rev().filter(|row| row.place < first) {
            self.rows.push_front(row.clone());
            self.first_number -= 1;
        }
        self.rows
            .extend(page.rows.iter().filter(|row| row.place > last).cloned());
        if page.rows.last().is_some_and(|row| row.place >= last) {
            self.reaches_the_end = page.is_the_end;
        }
        Joining::Joined
    }

    pub fn as_page(&self) -> ArticlePage {
        ArticlePage {
            rows: self.rows.iter().cloned().collect(),
            is_the_end: self.reaches_the_end,
        }
    }

    pub fn ends_with_a_row_starting(&self, text_without_spaces: &str) -> bool {
        self.rows.iter().rev().take(ROWS_OF_TEXT).any(|row| {
            let text: String = text_of(&row.cells).split_whitespace().collect();
            text.starts_with(text_without_spaces)
        })
    }

    pub fn starts_at_the_top(&self) -> bool {
        self.first_place().line == 1
    }

    pub fn reaches_the_end(&self) -> bool {
        self.reaches_the_end
    }

    pub fn first_place(&self) -> Place {
        self.rows[0].place
    }

    pub fn last_place(&self) -> Place {
        self.rows[self.rows.len() - 1].place
    }

    pub fn highest_top(&self) -> usize {
        self.first_number
    }

    pub fn lowest_top(&self) -> usize {
        let pictures: usize = self.rows_of_pictures_below.values().sum();
        self.first_number + (self.rows.len() + pictures).saturating_sub(ROWS_OF_TEXT)
    }

    pub fn last_number(&self) -> usize {
        self.first_number + self.rows.len() - 1
    }

    pub fn number_of(&self, place: Place) -> Option<usize> {
        Some(self.first_number + self.index_of(place)?)
    }

    pub fn set_rows_of_pictures(&mut self, below: BTreeMap<usize, usize>) {
        self.rows_of_pictures_below = below;
    }

    pub fn rows_of_pictures(&self) -> &BTreeMap<usize, usize> {
        &self.rows_of_pictures_below
    }

    pub fn height_down_to(&self, number: usize) -> usize {
        let pictures: usize = self
            .rows_of_pictures_below
            .range(..number)
            .map(|(_, rows)| rows)
            .sum();
        number + pictures
    }

    pub fn row_at(&self, height: f64) -> usize {
        let (first, last) = (self.first_number, self.last_number());
        let mut pictures = 0;
        for (number, rows) in &self.rows_of_pictures_below {
            if height < (number + pictures + 1) as f64 {
                break;
            }
            if height < (number + pictures + 1 + rows) as f64 {
                return *number;
            }
            pictures += rows;
        }
        (height as usize)
            .saturating_sub(pictures)
            .clamp(first, last)
    }

    pub fn first_row_from(&self, height: f64) -> usize {
        let row = self.row_at(height);
        if (self.height_down_to(row) as f64) < height && row < self.last_number() {
            row + 1
        } else {
            row
        }
    }

    pub fn rows_in_sight(&self, top: f64) -> Vec<RowInSight> {
        let top = top.floor() as usize;
        (self.row_at(top as f64)..=self.last_number())
            .map(|number| (self.height_down_to(number), number))
            .skip_while(|(height, _)| *height < top)
            .take_while(|(height, _)| *height <= top + ROWS_OF_TEXT)
            .map(|(height, number)| RowInSight {
                on_screen: height - top,
                number,
            })
            .collect()
    }

    pub fn links(&self) -> Vec<Link> {
        let mut section = Section::Body;
        let mut links = Vec::new();
        for (index, row) in self.rows.iter().enumerate() {
            let text = text_of(&row.cells);
            links.extend(
                addresses_in(&text, row.goes_on_below)
                    .into_iter()
                    .map(|address| Link {
                        row: self.first_number + index,
                        section,
                        address,
                    }),
            );
            if text.starts_with(COMMENTS_START_BELOW) {
                section = Section::Comments;
            } else if text == SIGNATURE_STARTS_BELOW && section == Section::Body {
                section = Section::Signature;
            }
        }
        links
    }

    pub fn rows_of_comments_on_the_last_page(&self) -> impl Iterator<Item = &PlacedRow> {
        let last_page = self.rows.len().saturating_sub(ROWS_OF_TEXT);
        self.rows
            .range(self.first_row_of_the_comments().max(last_page)..)
    }

    pub fn rows_of_comments(&self) -> impl Iterator<Item = &PlacedRow> {
        self.rows.range(self.first_row_of_the_comments()..)
    }

    pub fn has_every_comment(&self) -> bool {
        self.reaches_the_end && (self.starts_at_the_top() || self.footer().is_some())
    }

    fn footer(&self) -> Option<&PlacedRow> {
        self.rows.iter().rfind(|row| {
            let text = text_of(&row.cells);
            text.starts_with(COMMENTS_START_BELOW) || text.starts_with(ADDRESS_OF_THE_ARTICLE)
        })
    }

    fn first_row_of_the_comments(&self) -> usize {
        match self.footer() {
            Some(footer) => self
                .rows
                .partition_point(|row| row.place.line <= footer.place.line),
            None if self.starts_at_the_top() => self
                .rows
                .iter()
                .position(|row| read_comment(&row.cells).is_some())
                .unwrap_or(self.rows.len()),
            None => 0,
        }
    }

    pub fn web_links_around(&self, first: usize, last: usize) -> Vec<WebLink> {
        let index = |number: usize| number.saturating_sub(self.first_number);
        let is_a_later_part = |row: &PlacedRow| row.place.part > 0;
        let (first, end) = (index(first), (index(last) + 1).min(self.rows.len()));
        let first = (0..=first)
            .rev()
            .find(|index| !self.rows.get(*index).is_some_and(is_a_later_part))
            .unwrap_or(0);
        let end = (end..self.rows.len())
            .find(|index| !is_a_later_part(&self.rows[*index]))
            .unwrap_or(self.rows.len());
        let rows: Vec<(usize, RowOfALine)> = (first..end)
            .map(|index| {
                let row = &self.rows[index];
                let part = RowOfALine {
                    number: self.first_number + index,
                    cells: &row.cells,
                    goes_on_below: row.goes_on_below,
                };
                (row.place.line, part)
            })
            .collect();
        rows.chunk_by(|(one, _), (other, _)| one == other)
            .flat_map(|line| {
                let parts: Vec<_> = line.iter().map(|(_, part)| *part).collect();
                links_in_a_line(&parts)
            })
            .collect()
    }

    pub fn row(&self, number: usize) -> Option<&Row> {
        let index = number.checked_sub(self.first_number)?;
        self.rows.get(index).map(|row| &row.cells)
    }

    fn index_of(&self, place: Place) -> Option<usize> {
        self.rows.binary_search_by_key(&place, |row| row.place).ok()
    }
}

impl Cells for LongPage {
    fn cell(&self, position: Position) -> Cell {
        self.row(position.row)
            .map_or(Cell::BLANK, |row| row[position.column])
    }
}
