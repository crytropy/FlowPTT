use std::time::{Duration, Instant};

use bbs_app::grid_view::PATIENCE;
use bbs_app::live_mode::PAUSE_BUTTON;
use bbs_app::live_window::{LIVE_MODE_BUTTON, LIVE_MODE_ENDED_NOTICE};
use bbs_app::session::ConnectionStatus;
use gpui::TestAppContext;

use crate::live_mode::{comment, live, long_thread, numbered};
use crate::long_page::{SERIES, Site};
use crate::{Client, LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY, TIMEOUT};

const LEFT: &[u8] = b"\x1b[D";
const RIGHT: &[u8] = b"\x1b[C";
const END: &[u8] = b"\x1b[4~";
const INTERVAL: Duration = Duration::from_secs(3);
const MOMENT: Duration = Duration::from_millis(100);
const WAITS: &str = "每 3 秒更新";
const UPDATES: &str = "更新中";
const PAUSED: &str = "已暫停";

fn one_update() -> Vec<u8> {
    [LEFT, RIGHT, END].concat()
}

impl Site {
    fn sent_since_entering(&self) -> Vec<u8> {
        self.server.upstream()[END.len()..].to_vec()
    }

    fn gets_comments(&self, numbers: std::ops::RangeInclusive<usize>) {
        let mut pager = self.pager.lock().unwrap();
        pager
            .lines
            .extend(numbers.map(|number| vec![comment(number)]));
    }

    fn stops_answering(&self) {
        self.pager.lock().unwrap().answers = false;
    }

    fn answers_again(&self) {
        self.pager.lock().unwrap().answers = true;
    }
}

