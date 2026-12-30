use std::collections::VecDeque;

use bbs_screen::{Cell, Cells, Position, Row};

use crate::article_page::{ArticlePage, Place, PlacedRow, ROWS_OF_TEXT, text_of};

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

#[derive(Clone, Debug)]
pub struct LongPage {
    rows: VecDeque<PlacedRow>,
    first_number: usize,
    reaches_the_end: bool,
}

impl LongPage {
    pub fn starting_with(page: ArticlePage) -> Self {
        assert!(!page.rows.is_empty(), "a status row names at least a line");
        Self {
            rows: page.rows.into(),
            first_number: NUMBER_OF_THE_FIRST_ROW,
            reaches_the_end: page.is_the_end,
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
            self.rows[index].cells = row.cells;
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
        self.first_number + self.rows.len().saturating_sub(ROWS_OF_TEXT)
    }

    pub fn last_number(&self) -> usize {
        self.first_number + self.rows.len() - 1
    }

    pub fn number_of(&self, place: Place) -> Option<usize> {
        Some(self.first_number + self.index_of(place)?)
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
