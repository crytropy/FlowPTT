use std::sync::{Arc, Mutex};
use std::time::Duration;

use bbs_net::ConnectOptions;
use bbs_net::test_support::FakeServer;
use bbs_screen::Position;
use flowptt::article_page::text_of;
use flowptt::glide::GLIDE_TIME;
use flowptt::grid_view::{GRID, PATIENCE, PATIENCE_WITH_A_KEY};
use gpui::{EntityInputHandler, Modifiers, ScrollDelta, ScrollEvent, TestAppContext, point};

use crate::big5::big5;
use crate::comment_prompts::{CommentPrompts, Reply};
use crate::{Client, LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY, TIMEOUT, script};

const ROWS_OF_TEXT: usize = 23;
const PAGE_DOWN: &[u8] = b"\x1b[6~";
const PAGE_UP: &[u8] = b"\x1b[5~";
const LINE_UP: &[u8] = b"\x1b[A";
const HOME: &[u8] = b"\x1b[1~";
const END: &[u8] = b"\x1b[4~";
const LIST: &str = "【板主:somebody】 list of articles 看板《Test》";
pub(crate) const SERIES: &str = "【板主:somebody】 list of articles 系列《Test》";

#[derive(Clone, Copy, PartialEq)]
enum Place {
    Article,
    CommentPrompt,
    List,
}

pub(crate) struct Pager {
    pub(crate) lines: Vec<Vec<String>>,
    top: usize,
    place: Place,
    pub(crate) answers: bool,
    returns_to_the_list: bool,
    pub(crate) list: &'static str,
    pub(crate) listed_author: &'static str,
    asks_to_confirm: bool,
    typed: String,
    pub(crate) prompts: Option<CommentPrompts>,
}

impl Pager {
    pub(crate) fn with_lines(count: usize) -> Self {
        Self::new((1..=count).map(|number| vec![format!("line {number}")]))
    }

    fn with_wrapped_lines(count: usize) -> Self {
        Self::with_lines_wrapped_by(count, "\x1b[0;1;37m\\\x1b[m")
    }

    fn with_lines_wrapped_by(count: usize, mark: &'static str) -> Self {
        Self::new((1..=count).map(|number| {
            let parts = [1, 1, 3, 1, 2][number % 5];
            (1..=parts)
                .map(|part| {
                    let text = format!("line {number} part {part}");
                    if part < parts {
                        format!("{text:-<78}{mark}")
                    } else {
                        text
                    }
                })
                .collect()
        }))
    }

    pub(crate) fn new(lines: impl Iterator<Item = Vec<String>>) -> Self {
        Self {
            lines: lines.collect(),
            top: 0,
            place: Place::Article,
            answers: true,
            returns_to_the_list: false,
            list: LIST,
            listed_author: "somebody",
            asks_to_confirm: false,
            typed: String::new(),
            prompts: None,
        }
    }

    pub(crate) fn with_a_header(count: usize) -> Self {
        let mut pager = Self::with_lines(count);
        pager.lines[0] = vec![" 作者  somebody (Some Body)            看板  Test".to_owned()];
        pager.lines[1] = vec![" 標題  Re: [閒聊] a title that is quite long".to_owned()];
        pager.returns_to_the_list = true;
        pager
    }

    pub(crate) fn return_to_the_article(&mut self) {
        self.place = Place::Article;
    }

    fn shown(&self) -> (Vec<&String>, usize) {
        let mut rows = Vec::new();
        let mut last = self.top;
        for (index, line) in self.lines.iter().enumerate().skip(self.top) {
            if rows.len() >= ROWS_OF_TEXT {
                break;
            }
            last = index + 1;
            rows.extend(line);
        }
        rows.truncate(ROWS_OF_TEXT);
        (rows, last)
    }

    fn is_at_the_end(&self) -> bool {
        let rows: usize = self.lines.iter().skip(self.top).map(Vec::len).sum();
        rows <= ROWS_OF_TEXT
    }

    pub(crate) fn last_top(&self) -> usize {
        let mut top = self.lines.len();
        let mut rows = 0;
        while top > 0 && rows + self.lines[top - 1].len() <= ROWS_OF_TEXT {
            top -= 1;
            rows += self.lines[top].len();
        }
        top
    }

