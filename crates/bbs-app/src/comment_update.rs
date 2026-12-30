use bbs_screen::ScreenModel;

use crate::{
    article_header::{ArticleHeader, ListedArticle},
    article_page::{ArticlePage, PageRead, Place, ROWS_OF_TEXT, read_page},
    comment_list::{CommentList, Gap},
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
    Sends(&'static [u8]),
    HasRead { article: LongPage, gap: Option<Gap> },
    GivesUp,
    Stops(Stopped),
}

enum Step {
    LeavingTheArticle,
    EnteringTheArticle,
    GoingToTheEnd,
    ReadingBack(Box<PagesReadBack>),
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
    step: Step,
}

impl CommentUpdate {
    pub fn start(
        page: &ScreenModel,
        header: &ArticleHeader,
    ) -> Result<(Self, &'static [u8]), Stopped> {
        let step = match Whereabouts::on(page, header)? {
            Whereabouts::InTheArticle => Step::LeavingTheArticle,
            Whereabouts::OnTheList => Step::EnteringTheArticle,
        };
        let update = Self {
            header: header.clone(),
            step,
        };
        let key = update.unanswered_key();
        Ok((update, key))
    }

    pub fn unanswered_key(&self) -> &'static [u8] {
        match &self.step {
            Step::LeavingTheArticle => LEFT,
            Step::EnteringTheArticle => RIGHT,
            Step::GoingToTheEnd => END,
            Step::ReadingBack(back) => back.key(),
        }
    }

    pub fn follow(&mut self, page: &ScreenModel, list: &CommentList) -> Next {
        match &mut self.step {
            Step::LeavingTheArticle => match Whereabouts::on(page, &self.header) {
                Ok(Whereabouts::OnTheList) => self.goes_on_with(Step::EnteringTheArticle),
                Err(Stopped::AnotherArticle) => Next::Stops(Stopped::AnotherArticle),
                _ => Next::Waits,
            },
            Step::EnteringTheArticle => match read_page(page) {
                PageRead::Article(article)
                    if ArticleHeader::on(&article).as_ref() != Some(&self.header) =>
                {
                    Next::Stops(Stopped::AnotherArticle)
                }
                PageRead::Article(article) if article.is_the_end => {
                    self.read_the_last_page(article, list)
                }
                PageRead::Article(_) => self.goes_on_with(Step::GoingToTheEnd),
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
        }
    }

    fn read_the_last_page(&mut self, page: ArticlePage, list: &CommentList) -> Next {
        let top_of_the_site = page.rows[0].place;
        let last_page = LongPage::starting_with(page);
        let gap = list.gap_before(&last_page);
        let is_too_large = matches!(gap, Some(Gap::Lines(lines)) if lines > MOST_LINES_READ_BACK);
        if gap.is_none() || is_too_large || last_page.has_every_comment() {
            return Next::HasRead {
                article: last_page,
                gap,
            };
        }
        self.goes_on_with(Step::ReadingBack(Box::new(PagesReadBack {
            read: last_page.clone(),
            last_page,
            piece_above: None,
            top_of_the_site,
            pages: 1,
        })))
    }

    fn goes_on_with(&mut self, step: Step) -> Next {
        self.step = step;
        Next::Sends(self.unanswered_key())
    }
}

impl PagesReadBack {
    fn key(&self) -> &'static [u8] {
        match self.piece_above {
            Some(_) => PAGE_DOWN,
            None => PAGE_UP,
        }
    }

    fn take(&mut self, page: &ArticlePage, list: &CommentList) -> Next {
        let top = page.rows[0].place;
        let has_arrived = match self.piece_above {
            Some(_) => top > self.top_of_the_site,
            None => top < self.top_of_the_site,
        };
        if !has_arrived {
            return Next::Waits;
        }
        self.top_of_the_site = top;
        if !self.join(page) {
            tracing::warn!("a page read back does not fit the ones below it");
            return Next::GivesUp;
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
        Next::Sends(self.key())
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
