use std::borrow::Cow;

use bbs_screen::ScreenModel;

use crate::{
    article_header::{ArticleHeader, ListedArticle},
    article_page::{ArticlePage, PageRead, Place, ROWS_OF_TEXT, read_page},
    comment_list::{CommentList, Gap},
    comment_sending::{CommentSending, Draft, Progress, Refusal},
    keys::{END, LEFT, PAGE_DOWN, PAGE_UP, RIGHT},
    long_page::{Expected, Joining, LongPage},
};

pub const MOST_PAGES_READ_BACK: usize = 10;
const MOST_LINES_READ_BACK: usize = MOST_PAGES_READ_BACK * (ROWS_OF_TEXT - 1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    NoLastPage,
    NoHeader,
    UnknownPage,
    AnotherArticle,
    AnotherComment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whereabouts {
    InTheArticle,
    OnTheList,
}

impl Whereabouts {
    pub fn on(page: &ScreenModel, header: &ArticleHeader) -> Result<Self, Stopped> {
        if read_page(page) != PageRead::SomethingElse {
            return Ok(Self::InTheArticle);
        }
        match ListedArticle::under_the_cursor(page) {
            Some(listed) if header.is_listed_as(&listed) => Ok(Self::OnTheList),
            Some(_) => Err(Stopped::AnotherArticle),
            None => Err(Stopped::UnknownPage),
        }
    }
}

#[derive(Debug)]
pub enum Next {
    Waits,
    WaitsForTheRest,
    WaitsAgain,
    Sends(Cow<'static, [u8]>),
    HasSentTheComment {
        next_key: &'static [u8],
    },
    CommentWasRefused {
        refusal: Refusal,
        next_key: &'static [u8],
    },
    HasRead {
        article: LongPage,
        gap: Option<Gap>,
    },
    HasReadOlder(LongPage),
    HasNothingOlder,
    GivesUp,
    Stops(Stopped),
}

enum Step {
    LeavingTheArticle,
    SendingTheComment(CommentSending),
    EnteringTheArticle,
    GoingToTheEnd,
    ReadingBack(Box<PagesReadBack>),
    FillingTheWindow(Box<PagesReadBack>),
}

struct PagesReadBack {
    last_page: LongPage,
    read: LongPage,
    piece_above: Option<LongPage>,
    top_of_the_site: Place,
    pages: usize,
}

pub struct CommentUpdate {
    header: ArticleHeader,
    comment: Option<Draft>,
    is_for_a_comment: bool,
    has_sent_the_comment: bool,
    step: Step,
}

impl CommentUpdate {
    pub fn start(
        page: &ScreenModel,
        header: &ArticleHeader,
        comment: Option<Draft>,
    ) -> Result<(Self, &'static [u8]), Stopped> {
        let mut update = Self {
            header: header.clone(),
            is_for_a_comment: comment.is_some(),
            has_sent_the_comment: false,
            comment,
            step: Step::LeavingTheArticle,
        };
        let key = match Whereabouts::on(page, header)? {
            Whereabouts::InTheArticle => LEFT,
            Whereabouts::OnTheList => update.key_on_the_list(page),
        };
        Ok((update, key))
    }

    pub fn fill_the_window(
        page: &ScreenModel,
        header: &ArticleHeader,
    ) -> Option<(Self, &'static [u8])> {
        let PageRead::Article(page) = read_page(page) else {
            return None;
        };
        page.is_the_end.then(|| {
            let update = Self {
                header: header.clone(),
                comment: None,
                is_for_a_comment: false,
                has_sent_the_comment: false,
                step: Step::FillingTheWindow(Box::new(PagesReadBack::from_the_last(page))),
            };
            (update, PAGE_UP)
        })
    }

    pub fn key_to_an_older_page(&mut self) -> Option<&'static [u8]> {
        match &mut self.step {
            Step::FillingTheWindow(back) if back.pages < MOST_PAGES_READ_BACK => {
                back.pages += 1;
                Some(back.key())
            }
            _ => None,
        }
    }

    pub fn is_for_a_comment(&self) -> bool {
        self.is_for_a_comment
    }

    pub fn has_sent_the_comment(&self) -> bool {
        self.has_sent_the_comment
    }

    pub fn has_confirmed_the_comment(&self) -> bool {
        matches!(&self.step, Step::SendingTheComment(sending) if sending.is_confirmed())
    }

    pub fn most_columns(&self) -> Option<usize> {
        match &self.step {
            Step::SendingTheComment(sending) => sending.most_columns(),
            _ => None,
        }
    }

    pub fn unanswered_key(&self) -> Option<&'static [u8]> {
        match &self.step {
            Step::LeavingTheArticle => Some(LEFT),
            Step::SendingTheComment(_) => None,
            Step::EnteringTheArticle => Some(RIGHT),
            Step::GoingToTheEnd => Some(END),
            Step::ReadingBack(back) | Step::FillingTheWindow(back) => Some(back.key()),
        }
    }

    pub fn recognises(&self, page: &ScreenModel) -> Result<(), Stopped> {
        match &self.step {
            Step::SendingTheComment(sending) => sending.recognises(page, &self.header),
            _ => Whereabouts::on(page, &self.header).map(drop),
        }
    }

    fn key_on_the_list(&mut self, list: &ScreenModel) -> &'static [u8] {
        let (step, key) = match self.comment.take() {
            Some(comment) => {
                let (sending, key) = CommentSending::start(comment, list);
                (Step::SendingTheComment(sending), key)
            }
            None => (Step::EnteringTheArticle, RIGHT),
        };
        self.step = step;
        key
    }

    pub fn follow(&mut self, page: &ScreenModel, list: &CommentList) -> Next {
        match &mut self.step {
            Step::LeavingTheArticle => match Whereabouts::on(page, &self.header) {
                Ok(Whereabouts::OnTheList) => Next::Sends(self.key_on_the_list(page).into()),
                Err(Stopped::AnotherArticle) => Next::Stops(Stopped::AnotherArticle),
                _ => Next::Waits,
            },
            Step::SendingTheComment(sending) => {
                let progress = sending.follow(page, &self.header);
                self.go_on_after(progress)
            }
            Step::EnteringTheArticle => match read_page(page) {
                PageRead::Article(article)
                    if ArticleHeader::on(&article).as_ref() != Some(&self.header) =>
                {
                    Next::Stops(Stopped::AnotherArticle)
                }
                PageRead::Article(article) if article.is_the_end => {
                    self.read_the_last_page(article, list)
                }
                PageRead::Article(_) => {
                    self.step = Step::GoingToTheEnd;
                    Next::Sends(END.into())
                }
                PageRead::ArticleThatCannotBePlaced => Next::Stops(Stopped::UnknownPage),
                PageRead::SomethingElse => Next::Waits,
            },
            Step::GoingToTheEnd => match read_page(page) {
                PageRead::Article(article) if article.is_the_end => {
                    self.read_the_last_page(article, list)
                }
                PageRead::ArticleThatCannotBePlaced => Next::Stops(Stopped::UnknownPage),
                PageRead::Article(_) | PageRead::SomethingElse => Next::Waits,
            },
            Step::ReadingBack(back) => match read_page(page) {
                PageRead::Article(article) => back.take(&article, list),
                PageRead::ArticleThatCannotBePlaced => Next::Stops(Stopped::UnknownPage),
                PageRead::SomethingElse => Next::Waits,
            },
            Step::FillingTheWindow(back) => match read_page(page) {
                PageRead::Article(article) => back.take_older(&article),
                PageRead::ArticleThatCannotBePlaced => Next::Stops(Stopped::UnknownPage),
                PageRead::SomethingElse => Next::Waits,
            },
        }
    }

    pub fn take_as_the_answer(&mut self, page: &ScreenModel) -> Next {
        match &mut self.step {
            Step::SendingTheComment(sending) => {
                let progress = sending.take_as_the_answer(page, &self.header);
                self.go_on_after(progress)
            }
            _ => Next::Waits,
        }
    }

    fn go_on_after(&mut self, progress: Progress) -> Next {
        match progress {
            Progress::Waits => Next::Waits,
            Progress::WaitsForTheRest => Next::WaitsForTheRest,
            Progress::WaitsAgain => Next::WaitsAgain,
            Progress::Sends(keys) => Next::Sends(keys),
            Progress::Sent => {
                self.has_sent_the_comment = true;
                self.step = Step::EnteringTheArticle;
                Next::HasSentTheComment { next_key: RIGHT }
            }
            Progress::Refused(refusal) => {
                self.step = Step::EnteringTheArticle;
                Next::CommentWasRefused {
                    refusal,
                    next_key: RIGHT,
                }
            }
            Progress::Stops(why) => Next::Stops(why),
        }
    }

    fn read_the_last_page(&mut self, page: ArticlePage, list: &CommentList) -> Next {
        let back = PagesReadBack::from_the_last(page);
        let last_page = &back.last_page;
        let gap = list.gap_before(last_page);
        let is_too_large = matches!(gap, Some(Gap::Lines(lines)) if lines > MOST_LINES_READ_BACK);
        if gap.is_none() || is_too_large || last_page.has_every_comment() {
            return Next::HasRead {
                article: back.last_page,
                gap,
            };
        }
        self.step = Step::ReadingBack(Box::new(back));
        Next::Sends(PAGE_UP.into())
    }
}