    fn page(&self) -> Vec<u8> {
        let mut page = "\x1b[m\x1b[H\x1b[2J".to_owned();
        if self.place == Place::List {
            let number = "\x1b[5;1H●12345 + 112/15 ";
            let (list, author) = (self.list, self.listed_author);
            return big5(&format!(
                "{page}{list}{number}{author:<12} R: [閒聊] a title that is…\x1b[5;2H"
            ));
        }
        let (rows, last) = self.shown();
        for (index, row) in rows.iter().enumerate() {
            page += &format!("\x1b[{};1H{row}", index + 1);
        }
        let percent = if self.is_at_the_end() { 100 } else { 50 };
        page += &format!(
            "\x1b[24;1H  瀏覽 第 1/9 頁 ({percent:3}%)  目前顯示: 第 {:02}~{last:02} 行  (←)離開\x1b[24;80H",
            self.top + 1
        );
        big5(&page)
    }

    fn answer_like_ptt(&mut self, key: &[u8]) -> Vec<u8> {
        let (comment, answer) = match self.typed.split_once('\r') {
            Some((comment, answer)) => (comment.to_owned(), Some(answer.to_owned())),
            None => (self.typed.clone(), None),
        };
        if key == b"\x08" {
            self.typed.pop();
            return b"\x08 \x08".to_vec();
        }
        if key != b"\r" {
            self.typed += std::str::from_utf8(key).unwrap();
            return key.to_vec();
        }
        if comment.is_empty() {
            self.place = Place::List;
            return self.page();
        }
        let Some(answer) = answer else {
            self.typed.push('\r');
            return big5(&format!(
                "\x1b[24;1H\x1b[K推 me: \x1b[7m{comment:<40}\x1b[m 確定[y/N]:"
            ));
        };
        if answer == "y" {
            self.lines
                .push(vec![format!("推 me: {comment:<40} 12/30 14:00")]);
        }
        self.typed.clear();
        self.place = Place::List;
        self.page()
    }

    pub(crate) fn answer(&mut self, key: &[u8]) -> Vec<u8> {
        if !self.answers {
            return Vec::new();
        }
        if let Some(prompts) = &mut self.prompts {
            if self.place == Place::CommentPrompt {
                return match prompts.take(key) {
                    Reply::Asks(prompt) => prompt,
                    Reply::Returns(comment) => {
                        self.lines.extend(comment.map(|row| vec![row]));
                        self.place = Place::List;
                        self.page()
                    }
                };
            }
            if key == b"X" {
                self.place = Place::CommentPrompt;
                return prompts.open();
            }
        }
        if self.place == Place::CommentPrompt && self.asks_to_confirm {
            return self.answer_like_ptt(key);
        }
        if self.place == Place::CommentPrompt {
            if key == b"\r" {
                self.lines.push(vec!["a new comment".to_owned()]);
                self.place = if self.returns_to_the_list {
                    Place::List
                } else {
                    Place::Article
                };
                return self.page();
            }
            return key.to_vec();
        }
        let is_at_the_end = self.is_at_the_end();
        match key {
            PAGE_DOWN | b" " | b"\x1b[B" if self.place == Place::Article => {
                if is_at_the_end {
                    if key == PAGE_DOWN {
                        return Vec::new();
                    }
                    self.place = Place::List;
                } else {
                    let lines = self.shown().1 - self.top;
                    self.top = (self.top + (lines - 1).max(1)).min(self.last_top());
                }
            }
            PAGE_UP => self.top = self.top.saturating_sub(ROWS_OF_TEXT - 1),
            LINE_UP => self.top = self.top.saturating_sub(1),
            HOME => self.top = 0,
            END => self.top = self.last_top(),
            b"X" => {
                self.place = Place::CommentPrompt;
                return b"\x1b[24;1H\x1b[KYour comment: ".to_vec();
            }
            b"\x1b[D" => self.place = Place::List,
            b"\r" | b"\x1b[C" if self.place == Place::List => {
                self.place = Place::Article;
                self.top = 0;
            }
            _ => return Vec::new(),
        }
        self.page()
    }
}

pub(crate) struct Site {
    pub(crate) server: FakeServer,
    pub(crate) pager: Arc<Mutex<Pager>>,
}

impl Site {
    pub(crate) fn with(pager: Pager) -> Self {
        let first_page = pager.page();
        let pager = Arc::new(Mutex::new(pager));
        let answering = pager.clone();
        let server = FakeServer::start_answering(script(&[(0, &first_page)]), move |key| {
            answering.lock().unwrap().answer(key)
        });
        Self { server, pager }
    }

