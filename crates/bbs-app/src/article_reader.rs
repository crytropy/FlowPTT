use std::collections::{BTreeMap, VecDeque};

use bbs_screen::ScreenModel;

use crate::{
    article_header::{ArticleHeader, ListedArticle},
    article_page::{
        ArticlePage, PageRead, Place, ROWS_OF_TEXT, has_an_article_status, read_page, text_of,
    },
    keys::{END, ENTER, HOME, LEFT, PAGE_DOWN, PAGE_UP, RIGHT},
    long_page::{Expected, Joining, LongPage},
};

const ASKS_TO_CONFIRM_A_COMMENT: &str = "確定[y/N]";
const FIRST_CHARACTER_OF_LISTS_AND_MENUS: char = '【';
const ROWS_PER_PAGE_KEY: f64 = ROWS_OF_TEXT as f64 - 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollKey {
    PageDown,
    PageUp,
    LineDown,
    LineUp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldKey {
    pub scrolls: Option<ScrollKey>,
    pub bytes: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Pressed {
    BelongsToTheSite,
    Scrolled { to_send: Option<Vec<u8>> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Up,
    Down,
}

#[derive(Debug)]
pub enum LastPage<'a> {
    Read(&'a LongPage),
    OnItsWay,
    OutOfReach,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyToTheEnd {
    NotNeeded,
    WaitsForItsTurn,
    Sent,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Edge {
    Top,
    End,
}

struct Asked {
    direction: Direction,
    answers_owed: usize,
    gave_up: bool,
}

struct SitePage {
    first: Place,
    first_row: String,
    is_the_end: bool,
}

impl SitePage {
    fn of(page: &ArticlePage) -> Self {
        Self {
            first: page.rows[0].place,
            first_row: text_of(&page.rows[0].cells),
            is_the_end: page.is_the_end,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Comment {
    None,
    BeingWritten,
    LeftForTheList,
    EnteringTheArticleAgain,
    GoingBackToTheEnd,
}

#[derive(Default)]
struct Written {
    comment: Option<String>,
    asks_to_confirm: bool,
    is_confirmed: Option<bool>,
    started_at_the_end: bool,
}

impl Written {
    fn read(&mut self, page: &ScreenModel) {
        let asked = page.rows().iter().map(text_of).find_map(|row| {
            let (comment, _) = row.split_once(ASKS_TO_CONFIRM_A_COMMENT)?;
            Some(without_spaces(comment))
        });
        self.asks_to_confirm = asked.is_some();
        if let Some(comment) = asked.filter(|comment| !comment.is_empty()) {
            self.comment = Some(comment);
        }
    }

    fn take_the_answer(&mut self, bytes: &[u8]) {
        if !self.asks_to_confirm {
            return;
        }
        for byte in bytes {
            match byte {
                b'\r' => {}
                b'\x08' => self.is_confirmed = None,
                _ => {
                    let is_yes = matches!(byte, b'y' | b'Y');
                    self.is_confirmed.get_or_insert(is_yes);
                }
            }
        }
    }

    fn sent_comment(&self) -> Option<&str> {
        self.comment
            .as_deref()
            .filter(|_| self.is_confirmed == Some(true))
    }
}

fn without_spaces(text: &str) -> String {
    text.split_whitespace().collect()
}

struct Reading {
    last_page: ScreenModel,
    comment: Comment,
    comment_waits_for_an_answer: bool,
    written: Written,
    long: LongPage,
    piece_above_a_gap: Option<LongPage>,
    site: SitePage,
    top: f64,
    still_to_scroll: f64,
    wants: Option<Direction>,
    asked: Option<Asked>,
    site_has_a_key_to_answer: bool,
    edge_to_reach: Option<Edge>,
    key_to_the_end: KeyToTheEnd,
    key_for_the_last_page: Option<Vec<u8>>,
    is_shown: bool,
    was_interrupted: bool,
}

#[derive(Default)]
pub struct ArticleReader {
    reading: Option<Reading>,
    articles_started: usize,
    header: Option<ArticleHeader>,
    keys_held: VecDeque<HeldKey>,
}

impl ArticleReader {
    pub fn long_page(&self) -> Option<(&LongPage, f64)> {
        self.reading
            .as_ref()
            .filter(|reading| reading.is_shown)
            .map(|reading| (&reading.long, reading.top))
    }

    pub fn shown_article(&self) -> Option<usize> {
        self.long_page().map(|_| self.articles_started)
    }

    pub fn article_number(&self) -> usize {
        self.articles_started
    }

    pub fn article(&self) -> Option<(usize, &LongPage)> {
        self.reading
            .as_ref()
            .map(|reading| (self.articles_started, &reading.long))
    }

    pub fn last_page(&self) -> LastPage<'_> {
        match &self.reading {
            Some(reading) if reading.can_go_to_the_end() => {
                if reading.long.reaches_the_end() {
                    LastPage::Read(&reading.long)
                } else if reading.key_to_the_end == KeyToTheEnd::NotNeeded {
                    LastPage::OutOfReach
                } else {
                    LastPage::OnItsWay
                }
            }
            _ => LastPage::OutOfReach,
        }
    }

    pub fn header(&self) -> Option<&ArticleHeader> {
        self.header.as_ref()
    }

    pub fn come_back_from_an_update(
        &mut self,
        unanswered_key: &[u8],
        page: &ScreenModel,
    ) -> Option<Vec<u8>> {
        let reading = self.reading.as_mut()?;
        let read = read_page(page);
        reading.written = Written {
            started_at_the_end: true,
            ..Written::default()
        };
        reading.edge_to_reach = Some(Edge::End);
        reading.key_to_the_end = match unanswered_key {
            LEFT | RIGHT => KeyToTheEnd::WaitsForItsTurn,
            _ => KeyToTheEnd::NotNeeded,
        };
        reading.comment = match unanswered_key {
            LEFT => Comment::LeftForTheList,
            RIGHT => Comment::EnteringTheArticleAgain,
            _ => Comment::GoingBackToTheEnd,
        };
        if reading.comment == Comment::GoingBackToTheEnd
            && let PageRead::Article(article) = &read
        {
            reading.site = SitePage::of(article);
        }
        if unanswered_key == LEFT && read != PageRead::SomethingElse {
            return None;
        }
        if matches!(unanswered_key, PAGE_UP | PAGE_DOWN) {
            return Some(END.to_vec());
        }
        self.follow(page)
    }

    pub fn stop_waiting(&mut self) {
        if let Some(reading) = &mut self.reading {
            reading.site_has_a_key_to_answer = false;
            if let Some(asked) = &mut reading.asked {
                asked.gave_up = true;
            }
        }
    }

    pub fn waits_for_a_page(&self) -> bool {
        self.reading
            .as_ref()
            .is_some_and(|reading| reading.asked.is_some() || reading.site_has_a_key_to_answer)
    }

    pub fn can_go_to_the_end(&self) -> bool {
        self.reading
            .as_ref()
            .is_some_and(Reading::can_go_to_the_end)
    }

    pub fn go_to_the_end(&mut self) -> Option<Vec<u8>> {
        let reading = self
            .reading
            .as_mut()
            .filter(|reading| reading.can_go_to_the_end())?;
        reading.forget_the_last_scroll();
        reading.edge_to_reach = Some(Edge::End);
        if reading.key_to_the_end == KeyToTheEnd::NotNeeded {
            reading.key_to_the_end = KeyToTheEnd::WaitsForItsTurn;
        }
        reading.settle();
        self.key_to_the_end()
    }

    pub fn stay_unless_the_key_to_the_end_was_sent(&mut self) {
        if let Some(reading) = &mut self.reading
            && reading.key_to_the_end == KeyToTheEnd::WaitsForItsTurn
        {
            reading.key_to_the_end = KeyToTheEnd::NotNeeded;
            reading.edge_to_reach = None;
        }
    }

    fn key_to_the_end(&mut self) -> Option<Vec<u8>> {
        let reading = self.reading.as_mut()?;
        if reading.key_to_the_end != KeyToTheEnd::WaitsForItsTurn || !reading.may_ask() {
            return None;
        }
        reading.site_gets(END);
        reading.key_to_the_end = KeyToTheEnd::Sent;
        Some(END.to_vec())
    }

    pub fn follow(&mut self, page: &ScreenModel) -> Option<Vec<u8>> {
        match read_page(page) {
            PageRead::Article(article) => {
                let was_entering = self
                    .reading
                    .as_ref()
                    .is_some_and(|reading| reading.comment == Comment::EnteringTheArticleAgain);
                let header = ArticleHeader::on(&article);
                let is_the_same_article = header.is_none() || header == self.header;
                if header.is_some() || article.rows[0].place.line == 1 {
                    self.header = header;
                }
                let went_on = self.reading.as_mut().is_some_and(|reading| {
                    if reading.is_coming_back() {
                        is_the_same_article && reading.come_back_to(&article)
                    } else {
                        reading.take(&article)
                    }
                });
                if !went_on {
                    let before = self.reading.take();
                    let reading = self.reading.insert(Reading::starting_with(article, page));
                    if let Some(before) = before {
                        reading.edge_to_reach = before.edge_to_reach;
                        reading.key_to_the_end = before.key_to_the_end;
                    }
                    reading.settle();
                    self.articles_started += 1;
                }
                if let Some(reading) = &mut self.reading {
                    reading.last_page.clone_from(page);
                    if was_entering && reading.comment == Comment::GoingBackToTheEnd {
                        return Some(END.to_vec());
                    }
                }
                self.next_key()
            }
            PageRead::ArticleThatCannotBePlaced => {
                tracing::warn!("the status row does not match the rows of the article");
                self.reading = None;
                None
            }
            PageRead::SomethingElse if self.is_coming_back() => self.enter_from_the_list(page),
            PageRead::SomethingElse => {
                if let Some(reading) = &mut self.reading
                    && (reading.comment == Comment::BeingWritten
                        || !reading.waits_only_for_its_own_page())
                {
                    reading.is_shown = false;
                    reading.comment_waits_for_an_answer = false;
                    reading.was_interrupted = true;
                    if reading.was_left_for(page) {
                        if reading.comment == Comment::BeingWritten {
                            reading.comment = Comment::LeftForTheList;
                            reading.is_shown = true;
                            return self.enter_from_the_list(page);
                        }
                        self.reading = None;
                    } else if reading.comment == Comment::BeingWritten {
                        reading.written.read(page);
                    }
                }
                None
            }
        }
    }

    pub fn is_coming_back(&self) -> bool {
        self.reading.as_ref().is_some_and(Reading::is_coming_back)
    }

    pub fn page_kept_in_sight(&self) -> Option<&ScreenModel> {
        self.reading
            .as_ref()
            .filter(|reading| reading.is_coming_back())
            .map(|reading| &reading.last_page)
    }

    pub fn holds_keys(&self) -> bool {
        self.reading
            .as_ref()
            .is_some_and(|reading| reading.is_coming_back() || reading.comment_waits_for_an_answer)
    }

    pub fn hold(&mut self, scrolls: Option<ScrollKey>, bytes: &[u8]) {
        self.keys_held.push_back(HeldKey {
            scrolls,
            bytes: bytes.to_vec(),
        });
    }

    pub fn next_held_key(&mut self) -> Option<HeldKey> {
        if self.holds_keys() {
            return None;
        }
        self.keys_held.pop_front()
    }

    fn give_the_article_up(&mut self) {
        self.reading = None;
        self.keys_held.clear();
    }

    fn enter_from_the_list(&mut self, page: &ScreenModel) -> Option<Vec<u8>> {
        let reading = self.reading.as_mut()?;
        if reading.comment != Comment::LeftForTheList {
            return None;
        }
        let listed = ListedArticle::under_the_cursor(page)?;
        if self
            .header
            .as_ref()
            .is_some_and(|header| header.is_listed_as(&listed))
        {
            reading.comment = Comment::EnteringTheArticleAgain;
            return Some(RIGHT.to_vec());
        }
        self.give_the_article_up();
        None
    }

    pub fn press(&mut self, key: ScrollKey, bytes: &[u8]) -> Pressed {
        let Some(reading) = &mut self.reading else {
            return Pressed::BelongsToTheSite;
        };
        if !reading.is_shown || reading.site_has_a_key_to_answer {
            return Pressed::BelongsToTheSite;
        }
        let rows = match key {
            ScrollKey::PageDown => ROWS_PER_PAGE_KEY,
            ScrollKey::PageUp => -ROWS_PER_PAGE_KEY,
            ScrollKey::LineDown => 1.0,
            ScrollKey::LineUp => -1.0,
        };
        if rows > 0.0 && reading.is_at_the_very_end() {
            if reading.site.is_the_end {
                return Pressed::BelongsToTheSite;
            }
            reading.key_for_the_last_page = Some(bytes.to_vec());
        } else {
            reading.top = reading.top.round();
            reading.scroll_by(rows);
        }
        Pressed::Scrolled {
            to_send: self.next_key(),
        }
    }

    pub fn scroll_by(&mut self, rows: f64) -> Option<Vec<u8>> {
        if rows == 0.0 {
            return None;
        }
        let reading = self.reading.as_mut().filter(|reading| reading.is_shown)?;
        reading.scroll_by(rows);
        self.next_key()
    }

    pub fn site_gets(&mut self, bytes: &[u8]) {
        if let Some(reading) = &mut self.reading {
            reading.site_gets(bytes);
        }
    }

    pub fn set_rows_of_pictures(&mut self, below: BTreeMap<usize, usize>) {
        if let Some(reading) = &mut self.reading
            && *reading.long.rows_of_pictures() != below
        {
            let kept = reading.long.first_row_from(reading.top);
            let above_it = reading.long.height_down_to(kept) as f64 - reading.top;
            reading.long.set_rows_of_pictures(below);
            reading.top = reading.long.height_down_to(kept) as f64 - above_it;
            reading.settle();
        }
    }

    pub fn stop_waiting_for_an_answer(&mut self) -> Option<Vec<u8>> {
        if let Some(reading) = &mut self.reading {
            reading.comment_waits_for_an_answer = false;
            reading.site_has_a_key_to_answer = false;
        }
        self.key_to_the_end()
    }

    pub fn stop_waiting_for_a_page(&mut self, page: &ScreenModel) -> Option<Vec<u8>> {
        if self.is_coming_back() {
            tracing::warn!("the article did not come back after a comment");
            self.give_the_article_up();
        }
        if let Some(reading) = &mut self.reading {
            reading.forget_the_last_scroll();
            if reading.key_to_the_end == KeyToTheEnd::Sent {
                tracing::warn!("the site did not send the last page");
                reading.key_to_the_end = KeyToTheEnd::NotNeeded;
                reading.site_has_a_key_to_answer = false;
            }
            if let Some(asked) = &mut reading.asked
                && !asked.gave_up
            {
                tracing::warn!("the site did not send the page asked for");
                asked.gave_up = true;
            }
        }
        if read_page(page) == PageRead::SomethingElse {
            self.follow(page)
        } else {
            self.key_to_the_end()
        }
    }

    fn next_key(&mut self) -> Option<Vec<u8>> {
        if let Some(key) = self.key_to_the_end() {
            return Some(key);
        }
        let reading = self.reading.as_mut()?;
        if !reading.may_ask() {
            return None;
        }
        if reading.site.is_the_end
            && let Some(key) = reading.key_for_the_last_page.take()
        {
            reading.site_gets(&key);
            return Some(key);
        }
        let direction = reading.direction_to_ask_for()?;
        reading.ask_for(direction);
        Some(match direction {
            Direction::Down => PAGE_DOWN.to_vec(),
            Direction::Up => PAGE_UP.to_vec(),
        })
    }
}

impl Reading {
    fn starting_with(page: ArticlePage, drawn: &ScreenModel) -> Self {
        let site = SitePage::of(&page);
        let long = LongPage::starting_with(page);
        Self {
            last_page: drawn.clone(),
            comment: Comment::None,
            comment_waits_for_an_answer: false,
            written: Written::default(),
            top: long.highest_top() as f64,
            long,
            piece_above_a_gap: None,
            site,
            still_to_scroll: 0.0,
            wants: None,
            asked: None,
            site_has_a_key_to_answer: false,
            edge_to_reach: None,
            key_to_the_end: KeyToTheEnd::NotNeeded,
            key_for_the_last_page: None,
            is_shown: true,
            was_interrupted: false,
        }
    }

    fn can_go_to_the_end(&self) -> bool {
        self.is_shown && self.comment == Comment::None
    }

    fn may_ask(&self) -> bool {
        self.is_shown
            && !self.site_has_a_key_to_answer
            && !self.is_waiting()
            && !self.is_coming_back()
    }

    fn is_coming_back(&self) -> bool {
        matches!(
            self.comment,
            Comment::LeftForTheList | Comment::EnteringTheArticleAgain | Comment::GoingBackToTheEnd
        )
    }

    fn come_back_to(&mut self, page: &ArticlePage) -> bool {
        let is_the_first_page_again = self.comment == Comment::GoingBackToTheEnd
            && page.rows[0].place == self.site.first
            && !page.is_the_end;
        if is_the_first_page_again {
            return true;
        }
        let read_to_the_end = self.long.reaches_the_end();
        let joining = self.long.join(page, Expected::SomeChangedLines);
        let is_entering = self.comment == Comment::EnteringTheArticleAgain;
        let has_to_see_the_end = read_to_the_end || self.written.sent_comment().is_some();
        let is_far_from_the_top = is_entering && joining == Joining::NothingInCommon;
        if joining == Joining::DifferentText
            || (joining == Joining::NothingInCommon && !(is_far_from_the_top && has_to_see_the_end))
        {
            return false;
        }
        self.site = SitePage::of(page);
        self.asked = None;
        self.piece_above_a_gap = None;
        self.was_interrupted = false;
        self.site_has_a_key_to_answer = false;
        self.comment = if is_entering && has_to_see_the_end && !page.is_the_end {
            Comment::GoingBackToTheEnd
        } else {
            Comment::None
        };
        if self.comment == Comment::None {
            self.show_the_new_comment();
        }
        self.settle();
        true
    }

    fn show_the_new_comment(&mut self) {
        let written = std::mem::take(&mut self.written);
        let is_there = written
            .sent_comment()
            .is_some_and(|comment| self.long.ends_with_a_row_starting(comment));
        if is_there || (written.started_at_the_end && self.long.reaches_the_end()) {
            self.top = self.long.lowest_top() as f64;
        }
    }

    fn is_waiting(&self) -> bool {
        self.asked.as_ref().is_some_and(|asked| !asked.gave_up)
    }

    fn waits_only_for_its_own_page(&self) -> bool {
        self.key_to_the_end == KeyToTheEnd::Sent
            || (self.is_waiting() && !self.site_has_a_key_to_answer)
    }

    fn was_left_for(&self, page: &ScreenModel) -> bool {
        let first_row = text_of(&page.rows()[0]);
        !has_an_article_status(page)
            && first_row.starts_with(FIRST_CHARACTER_OF_LISTS_AND_MENUS)
            && first_row != self.site.first_row
    }

    fn take(&mut self, page: &ArticlePage) -> bool {
        let expected = if self.was_interrupted {
            Expected::SomeChangedLines
        } else {
            Expected::TheSameText
        };
        let has_moved = page.rows[0].place != self.site.first;
        let was_asked_for = has_moved && self.is_the_page_asked_for(page);
        let went_on = match self.long.join(page, expected) {
            Joining::Joined => {
                self.close_the_gap(page);
                true
            }
            Joining::NothingInCommon if was_asked_for => self.keep_above_the_gap(page),
            Joining::NothingInCommon | Joining::DifferentText => false,
        };
        if !went_on {
            return false;
        }
        self.site = SitePage::of(page);
        if was_asked_for {
            self.count_an_answer();
        } else if has_moved {
            self.go_where_the_site_is();
        }
        if !was_asked_for {
            self.site_has_a_key_to_answer = false;
        }
        if self.was_interrupted {
            self.comment = Comment::None;
        }
        self.comment_waits_for_an_answer = false;
        self.is_shown = true;
        self.was_interrupted = false;
        self.settle();
        true
    }

    fn is_the_page_asked_for(&self, page: &ArticlePage) -> bool {
        let first = page.rows[0].place;
        let reaches_the_edge_of_a_key = match self.edge_to_reach {
            Some(Edge::End) => page.is_the_end,
            Some(Edge::Top) => first.line == 1,
            None => false,
        };
        !(self.site_has_a_key_to_answer && reaches_the_edge_of_a_key)
            && match self.asked.as_ref().map(|asked| asked.direction) {
                Some(Direction::Down) => first > self.site.first,
                Some(Direction::Up) => first < self.site.first,
                None => false,
            }
    }

    fn count_an_answer(&mut self) {
        if let Some(asked) = &mut self.asked {
            asked.answers_owed -= 1;
            asked.gave_up = true;
            if asked.answers_owed == 0 {
                self.asked = None;
            }
        }
    }

    fn go_where_the_site_is(&mut self) {
        if let Some(number) = self.long.number_of(self.site.first) {
            self.top = self.long.height_down_to(number) as f64;
        }
        self.asked = None;
        self.forget_the_last_scroll();
    }

    fn forget_the_last_scroll(&mut self) {
        self.still_to_scroll = 0.0;
        self.wants = None;
        self.key_for_the_last_page = None;
        self.piece_above_a_gap = None;
    }

    fn keep_above_the_gap(&mut self, page: &ArticlePage) -> bool {
        if page.rows[page.rows.len() - 1].place >= self.long.first_place() {
            return false;
        }
        match &mut self.piece_above_a_gap {
            Some(piece) => piece.join(page, Expected::TheSameText) == Joining::Joined,
            None => {
                self.piece_above_a_gap = Some(LongPage::starting_with(page.clone()));
                true
            }
        }
    }

    fn close_the_gap(&mut self, page: &ArticlePage) {
        if let Some(mut piece) = self.piece_above_a_gap.take()
            && piece.join(page, Expected::TheSameText) == Joining::Joined
        {
            let joining = self.long.join(&piece.as_page(), Expected::TheSameText);
            if joining != Joining::Joined {
                tracing::warn!("the pages above a gap do not fit: {joining:?}");
            }
        }
    }

    fn scroll_by(&mut self, rows: f64) {
        self.edge_to_reach = None;
        self.key_for_the_last_page = None;
        self.still_to_scroll += rows;
        self.wants = Some(if self.still_to_scroll > 0.0 {
            Direction::Down
        } else {
            Direction::Up
        });
        self.settle();
    }

    fn settle(&mut self) {
        if self.long.reaches_the_end() {
            self.key_to_the_end = KeyToTheEnd::NotNeeded;
        }
        let highest = self.long.highest_top() as f64;
        let lowest = self.long.lowest_top() as f64;
        let wanted = self.top + self.still_to_scroll;
        self.top = wanted.clamp(highest, lowest);
        let beyond = wanted - self.top;
        self.still_to_scroll = if (beyond < 0.0 && self.long.starts_at_the_top())
            || (beyond > 0.0 && self.long.reaches_the_end())
        {
            0.0
        } else {
            beyond.clamp(-ROWS_PER_PAGE_KEY, ROWS_PER_PAGE_KEY)
        };
        match self.edge_to_reach {
            Some(Edge::End) if self.long.reaches_the_end() => self.top = lowest,
            Some(Edge::Top) if self.long.starts_at_the_top() => self.top = highest,
            _ => {}
        }
    }

    fn is_at_the_very_end(&self) -> bool {
        self.long.reaches_the_end() && self.top >= self.long.lowest_top() as f64
    }

    fn site_gets(&mut self, bytes: &[u8]) {
        self.forget_the_last_scroll();
        self.key_to_the_end = KeyToTheEnd::NotNeeded;
        let reaches_the_article = self.is_shown && !self.site_has_a_key_to_answer;
        if self.comment == Comment::BeingWritten {
            self.written.take_the_answer(bytes);
        }
        if self.is_shown && matches!(bytes, b"X" | b"%") {
            self.comment = Comment::BeingWritten;
            self.written = Written {
                started_at_the_end: self.is_at_the_very_end(),
                ..Written::default()
            };
        } else if reaches_the_article || (self.is_shown && bytes == LEFT) {
            self.comment = Comment::None;
        }
        self.comment_waits_for_an_answer = self.comment == Comment::BeingWritten && bytes == ENTER;
        let (edge, is_already_there) = match bytes {
            _ if !reaches_the_article => (None, false),
            END | b"$" | b"G" => (Some(Edge::End), self.site.is_the_end),
            HOME | b"0" | b"g" => (Some(Edge::Top), self.site.first.line == 1),
            PAGE_DOWN => (None, self.site.is_the_end),
            _ => (None, false),
        };
        self.edge_to_reach = edge;
        if !is_already_there || self.is_waiting() {
            self.site_has_a_key_to_answer = true;
        }
        self.settle();
    }

    fn direction_to_ask_for(&mut self) -> Option<Direction> {
        if self.piece_above_a_gap.is_some() || self.key_for_the_last_page.is_some() {
            return Some(Direction::Down);
        }
        let less_than_a_page = |rows: f64| rows < ROWS_OF_TEXT as f64;
        let is_needed = match self.wants? {
            Direction::Down => {
                !self.long.reaches_the_end()
                    && less_than_a_page(self.long.lowest_top() as f64 - self.top)
            }
            Direction::Up => {
                !self.long.starts_at_the_top()
                    && less_than_a_page(self.top - self.long.highest_top() as f64)
            }
        };
        if !is_needed {
            self.wants = None;
        }
        self.wants
    }

    fn ask_for(&mut self, direction: Direction) {
        let still_owed = match &self.asked {
            Some(asked) if asked.direction == direction => asked.answers_owed,
            _ => 0,
        };
        self.asked = Some(Asked {
            direction,
            answers_owed: still_owed + 1,
            gave_up: false,
        });
    }
}