enum Arrival {
    NotYet,
    Fits,
    FitsNowhere,
}

impl PagesReadBack {
    fn from_the_last(page: ArticlePage) -> Self {
        let top_of_the_site = page.rows[0].place;
        let last_page = LongPage::starting_with(page);
        Self {
            read: last_page.clone(),
            last_page,
            piece_above: None,
            top_of_the_site,
            pages: 1,
        }
    }

    fn key(&self) -> &'static [u8] {
        match self.piece_above {
            Some(_) => PAGE_DOWN,
            None => PAGE_UP,
        }
    }

    fn arrive(&mut self, page: &ArticlePage) -> Arrival {
        let top = page.rows[0].place;
        let has_arrived = match self.piece_above {
            Some(_) => top > self.top_of_the_site,
            None => top < self.top_of_the_site,
        };
        if !has_arrived {
            return Arrival::NotYet;
        }
        self.top_of_the_site = top;
        if self.join(page) {
            Arrival::Fits
        } else {
            tracing::warn!("a page read back does not fit the ones below it");
            Arrival::FitsNowhere
        }
    }

    fn take_older(&mut self, page: &ArticlePage) -> Next {
        match self.arrive(page) {
            Arrival::NotYet => Next::Waits,
            Arrival::Fits => Next::HasReadOlder(self.read.clone()),
            Arrival::FitsNowhere => Next::HasNothingOlder,
        }
    }

    fn take(&mut self, page: &ArticlePage, list: &CommentList) -> Next {
        match self.arrive(page) {
            Arrival::NotYet => return Next::Waits,
            Arrival::Fits => {}
            Arrival::FitsNowhere => return Next::GivesUp,
        }
        let gap = list.gap_before(&self.read);
        if self.piece_above.is_none() && gap.is_none() {
            return Next::HasRead {
                article: self.read.clone(),
                gap,
            };
        }
        let has_every_comment = self.read.has_every_comment();
        if has_every_comment || self.pages == MOST_PAGES_READ_BACK {
            return Next::HasRead {
                article: self.last_page.clone(),
                gap: if has_every_comment {
                    Some(Gap::ArticleChanged)
                } else {
                    list.gap_before(&self.last_page)
                },
            };
        }
        self.pages += 1;
        Next::Sends(self.key().into())
    }

    fn join(&mut self, page: &ArticlePage) -> bool {
        let Some(mut piece) = self.piece_above.take() else {
            return match self.read.join(page, Expected::TheSameText) {
                Joining::Joined => true,
                Joining::NothingInCommon => {
                    self.piece_above = Some(LongPage::starting_with(page.clone()));
                    true
                }
                Joining::DifferentText => false,
            };
        };
        if piece.join(page, Expected::TheSameText) != Joining::Joined {
            return false;
        }
        match self.read.join(&piece.as_page(), Expected::TheSameText) {
            Joining::Joined => true,
            Joining::NothingInCommon => {
                self.piece_above = Some(piece);
                true
            }
            Joining::DifferentText => false,
        }
    }
}