    pub(crate) fn reader<'a>(&self, cx: &'a mut TestAppContext) -> Client<'a> {
        self.reader_of("line 1", cx)
    }

    pub(crate) fn reader_of<'a>(&self, text: &str, cx: &'a mut TestAppContext) -> Client<'a> {
        let mut client = Client::open(ConnectOptions::new(self.server.endpoint()), cx);
        client.wait_for_page_with(text);
        client.leave_room_for_one_page_of_comments();
        client
    }

    fn all_rows(&self) -> Vec<String> {
        let pager = self.pager.lock().unwrap();
        pager
            .lines
            .iter()
            .flatten()
            .map(|row| row.replace("\x1b[0;1;37m", "").replace("\x1b[m", ""))
            .collect()
    }

    pub(crate) fn got(&self, key: &[u8]) -> usize {
        self.server
            .upstream()
            .windows(key.len())
            .filter(|bytes| *bytes == key)
            .count()
    }
}

impl Client<'_> {
    pub(crate) fn lines(&mut self) -> Vec<String> {
        self.with_grid(|grid, _, cx| {
            let page = grid.shown_page(cx);
            let mut lines: Vec<String> = page.rows().iter().map(text_of).collect();
            if let Some((long, top)) = grid.long_page(cx) {
                lines[..ROWS_OF_TEXT].fill(String::new());
                for row in long.rows_in_sight(top.round()) {
                    if row.on_screen < ROWS_OF_TEXT {
                        lines[row.on_screen] = text_of(long.row(row.number).unwrap());
                    }
                }
            }
            lines
        })
    }

    pub(crate) fn text(&mut self) -> Vec<String> {
        let mut lines = self.lines();
        lines.truncate(ROWS_OF_TEXT);
        lines
    }

    pub(crate) fn first_line(&mut self) -> String {
        self.lines()[0].clone()
    }

    pub(crate) fn joined_rows(&mut self) -> Vec<String> {
        self.with_grid(|grid, _, cx| {
            let (long, _) = grid.long_page(cx).expect("a long page is shown");
            (long.highest_top()..=long.last_number())
                .map(|number| text_of(long.row(number).unwrap()))
                .collect()
        })
    }

    pub(crate) fn key(&mut self, key: &str) {
        self.cx.simulate_keystrokes(key);
        self.cx.run_until_parked();
    }

    pub(crate) fn settle(&mut self) {
        self.keep_running_for(Duration::from_millis(60));
    }

    pub(crate) fn press_until(&mut self, key: &str, what: &str) {
        for _ in 0..200 {
            if self.text().iter().any(|line| line == what) {
                return;
            }
            self.key(key);
            self.settle();
        }
        panic!("never saw {what:?}, only {:#?}", self.text());
    }

    pub(crate) fn turn_the_wheel(&mut self, lines: f32) {
        self.start_turning_the_wheel(point(0.0, lines));
        self.pass(GLIDE_TIME);
    }

    pub(crate) fn rows_above(&mut self) -> f64 {
        self.with_grid(|grid, _, cx| {
            let (long, top) = grid.long_page(cx).unwrap();
            top - long.highest_top() as f64
        })
    }

    pub(crate) fn start_turning_the_wheel(&mut self, lines: gpui::Point<f32>) {
        let position = self.cx.debug_bounds(GRID).unwrap().center();
        self.cx.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Lines(lines),
            modifiers: Modifiers::none(),
            ..Default::default()
        });
    }
}

fn numbered(numbers: std::ops::RangeInclusive<usize>) -> Vec<String> {
    numbers.map(|number| format!("line {number}")).collect()
}

fn read_to_the_end(pager: Pager, cx: &mut TestAppContext) {
    let site = Site::with(pager);
    let mut client = site.reader(cx);
    let all = site.all_rows();
    client.press_until("space", all.last().unwrap());
    assert_eq!(client.joined_rows(), all);
    assert_eq!(client.text(), all[all.len() - ROWS_OF_TEXT..]);
}

#[gpui::test]
fn every_line_is_there_once_when_the_last_page_overlaps(cx: &mut TestAppContext) {
    read_to_the_end(Pager::with_lines(75), cx);
}

#[gpui::test]
fn every_line_is_there_once_when_lines_are_wrapped(cx: &mut TestAppContext) {
    read_to_the_end(Pager::with_wrapped_lines(75), cx);
}

#[gpui::test]
fn lines_are_joined_when_the_mark_on_wrapped_rows_is_turned_off(cx: &mut TestAppContext) {
    read_to_the_end(Pager::with_lines_wrapped_by(75, ""), cx);
}

#[gpui::test]
fn a_wheel_turned_sideways_asks_for_nothing(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(200));
    let mut client = site.reader(cx);
    client.key("end");
    client.wait_for_page_with("line 200");
    client.start_turning_the_wheel(point(3.0, 0.0));
    client.settle();
    assert_eq!(site.server.upstream(), END);
}