impl Client<'_> {
    fn finish_the_update(&mut self) {
        let deadline = Instant::now() + TIMEOUT;
        while self.shows(UPDATES) {
            assert!(Instant::now() < deadline, "the update never ends");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn wait_for_an_update(&mut self) {
        self.pass(INTERVAL);
        self.finish_the_update();
    }
}

#[gpui::test]
fn new_comments_are_added_every_three_seconds(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    assert!(client.shows(WAITS));
    for last in [61, 63] {
        let before = site.sent_since_entering();
        let first = if last == 61 { 61 } else { 62 };
        site.gets_comments(first..=last);
        client.pass(INTERVAL - MOMENT);
        client.settle();
        assert_eq!(site.sent_since_entering(), before);
        client.pass(MOMENT);
        assert!(client.shows(UPDATES));
        client.finish_the_update();
        assert!(client.shows(WAITS));
        assert_eq!(site.sent_since_entering(), [before, one_update()].concat());
        let listed = client.listed();
        assert_eq!(listed, numbered(last + 1 - listed.len()..=last));
    }
    client.key("home");
    assert_eq!(client.listed()[0], numbered(38..=38)[0]);
}

#[gpui::test]
fn the_interval_starts_when_the_update_before_has_ended(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    site.stops_answering();
    client.pass(INTERVAL);
    client.settle();
    client.pass(INTERVAL);
    client.settle();
    assert_eq!(site.sent_since_entering(), LEFT);
}

#[gpui::test]
fn an_update_goes_through_the_list_of_a_search_too(cx: &mut TestAppContext) {
    let mut pager = long_thread();
    pager.list = SERIES;
    let site = Site::with(pager);
    let mut client = live(&site, cx);
    site.gets_comments(61..=61);
    client.wait_for_an_update();
    assert_eq!(client.listed().last(), numbered(61..=61).last());
    assert_eq!(site.sent_since_entering(), one_update());
}

#[gpui::test]
fn an_article_of_one_page_needs_no_key_to_the_end(cx: &mut TestAppContext) {
    let mut pager = long_thread();
    pager.lines.drain(2..85);
    let site = Site::with(pager);
    let mut client = site.reader_of("a title", cx);
    client.key(crate::live_mode::TOGGLE);
    site.gets_comments(61..=61);
    let before = site.server.upstream();
    client.wait_for_an_update();
    assert_eq!(client.listed().last(), numbered(61..=61).last());
    assert_eq!(
        site.server.upstream()[before.len()..],
        [LEFT, RIGHT].concat()
    );
}

#[gpui::test]
fn the_list_stays_in_sight_through_every_step(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    let listed = client.listed();
    site.stops_answering();
    client.pass(INTERVAL);
    for key in [LEFT, RIGHT] {
        let answer = {
            let mut pager = site.pager.lock().unwrap();
            pager.answers = true;
            let answer = pager.answer(key);
            pager.answers = false;
            answer
        };
        client.page_gets(&answer);
        assert!(client.is_live());
        assert_eq!(client.listed(), listed);
    }
}

#[gpui::test]
fn nothing_is_sent_while_paused_and_going_on_updates_at_once(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    client.click(PAUSE_BUTTON);
    assert!(client.shows(PAUSED));
    site.gets_comments(61..=61);
    client.pass(INTERVAL * 10);
    client.keep_running_for(LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY);
    assert_eq!(site.sent_since_entering(), b"");
    client.click(PAUSE_BUTTON);
    client.finish_the_update();
    assert_eq!(site.sent_since_entering(), one_update());
    assert_eq!(client.listed().last(), numbered(61..=61).last());
    client.wait_for_an_update();
    assert_eq!(
        site.sent_since_entering(),
        [one_update(), one_update()].concat()
    );
    client.key("home");
    assert_eq!(client.listed()[0], numbered(38..=38)[0]);
}

#[gpui::test]
fn a_pause_in_the_middle_of_an_update_sends_nothing_more(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    client.pass(INTERVAL);
    client.click(PAUSE_BUTTON);
    let sent = site.sent_since_entering();
    client.keep_running_for(LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY);
    client.pass(PATIENCE * 2);
    client.settle();
    assert!(client.is_live());
    assert_eq!(site.sent_since_entering(), sent);
    client.click(PAUSE_BUTTON);
    client.finish_the_update();
    let twice = [one_update(), one_update()].concat();
    assert_eq!(site.sent_since_entering(), twice);
}

#[gpui::test]
fn leaving_stops_the_keys(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    site.gets_comments(61..=61);
    client.wait_for_an_update();
    client.click(LIVE_MODE_BUTTON);
    assert!(!client.is_live());
    assert!(client.text()[22].contains("comment 61"));
    client.pass(INTERVAL * 10);
    client.keep_running_for(LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY);
    assert_eq!(site.sent_since_entering(), one_update());
    client.press_until("pageup", "line 3");
}

#[gpui::test]
fn leaving_in_the_middle_of_an_update_shows_where_the_site_is(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    site.stops_answering();
    client.pass(INTERVAL);
    client.settle();
    client.click(LIVE_MODE_BUTTON);
    assert!(!client.is_live());
    site.answers_again();
    let list = site.pager.lock().unwrap().answer(LEFT);
    client.page_gets(&list);
    client.pass(PATIENCE * 2);
    client.settle();
    assert!(client.first_line().contains("list of"));
    assert_eq!(site.sent_since_entering(), LEFT);
}

#[gpui::test]
fn without_live_mode_nothing_is_sent_as_time_passes(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = site.reader_of("a title", cx);
    client.pass(INTERVAL * 100);
    client.keep_running_for(LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY);
    assert_eq!(site.server.upstream(), b"");
}

#[gpui::test]
fn another_article_under_the_cursor_ends_live_mode(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    site.pager.lock().unwrap().listed_author = "nobody";
    client.pass(INTERVAL);
    client.wait_for_page_with("list of");
    client.settle();
    assert!(!client.is_live());
    assert!(client.shows(LIVE_MODE_ENDED_NOTICE));
    assert!(client.first_line().contains("list of"));
    client.pass(INTERVAL * 10);
    client.settle();
    assert_eq!(site.sent_since_entering(), LEFT);
}

#[gpui::test]
fn an_unknown_page_in_an_update_ends_live_mode_after_the_wait(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    site.stops_answering();
    client.pass(INTERVAL);
    client.page_gets(b"\x1b[m\x1b[H\x1b[2Jsomething else");
    assert!(client.is_live());
    client.pass(PATIENCE);
    assert!(!client.is_live());
    assert!(client.shows(LIVE_MODE_ENDED_NOTICE));
    assert_eq!(client.first_line(), "something else");
    assert_eq!(site.sent_since_entering(), LEFT);
}

#[gpui::test]
fn an_answer_that_never_comes_skips_only_that_update(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    site.stops_answering();
    client.pass(INTERVAL);
    client.settle();
    client.pass(PATIENCE);
    assert!(client.is_live());
    assert!(client.shows(WAITS));
    site.answers_again();
    site.gets_comments(61..=61);
    client.wait_for_an_update();
    assert_eq!(client.listed().last(), numbered(61..=61).last());
    assert_eq!(site.sent_since_entering(), [LEFT, &one_update()].concat());
}

#[gpui::test]
fn an_update_goes_on_from_the_list_the_one_before_was_left_on(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    site.stops_answering();
    client.pass(INTERVAL);
    let list = {
        let mut pager = site.pager.lock().unwrap();
        pager.answers = true;
        let list = pager.answer(LEFT);
        pager.answers = false;
        list
    };
    client.page_gets(&list);
    client.pass(PATIENCE);
    client.settle();
    site.answers_again();
    client.wait_for_an_update();
    assert_eq!(
        site.sent_since_entering(),
        [LEFT, RIGHT, RIGHT, END].concat()
    );
    assert!(client.is_live());
}

#[gpui::test]
fn losing_the_connection_in_an_update_ends_live_mode(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    site.stops_answering();
    client.pass(INTERVAL);
    site.server.hang_up();
    client.wait_for_status(ConnectionStatus::Disconnected);
    assert!(!client.is_live());
    assert!(client.shows("已斷線"));
}

#[gpui::test]
fn reconnecting_from_live_mode_gives_no_reason_for_leaving_it(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    client.click_reconnect();
    assert!(!client.is_live());
    assert!(!client.shows(LIVE_MODE_ENDED_NOTICE));
}
