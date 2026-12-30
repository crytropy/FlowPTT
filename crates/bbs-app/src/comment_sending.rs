use std::borrow::Cow;

use bbs_screen::ScreenModel;

use crate::{
    article_header::ArticleHeader,
    comment::CommentKind,
    comment_prompt::CommentPrompt,
    comment_update::{Stopped, Whereabouts},
    keys::{ENTER, encode_what_has_a_code, text_to_send},
    site::Encoding,
};

const COMMENT: &[u8] = b"X";
const YES: &[u8] = b"y\r";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    kind: CommentKind,
    text: String,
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

#[derive(Debug, PartialEq, Eq)]
pub enum Progress {
    Waits,
    Sends(Cow<'static, [u8]>),
    Sent,
    Stops(Stopped),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    AskingToComment,
    ChoosingTheKind,
    WritingTheContent,
    Confirming,
}

pub struct CommentSending {
    draft: Draft,
    step: Step,
}

impl CommentSending {
    pub fn start(draft: Draft) -> (Self, &'static [u8]) {
        let sending = Self {
            draft,
            step: Step::AskingToComment,
        };
        (sending, COMMENT)
    }

    pub fn follow(&mut self, page: &ScreenModel, header: &ArticleHeader) -> Progress {
        match (self.step, CommentPrompt::on(page)) {
            (Step::AskingToComment, Some(CommentPrompt::ForTheKind { offers_a_boo })) => {
                self.step = Step::ChoosingTheKind;
                Progress::Sends(self.draft.key_of_the_kind(offers_a_boo).into())
            }
            (Step::AskingToComment | Step::ChoosingTheKind, Some(CommentPrompt::ForTheContent)) => {
                self.step = Step::WritingTheContent;
                Progress::Sends([&self.draft.bytes, ENTER].concat().into())
            }
            (Step::WritingTheContent, Some(CommentPrompt::ToConfirm { content })) => {
                if !self.draft.reads_like(&content) {
                    return Progress::Stops(Stopped::AnotherComment);
                }
                self.step = Step::Confirming;
                Progress::Sends(YES.into())
            }
            (Step::Confirming, None) => match Whereabouts::on(page, header) {
                Ok(Whereabouts::OnTheList) => Progress::Sent,
                Err(Stopped::AnotherArticle) => Progress::Stops(Stopped::AnotherArticle),
                _ => Progress::Waits,
            },
            _ => Progress::Waits,
        }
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