#[gpui::test]
fn a_page_that_never_came_does_not_slow_the_next_ones(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(200));
    let mut client = site.reader(cx);
    site.pager.lock().unwrap().answers = false;
    client.key("down");
    client.settle();
    client.pass(PATIENCE);
    site.pager.lock().unwrap().answers = true;
    client.press_until("space", "line 200");
    assert_eq!(client.joined_rows(), site.all_rows());
}

#[gpui::test]
fn a_key_the_site_ignores_does_not_stop_the_scrolling_for_long(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(300));
    let mut client = site.reader(cx);
    client.press_until("space", "line 23");
    client.key("space");
    client.settle();
    let first = client.first_line();
    client.cx.simulate_input("?");
    client.pass(PATIENCE_WITH_A_KEY);
    client.key("down");
    client.settle();
    let after = client.first_line();
    assert_eq!((first.as_str(), after.as_str()), ("line 23", "line 24"));
}

#[gpui::test]
fn page_down_at_the_very_end_leaves_the_other_keys_to_the_long_page(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(75));
    let mut client = site.reader(cx);
    client.press_until("space", "line 75");
    client.settle();
    let asked = site.got(PAGE_DOWN);
    client.key("pagedown");
    client.settle();
    assert_eq!(site.got(PAGE_DOWN), asked + 1);
    client.key("pageup");
    client.settle();
    assert_eq!(client.text(), numbered(31..=53));
    assert_eq!(site.got(PAGE_UP), 0);
}

#[gpui::test]
fn a_selection_goes_away_with_the_long_page(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(200));
    let mut client = site.reader(cx);
    for (leave, shown) in [
        ("shift-x", "Your comment"),
        ("enter", "line 1"),
        ("left", "list of"),
    ] {
        if leave != "enter" {
            client.drag(
                Position { row: 0, column: 0 },
                Position { row: 2, column: 7 },
            );
            assert!(client.copied().is_some());
        }
        match leave {
            "shift-x" => client.cx.simulate_input("X"),
            key => client.key(key),
        }
        client.wait_until(shown, |client| client.page().contains(shown));
        client.settle();
        assert_eq!(client.copied(), None, "{shown}");
    }
}

#[gpui::test]
fn a_drag_that_outlives_the_long_page_selects_nothing(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(200));
    let mut client = site.reader(cx);
    let start = client.middle_of(Position { row: 1, column: 0 });
    client.mouse_down(start);
    client.key("left");
    client.wait_until("the list", |client| client.page().contains("list of"));
    let end = client.middle_of(Position { row: 3, column: 9 });
    client.mouse_move(end);
    assert_eq!(client.copied(), None);
}

#[gpui::test]
fn a_first_row_that_looks_like_a_list_keeps_the_article(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(100));
    let mut client = site.reader(cx);
    client.press_until("space", "line 40");
    client.settle();
    let joined = client.joined_rows().len();
    client.cx.simulate_input("?");
    client.page_gets(&big5("\x1b[1;1H【half of the next page】\x1b[K"));
    let mut next = Pager::with_lines(100);
    next.top = site.pager.lock().unwrap().top;
    client.page_gets(&next.page());
    assert_eq!(client.joined_rows().len(), joined);
}

#[gpui::test]
fn wrapped_lines_are_also_joined_from_the_end_to_the_top(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_wrapped_lines(120));
    let mut client = site.reader(cx);
    let all = site.all_rows();
    client.key("end");
    client.wait_until("the end", |client| {
        client.page().contains("line 120 part 1")
    });
    client.press_until("pageup", &all[0]);
    assert_eq!(client.joined_rows(), all);
}

#[gpui::test]
fn nothing_is_asked_for_until_the_person_scrolls_and_then_one_page_at_a_time(
    cx: &mut TestAppContext,
) {
    let site = Site::with(Pager::with_lines(300));
    let mut client = site.reader(cx);
    client.keep_running_for(LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY);
    client.pass(PATIENCE * 3);
    assert_eq!(site.server.upstream(), b"");

    site.pager.lock().unwrap().answers = false;
    for _ in 0..5 {
        client.key("down");
        client.turn_the_wheel(-3.0);
        client.key("space");
    }
    client.settle();
    assert_eq!(site.server.upstream(), PAGE_DOWN);

    client.pass(PATIENCE);
    client.settle();
    assert_eq!(site.server.upstream(), PAGE_DOWN);
    client.key("down");
    client.settle();
    assert_eq!(site.got(PAGE_DOWN), 2);
}

