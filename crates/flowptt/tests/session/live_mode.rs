use flowptt::article_page::text_in;
use flowptt::comment_list_view::{COMMENT_LIST, COMMENT_SCROLLBAR};
use flowptt::glide::GLIDE_TIME;
use flowptt::grid_placement::GridPlacement;
use flowptt::grid_view::{GRID, PATIENCE, PATIENCE_WITH_A_KEY};
use flowptt::live_window::LIVE_MODE_BUTTON;
use flowptt::session::ConnectionStatus;
use flowptt::settings::LiveSettings;
use gpui::{Modifiers, ScrollDelta, ScrollEvent, TestAppContext, point, px, size};

use crate::long_page::{Pager, Site};
use crate::{Client, LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY};

const END: &[u8] = b"\x1b[4~";
const PAGE_DOWN: &[u8] = b"\x1b[6~";
pub(crate) const TOGGLE: &str = "ctrl-shift-l";
const LINES_OF_THE_ARTICLE: usize = 40;

pub(crate) fn comment(number: usize) -> String {
    comment_saying(&format!("comment {number}"))
}

pub(crate) fn comment_saying(content: &str) -> String {
    format!("\x1b[1;37m推 \x1b[33msomebody\x1b[m\x1b[33m: {content}\x1b[m\x1b[68G12/30 16:36")
}

pub(crate) fn thread(comments: impl IntoIterator<Item = String>) -> Pager {
    let mut pager = Pager::with_a_header(LINES_OF_THE_ARTICLE);
    for row in [
        "--",
        "※ 發信站: 批踢踢實業坊(ptt.cc)",
        "※ 文章網址: https://a.example/",
    ] {
        pager.lines.push(vec![row.to_owned()]);
    }
    pager
        .lines
        .extend(comments.into_iter().map(|row| vec![row]));
    pager
}

pub(crate) fn long_thread() -> Pager {
    thread((1..=60).map(comment))
}

pub(crate) fn numbered(numbers: std::ops::RangeInclusive<usize>) -> Vec<String> {
    numbers
        .map(|number| format!("推 somebody: comment {number}"))
        .collect()
}

impl Client<'_> {
    pub(crate) fn listed(&mut self) -> Vec<String> {
        self.cx.run_until_parked();
        let comments = self
            .live
            .read_with(self.cx, |live, cx| live.comments_in_live_mode(cx).cloned())
            .expect("live mode is on");
        comments.read_with(self.cx, |view, cx| {
            view.rows_in_sight(cx)
                .map(|(_, row)| text_in(view.list().cells(row)))
                .collect()
        })
    }

    pub(crate) fn is_live(&mut self) -> bool {
        let shows_the_list = self.shows(COMMENT_LIST);
        assert_ne!(shows_the_list, self.shows(GRID));
        shows_the_list
    }

    fn enter_live_mode(&mut self) {
        self.click(LIVE_MODE_BUTTON);
        assert!(self.is_live());
    }

    pub(crate) fn leave_room_for_one_page_of_comments(&mut self) {
        self.resize_the_window(1000.0, 510.0);
    }

    pub(crate) fn resize_the_window(&mut self, width: f32, height: f32) {
        self.cx.simulate_resize(size(px(width), px(height)));
        self.cx.run_until_parked();
    }

    fn list_placement(&mut self) -> GridPlacement {
        let bounds = self.cx.debug_bounds(COMMENT_LIST).unwrap();
        let scale_factor = self.cx.update(|window, _| window.scale_factor());
        GridPlacement::filling(LiveSettings::default().font_size, bounds, scale_factor).0
    }

    pub(crate) fn line_height_of_the_list(&mut self) -> f32 {
        let placement = self.list_placement();
        let scale_factor = self.cx.update(|window, _| window.scale_factor());
        placement.metrics.line_height as f32 / scale_factor
    }

    pub(crate) fn turn_the_wheel_over_the_list(&mut self, lines: f32) {
        let position = self.cx.debug_bounds(COMMENT_LIST).unwrap().center();
        self.cx.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Lines(point(0.0, lines)),
            modifiers: Modifiers::none(),
            ..Default::default()
        });
        self.pass(GLIDE_TIME);
    }
}

fn reading<'a>(site: &Site, cx: &'a mut TestAppContext) -> Client<'a> {
    site.reader_of("a title", cx)
}

pub(crate) fn live<'a>(site: &Site, cx: &'a mut TestAppContext) -> Client<'a> {
    let mut client = reading(site, cx);
    client.enter_live_mode();
    client.wait_until("the last page", |client| client.page().contains("(100%)"));
    client.settle();
    client
}

#[gpui::test]
fn entering_asks_for_the_last_page_once_and_lists_its_comments(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    assert_eq!(client.listed(), numbered(38..=60));
    client.keep_running_for(LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY);
    assert_eq!(site.server.upstream(), END);
}

