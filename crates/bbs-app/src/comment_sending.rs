use std::borrow::Cow;

use bbs_screen::{ROWS, ScreenModel};

use crate::{
    article_header::ArticleHeader,
    article_page::text_of,
    comment::CommentKind,
    comment_prompt::CommentPrompt,
    comment_update::{Stopped, Whereabouts},
    keys::{ENTER, encode_what_has_a_code, text_to_send},
    site::Encoding,
};

const COMMENT: &[u8] = b"X";
const YES: &[u8] = b"y\r";
const COLUMNS_OF_THE_NAME_AND_THE_FIELD: usize = 61;
pub const LONGEST_NAME: usize = 12;
const COLUMNS_ALWAYS_LEFT_BLANK: usize = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub kind: CommentKind,
    pub text: String,
    bytes: Vec<u8>,
}

impl Draft {
    pub fn new(kind: CommentKind, text: &str, encoding: Encoding) -> Option<Self> {
        let text = text.trim();
        let bytes = text_to_send(text, encoding).bytes;
        (!bytes.is_empty()).then(|| Self {
            kind,
            text: text.to_owned(),
            bytes,
        })
    }

    fn key_of_the_kind(&self, offers_a_boo: bool) -> &'static [u8] {
        match self.kind {
            CommentKind::Push => b"1",
            CommentKind::Boo if offers_a_boo => b"2",
            CommentKind::Boo | CommentKind::Arrow => b"3",
        }
    }

    fn reads_like(&self, content: &str) -> bool {
        let bytes = |text: &str| {
            let text: String = text.split_whitespace().collect();
            encode_what_has_a_code(&text, Encoding::Big5Uao).bytes
        };
        bytes(&self.text) == bytes(content)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    BySite { why: Option<String> },
    TooLong,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Progress {
    Waits,
    WaitsForTheRest,
    Sends(Cow<'static, [u8]>),
    Sent,
    Refused(Refusal),
    Stops(Stopped),
}

#[derive(Clone, PartialEq, Eq)]
enum Step {
    AskingToComment,
    ChoosingTheKind,
    WritingTheContent,
    Confirming,
    GoingBack {
        refusal: Refusal,
        has_left_the_field: bool,
    },
}

pub struct CommentSending {
    draft: Draft,
    step: Step,
    rows_of_the_list: Vec<String>,
    most_columns: Option<usize>,
}

impl CommentSending {
    pub fn start(draft: Draft, list: &ScreenModel) -> (Self, &'static [u8]) {
        let sending = Self {
            draft,
            step: Step::AskingToComment,
            rows_of_the_list: list.rows().iter().map(text_of).collect(),
            most_columns: None,
        };
        (sending, COMMENT)
    }

    pub fn most_columns(&self) -> Option<usize> {
        self.most_columns
    }

    pub fn is_confirmed(&self) -> bool {
        self.step == Step::Confirming
    }

    pub fn follow(&mut self, page: &ScreenModel, header: &ArticleHeader) -> Progress {
        let Some(prompt) = CommentPrompt::on(page) else {
            return self.follow_without_a_prompt(page, header);
        };
        match (&mut self.step, prompt) {
            (Step::AskingToComment, CommentPrompt::ForTheKind { offers_a_boo }) => {
                self.step = Step::ChoosingTheKind;
                Progress::Sends(self.draft.key_of_the_kind(offers_a_boo).into())
            }
            (
                Step::AskingToComment | Step::ChoosingTheKind,
                CommentPrompt::ForTheContent {
                    columns_of_the_field: Some(columns),
                },
            ) => {
                let most_columns = columns - COLUMNS_ALWAYS_LEFT_BLANK;
                self.most_columns = Some(most_columns);
                if columns_of(&self.draft.text) > most_columns {
                    self.step = Step::GoingBack {
                        refusal: Refusal::TooLong,
                        has_left_the_field: true,
                    };
                    return Progress::Sends(ENTER.into());
                }
                self.step = Step::WritingTheContent;
                Progress::Sends([&self.draft.bytes, ENTER].concat().into())
            }
            (Step::WritingTheContent, CommentPrompt::ToConfirm { content }) => {
                if !self.draft.reads_like(&content) {
                    return Progress::Stops(Stopped::AnotherComment);
                }
                self.step = Step::Confirming;
                Progress::Sends(YES.into())
            }
            (
                Step::GoingBack {
                    has_left_the_field, ..
                },
                CommentPrompt::ForTheContent {
                    columns_of_the_field: Some(_),
                },
            ) if !*has_left_the_field => {
                *has_left_the_field = true;
                Progress::Sends(ENTER.into())
            }
            _ => Progress::Waits,
        }
    }

    fn follow_without_a_prompt(&self, page: &ScreenModel, header: &ArticleHeader) -> Progress {
        match (&self.step, Whereabouts::on(page, header)) {
            (Step::AskingToComment, Ok(_) | Err(Stopped::AnotherArticle)) => Progress::Waits,
            (_, Err(Stopped::AnotherArticle)) => Progress::Stops(Stopped::AnotherArticle),
            (Step::Confirming, Ok(Whereabouts::OnTheList)) => Progress::Sent,
            (Step::GoingBack { refusal, .. }, Ok(Whereabouts::OnTheList)) => {
                Progress::Refused(refusal.clone())
            }
            (_, Ok(Whereabouts::OnTheList)) => Progress::Refused(self.refusal_on_the_list(page)),
            (Step::Confirming | Step::GoingBack { .. }, _) => Progress::Waits,
            _ => Progress::WaitsForTheRest,
        }
    }

    pub fn take_as_the_answer(&mut self, page: &ScreenModel, header: &ArticleHeader) -> Progress {
        if CommentPrompt::on(page).is_some() || matches!(self.step, Step::GoingBack { .. }) {
            return Progress::Waits;
        }
        match Whereabouts::on(page, header) {
            Ok(Whereabouts::OnTheList) if self.changed_rows(page).next().is_some() => {
                Progress::Refused(self.refusal_on_the_list(page))
            }
            Err(Stopped::UnknownPage) => {
                let why = self.changed_rows(page).find(|row| !row.is_empty());
                self.step = Step::GoingBack {
                    refusal: Refusal::BySite { why },
                    has_left_the_field: false,
                };
                Progress::Sends(ENTER.into())
            }
            _ => Progress::Waits,
        }
    }

    fn refusal_on_the_list(&self, page: &ScreenModel) -> Refusal {
        let row = text_of(&page.rows()[ROWS - 1]);
        let is_new = self.rows_of_the_list.last() != Some(&row);
        Refusal::BySite {
            why: Some(without_decoration(&row).to_owned()).filter(|why| is_new && !why.is_empty()),
        }
    }

    fn changed_rows(&self, page: &ScreenModel) -> impl Iterator<Item = String> {
        page.rows()
            .iter()
            .map(text_of)
            .zip(&self.rows_of_the_list)
            .rev()
            .filter(|(row, before)| row != *before)
            .map(|(row, _)| without_decoration(&row).to_owned())
    }

    pub fn recognises(&self, page: &ScreenModel, header: &ArticleHeader) -> Result<(), Stopped> {
        if CommentPrompt::on(page).is_some() {
            return Ok(());
        }
        match Whereabouts::on(page, header)? {
            Whereabouts::OnTheList => Ok(()),
            Whereabouts::InTheArticle => Err(Stopped::UnknownPage),
        }
    }
}

fn without_decoration(row: &str) -> &str {
    let row = row.trim();
    let message = match row.rsplit_once('[') {
        Some((message, hint)) if hint.ends_with(']') => message,
        _ => row,
    };
    message.trim_matches(|character: char| character.is_whitespace() || character == '◆')
}

pub fn columns_of(text: &str) -> usize {
    text.chars().map(columns_of_a_character).sum()
}

pub fn columns_of_a_character(character: char) -> usize {
    if character.is_control() {
        0
    } else if character.is_ascii() {
        1
    } else {
        2
    }
}

pub fn most_columns_with_a_name_of(letters: usize) -> usize {
    COLUMNS_OF_THE_NAME_AND_THE_FIELD.saturating_sub(letters + COLUMNS_ALWAYS_LEFT_BLANK)
}
