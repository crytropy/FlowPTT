use std::time::{Duration, Instant};

use bbs_app::article_page::text_in;
use bbs_app::comment_list_view::NEW_COMMENTS_BUTTON;
use bbs_app::grid_view::PATIENCE;
use bbs_app::live_mode::PAUSE_BUTTON;
use bbs_app::live_window::{LIVE_MODE_BUTTON, LIVE_MODE_ENDED_NOTICE};
use bbs_app::session::ConnectionStatus;
use bbs_app::settings::LiveSettings;
use gpui::{Modifiers, TestAppContext, WindowVisibility};

use crate::live_mode::{comment, comment_saying, live, long_thread, numbered, thread};
use crate::long_page::{SERIES, Site};
use crate::{Client, LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY, TIMEOUT};

const LEFT: &[u8] = b"\x1b[D";
const RIGHT: &[u8] = b"\x1b[C";
const END: &[u8] = b"\x1b[4~";
const PAGE_UP: &[u8] = b"\x1b[5~";
const PAGE_DOWN: &[u8] = b"\x1b[6~";
pub(crate) const INTERVAL: Duration = Duration::from_secs(3);
const MOMENT: Duration = Duration::from_millis(100);
pub(crate) const PAUSED: &str = "已暫停";

pub(crate) fn one_update() -> Vec<u8> {
    [LEFT, RIGHT, END].concat()
}

impl Site {
    pub(crate) fn sent_since_entering(&self) -> Vec<u8> {
        self.server.upstream()[END.len()..].to_vec()
    }

    pub(crate) fn gets_comments(&self, numbers: std::ops::RangeInclusive<usize>) {
        let mut pager = self.pager.lock().unwrap();
        pager
            .lines
            .extend(numbers.map(|number| vec![comment(number)]));
    }

    pub(crate) fn stops_answering(&self) {
        self.pager.lock().unwrap().answers = false;
    }

    pub(crate) fn would_answer(&self, key: &[u8]) -> Vec<u8> {
        let mut pager = self.pager.lock().unwrap();
        let answers = std::mem::replace(&mut pager.answers, true);
        let answer = pager.answer(key);
        pager.answers = answers;
        answer
    }

    pub(crate) fn answers_again(&self) {
        self.pager.lock().unwrap().answers = true;
    }
}

