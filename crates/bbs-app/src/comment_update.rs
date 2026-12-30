use bbs_screen::ScreenModel;

use crate::{
    article_header::{ArticleHeader, ListedArticle},
    article_page::{PageRead, read_page},
    keys::{END, LEFT, RIGHT},
    long_page::LongPage,
};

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
    HasRead(LongPage),
    Stops(Stopped),
}

#[derive(Clone, Copy)]
enum Step {
    LeavingTheArticle,
    EnteringTheArticle,
    GoingToTheEnd,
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
        match self.step {
            Step::LeavingTheArticle => LEFT,
            Step::EnteringTheArticle => RIGHT,
            Step::GoingToTheEnd => END,
        }
    }

    pub fn follow(&mut self, page: &ScreenModel) -> Next {
        match self.step {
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
                    Next::HasRead(LongPage::starting_with(article))
                }
                PageRead::Article(_) => self.goes_on_with(Step::GoingToTheEnd),
                PageRead::ArticleThatCannotBePlaced => Next::Stops(Stopped::UnknownPage),
                PageRead::SomethingElse => Next::Waits,
            },
            Step::GoingToTheEnd => match read_page(page) {
                PageRead::Article(article) if article.is_the_end => {
                    Next::HasRead(LongPage::starting_with(article))
                }
                PageRead::ArticleThatCannotBePlaced => Next::Stops(Stopped::UnknownPage),
                PageRead::Article(_) | PageRead::SomethingElse => Next::Waits,
            },
        }
    }

    fn goes_on_with(&mut self, step: Step) -> Next {
        self.step = step;
        Next::Sends(self.unanswered_key())
    }
}
