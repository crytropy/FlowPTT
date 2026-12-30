use std::time::{Duration, Instant};

use bbs_app::comment_box::{ARROW_BUTTON, BOO_BUTTON, PUSH_BUTTON};
use bbs_app::comment_list_view::{COMMENT_LIST, NEW_COMMENTS_BUTTON};
use bbs_app::grid_view::PATIENCE;
use bbs_app::live_mode::PAUSE_BUTTON;
use bbs_app::live_window::{LIVE_MODE_BUTTON, LIVE_MODE_ENDED_NOTICE};
use bbs_app::session::ConnectionStatus;
use gpui::{ClipboardItem, TestAppContext, WindowVisibility};

use crate::big5::big5;
use crate::comment_prompts::{COLUMNS_OF_THE_FIELD, CommentPrompts, Offers};
use crate::live_mode::{live, long_thread, numbered};
use crate::live_updates::{
    HALF_AN_HOUR, INTERVAL, MINUTE, PAUSED, PAUSED_FOR_WANT_OF_COMMENTS, UPDATES, WAITS_A_MINUTE,
    live_with_a_minute_between_updates, one_update,
};
use crate::long_page::Site;
use crate::{Client, LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY, TIMEOUT};

const LEFT: &[u8] = b"\x1b[D";
const RIGHT: &[u8] = b"\x1b[C";
const END: &[u8] = b"\x1b[4~";
const SENDS: &str = "送出中";

fn site() -> Site {
    site_offering(Offers::EveryKind)
}

fn site_offering(offers: Offers) -> Site {
    let mut pager = long_thread();
    pager.prompts = Some(CommentPrompts::offering(offers));
    Site::with(pager)
}

fn one_comment(kind: &[u8], content: &str) -> Vec<u8> {
    [LEFT, b"X", kind, &big5(content), b"\ry\r", RIGHT, END].concat()
}

