use std::ops::Range;

use bbs_screen::{Cell, Glyph};
use gpui::http_client::Url;

use crate::article_page::has_a_wrap_mark;

const STARTS: [&str; 2] = ["http://", "https://"];
const NEVER_IN_AN_ADDRESS: [char; 4] = ['<', '>', '"', '\\'];
const AFTER_AN_ADDRESS: [char; 8] = ['.', ',', ';', ':', '!', '?', '\'', ']'];
const BEFORE_AN_ADDRESS_INSIDE_ANOTHER: [u8; 3] = *b"/=:";

#[derive(Clone, Copy)]
pub struct RowOfALine<'a> {
    pub number: usize,
    pub cells: &'a [Cell],
    pub goes_on_below: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebLink {
    pub address: String,
    pub places: Vec<(usize, Range<usize>)>,
}

impl WebLink {
    pub fn covers(&self, row: usize, column: usize) -> bool {
        self.places
            .iter()
            .any(|(number, columns)| *number == row && columns.contains(&column))
    }
}

pub fn addresses_in_text(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(start) = next_start(text, from) {
        let length = text[start..]
            .find(|character: char| {
                !character.is_ascii_graphic() || NEVER_IN_AN_ADDRESS.contains(&character)
            })
            .unwrap_or(text.len() - start);
        let end = start + length;
        let end = (start + 1..end)
            .find(|at| starts_another_address(text, *at))
            .unwrap_or(end);
        found.push(start..start + without_what_follows(&text[start..end]).len());
        from = end;
    }
    found
}

pub fn links_in_a_line(rows: &[RowOfALine]) -> Vec<WebLink> {
    let mut text = String::new();
    let mut cells = Vec::new();
    for row in rows {
        let is_marked = row.goes_on_below && has_a_wrap_mark(row.cells);
        let last_mark = row
            .cells
            .iter()
            .rposition(|cell| is_marked && cell.glyph == Glyph::Narrow('\\'));
        let end = last_mark.unwrap_or_else(|| {
            row.cells
                .iter()
                .rposition(|cell| cell.glyph != Glyph::Narrow(' '))
                .map_or(0, |last| last + 1)
        });
        for (column, cell) in row.cells[..end].iter().enumerate() {
            if let Glyph::Narrow(character) | Glyph::WideLeft(character) = cell.glyph {
                cells.extend(std::iter::repeat_n(
                    (row.number, column),
                    character.len_utf8(),
                ));
                text.push(character);
            }
        }
    }
    let is_cut_at_the_end = rows.last().is_some_and(|row| row.goes_on_below);
    addresses_in_text(&text)
        .into_iter()
        .filter(|address| !(is_cut_at_the_end && address.end == text.len()))
        .filter_map(|address| {
            let url = Url::parse(&text[address.clone()]).ok()?;
            url.host_str()?;
            let mut places: Vec<(usize, Range<usize>)> = Vec::new();
            for (number, column) in &cells[address] {
                match places.last_mut() {
                    Some((row, columns)) if row == number => columns.end = column + 1,
                    _ => places.push((*number, *column..column + 1)),
                }
            }
            Some(WebLink {
                address: url.into(),
                places,
            })
        })
        .collect()
}

fn next_start(text: &str, from: usize) -> Option<usize> {
    (from..text.len()).find(|at| starts_an_address(text, *at))
}

fn starts_an_address(text: &str, at: usize) -> bool {
    text.get(at..)
        .is_some_and(|rest| STARTS.iter().any(|start| rest.starts_with(start)))
}

fn starts_another_address(text: &str, at: usize) -> bool {
    starts_an_address(text, at)
        && !BEFORE_AN_ADDRESS_INSIDE_ANOTHER.contains(&text.as_bytes()[at - 1])
}

fn without_what_follows(address: &str) -> &str {
    let mut address = address;
    loop {
        let has_an_extra_parenthesis =
            address.ends_with(')') && address.matches(')').count() > address.matches('(').count();
        address = if has_an_extra_parenthesis {
            &address[..address.len() - 1]
        } else if let Some(shorter) = address.strip_suffix(AFTER_AN_ADDRESS) {
            shorter
        } else {
            return address;
        };
    }
}