impl Client<'_> {
    pub(crate) fn is_updating(&mut self) -> bool {
        self.cx.run_until_parked();
        self.live.read_with(self.cx, |window, cx| {
            window
                .live_mode()
                .is_some_and(|live| live.read(cx).is_updating())
        })
    }

    pub(crate) fn finish_the_update(&mut self) {
        let deadline = Instant::now() + TIMEOUT;
        while self.is_updating() {
            assert!(Instant::now() < deadline, "the update never ends");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn interval(&mut self) -> Duration {
        let seconds = self.with_grid(|grid, _, _| grid.live_settings().seconds_between_updates);
        Duration::from_secs(seconds.into())
    }

    pub(crate) fn wait_for_an_update(&mut self) {
        let interval = self.interval();
        self.pass(interval);
        self.finish_the_update();
    }
}

#[gpui::test]
fn new_comments_are_added_every_three_seconds(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    assert!(!client.is_updating());
    for last in [61, 63] {
        let before = site.sent_since_entering();
        let first = if last == 61 { 61 } else { 62 };
        site.gets_comments(first..=last);
        client.pass(INTERVAL - MOMENT);
        client.settle();
        assert_eq!(site.sent_since_entering(), before);
        client.pass(MOMENT);
        client.finish_the_update();
        assert!(!client.is_updating());
        assert_eq!(site.sent_since_entering(), [before, one_update()].concat());
        assert_eq!(client.whole_list(), numbered(38..=last));
        assert_eq!(client.listed().last(), numbered(last..=last).last());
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
        client.page_gets(&site.would_answer(key));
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
    client.settle();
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
fn leaving_at_any_step_of_an_update_ends_at_the_end_of_the_article(cx: &mut TestAppContext) {
    for paused in [false, true] {
        for steps in 0..3 {
            let site = Site::with(long_thread());
            let mut client = live(&site, cx);
            site.gets_comments(61..=61);
            site.stops_answering();
            client.pass(INTERVAL);
            client.settle();
            for key in &[LEFT, RIGHT][..steps] {
                client.page_gets(&site.would_answer(key));
                client.settle();
            }
            let next = [LEFT, RIGHT, END][steps];
            if paused {
                client.click(PAUSE_BUTTON);
                client.page_gets(&site.would_answer(next));
                site.answers_again();
            }
            client.click(LIVE_MODE_BUTTON);
            assert!(!client.is_live());
            assert!(!client.first_line().contains("list of"));
            site.answers_again();
            if !paused {
                client.page_gets(&site.would_answer(next));
            }
            client.wait_until("the new comment", |client| {
                client.page().contains("comment 61")
            });
            client.settle();
            assert!(client.text()[22].contains("comment 61"), "{steps} {paused}");
            client.pass(INTERVAL * 10);
            client.settle();
            assert_eq!(site.sent_since_entering(), one_update(), "{steps} {paused}");
        }
    }
}

#[gpui::test]
fn leaving_while_pages_are_read_back_ends_at_the_end(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    site.gets_comments(61..=160);
    site.stops_answering();
    client.pass(INTERVAL);
    for key in [LEFT, RIGHT, END, PAGE_UP] {
        client.settle();
        client.page_gets(&site.would_answer(key));
    }
    client.settle();
    client.click(LIVE_MODE_BUTTON);
    site.answers_again();
    client.page_gets(&site.would_answer(PAGE_UP));
    client.page_gets(&site.would_answer(END));
    client.settle();
    assert!(client.text()[22].contains("comment 160"));
    assert_eq!(
        site.sent_since_entering(),
        [&one_update(), PAGE_UP, PAGE_UP, END].concat()
    );
}

#[gpui::test]
fn leaving_an_edited_article_still_ends_at_its_end(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = site.reader_of("a title", cx);
    client.press_until("pagedown", "line 40");
    client.key(crate::live_mode::TOGGLE);
    client.wait_for_page_with("(100%)");
    client.settle();
    let before = site.server.upstream();
    for row in &mut site.pager.lock().unwrap().lines[2..40] {
        *row = vec!["rewritten".to_owned()];
    }
    site.stops_answering();
    client.pass(INTERVAL);
    client.settle();
    client.click(LIVE_MODE_BUTTON);
    site.answers_again();
    client.page_gets(&site.would_answer(LEFT));
    client.wait_until("the end", |client| client.page().contains("comment 60"));
    client.settle();
    assert!(client.text()[22].contains("comment 60"));
    assert_eq!(site.server.upstream()[before.len()..], one_update());
}

#[gpui::test]
fn leaving_an_update_onto_another_article_opens_nothing(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    site.stops_answering();
    client.pass(INTERVAL);
    client.settle();
    client.click(LIVE_MODE_BUTTON);
    site.pager.lock().unwrap().listed_author = "nobody";
    client.page_gets(&site.would_answer(LEFT));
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
fn a_late_answer_is_waited_for_and_no_key_is_sent_twice(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    site.gets_comments(61..=61);
    site.stops_answering();
    let mut sent: Vec<u8> = Vec::new();
    client.pass(INTERVAL);
    for key in [LEFT, RIGHT, END] {
        sent.extend_from_slice(key);
        for _ in 0..3 {
            client.settle();
            assert!(client.is_updating());
            client.pass(PATIENCE);
            assert!(client.is_live());
            assert!(!client.is_updating());
            client.pass(INTERVAL);
        }
        client.settle();
        assert_eq!(site.sent_since_entering(), sent);
        client.page_gets(&site.would_answer(key));
    }
    assert_eq!(client.whole_list(), numbered(38..=61));
    assert!(!client.is_updating());
    site.answers_again();
    client.wait_for_an_update();
    assert_eq!(
        site.sent_since_entering(),
        [one_update(), one_update()].concat()
    );
}

#[gpui::test]
fn an_answer_that_comes_between_two_updates_is_used_by_the_next(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    site.stops_answering();
    client.pass(INTERVAL);
    client.settle();
    client.pass(PATIENCE);
    client.page_gets(&site.would_answer(LEFT));
    client.settle();
    assert_eq!(site.sent_since_entering(), LEFT);
    site.answers_again();
    client.wait_for_an_update();
    assert_eq!(site.sent_since_entering(), one_update());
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

impl Client<'_> {
    pub(crate) fn whole_list(&mut self) -> Vec<String> {
        self.cx.run_until_parked();
        let comments = self
            .live
            .read_with(self.cx, |live, cx| live.comments_in_live_mode(cx).cloned())
            .expect("live mode is on");
        comments.read_with(self.cx, |view, _| {
            let list = view.list();
            list.folded(80)
                .iter()
                .map(|row| text_in(list.cells(row)))
                .collect()
        })
    }
}

#[gpui::test]
fn comments_that_fill_more_than_a_page_are_all_read(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    site.gets_comments(61..=160);
    client.wait_for_an_update();
    assert_eq!(client.whole_list(), numbered(38..=160));
    assert_eq!(
        site.sent_since_entering(),
        [one_update(), PAGE_UP.repeat(4)].concat()
    );
}

#[gpui::test]
fn a_full_page_of_new_comments_without_a_gap_needs_no_other_key(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    site.gets_comments(61..=83);
    client.wait_for_an_update();
    assert_eq!(client.whole_list(), numbered(38..=83));
    assert_eq!(site.sent_since_entering(), one_update());
}

#[gpui::test]
fn the_pages_of_a_gap_appear_all_at_once(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    client.resize_the_window(800.0, 300.0);
    client.key("home");
    client.key("down");
    let (all, in_sight) = (client.whole_list(), client.listed());
    site.gets_comments(61..=120);
    site.stops_answering();
    client.pass(INTERVAL);
    for key in [LEFT, RIGHT, END, PAGE_UP] {
        assert_eq!(client.whole_list(), all);
        client.page_gets(&site.would_answer(key));
    }
    assert_eq!(client.whole_list(), all);
    let answer = {
        site.answers_again();
        site.pager.lock().unwrap().answer(PAGE_UP)
    };
    client.page_gets(&answer);
    assert_eq!(client.whole_list(), numbered(38..=120));
    assert_eq!(client.listed(), in_sight);
}

#[gpui::test]
fn ten_pages_are_the_most_that_are_read_back(cx: &mut TestAppContext) {
    for (new, pages, skipped) in [(243, 10, None), (244, 0, Some(221)), (1000, 0, Some(977))] {
        let site = Site::with(long_thread());
        let mut client = live(&site, cx);
        site.gets_comments(61..=60 + new);
        client.wait_for_an_update();
        let expected = match skipped {
            None => numbered(38..=60 + new),
            Some(lines) => [
                numbered(38..=60),
                vec![format!("略過 {lines} 列")],
                numbered(38 + new..=60 + new),
            ]
            .concat(),
        };
        assert_eq!(client.whole_list(), expected, "{new}");
        assert_eq!(site.got(PAGE_UP), pages, "{new}");
        site.gets_comments(61 + new..=61 + new);
        client.wait_for_an_update();
        assert_eq!(
            client.whole_list(),
            [expected, numbered(61 + new..=61 + new)].concat()
        );
    }
}

#[gpui::test]
fn comments_folded_by_the_site_are_read_back_too(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    let line = |number: usize| {
        let start = format!("{number:-<78}");
        (
            vec![format!("{start}\x1b[0;1;37m\\\x1b[m"), "end".to_owned()],
            format!("{start}end"),
        )
    };
    let (sent, shown): (Vec<_>, Vec<_>) = (1..=40).map(line).unzip();
    site.pager.lock().unwrap().lines.extend(sent);
    client.wait_for_an_update();
    let folded: Vec<String> = shown
        .iter()
        .flat_map(|text| [text[..80].to_owned(), text[80..].to_owned()])
        .collect();
    assert_eq!(client.whole_list(), [numbered(38..=60), folded].concat());
    assert!(site.got(PAGE_DOWN) > 0);
}

#[gpui::test]
fn an_edited_article_neither_repeats_nor_loses_comments(cx: &mut TestAppContext) {
    for new in [0, 5, 21, 22, 23, 50] {
        for lines in [-35_isize, -1, 1, 2, 30] {
            let site = Site::with(long_thread());
            let mut client = live(&site, cx);
            {
                let mut pager = site.pager.lock().unwrap();
                if lines < 0 {
                    pager.lines.drain(3..3 + lines.unsigned_abs());
                } else {
                    let added = (0..lines).map(|line| vec![format!("added {line}")]);
                    pager.lines.splice(3..3, added);
                }
            }
            site.gets_comments(61..=60 + new);
            client.wait_for_an_update();
            assert_eq!(
                client.whole_list(),
                numbered(38..=60 + new),
                "{lines} lines, {new} new"
            );
        }
    }
}

#[gpui::test]
fn an_article_that_fits_nowhere_is_marked_as_changed(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    {
        let mut pager = site.pager.lock().unwrap();
        let start = pager.lines.len() - 60;
        pager.lines.truncate(start);
    }
    site.gets_comments(101..=130);
    client.wait_for_an_update();
    assert_eq!(
        client.whole_list(),
        [
            numbered(38..=60),
            vec!["文章有變動".to_owned()],
            numbered(108..=130)
        ]
        .concat()
    );
}

fn live_in_a_low_window<'a>(site: &Site, cx: &'a mut TestAppContext) -> Client<'a> {
    let mut client = live(site, cx);
    client.resize_the_window(800.0, 300.0);
    client
}

#[gpui::test]
fn new_comments_leave_the_ones_being_read_in_place(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live_in_a_low_window(&site, cx);
    client.key("pageup");
    let in_sight = client.listed();
    assert!(!client.shows(NEW_COMMENTS_BUTTON));
    for (new, notice) in [(61..=61, "↓ 1 則新推文"), (62..=63, "↓ 3 則新推文")] {
        site.gets_comments(new);
        client.wait_for_an_update();
        assert_eq!(client.listed(), in_sight);
        assert!(client.shows(notice));
    }
    site.pager
        .lock()
        .unwrap()
        .lines
        .push(vec!["the author adds a line".to_owned()]);
    client.wait_for_an_update();
    assert!(client.shows("↓ 3 則新推文"));
}

#[gpui::test]
fn going_back_to_the_bottom_follows_new_comments_again(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live_in_a_low_window(&site, cx);
    let mut last = 60;
    for way in ["button", "end", "pagedown", "wheel"] {
        client.key("pageup");
        last += 1;
        site.gets_comments(last..=last);
        client.wait_for_an_update();
        assert!(client.shows(NEW_COMMENTS_BUTTON), "{way}");
        match way {
            "button" => client.click(NEW_COMMENTS_BUTTON),
            "wheel" => client.turn_the_wheel_over_the_list(-50.0),
            "pagedown" => {
                client.key("pagedown");
                client.key("pagedown");
            }
            key => client.key(key),
        }
        assert!(!client.shows(NEW_COMMENTS_BUTTON), "{way}");
        assert_eq!(client.listed().last(), numbered(last..=last).last());
        last += 1;
        site.gets_comments(last..=last);
        client.wait_for_an_update();
        assert!(!client.shows(NEW_COMMENTS_BUTTON), "{way}");
        assert_eq!(client.listed().last(), numbered(last..=last).last());
    }
}

#[gpui::test]
fn a_list_at_the_bottom_stays_there_in_a_window_of_another_size(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live_in_a_low_window(&site, cx);
    for (width, height) in [(200.0, 400.0), (900.0, 250.0), (400.0, 700.0)] {
        client.resize_the_window(width, height);
        let last = client.listed().pop().unwrap();
        assert!(numbered(60..=60)[0].ends_with(&last), "{width}x{height}");
    }
}

#[gpui::test]
fn a_key_up_in_a_list_that_fits_keeps_following(cx: &mut TestAppContext) {
    let site = Site::with(thread((1..=3).map(comment)));
    let mut client = live(&site, cx);
    client.key("up");
    site.gets_comments(4..=40);
    client.wait_for_an_update();
    assert!(!client.shows(NEW_COMMENTS_BUTTON));
    assert_eq!(client.listed().last(), numbered(40..=40).last());
}

pub(crate) const HALF_AN_HOUR: Duration = Duration::from_secs(30 * 60);
pub(crate) const PAUSED_FOR_WANT_OF_COMMENTS: &str = "已暫停，按一下繼續";

impl Client<'_> {
    fn wait_for_the_first_update(&mut self) {
        self.pass(INTERVAL);
        self.finish_the_update();
    }

    pub(crate) fn update_until(&mut self, end: Duration) {
        let mut passed = Duration::ZERO;
        while passed < end {
            self.wait_for_an_update();
            passed += self.interval();
        }
    }
}

pub(crate) const MINUTE: Duration = Duration::from_secs(60);

pub(crate) fn live_with_a_minute_between_updates<'a>(
    site: &Site,
    cx: &'a mut TestAppContext,
) -> Client<'a> {
    let mut client = live(site, cx);
    client.choose(|settings| settings.seconds_between_updates = 60);
    client.wait_for_the_first_update();
    client
}