impl Client<'_> {
    fn typed(&mut self) -> String {
        self.cx.run_until_parked();
        self.live.read_with(self.cx, |live, cx| {
            let live = live.live_mode().expect("live mode is on").read(cx);
            live.comment_box().read(cx).text(cx).to_string()
        })
    }

    fn finish_sending(&mut self) {
        let deadline = Instant::now() + TIMEOUT;
        while self.shows(SENDS) || self.shows(UPDATES) {
            assert!(
                Instant::now() < deadline,
                "still sending at\n{}",
                self.page()
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn send_a_comment(&mut self, content: &str) {
        self.cx.simulate_input(content);
        self.key("enter");
        self.finish_sending();
    }
}

impl Client<'_> {
    fn gets_the_answer_to(&mut self, keys: &[u8], site: &Site) {
        site.server
            .wait_for_upstream(|sent| sent.ends_with(keys), TIMEOUT);
        self.page_gets(&site.would_answer(keys));
    }

    fn gets_the_answer_to_and_the_rest(&mut self, keys: &[u8], site: &Site) {
        site.server
            .wait_for_upstream(|sent| sent.ends_with(keys), TIMEOUT);
        self.settle();
        site.answers_again();
        self.page_gets(&site.would_answer(keys));
    }

    fn last_listed(&mut self) -> String {
        self.listed().pop().unwrap()
    }

    fn write(&mut self, content: &str) {
        self.cx.simulate_input(content);
        self.key("enter");
        self.settle();
    }
}

#[gpui::test]
fn enter_sends_what_was_typed_and_lists_it(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    client.cx.simulate_input("first");
    assert_eq!(client.typed(), "first");
    client.key("enter");
    client.finish_sending();
    assert!(client.is_live());
    assert_eq!(client.typed(), "");
    assert_eq!(site.sent_since_entering(), one_comment(b"1", "first"));
    let own = "推 somebody: first".to_owned();
    assert_eq!(client.listed(), [numbered(38..=60), vec![own]].concat());
    client.send_a_comment("second");
    assert_eq!(client.last_listed(), "推 somebody: second");
}

#[gpui::test]
fn every_kind_can_be_sent(cx: &mut TestAppContext) {
    for (button, key, mark) in [
        (BOO_BUTTON, b"2", "噓"),
        (ARROW_BUTTON, b"3", "→"),
        (PUSH_BUTTON, b"1", "推"),
    ] {
        let site = site();
        let mut client = live(&site, cx);
        client.click(BOO_BUTTON);
        client.click(button);
        client.send_a_comment("a word");
        assert_eq!(site.sent_since_entering(), one_comment(key, "a word"));
        assert_eq!(client.last_listed(), format!("{mark} somebody: a word"));
    }
}

#[gpui::test]
fn a_comment_too_soon_after_another_is_sent_as_an_arrow(cx: &mut TestAppContext) {
    let site = site_offering(Offers::OnlyTheArrow);
    let mut client = live(&site, cx);
    client.send_a_comment("again");
    assert_eq!(site.sent_since_entering(), one_comment(b"", "again"));
    assert_eq!(client.last_listed(), "→ somebody: again");
}

#[gpui::test]
fn a_boo_on_a_board_without_boos_is_sent_as_an_arrow(cx: &mut TestAppContext) {
    let site = site_offering(Offers::NoBoo);
    let mut client = live(&site, cx);
    client.click(BOO_BUTTON);
    client.send_a_comment("bad");
    assert_eq!(site.sent_since_entering(), one_comment(b"3", "bad"));
    assert_eq!(client.last_listed(), "→ somebody: bad");
}

#[gpui::test]
fn chinese_is_sent_in_the_encoding_of_the_site(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    let content = "石頭 總之先自拍 ㄏㄏ★喆";
    client.send_a_comment(content);
    assert_eq!(site.sent_since_entering(), one_comment(b"1", content));
    assert_eq!(client.last_listed(), format!("推 somebody: {content}"));
}

#[gpui::test]
fn enter_in_an_empty_box_sends_nothing(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    for content in ["", "   "] {
        client.write(content);
        client.keep_running_for(LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY);
        assert!(!client.shows(SENDS));
        assert_eq!(site.sent_since_entering(), b"");
    }
}

#[gpui::test]
fn a_comment_waits_until_the_update_under_way_has_ended(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    site.stops_answering();
    client.pass(INTERVAL);
    client.write("later");
    assert!(client.shows(SENDS));
    let mut sent = Vec::new();
    for key in [LEFT, RIGHT, END] {
        sent.extend_from_slice(key);
        client.settle();
        assert_eq!(site.sent_since_entering(), sent);
        client.gets_the_answer_to(key, &site);
    }
    client.gets_the_answer_to_and_the_rest(LEFT, &site);
    client.finish_sending();
    assert_eq!(
        site.sent_since_entering(),
        [one_update(), one_comment(b"1", "later")].concat()
    );
    assert_eq!(client.last_listed(), "推 somebody: later");
}

#[gpui::test]
fn a_comment_waits_for_the_last_page_of_the_article(cx: &mut TestAppContext) {
    let site = site();
    let mut client = site.reader_of("a title", cx);
    site.stops_answering();
    client.click(LIVE_MODE_BUTTON);
    client.write("early");
    assert_eq!(site.sent_since_entering(), b"");
    client.gets_the_answer_to_and_the_rest(END, &site);
    client.finish_sending();
    assert_eq!(site.sent_since_entering(), one_comment(b"1", "early"));
    assert_eq!(client.last_listed(), "推 somebody: early");
}

#[gpui::test]
fn no_update_starts_while_a_comment_is_sent(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    site.stops_answering();
    client.write("slow");
    let content = b"slow\r";
    let mut sent = Vec::new();
    for keys in [LEFT, b"X", b"1", content, b"y\r"] {
        sent.extend_from_slice(keys);
        client.settle();
        for _ in 0..3 {
            client.pass(PATIENCE);
            client.settle();
        }
        assert!(client.shows(SENDS));
        assert_eq!(site.sent_since_entering(), sent);
        client.gets_the_answer_to(keys, &site);
    }
    client.settle();
    assert!(!client.shows(SENDS));
    assert_eq!(site.sent_since_entering(), [&sent, RIGHT].concat());
}

#[gpui::test]
fn the_interval_starts_again_after_a_comment(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    client.pass(INTERVAL / 2);
    client.send_a_comment("a word");
    let sent = site.sent_since_entering();
    client.pass(INTERVAL / 2);
    client.settle();
    assert_eq!(site.sent_since_entering(), sent);
    client.wait_for_an_update();
    assert_eq!(site.sent_since_entering(), [sent, one_update()].concat());
}

#[gpui::test]
fn nothing_is_written_under_another_article(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    site.pager.lock().unwrap().listed_author = "nobody";
    client.write("a word");
    client.wait_until("the list", |client| client.page().contains("list of"));
    client.settle();
    assert!(!client.is_live());
    assert!(client.shows(LIVE_MODE_ENDED_NOTICE));
    assert_eq!(site.sent_since_entering(), LEFT);
}

#[gpui::test]
fn an_answer_it_does_not_know_ends_live_mode(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    site.stops_answering();
    client.write("a word");
    client.gets_the_answer_to(LEFT, &site);
    client.page_gets(&big5("\x1b[24;1H\x1b[K something else [按任意鍵繼續]"));
    client.settle();
    assert!(client.is_live());
    client.pass(PATIENCE);
    assert!(!client.is_live());
    assert!(client.shows(LIVE_MODE_ENDED_NOTICE));
    assert!(client.lines()[23].contains("something else"));
    client.pass(INTERVAL * 10);
    client.settle();
    assert_eq!(site.sent_since_entering(), [LEFT, b"X"].concat());
}

#[gpui::test]
fn a_comment_the_site_cut_off_is_not_confirmed(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    let content = "x".repeat(COLUMNS_OF_THE_FIELD + 1);
    client.write(&content);
    client.wait_until("the question", |client| client.page().contains("確定"));
    client.settle();
    assert!(!client.is_live());
    assert!(client.shows(LIVE_MODE_ENDED_NOTICE));
    assert!(client.lines()[23].contains("確定[y/N]"));
    let sent = site.sent_since_entering();
    assert_eq!(sent, [LEFT, b"X1", content.as_bytes(), b"\r"].concat());
}

#[gpui::test]
fn what_is_typed_goes_to_the_box_wherever_was_clicked(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    let mut expected = String::new();
    for place in [COMMENT_LIST, ARROW_BUTTON, PAUSE_BUTTON, COMMENT_LIST] {
        client.click(place);
        client.cx.simulate_input("Xy ");
        client.key("tab");
        client.key("up");
        expected += "Xy ";
        assert_eq!(client.typed(), expected, "{place}");
    }
    assert_eq!(site.sent_since_entering(), b"");
}

#[gpui::test]
fn text_is_pasted_into_the_box_as_one_line(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    let clipboard = ClipboardItem::new_string("one\ntwo".to_owned());
    client.cx.write_to_clipboard(clipboard);
    for key in ["ctrl-shift-v", "shift-insert"] {
        client.key(key);
    }
    assert_eq!(client.typed(), "one twoone two");
    assert_eq!(site.sent_since_entering(), b"");
}

#[gpui::test]
fn another_enter_while_a_comment_is_sent_keeps_the_text(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    site.stops_answering();
    client.write("first");
    client.write("second");
    assert_eq!(client.typed(), "second");
    client.gets_the_answer_to_and_the_rest(LEFT, &site);
    client.finish_sending();
    assert_eq!(client.typed(), "second");
    assert_eq!(site.sent_since_entering(), one_comment(b"1", "first"));
}

#[gpui::test]
fn a_comment_is_sent_while_paused_and_the_pause_goes_on(cx: &mut TestAppContext) {
    for in_an_update in [false, true] {
        let site = site();
        let mut client = live(&site, cx);
        let mut before = Vec::new();
        if in_an_update {
            site.stops_answering();
            client.pass(INTERVAL);
            client.settle();
            before = one_update();
        }
        client.click(PAUSE_BUTTON);
        if in_an_update {
            client.gets_the_answer_to_and_the_rest(LEFT, &site);
        }
        client.send_a_comment("a word");
        client.settle();
        assert_eq!(client.last_listed(), "推 somebody: a word");
        assert!(client.shows(PAUSED));
        let expected = [before, one_comment(b"1", "a word")].concat();
        assert_eq!(site.sent_since_entering(), expected);
        client.pass(INTERVAL * 5);
        client.settle();
        assert_eq!(site.sent_since_entering(), expected);
    }
}

#[gpui::test]
fn a_comment_ends_a_pause_for_want_of_comments(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live_with_a_minute_between_updates(&site, cx);
    client.update_until(HALF_AN_HOUR + MINUTE);
    assert!(client.shows(PAUSED_FOR_WANT_OF_COMMENTS));
    client.send_a_comment("a word");
    assert_eq!(client.last_listed(), "推 somebody: a word");
    assert!(client.shows(WAITS_A_MINUTE));
    assert!(!client.shows(PAUSED_FOR_WANT_OF_COMMENTS));
}

#[gpui::test]
fn a_minimized_window_does_not_stop_a_comment_half_way(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    site.stops_answering();
    client.write("a word");
    client
        .cx
        .simulate_visibility_change(WindowVisibility::Hidden);
    client.gets_the_answer_to_and_the_rest(LEFT, &site);
    client.wait_until("the comment", |client| client.page().contains(": a word"));
    client.pass(INTERVAL * 5);
    client.settle();
    assert_eq!(site.sent_since_entering(), one_comment(b"1", "a word"));
}

#[gpui::test]
fn a_pause_does_not_stop_a_comment_half_way(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    site.stops_answering();
    client.write("a word");
    client.gets_the_answer_to(LEFT, &site);
    client.click(PAUSE_BUTTON);
    client.gets_the_answer_to_and_the_rest(b"X", &site);
    client.finish_sending();
    assert!(client.shows(PAUSED));
    assert_eq!(site.sent_since_entering(), one_comment(b"1", "a word"));
    assert_eq!(client.last_listed(), "推 somebody: a word");
}

#[gpui::test]
fn the_own_comment_is_in_sight_after_reading_above(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    client.resize_the_window(800.0, 300.0);
    client.key("pageup");
    client.send_a_comment("a word");
    assert_eq!(client.last_listed(), "推 somebody: a word");
    assert!(!client.shows(NEW_COMMENTS_BUTTON));
}

#[gpui::test]
fn leaving_waits_until_the_comment_is_sent(cx: &mut TestAppContext) {
    for steps in 0..5 {
        let site = site();
        let mut client = live(&site, cx);
        site.stops_answering();
        client.write("a word");
        let keys = [LEFT, b"X", b"1", b"a word\r", b"y\r"];
        for keys in &keys[..steps] {
            client.gets_the_answer_to(keys, &site);
            client.settle();
        }
        client.click(LIVE_MODE_BUTTON);
        assert!(client.is_live(), "{steps}");
        client.gets_the_answer_to_and_the_rest(keys[steps], &site);
        client.wait_until("the comment", |client| client.page().contains(": a word"));
        client.settle();
        assert!(!client.is_live(), "{steps}");
        assert!(client.text()[22].starts_with("推 somebody: a word"));
        client.pass(INTERVAL * 10);
        client.settle();
        let sent = site.sent_since_entering();
        assert_eq!(sent, one_comment(b"1", "a word"), "{steps}");
    }
}

#[gpui::test]
fn leaving_twice_or_without_an_answer_leaves_the_comment_as_it_is(cx: &mut TestAppContext) {
    for asks_twice in [true, false] {
        let site = site();
        let mut client = live(&site, cx);
        site.stops_answering();
        client.write("a word");
        for keys in [LEFT, b"X", b"1"] {
            client.gets_the_answer_to(keys, &site);
            client.settle();
        }
        client.click(LIVE_MODE_BUTTON);
        assert!(client.is_live());
        if asks_twice {
            client.click(LIVE_MODE_BUTTON);
        } else {
            client.pass(PATIENCE);
        }
        assert!(!client.is_live());
        assert!(client.lines()[23].starts_with("推 somebody:"));
        client.pass(INTERVAL * 10);
        client.settle();
        assert_eq!(site.sent_since_entering(), [LEFT, b"X1a word\r"].concat());
    }
}

#[gpui::test]
fn losing_the_connection_while_a_comment_is_sent_ends_live_mode(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    site.stops_answering();
    client.write("a word");
    site.server.hang_up();
    client.wait_for_status(ConnectionStatus::Disconnected);
    assert!(!client.is_live());
    assert!(client.shows("已斷線"));
}
