use bbs_screen::{COLUMNS, Glyph, Row, ScreenModel};

use crate::article_page::{ArticlePage, text_of};

const AUTHOR: &str = "作者";
const TITLE: &str = "標題";
const PREFIXES_SHOWN_AS_A_MARK: [&str; 2] = ["Re:", "Fw:"];
const FIRST_COLUMN_OF_THE_AUTHOR: usize = 17;
const FIRST_COLUMN_OF_THE_MARK: usize = 30;
const FIRST_COLUMN_OF_THE_TITLE: usize = 33;
const COLUMN_OF_THE_CURSOR_ON_A_LIST: usize = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArticleHeader {
    author: String,
    title: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ListedArticle {
    author: String,
    start_of_the_title: String,
}

impl ArticleHeader {
    pub fn on(page: &ArticlePage) -> Option<Self> {
        let [first, second, ..] = &page.rows[..] else {
            return None;
        };
        if first.place.line != 1 {
            return None;
        }
        let (first, second) = (text_of(&first.cells), text_of(&second.cells));
        let author = first.trim_start().strip_prefix(AUTHOR)?;
        let title = second.trim_start().strip_prefix(TITLE)?.trim();
        let title = PREFIXES_SHOWN_AS_A_MARK
            .iter()
            .find_map(|prefix| title.strip_prefix(prefix))
            .unwrap_or(title);
        Some(Self {
            author: author.split_whitespace().next()?.to_owned(),
            title: title.trim().to_owned(),
        })
    }

    pub fn is_listed_as(&self, listed: &ListedArticle) -> bool {
        self.author == listed.author
            && !listed.start_of_the_title.is_empty()
            && self.title.starts_with(&listed.start_of_the_title)
    }
}

impl ListedArticle {
    pub fn under_the_cursor(page: &ScreenModel) -> Option<Self> {
        let cursor = page.cursor();
        let row = &page.rows()[cursor.row];
        let is_on_a_list = cursor.column == COLUMN_OF_THE_CURSOR_ON_A_LIST
            && matches!(row[0].glyph, Glyph::WideLeft('●') | Glyph::Narrow('>'));
        is_on_a_list.then(|| Self {
            author: text_in(row, FIRST_COLUMN_OF_THE_AUTHOR, FIRST_COLUMN_OF_THE_MARK),
            start_of_the_title: text_in(row, FIRST_COLUMN_OF_THE_TITLE, COLUMNS)
                .trim_end_matches('…')
                .trim_end()
                .to_owned(),
        })
    }
}

fn text_in(row: &Row, first: usize, end: usize) -> String {
    let text: String = row[first..end]
        .iter()
        .filter_map(|cell| match cell.glyph {
            Glyph::Narrow(character) | Glyph::WideLeft(character) => Some(character),
            Glyph::WideRight(_) => None,
        })
        .collect();
    text.trim().to_owned()
}