#[gpui::test]
fn nothing_is_sent_when_the_last_page_was_already_read(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = reading(&site, cx);
    client.key("end");
    client.wait_for_page_with("comment 60");
    client.settle();
    client.key("up");
    client.settle();
    let sent = site.server.upstream();
    client.key(TOGGLE);
    client.settle();
    assert_eq!(client.listed(), numbered(38..=60));
    assert_eq!(site.server.upstream(), sent);
}

#[gpui::test]
fn the_shortcut_and_the_button_both_leave_at_the_very_end(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    for leave in ["button", "shortcut"] {
        if leave == "button" {
            client.click(LIVE_MODE_BUTTON);
        } else {
            client.key(TOGGLE);
            assert!(client.is_live());
            client.key(TOGGLE);
        }
        assert!(!client.is_live(), "{leave}");
        assert!(client.text()[22].contains("comment 60"), "{leave}");
    }
    client.key("up");
    client.settle();
    assert!(client.text()[22].contains("comment 59"));
    client.press_until("pageup", "line 3");
    assert_eq!(
        client.joined_rows().len(),
        site.pager.lock().unwrap().lines.len()
    );
}

#[gpui::test]
fn a_comment_after_live_mode_works_as_before(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    client.key(TOGGLE);
    client.cx.simulate_input("X");
    client.wait_for_page_with("Your comment");
    client.key("enter");
    client.wait_until("the new comment", |client| {
        client.page().contains("a new comment")
    });
    client.settle();
    assert_eq!(client.text()[22], "a new comment");
}

#[gpui::test]
fn live_mode_is_only_for_articles(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = reading(&site, cx);
    client.key("left");
    client.wait_for_page_with("list of");
    client.settle();
    let sent = site.server.upstream();
    client.click(LIVE_MODE_BUTTON);
    assert!(!client.is_live());
    client.key(TOGGLE);
    assert!(!client.is_live());
    assert_eq!(site.server.upstream(), sent);
}

#[gpui::test]
fn live_mode_does_not_start_while_a_comment_is_written(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = reading(&site, cx);
    client.cx.simulate_input("X");
    client.key(TOGGLE);
    assert!(!client.is_live());
    client.wait_for_page_with("Your comment");
    client.key(TOGGLE);
    assert!(!client.is_live());
    assert_eq!(site.server.upstream(), b"X");
}

#[gpui::test]
fn no_key_of_the_person_reaches_the_site_before_enter(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    client.cx.simulate_input("Xqy% ");
    client
        .cx
        .write_to_clipboard(gpui::ClipboardItem::new_string("pasted\n".to_owned()));
    for key in [
        "escape",
        "left",
        "right",
        "up",
        "down",
        "pageup",
        "pagedown",
        "home",
        "end",
        "tab",
        "backspace",
        "ctrl-q",
        "ctrl-shift-v",
        "shift-insert",
        "space",
    ] {
        client.press(key);
        assert!(client.is_live(), "{key}");
    }
    client.turn_the_wheel_over_the_list(3.0);
    client.keep_running_for(LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY);
    assert_eq!(site.server.upstream(), END);
}

#[gpui::test]
fn keys_and_the_wheel_scroll_the_list(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    let line_height = client.line_height_of_the_list();
    let around_the_list = {
        let bounds = client.cx.debug_bounds(COMMENT_LIST).unwrap();
        let window = client.cx.update(|window, _| window.viewport_size());
        f32::from(window.height - bounds.size.height)
    };
    client.resize_the_window(800.0, around_the_list + 10.0 * line_height);
    let first = |client: &mut Client| client.listed()[0].clone();
    let comment = |number: usize| format!("推 somebody: comment {number}");
    assert_eq!(first(&mut client), comment(51));
    assert!(!client.shows(COMMENT_SCROLLBAR));
    for (key, expected) in [
        ("up", 50),
        ("down", 51),
        ("down", 51),
        ("pageup", 42),
        ("pagedown", 51),
        ("home", 38),
        ("up", 38),
        ("down", 39),
        ("end", 51),
    ] {
        client.key(key);
        assert_eq!(first(&mut client), comment(expected), "{key}");
        assert_eq!(client.shows(COMMENT_SCROLLBAR), expected < 51, "{key}");
    }
    client.turn_the_wheel_over_the_list(3.0);
    assert_eq!(first(&mut client), comment(48));
    client.turn_the_wheel_over_the_list(-9.0);
    assert_eq!(first(&mut client), comment(51));
}

#[gpui::test]
fn a_larger_window_shows_more_rows_of_the_same_size(cx: &mut TestAppContext) {
    let long = "很長的推文".repeat(5);
    let site = Site::with(thread((1..=60).map(|_| comment_saying(&long))));
    let mut client = live(&site, cx);
    client.resize_the_window(1200.0, 300.0);
    let (small, few) = (client.list_placement().metrics, client.listed());
    client.resize_the_window(1200.0, 500.0);
    let (large, more) = (client.list_placement().metrics, client.listed());
    assert_eq!(small, large);
    assert!(more.len() > few.len());
    assert_eq!(more[0], format!("推 somebody: {long}"));
    client.resize_the_window(320.0, 500.0);
    assert_eq!(client.list_placement().metrics, small);
    let folded = client.listed();
    assert_eq!(
        folded[folded.len() - 2..].concat(),
        format!("推 somebody: {long}")
    );
}