#[gpui::test]
fn half_an_hour_without_a_new_comment_pauses(cx: &mut TestAppContext) {
    let site = Site::with(thread((1..=3).map(comment)));
    let mut client = live_with_a_minute_between_updates(&site, cx);
    client.update_until(HALF_AN_HOUR - MINUTE * 2);
    site.gets_comments(4..=4);
    client.update_until(HALF_AN_HOUR);
    assert!(!client.shows(PAUSED));
    assert!(!client.shows(PAUSED_FOR_WANT_OF_COMMENTS));
    client.update_until(MINUTE * 2);
    assert!(client.shows(PAUSED_FOR_WANT_OF_COMMENTS));
    assert!(client.shows(PAUSED));
    let sent = site.server.upstream();
    client.pass(HALF_AN_HOUR);
    client.settle();
    assert_eq!(site.server.upstream(), sent);

    site.gets_comments(5..=5);
    client.click(PAUSED_FOR_WANT_OF_COMMENTS);
    client.finish_the_update();
    assert_eq!(site.server.upstream(), [sent, one_update()].concat());
    assert!(client.listed().last().unwrap().contains("comment 5"));
    assert!(!client.shows(PAUSED_FOR_WANT_OF_COMMENTS));
    client.update_until(MINUTE * 5);
    assert!(!client.shows(PAUSED));
}