#[gpui::test]
fn a_page_is_ready_before_the_person_reaches_it(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(300));
    let mut client = site.reader(cx);
    client.key("space");
    client.wait_until("the pages ahead", |_| site.got(PAGE_DOWN) == 3);
    client.settle();
    assert_eq!(client.text(), numbered(23..=45));
    client.key("space");
    assert_eq!(client.text(), numbered(45..=67));
    client.key("up");
    assert_eq!(client.text(), numbered(44..=66));
    client.key("pageup");
    client.key("pageup");
    client.key("pageup");
    assert_eq!(client.text(), numbered(1..=23));
    assert_eq!(site.got(PAGE_UP) + site.got(LINE_UP), 0);
}

#[gpui::test]
fn every_scroll_key_scrolls_and_a_space_from_the_input_method_does_too(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(300));
    let mut client = site.reader(cx);
    for (key, first) in [
        ("space", 23),
        ("pagedown", 45),
        ("right", 67),
        ("down", 68),
        ("up", 67),
        ("pageup", 45),
    ] {
        client.key(key);
        client.settle();
        assert_eq!(client.first_line(), format!("line {first}"), "{key}");
    }
    client.with_grid(|grid, window, cx| grid.replace_text_in_range(None, " ", window, cx));
    client.settle();
    assert_eq!(client.first_line(), "line 67");
    assert_eq!(
        site.server.upstream(),
        PAGE_DOWN.repeat(site.got(PAGE_DOWN))
    );
}

#[gpui::test]
fn the_wheel_scrolls_smoothly_and_never_leaves_the_article(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(30));
    let mut client = site.reader(cx);
    client.turn_the_wheel(-3.0);
    client.settle();
    client.start_turning_the_wheel(point(0.0, -1.5));
    assert_eq!(client.rows_above(), 3.0);
    client.pass(GLIDE_TIME / 4);
    let under_way = client.rows_above();
    assert!((3.1..4.4).contains(&under_way), "{under_way}");
    client.pass(GLIDE_TIME);
    assert_eq!(client.rows_above(), 4.5);
    for _ in 0..10 {
        client.turn_the_wheel(-3.0);
    }
    client.settle();
    assert_eq!(client.text(), numbered(8..=30));
    assert_eq!(site.server.upstream(), PAGE_DOWN);
    for _ in 0..10 {
        client.turn_the_wheel(3.0);
    }
    assert_eq!(client.text(), numbered(1..=23));
}

#[gpui::test]
fn end_goes_straight_to_the_end_and_pages_are_joined_on_the_way_up(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(200));
    let mut client = site.reader(cx);
    client.key("end");
    client.wait_for_page_with("line 200");
    client.settle();
    assert_eq!(client.text(), numbered(178..=200));
    assert_eq!(site.server.upstream(), END);
    client.key("up");
    client.settle();
    assert_eq!(client.text(), numbered(177..=199));
    assert_eq!(site.got(PAGE_UP), 2);
    assert_eq!(client.joined_rows(), numbered(134..=200));
    client.press_until("pageup", "line 1");
    assert_eq!(client.joined_rows(), site.all_rows());
}

#[gpui::test]
fn home_and_end_work_when_the_site_is_already_there(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(60));
    let mut client = site.reader(cx);
    client.press_until("space", "line 60");
    client.key("pageup");
    client.key("end");
    client.settle();
    assert_eq!(client.text(), numbered(38..=60));
    client.key("up");
    assert_eq!(client.text(), numbered(37..=59));
    client.key("home");
    client.settle();
    assert_eq!(client.text(), numbered(1..=23));
}

#[gpui::test]
fn a_key_at_the_very_end_goes_to_the_site_once_it_shows_the_last_page(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(150));
    let mut client = site.reader(cx);
    client.key("end");
    client.wait_for_page_with("line 150");
    client.settle();
    client.press_until("pageup", "line 1");
    while client.text() != numbered(128..=150) {
        client.key("pagedown");
    }
    assert!(site.pager.lock().unwrap().top < 100);
    client.key("space");
    client.wait_until("the list", |client| client.page().contains("list of"));
    assert_eq!(site.got(b" "), 1);
    assert!(client.lines()[0].contains("list of"));
}

#[gpui::test]
fn up_at_the_very_top_does_nothing(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(100));
    let mut client = site.reader(cx);
    client.key("up");
    client.key("pageup");
    client.settle();
    assert_eq!(client.text(), numbered(1..=23));
    assert_eq!(site.server.upstream(), b"");
}