#[gpui::test]
fn an_address_in_a_comment_opens_on_a_click(cx: &mut TestAppContext) {
    let site = Site::with(thread([
        comment_saying("see https://a.example/b now"),
        comment(2),
    ]));
    let mut client = live(&site, cx);
    let row = client
        .listed()
        .iter()
        .position(|row| row.contains("a.example"))
        .unwrap();
    let placement = client.list_placement();
    let space_above = px(client.space_above_the_comments());
    for (column, opened) in [(5, None), (45, None), (22, Some("https://a.example/b"))] {
        let place = placement.cell_bounds(bbs_screen::Position { row, column });
        let place = place.center() + point(px(0.0), space_above);
        client.cx.simulate_click(place, Modifiers::none());
        client.cx.run_until_parked();
        assert_eq!(client.cx.opened_url().as_deref(), opened, "{column}");
    }
}

#[gpui::test]
fn losing_the_connection_ends_live_mode(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    site.server.hang_up();
    client.wait_for_status(ConnectionStatus::Disconnected);
    assert!(!client.is_live());
    assert!(client.shows("已斷線"));
    assert!(client.text()[22].contains("comment 60"));
}

#[gpui::test]
fn a_last_page_that_never_comes_ends_live_mode(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = reading(&site, cx);
    site.pager.lock().unwrap().answers = false;
    client.enter_live_mode();
    client.settle();
    client.pass(PATIENCE);
    assert!(!client.is_live());
    assert_eq!(
        client.first_line(),
        " 作者  somebody (Some Body)            看板  Test"
    );
    assert_eq!(site.server.upstream(), END);
}

#[gpui::test]
fn the_key_to_the_end_waits_for_a_key_the_site_has_not_answered(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = reading(&site, cx);
    client.cx.simulate_input("?");
    client.enter_live_mode();
    client.settle();
    assert_eq!(site.server.upstream(), b"?");
    client.pass(PATIENCE_WITH_A_KEY);
    client.wait_until("the last page", |client| client.page().contains("(100%)"));
    client.settle();
    assert_eq!(client.listed(), numbered(38..=60));
    assert_eq!(site.server.upstream(), [b"?", END].concat());
}

#[gpui::test]
fn the_key_to_the_end_waits_for_a_page_already_asked_for(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = reading(&site, cx);
    site.pager.lock().unwrap().answers = false;
    client.key("down");
    client.enter_live_mode();
    client.settle();
    assert_eq!(site.server.upstream(), PAGE_DOWN);
    site.pager.lock().unwrap().answers = true;
    client.pass(PATIENCE);
    client.wait_until("the last page", |client| client.page().contains("(100%)"));
    client.settle();
    assert_eq!(client.listed(), numbered(38..=60));
    assert_eq!(site.server.upstream(), [PAGE_DOWN, END].concat());
}

#[gpui::test]
fn a_last_page_that_arrives_in_pieces_keeps_live_mode_on(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = reading(&site, cx);
    site.pager.lock().unwrap().answers = false;
    client.enter_live_mode();
    client.page_gets(b"\x1b[m\x1b[H\x1b[2Jhalf a page");
    assert!(client.is_live());
    assert_eq!(client.listed(), [""; 0]);
}

#[gpui::test]
fn an_unknown_page_ends_live_mode(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    client.page_gets(b"\x1b[m\x1b[H\x1b[2Jthe article is gone");
    assert!(!client.is_live());
    assert_eq!(client.first_line(), "the article is gone");
}

#[gpui::test]
fn leaving_before_the_last_page_comes_does_not_hide_the_list(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = reading(&site, cx);
    site.pager.lock().unwrap().answers = false;
    client.enter_live_mode();
    client.settle();
    client.key(TOGGLE);
    assert!(!client.is_live());
    site.pager.lock().unwrap().answers = true;
    client.key("left");
    client.wait_for_page_with("list of");
    client.settle();
    assert!(client.first_line().contains("list of"));
    client.pass(PATIENCE_WITH_A_KEY);
    client.turn_the_wheel(-3.0);
    client.settle();
    assert_eq!(site.server.upstream(), [END, b"\x1b[D"].concat());
}

#[gpui::test]
fn a_last_page_that_comes_after_leaving_is_shown_at_its_end(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = reading(&site, cx);
    site.pager.lock().unwrap().answers = false;
    client.enter_live_mode();
    client.settle();
    client.key(TOGGLE);
    let last_page = {
        let mut pager = site.pager.lock().unwrap();
        pager.answers = true;
        pager.answer(END)
    };
    client.page_gets(&last_page);
    assert!(!client.is_live());
    assert!(client.text()[22].contains("comment 60"));
}
