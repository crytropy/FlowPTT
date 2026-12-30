use bbs_screen::{Cell, DEFAULT_BACKGROUND, ROWS, ScreenModel};

use crate::article_page::text_of;

const ROW_OF_THE_PROMPT: usize = ROWS - 1;
const ASKS_FOR_THE_KIND: &str = "您覺得這篇文章";
const OFFERS_A_BOO: &str = "2.給它噓聲";
const ASKS_TO_CONFIRM: &str = "確定[y/N]";
const MARKS_OF_THE_KINDS: [char; 3] = ['推', '噓', '→'];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommentPrompt {
    ForTheKind { offers_a_boo: bool },
    ForTheContent { columns_of_the_field: Option<usize> },
    ToConfirm { content: String },
}

impl CommentPrompt {
    pub fn on(page: &ScreenModel) -> Option<Self> {
        if page.cursor().row != ROW_OF_THE_PROMPT {
            return None;
        }
        let prompt = text_of(&page.rows()[ROW_OF_THE_PROMPT]);
        if prompt.starts_with(ASKS_FOR_THE_KIND) {
            return Some(Self::ForTheKind {
                offers_a_boo: prompt.contains(OFFERS_A_BOO),
            });
        }
        match before_the_question(&prompt) {
            Some(comment) => content_of(comment).map(|content| Self::ToConfirm {
                content: content.to_owned(),
            }),
            None => content_of(&prompt).map(|_| Self::ForTheContent {
                columns_of_the_field: columns_of_the_empty_field(page),
            }),
        }
    }
}

pub fn comment_to_confirm(page: &ScreenModel) -> Option<String> {
    page.rows()
        .iter()
        .map(text_of)
        .find_map(|row| before_the_question(&row).map(str::to_owned))
}

fn columns_of_the_empty_field(page: &ScreenModel) -> Option<usize> {
    let is_in_a_field = |cell: &&Cell| cell.style.visible_background() != DEFAULT_BACKGROUND;
    let (before, field) = page.rows()[ROW_OF_THE_PROMPT].split_at(page.cursor().column);
    let columns = field.iter().take_while(is_in_a_field).count();
    let starts_here = !before.iter().any(|cell| is_in_a_field(&cell));
    (starts_here && columns > 0).then_some(columns)
}

fn before_the_question(row: &str) -> Option<&str> {
    row.rsplit_once(ASKS_TO_CONFIRM).map(|(comment, _)| comment)
}

fn content_of(comment: &str) -> Option<&str> {
    let (author, content) = comment
        .strip_prefix(MARKS_OF_THE_KINDS)?
        .trim_start()
        .split_once(':')?;
    let author = author.trim_end();
    let is_a_name = !author.is_empty()
        && author
            .chars()
            .all(|character| character.is_ascii_alphanumeric());
    is_a_name.then(|| content.trim())
}