#[gpui::test]
fn a_minimized_window_sends_nothing_until_it_is_restored(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    client
        .cx
        .simulate_visibility_change(WindowVisibility::Hidden);
    client.pass(HALF_AN_HOUR * 2);
    client.settle();
    assert_eq!(site.sent_since_entering(), b"");
    client
        .cx
        .simulate_visibility_change(WindowVisibility::Visible);
    client.finish_the_update();
    assert_eq!(site.sent_since_entering(), one_update());
    client.wait_for_an_update();
    assert_eq!(
        site.sent_since_entering(),
        [one_update(), one_update()].concat()
    );
}

#[gpui::test]
fn restoring_the_window_leaves_a_pause_of_the_person_alone(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    client.click(PAUSE_BUTTON);
    for visibility in [WindowVisibility::Hidden, WindowVisibility::Visible] {
        client.cx.simulate_visibility_change(visibility);
        client.pass(INTERVAL * 5);
        client.settle();
    }
    assert!(client.shows(PAUSED));
    assert_eq!(site.sent_since_entering(), b"");
}

#[gpui::test]
fn restoring_the_window_ends_a_pause_for_want_of_comments(cx: &mut TestAppContext) {
    let site = Site::with(thread((1..=3).map(comment)));
    let mut client = live_with_a_minute_between_updates(&site, cx);
    client.update_until(HALF_AN_HOUR + MINUTE);
    assert!(client.shows(PAUSED_FOR_WANT_OF_COMMENTS));
    let sent = site.server.upstream();
    for visibility in [WindowVisibility::Hidden, WindowVisibility::Visible] {
        client.cx.simulate_visibility_change(visibility);
    }
    client.finish_the_update();
    assert_eq!(site.server.upstream(), [sent, one_update()].concat());
    assert!(!client.shows(PAUSED));
}

