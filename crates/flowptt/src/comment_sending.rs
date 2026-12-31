use std::borrow::Cow;

use bbs_screen::{ROWS, ScreenModel};

use crate::{
    article_header::ArticleHeader,
    article_page::text_of,
    comment::CommentKind,
    comment_prompt::{CommentPrompt, starts_like_a_prompt},
    comment_update::{Stopped, Whereabouts},
    composition::cells_taken_by,
    keys::{ENTER, encode_what_has_a_code, text_to_send},
    site::Encoding,
};

const COMMENT: &[u8] = b"X";
const YES: &[u8] = b"y\r";
const COLUMNS_OF_THE_NAME_AND_THE_FIELD: usize = 61;
pub const LONGEST_NAME: usize = 12;
const COLUMNS_ALWAYS_LEFT_BLANK: usize = 1;
const ENOUGH_TO_KNOW_A_ROW_AGAIN: usize = 4;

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
    WaitsAgain,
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
    GoingBack { refusal: Refusal, enter: LastEnter },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LastEnter {
    ClosesTheMessage,
    AnsweredTheKind,
    LeftTheField,
}

pub struct CommentSending {
    draft: Draft,
    step: Step,
    is_confirmed: bool,
    rows_of_the_list: Vec<String>,
    most_columns: Option<usize>,
}

impl CommentSending {
    pub fn start(draft: Draft, list: &ScreenModel) -> (Self, &'static [u8]) {
        let sending = Self {
            draft,
            step: Step::AskingToComment,
            is_confirmed: false,
            rows_of_the_list: list.rows().iter().map(text_of).collect(),
            most_columns: None,
        };
        (sending, COMMENT)
    }

    pub fn most_columns(&self) -> Option<usize> {
        self.most_columns
    }

    pub fn is_confirmed(&self) -> bool {
        self.is_confirmed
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
                        enter: LastEnter::LeftTheField,
                    };
                    return Progress::Sends(ENTER.into());
                }
                self.step = Step::WritingTheContent;
                Progress::Sends([&self.draft.bytes, ENTER].concat().into())
            }
            (Step::WritingTheContent, CommentPrompt::ToConfirm { content, .. }) => {
                if !self.draft.reads_like(&content) {
                    return Progress::Stops(Stopped::AnotherComment);
                }
                self.step = Step::Confirming;
                self.is_confirmed = true;
                Progress::Sends(YES.into())
            }
            (Step::GoingBack { enter, .. }, prompt) => match (*enter, prompt) {
                (LastEnter::ClosesTheMessage, CommentPrompt::ForTheKind { .. }) => {
                    *enter = LastEnter::AnsweredTheKind;
                    Progress::WaitsAgain
                }
                (LastEnter::AnsweredTheKind, prompt) if prompt.is_an_empty_field() => {
                    *enter = LastEnter::LeftTheField;
                    Progress::Sends(ENTER.into())
                }
                _ => Progress::WaitsAgain,
            },
            _ => Progress::Waits,
        }
    }

    fn follow_without_a_prompt(&self, page: &ScreenModel, header: &ArticleHeader) -> Progress {
        match (&self.step, Whereabouts::on(page, header)) {
            (Step::AskingToComment, Ok(_) | Err(Stopped::AnotherArticle)) => Progress::WaitsAgain,
            (_, Err(Stopped::AnotherArticle)) => Progress::Stops(Stopped::AnotherArticle),
            (Step::Confirming, Ok(Whereabouts::OnTheList)) => Progress::Sent,
            (Step::GoingBack { refusal, .. }, Ok(Whereabouts::OnTheList)) => {
                Progress::Refused(refusal.clone())
            }
            (_, Ok(Whereabouts::OnTheList)) => Progress::Refused(self.refusal_on_the_list(page)),
            (Step::Confirming | Step::GoingBack { .. }, _) => Progress::WaitsAgain,
            _ => Progress::WaitsForTheRest,
        }
    }

    pub fn take_as_the_answer(&mut self, page: &ScreenModel, header: &ArticleHeader) -> Progress {
        let prompt = CommentPrompt::on(page);
        if let Step::GoingBack { enter, .. } = &mut self.step {
            let is_in_an_empty_field = prompt.is_some_and(|prompt| prompt.is_an_empty_field());
            if is_in_an_empty_field && *enter != LastEnter::LeftTheField {
                *enter = LastEnter::LeftTheField;
                return Progress::Sends(ENTER.into());
            }
            return Progress::Waits;
        }
        if prompt.is_some() {
            return Progress::Waits;
        }
        match Whereabouts::on(page, header) {
            Ok(Whereabouts::OnTheList) if self.has_changed(page) => {
                Progress::Refused(self.refusal_on_the_list(page))
            }
            Err(Stopped::UnknownPage) => match self.message_waiting_for_a_key_on(page) {
                Some(why) => {
                    self.step = Step::GoingBack {
                        refusal: Refusal::BySite { why: Some(why) },
                        enter: LastEnter::ClosesTheMessage,
                    };
                    Progress::Sends(ENTER.into())
                }
                None => Progress::Waits,
            },
            _ => Progress::Waits,
        }
    }

    fn refusal_on_the_list(&self, page: &ScreenModel) -> Refusal {
        Refusal::BySite {
            why: self.message_on(page),
        }
    }

    fn message_on(&self, page: &ScreenModel) -> Option<String> {
        let row = text_of(&page.rows()[ROWS - 1]);
        let is_new = self.rows_of_the_list.last() != Some(&row);
        Some(without_decoration(&row).to_owned()).filter(|message| is_new && !message.is_empty())
    }

    fn message_waiting_for_a_key_on(&self, page: &ScreenModel) -> Option<String> {
        let row = text_of(&page.rows()[ROWS - 1]);
        let is_still_being_drawn = page.cursor().row != ROWS - 1
            || starts_like_a_prompt(row.trim())
            || self.starts_like_the_last_row_of_the_list(&row);
        self.message_on(page).filter(|_| !is_still_being_drawn)
    }

    fn starts_like_the_last_row_of_the_list(&self, row: &str) -> bool {
        let start = |row: &str| -> String {
            row.trim_start()
                .chars()
                .take(ENOUGH_TO_KNOW_A_ROW_AGAIN)
                .collect()
        };
        self.rows_of_the_list.last().is_some_and(|of_the_list| {
            !of_the_list.is_empty() && start(of_the_list).starts_with(&start(row))
        })
    }

    fn has_changed(&self, page: &ScreenModel) -> bool {
        !page
            .rows()
            .iter()
            .map(text_of)
            .eq(self.rows_of_the_list.iter().cloned())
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
    } else {
        cells_taken_by(character)
    }
}

pub fn most_columns_with_a_name_of(letters: usize) -> usize {
    COLUMNS_OF_THE_NAME_AND_THE_FIELD.saturating_sub(letters + COLUMNS_ALWAYS_LEFT_BLANK)
}