#[gpui::test]
fn a_comment_shows_the_prompt_and_comes_back_to_the_same_place(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(60));
    let mut client = site.reader(cx);
    client.press_until("space", "line 60");
    client.key("pageup");
    let reading = client.text();
    client.cx.simulate_input("X");
    client.wait_for_page_with("Your comment");
    assert_eq!(client.lines()[23], "Your comment:");
    client.cx.simulate_input("so good");
    client.wait_for_page_with("so good");
    assert_eq!(site.got(b"so good"), 1);
    client.key("enter");
    client.wait_for_page_with("line 38");
    client.settle();
    assert_eq!(client.text(), reading);
    client.press_until("space", "a new comment");
    assert_eq!(client.joined_rows(), site.all_rows());
}

fn comment(client: &mut Client) {
    client.cx.simulate_input("X");
    client.wait_for_page_with("Your comment");
    client.cx.simulate_input("good");
    client.wait_for_page_with("good");
}

#[gpui::test]
fn a_comment_stays_in_the_article_and_never_shows_the_list(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_a_header(200));
    let mut client = site.reader_of("a title", cx);
    client.key("end");
    client.wait_for_page_with("line 200");
    client.settle();
    client.key("pageup");
    client.settle();
    let reading = client.text();
    comment(&mut client);
    client.cx.simulate_keystrokes("enter");
    for _ in 0..40 {
        client.keep_running_for(Duration::from_millis(5));
        let lines = client.lines();
        if !lines[23].contains("Your comment") {
            assert_eq!(lines[..ROWS_OF_TEXT], reading);
            assert!(lines[23].contains("瀏覽"), "{}", lines[23]);
        }
    }
    let sent = site.server.upstream();
    assert!(sent.ends_with(b"\r\x1b[C\x1b[4~"), "{sent:?}");
    client.press_until("space", "a new comment");
}

fn article_that_asks_to_confirm(lines: usize) -> Site {
    let mut pager = Pager::with_a_header(lines);
    pager.asks_to_confirm = true;
    Site::with(pager)
}

fn comment_and_answer(client: &mut Client, answer: &str) {
    client.cx.simulate_input("X");
    client.wait_for_page_with("Your comment");
    client.cx.simulate_input("so good");
    client.wait_for_page_with("so good");
    client.key("enter");
    client.wait_for_page_with("確定");
    client.cx.simulate_input(answer);
    client.key("enter");
}

fn shows_the_new_comment(client: &mut Client) -> bool {
    client
        .text()
        .last()
        .is_some_and(|line| line.starts_with("推 me: so good"))
}

#[gpui::test]
fn a_sent_comment_is_shown_at_once_wherever_the_person_was_reading(cx: &mut TestAppContext) {
    for reading in ["the end", "above the end", "the middle", "the top"] {
        let site = article_that_asks_to_confirm(300);
        let mut client = site.reader_of("a title", cx);
        match reading {
            "the end" | "above the end" => {
                client.key("end");
                client.wait_for_page_with("line 300");
                client.settle();
                if reading == "above the end" {
                    client.key("pageup");
                }
            }
            "the middle" => client.press_until("space", "line 60"),
            _ => {}
        }
        client.settle();
        comment_and_answer(&mut client, "y");
        client.wait_until("the new comment", |client| {
            client.page().contains("推 me: so good")
        });
        client.settle();
        assert!(shows_the_new_comment(&mut client), "{reading}");
        client.press_until("pageup", "line 250");
    }
}

#[gpui::test]
fn a_comment_answered_no_stays_where_the_person_was_reading(cx: &mut TestAppContext) {
    let site = article_that_asks_to_confirm(300);
    let mut client = site.reader_of("a title", cx);
    client.press_until("space", "line 60");
    client.settle();
    let reading = client.text();
    for answer in ["n", ""] {
        let before = site.got(b"\x1b[C");
        comment_and_answer(&mut client, answer);
        client.wait_until("the way back", |_| site.got(b"\x1b[C") == before + 1);
        client.settle();
        assert_eq!(client.text(), reading, "{answer:?}");
    }
    assert_eq!(site.got(END), 0);
}

#[gpui::test]
fn an_answer_that_was_changed_to_yes_counts_as_yes(cx: &mut TestAppContext) {
    let site = article_that_asks_to_confirm(300);
    let mut client = site.reader_of("a title", cx);
    client.cx.simulate_input("X");
    client.wait_for_page_with("Your comment");
    client.cx.simulate_input("so good");
    client.key("enter");
    client.wait_for_page_with("確定");
    client.cx.simulate_input("n");
    client.key("backspace");
    client.cx.simulate_input("y");
    client.key("enter");
    client.wait_until("the end", |_| site.got(END) == 1);
    client.settle();
    assert!(shows_the_new_comment(&mut client));
}