#[gpui::test]
fn live_mode_entered_just_before_the_window_is_minimized_waits(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = site.reader_of("a title", cx);
    site.stops_answering();
    client.click(LIVE_MODE_BUTTON);
    client
        .cx
        .simulate_visibility_change(WindowVisibility::Hidden);
    site.answers_again();
    let last_page = site.pager.lock().unwrap().answer(END);
    client.page_gets(&last_page);
    client.pass(INTERVAL * 5);
    client.settle();
    assert_eq!(site.sent_since_entering(), b"");
}

impl Client<'_> {
    fn choose(&mut self, change: impl FnOnce(&mut LiveSettings)) {
        self.with_grid(|grid, _, cx| {
            let mut settings = *grid.live_settings();
            change(&mut settings);
            grid.set_live_settings(settings, cx);
        });
    }
}

#[gpui::test]
fn another_interval_counts_from_the_next_update(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    client.choose(|settings| settings.seconds_between_updates = 20);
    client.wait_for_the_first_update();
    assert_eq!(site.sent_since_entering(), one_update());
    client.pass(Duration::from_secs(19));
    client.settle();
    assert_eq!(site.sent_since_entering(), one_update());
    client.pass(Duration::from_secs(1));
    client.finish_the_update();
    assert_eq!(
        site.sent_since_entering(),
        [one_update(), one_update()].concat()
    );
}