#[gpui::test]
fn a_comment_on_a_short_article_is_shown(cx: &mut TestAppContext) {
    let site = article_that_asks_to_confirm(23);
    let mut client = site.reader_of("a title", cx);
    comment_and_answer(&mut client, "y");
    client.wait_until("the end", |_| site.got(END) == 1);
    client.settle();
    assert!(shows_the_new_comment(&mut client));
}

#[gpui::test]
fn a_comment_in_the_middle_of_an_article_stays_there(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_a_header(300));
    let mut client = site.reader_of("a title", cx);
    client.press_until("space", "line 60");
    client.settle();
    let reading = client.text();
    comment(&mut client);
    client.key("enter");
    client.wait_until("the way back", |_| site.got(b"\x1b[C") == 1);
    client.settle();
    assert_eq!(client.text(), reading);
    assert_eq!(site.got(END), 0);
    client.press_until("space", "line 200");
}

#[gpui::test]
fn another_article_under_the_cursor_is_not_entered(cx: &mut TestAppContext) {
    let mut pager = Pager::with_a_header(100);
    pager.listed_author = "someone";
    let site = Site::with(pager);
    let mut client = site.reader_of("a title", cx);
    comment(&mut client);
    client.key("enter");
    client.wait_for_page_with("list of");
    client.settle();
    assert!(client.lines()[0].contains("list of"));
    assert_eq!(site.got(b"\x1b[C"), 0);
}

#[gpui::test]
fn leaving_an_article_does_not_enter_it_again(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_a_header(100));
    let mut client = site.reader_of("a title", cx);
    client.key("left");
    client.wait_for_page_with("list of");
    client.settle();
    assert!(client.lines()[0].contains("list of"));
    assert_eq!(site.server.upstream(), b"\x1b[D");
}

#[gpui::test]
fn the_list_is_shown_when_the_article_does_not_come_back(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_a_header(100));
    let mut client = site.reader_of("a title", cx);
    comment(&mut client);
    let list = {
        let mut pager = site.pager.lock().unwrap();
        pager.answers = false;
        pager.place = Place::List;
        pager.page()
    };
    client.page_gets(&list);
    assert!(client.lines()[23].contains("瀏覽"));
    client.cx.simulate_input("q");
    client.settle();
    assert_eq!(site.got(b"q"), 0);
    client.pass(PATIENCE);
    assert!(client.lines()[0].contains("list of"));
}

#[gpui::test]
fn keys_pressed_on_the_way_back_reach_the_article(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_a_header(100));
    let mut client = site.reader_of("a title", cx);
    comment(&mut client);
    let page = |place| {
        let mut pager = site.pager.lock().unwrap();
        pager.answers = false;
        pager.place = place;
        pager.page()
    };
    client.page_gets(&page(Place::List));
    client.cx.simulate_input("?");
    client.settle();
    assert_eq!(site.got(b"?"), 0);
    client.page_gets(&page(Place::Article));
    client.settle();
    assert!(site.server.upstream().ends_with(b"\x1b[C?"));
}

#[gpui::test]
fn scrolling_right_after_a_comment_stays_in_the_article(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_a_header(200));
    let mut client = site.reader_of("a title", cx);
    client.key("end");
    client.wait_for_page_with("line 200");
    client.settle();
    comment(&mut client);
    client.cx.simulate_keystrokes("enter up up down");
    client.wait_until("the end again", |_| site.got(END) == 2);
    client.settle();
    assert_eq!(client.text(), numbered(178..=200));
    assert_eq!(site.got(b"\x1b[B"), 0);
    assert_eq!(site.got(b"\x1b[C"), 1);
}

#[gpui::test]
fn moving_the_caret_in_a_comment_still_comes_back(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_a_header(100));
    let mut client = site.reader_of("a title", cx);
    comment(&mut client);
    client.key("left");
    client.settle();
    client.key("enter");
    client.wait_until("the way back", |_| site.got(b"\x1b[C") == 1);
    client.settle();
    assert_eq!(client.joined_rows()[2], "line 3");
}

#[gpui::test]
fn a_comment_while_a_page_is_on_its_way_comes_back(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_a_header(300));
    let mut client = site.reader_of("a title", cx);
    site.pager.lock().unwrap().answers = false;
    let reading = client.text();
    client.key("down");
    client.cx.simulate_input("X");
    let (page_on_its_way, prompt) = {
        let mut pager = site.pager.lock().unwrap();
        pager.answers = true;
        (pager.answer(PAGE_DOWN), pager.answer(b"X"))
    };
    client.page_gets(&page_on_its_way);
    client.page_gets(&prompt);
    assert_eq!(client.lines()[23], "Your comment:");
    client.key("enter");
    client.wait_until("the way back", |_| site.got(b"\x1b[C") == 1);
    client.settle();
    assert_eq!(client.text(), reading);
}

#[gpui::test]
fn the_first_page_drawn_twice_asks_for_the_end_once(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_a_header(200));
    let mut client = site.reader_of("a title", cx);
    client.key("end");
    client.wait_for_page_with("line 200");
    client.settle();
    let reading = client.text();
    comment(&mut client);
    let pages = {
        let mut pager = site.pager.lock().unwrap();
        pager.answers = false;
        pager.place = Place::List;
        let list = pager.page();
        pager.place = Place::Article;
        pager.top = 0;
        let first = pager.page();
        pager.top = pager.last_top();
        [list, first.clone(), first, pager.page()]
    };
    for page in &pages {
        client.page_gets(page);
        assert_eq!(client.text(), reading);
    }
    client.settle();
    assert_eq!(site.got(END), 2);
}

#[gpui::test]
fn leaving_works_while_a_page_is_awaited_and_drops_the_long_page(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(100));
    let mut client = site.reader(cx);
    client.press_until("space", "line 50");
    client.key("space");
    client.key("left");
    client.wait_until("the list", |client| client.page().contains("list of"));
    assert!(client.lines()[0].contains("list of"));
    client.key("enter");
    client.wait_for_page_with("line 1");
    client.settle();
    assert_eq!(client.joined_rows(), numbered(1..=23));
}

#[gpui::test]
fn another_article_starts_a_new_long_page(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(100));
    let mut client = site.reader(cx);
    client.press_until("space", "line 60");
    let mut other = Pager::new((1..=80).map(|number| vec![format!("other {number}")]));
    client.page_gets(&other.page());
    assert_eq!(client.first_line(), "other 1");
    other.top = 50;
    client.page_gets(&other.page());
    assert_eq!(client.first_line(), "other 51");
    assert_eq!(client.joined_rows().len(), ROWS_OF_TEXT);
}

#[gpui::test]
fn a_status_row_that_does_not_add_up_leaves_everything_as_it_was(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(100));
    let mut client = site.reader(cx);
    let page = Pager::with_lines(100).page();
    let changed = String::from_utf8_lossy(&page).contains("01~23");
    assert!(changed);
    let at = page.windows(5).position(|bytes| bytes == b"01~23").unwrap();
    let mut wrong = page.clone();
    wrong[at..at + 5].copy_from_slice(b"01~19");
    client.page_gets(&wrong);
    assert_eq!(client.first_line(), "line 1");
    site.stops_answering();
    client.key("up");
    client.key("space");
    let keys = || site.got(LINE_UP) + site.got(b" ");
    client.wait_until("both keys at the site", |_| keys() >= 2);
    client.settle();
    assert_eq!(keys(), 2);
}

#[gpui::test]
fn a_page_that_is_still_arriving_changes_nothing(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(100));
    let mut client = site.reader(cx);
    site.pager.lock().unwrap().answers = false;
    client.key("space");
    client.settle();
    client.page_gets(b"\x1b[1;1Hhalf of the next page");
    assert_eq!(client.text(), numbered(1..=23));
    client.pass(PATIENCE);
    assert_eq!(client.first_line(), "half of the next page");
}

#[gpui::test]
fn a_selection_copies_text_across_pages_and_stays_on_it(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(200));
    let mut client = site.reader(cx);
    client.press_until("space", "line 40");
    client.settle();
    client.drag(
        Position { row: 0, column: 0 },
        Position { row: 2, column: 7 },
    );
    assert_eq!(
        client.copied().as_deref(),
        Some("line 23\nline 24\nline 25")
    );
    client.key("space");
    client.settle();
    assert_eq!(
        client.copied().as_deref(),
        Some("line 23\nline 24\nline 25")
    );
}

#[gpui::test]
fn reconnecting_forgets_the_article(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(100));
    let mut client = site.reader(cx);
    client.press_until("space", "line 60");
    client.click_reconnect();
    client.wait_for_page_with("line 1");
    client.settle();
    assert_eq!(client.joined_rows(), numbered(1..=23));
    site.server
        .wait_for_upstream(|bytes| bytes.starts_with(PAGE_DOWN), TIMEOUT);
}