#[gpui::test]
fn another_font_size_and_the_times_show_at_once(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live_in_a_low_window(&site, cx);
    let before = client.listed();
    client.choose(|settings| {
        settings.font_size = 32;
        settings.shows_times = true;
    });
    let after = client.listed();
    assert!(after.len() < before.len());
    assert_eq!(after.last().unwrap(), "推 somebody: comment 60 12/30 16:36");
}

#[gpui::test]
fn a_button_over_an_address_does_not_open_it(cx: &mut TestAppContext) {
    let address = format!("https://a.example/{}", "b".repeat(30));
    let links = (1..=60).map(|_| comment_saying(&address));
    let site = Site::with(thread(links));
    let mut client = live(&site, cx);
    client.resize_the_window(640.0, 300.0);
    client.key("pageup");
    site.gets_comments(61..=61);
    client.wait_for_an_update();
    let place = client.cx.debug_bounds(NEW_COMMENTS_BUTTON).unwrap();
    client.click(NEW_COMMENTS_BUTTON);
    assert_eq!(client.cx.opened_url(), None);
    assert!(!client.shows(NEW_COMMENTS_BUTTON));
    client.cx.simulate_click(place.center(), Modifiers::none());
    assert_eq!(client.cx.opened_url(), Some(address));
}

#[gpui::test]
fn an_article_without_a_header_is_not_taken_for_the_one_before(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = site.reader_of("a title", cx);
    client.key("left");
    client.wait_for_page_with("list of");
    client.settle();
    site.pager.lock().unwrap().lines[..2].fill(vec!["no header".to_owned()]);
    client.key("enter");
    client.wait_for_page_with("no header");
    client.settle();
    let sent = site.server.upstream();
    client.click(LIVE_MODE_BUTTON);
    client.wait_for_page_with("(100%)");
    client.settle();
    assert!(!client.is_live());
    assert!(client.shows(LIVE_MODE_ENDED_NOTICE));
    client.pass(INTERVAL * 2);
    client.settle();
    assert_eq!(site.server.upstream(), [sent, END.to_vec()].concat());
}

#[gpui::test]
fn a_page_asked_for_before_live_mode_does_not_stop_the_scrolling_after_it(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = site.reader_of("a title", cx);
    client.key("end");
    client.wait_for_page_with("comment 60");
    client.settle();
    site.stops_answering();
    client.key("pageup");
    client.settle();
    assert_eq!(site.got(PAGE_UP), 1);
    client.key(crate::live_mode::TOGGLE);
    client.click(PAUSE_BUTTON);
    client.key(crate::live_mode::TOGGLE);
    assert!(!client.is_live());
    site.answers_again();
    client.press_until("pageup", "line 3");
}
