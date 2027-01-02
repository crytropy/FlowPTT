use std::time::{Duration, Instant};

use bbs_net::ConnectOptions;
use flowptt::comment_box::{COMMENT_COLUMNS, COMMENT_KIND_BUTTON};
use flowptt::comment_list_view::{COMMENT_LIST, NEW_COMMENTS_BUTTON};
use flowptt::destination::Destination;
use flowptt::grid_view::PATIENCE;
use flowptt::leave_out_prompt::{CANCEL_BUTTON, LEAVE_OUT_BUTTON, PROMPT};
use flowptt::live_mode::{DISMISS_REFUSAL_BUTTON, LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE};
use flowptt::live_window::{LIVE_MODE_BUTTON, LIVE_MODE_ENDED_NOTICE};
use flowptt::session::ConnectionStatus;
use gpui::{ClipboardItem, Modifiers, TestAppContext, WindowVisibility};
use gpui_kit::test::TestQueryExt;

use crate::big5::big5;
use crate::comment_prompts::{CommentPrompts, Offers, Refuses};
use crate::live_mode::{TOGGLE, live, long_thread, numbered};
use crate::live_updates::{
    HALF_AN_HOUR, INTERVAL, MINUTE, PAUSED, PAUSED_FOR_WANT_OF_COMMENTS,
    live_with_a_minute_between_updates, one_update,
};
use crate::long_page::Site;
use crate::{
    Client, LONG_ENOUGH_FOR_A_DIALOG_TO_MOVE, LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY, TIMEOUT,
};

const LEFT: &[u8] = b"\x1b[D";
const ENTER: &[u8] = b"\r";
const RIGHT: &[u8] = b"\x1b[C";
const END: &[u8] = b"\x1b[4~";
const SENDS: &str = "送出中";
pub(crate) const SENDS_AND_THEN_LEAVES: &str = "送出中，送完就離開";
const BANNED: &str = "抱歉, 禁止推薦";
const SAYS_BANNED: &str = "推文送不出去：抱歉, 禁止推薦";

pub(crate) fn site() -> Site {
    site_offering(Offers::EveryKind)
}

fn site_offering(offers: Offers) -> Site {
    let mut pager = long_thread();
    pager.prompts = Some(CommentPrompts::offering(offers));
    Site::with(pager)
}

pub(crate) fn site_refusing(when: Refuses) -> Site {
    let site = site();
    site.prompts(|prompts| prompts.refusal = Some((when, BANNED)));
    site
}

impl Site {
    pub(crate) fn prompts(&self, change: impl FnOnce(&mut CommentPrompts)) {
        change(self.pager.lock().unwrap().prompts.as_mut().unwrap());
    }
}

pub(crate) fn one_comment(kind: &[u8], content: &str) -> Vec<u8> {
    [LEFT, b"X", kind, &big5(content), b"\ry\r", RIGHT, END].concat()
}

impl Client<'_> {
    pub(crate) fn finish_sending(&mut self) {
        let deadline = Instant::now() + TIMEOUT;
        while self.is_updating() || self.shows(SENDS) || self.shows(SENDS_AND_THEN_LEAVES) {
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
    pub(crate) fn gets_the_answer_to(&mut self, keys: &[u8], site: &Site) {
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

    pub(crate) fn last_listed(&mut self) -> String {
        self.listed().pop().unwrap()
    }

    pub(crate) fn write(&mut self, content: &str) {
        self.cx.simulate_input(content);
        self.key("enter");
        self.settle();
    }

    pub(crate) fn choose_comment_kind(&mut self, mark: &str) {
        self.click(COMMENT_KIND_BUTTON);
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
        self.cx.run_until_parked();
        let item = self.cx.update(|window, _| {
            window
                .try_find_by_label(mark)
                .unwrap_or_else(|| panic!("no menu item {mark:?}"))
                .bounds()
                .center()
        });
        self.cx.simulate_click(item, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn shows_columns(&mut self, count: &str) -> bool {
        let selector: &'static str = format!("{COMMENT_COLUMNS}:{count}").leak();
        self.shows(selector)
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
    assert_eq!(client.whole_list(), [numbered(38..=60), vec![own]].concat());
    client.send_a_comment("second");
    assert_eq!(client.last_listed(), "推 somebody: second");
}

#[gpui::test]
fn every_kind_can_be_sent(cx: &mut TestAppContext) {
    for (mark, key) in [("噓", b"2"), ("→", b"3"), ("推", b"1")] {
        let site = site();
        let mut client = live(&site, cx);
        client.choose_comment_kind("噓");
        client.choose_comment_kind(mark);
        client.send_a_comment("a word");
        assert_eq!(site.sent_since_entering(), one_comment(key, "a word"));
        assert_eq!(client.last_listed(), format!("{mark} somebody: a word"));
    }
}

#[gpui::test]
fn escape_closes_the_kind_menu_and_returns_focus_to_the_box(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    client.click(COMMENT_KIND_BUTTON);
    client.cx.update(|window, cx| window.draw(cx).clear(cx));
    client.cx.run_until_parked();
    let trigger = client.cx.debug_bounds(COMMENT_KIND_BUTTON).unwrap();
    let boo = client.cx.update(|window, _| {
        window
            .try_find_by_label("噓")
            .expect("the menu is open")
            .bounds()
    });
    assert!(boo.bottom() <= trigger.top(), "{boo:?} vs {trigger:?}");

    client.key("escape");
    client.cx.update(|window, cx| window.draw(cx).clear(cx));
    client.cx.run_until_parked();
    let still_open = client
        .cx
        .update(|window, _| window.try_find_by_label("噓").is_some());
    assert!(!still_open);
    client.cx.simulate_input("back");
    assert_eq!(client.typed(), "back");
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
    client.choose_comment_kind("噓");
    client.send_a_comment("bad");
    assert_eq!(site.sent_since_entering(), one_comment(b"3", "bad"));
    assert_eq!(client.last_listed(), "→ somebody: bad");
}

#[gpui::test]
fn a_refusal_is_shown_and_the_text_stays_while_updates_go_on(cx: &mut TestAppContext) {
    let a_moment = LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE;
    for (when, before, time) in [
        (Refuses::AtOnce, &b"X"[..], a_moment),
        (Refuses::AfterTheKind, b"X1", a_moment),
        (Refuses::AfterTheAnswer, b"X1a word\ry\r", PATIENCE),
    ] {
        let site = site_refusing(when);
        let mut client = live(&site, cx);
        client.write("a word");
        client.wait_for_page_with("禁止推薦");
        client.settle();
        client.pass(time);
        client.finish_sending();
        assert!(client.shows(SAYS_BANNED), "{when:?}");
        assert_eq!(client.typed(), "a word");
        assert_eq!(client.whole_list(), numbered(38..=60));
        let sent = [LEFT, before, ENTER, RIGHT, END].concat();
        assert_eq!(site.sent_since_entering(), sent, "{when:?}");
        site.gets_comments(61..=61);
        client.wait_for_an_update();
        assert_eq!(client.listed().last(), numbered(61..=61).last());
        assert_eq!(site.sent_since_entering(), [sent, one_update()].concat());
        assert!(client.shows(SAYS_BANNED));
    }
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
fn a_message_that_stays_after_enter_ends_live_mode_and_the_text_is_kept(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    site.stops_answering();
    client.write("a word");
    client.gets_the_answer_to(LEFT, &site);
    client.page_gets(&big5("\x1b[24;1H\x1b[K something else [按任意鍵繼續]"));
    client.settle();
    assert_eq!(site.sent_since_entering(), [LEFT, b"X"].concat());
    client.pass(LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE);
    client.settle();
    assert!(client.is_live());
    assert_eq!(site.sent_since_entering(), [LEFT, b"X", ENTER].concat());
    client.pass(PATIENCE);
    assert!(!client.is_live());
    assert!(client.shows(LIVE_MODE_ENDED_NOTICE));
    assert!(client.lines()[23].contains("something else"));
    client.pass(INTERVAL * 10);
    client.settle();
    assert_eq!(site.sent_since_entering(), [LEFT, b"X", ENTER].concat());
    let article = [&site.would_answer(LEFT)[..], &site.would_answer(RIGHT)].concat();
    client.page_gets(&article);
    site.answers_again();
    client.key(TOGGLE);
    assert_eq!(client.typed(), "a word");
}

#[gpui::test]
fn a_refusal_that_waits_for_no_key_gets_none(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    site.stops_answering();
    client.write("a word");
    client.gets_the_answer_to(LEFT, &site);
    client.page_gets(&big5("\x1b[24;1H\x1b[K不能在這裡推文\x1b[5;2H"));
    client.pass(PATIENCE);
    client.settle();
    assert!(client.shows("推文送不出去：不能在這裡推文"));
    assert_eq!(client.typed(), "a word");
    assert_eq!(site.sent_since_entering(), [LEFT, b"X", RIGHT].concat());
}

#[gpui::test]
fn a_return_to_the_list_without_a_question_is_a_refusal(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    site.stops_answering();
    client.write("a word");
    let list = site.would_answer(LEFT);
    client.page_gets(&list);
    client.gets_the_answer_to(b"X", &site);
    client.settle();
    client.page_gets(&list);
    client.settle();
    assert!(client.shows("推文送不出去，PTT 沒有說原因"));
    assert_eq!(client.typed(), "a word");
    assert_eq!(site.sent_since_entering(), [LEFT, b"X1", RIGHT].concat());
}

#[gpui::test]
fn a_question_that_comes_after_enter_is_left_without_a_comment(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    site.stops_answering();
    client.write("a word");
    client.gets_the_answer_to(LEFT, &site);
    client.page_gets(&big5("\x1b[24;1H\x1b[K請稍候"));
    client.pass(LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE);
    client.settle();
    client.page_gets(&site.would_answer(b"X"));
    client.gets_the_answer_to(ENTER, &site);
    client.gets_the_answer_to_and_the_rest(ENTER, &site);
    client.finish_sending();
    assert_eq!(client.typed(), "a word");
    assert_eq!(client.whole_list(), numbered(38..=60));
    let sent = [LEFT, b"X", ENTER, ENTER, RIGHT, END].concat();
    assert_eq!(site.sent_since_entering(), sent);
}

#[gpui::test]
fn a_refusal_keeps_live_mode_on_when_the_person_was_leaving(cx: &mut TestAppContext) {
    let site = site_refusing(Refuses::AtOnce);
    let mut client = live(&site, cx);
    client.write("a word");
    client.click(LIVE_MODE_BUTTON);
    client.wait_for_page_with("禁止推薦");
    client.pass(LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE);
    client.finish_sending();
    assert!(client.is_live());
    assert!(client.shows(SAYS_BANNED));
    site.prompts(|prompts| prompts.refusal = None);
    client.key("enter");
    client.finish_sending();
    assert_eq!(client.last_listed(), "推 somebody: a word");
    assert!(client.is_live());
}

#[gpui::test]
fn refused_text_does_not_replace_what_was_typed_after_it(cx: &mut TestAppContext) {
    let site = site_refusing(Refuses::AtOnce);
    let mut client = live(&site, cx);
    client.choose_comment_kind("噓");
    client.write("first");
    client.choose_comment_kind("推");
    client.cx.simulate_input("second");
    client.wait_for_page_with("禁止推薦");
    client.pass(LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE);
    client.finish_sending();
    assert_eq!(client.typed(), "second");
    assert!(client.shows("推文送不出去：抱歉, 禁止推薦（輸入框清空後，沒送出的字會放回來）"));
    site.prompts(|prompts| prompts.refusal = None);
    client.key("enter");
    client.finish_sending();
    assert_eq!(client.last_listed(), "推 somebody: second");
    assert_eq!(client.typed(), "first");
    client.key("enter");
    client.finish_sending();
    assert_eq!(client.last_listed(), "噓 somebody: first");
    assert_eq!(client.typed(), "");
}

#[gpui::test]
fn the_reason_goes_away_with_the_text(cx: &mut TestAppContext) {
    let site = site_refusing(Refuses::AtOnce);
    let mut client = live(&site, cx);
    client.write("x");
    client.wait_for_page_with("禁止推薦");
    client.pass(LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE);
    client.finish_sending();
    assert!(client.shows(SAYS_BANNED));
    client.key("backspace");
    assert!(!client.shows(SAYS_BANNED));
}

#[gpui::test]
fn the_refusal_notice_can_be_dismissed_without_losing_focus(cx: &mut TestAppContext) {
    let site = site_refusing(Refuses::AtOnce);
    let mut client = live(&site, cx);
    client.write("x");
    client.wait_for_page_with("禁止推薦");
    client.pass(LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE);
    client.finish_sending();
    assert!(client.shows(SAYS_BANNED));
    assert!(client.shows(DISMISS_REFUSAL_BUTTON));
    client.click(DISMISS_REFUSAL_BUTTON);
    assert!(!client.shows(SAYS_BANNED));
    assert_eq!(client.typed(), "x");
    client.cx.simulate_input("y");
    assert_eq!(client.typed(), "xy");
}

#[gpui::test]
fn a_comment_the_site_cut_off_is_not_confirmed(cx: &mut TestAppContext) {
    let site = site();
    site.prompts(|prompts| prompts.most_columns = 5);
    let mut client = live(&site, cx);
    client.write("a word");
    client.wait_until("the question", |client| client.page().contains("確定"));
    client.settle();
    assert!(!client.is_live());
    assert!(client.shows(LIVE_MODE_ENDED_NOTICE));
    assert!(client.lines()[23].contains("確定[y/N]"));
    assert_eq!(site.sent_since_entering(), [LEFT, b"X1a word\r"].concat());
}

#[gpui::test]
fn what_is_typed_goes_to_the_box_wherever_was_clicked(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    let mut expected = String::new();
    for place in [COMMENT_LIST, "實況模式", COMMENT_LIST] {
        client.click(place);
        client.cx.simulate_input("Xy ");
        client.key("tab");
        client.key("up");
        expected += "Xy ";
        assert_eq!(client.typed(), expected, "{place}");
    }
    client.choose_comment_kind("→");
    client.cx.simulate_input("Xy ");
    expected += "Xy ";
    assert_eq!(client.typed(), expected);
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
fn a_comment_ends_a_pause_for_want_of_comments(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live_with_a_minute_between_updates(&site, cx);
    client.update_until(HALF_AN_HOUR + MINUTE);
    assert!(client.shows(PAUSED_FOR_WANT_OF_COMMENTS));
    client.send_a_comment("a word");
    assert_eq!(client.last_listed(), "推 somebody: a word");
    assert!(!client.shows(PAUSED));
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

#[gpui::test]
fn text_not_sent_comes_back_with_live_mode(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    client.choose_comment_kind("→");
    client.cx.simulate_input("half a tho");
    client.click(LIVE_MODE_BUTTON);
    assert!(!client.is_live());
    client.key(TOGGLE);
    assert_eq!(client.typed(), "half a tho");
    client.send_a_comment("ught");
    assert_eq!(client.last_listed(), "→ somebody: half a thought");
}

#[gpui::test]
fn a_comment_cut_short_comes_back_unless_it_was_confirmed(cx: &mut TestAppContext) {
    for (steps, expected) in [(0, "a word"), (3, "a word"), (4, "")] {
        let site = site();
        let mut client = live(&site, cx);
        site.stops_answering();
        client.write("a word");
        for keys in &[LEFT, b"X", b"1", b"a word\r"][..steps] {
            client.gets_the_answer_to(keys, &site);
            client.settle();
        }
        client.click(LIVE_MODE_BUTTON);
        client.click(LIVE_MODE_BUTTON);
        assert!(!client.is_live());
        site.answers_again();
        client.page_gets(&site.would_answer(b"\r"));
        site.pager.lock().unwrap().return_to_the_article();
        client.page_gets(&site.would_answer(END));
        client.settle();
        client.key(TOGGLE);
        assert_eq!(client.typed(), expected, "{steps}");
    }
}

#[gpui::test]
fn the_box_shows_how_much_still_fits_and_takes_no_more(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    assert!(client.shows_columns("48"));
    client.cx.simulate_input("a中★");
    assert!(client.shows_columns("43"));
    client.cx.simulate_input(&"文".repeat(21));
    assert!(client.shows_columns("1"));
    let full = client.typed();
    client.cx.simulate_input("文");
    assert_eq!(client.typed(), full);
    client.cx.simulate_input("b");
    assert!(client.shows_columns("0"));
    client.cx.simulate_input("cd");
    assert_eq!(client.typed(), format!("{full}b"));
}

#[gpui::test]
fn a_full_box_takes_nothing_in_the_middle_and_can_be_undone(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    client.paste(&"a".repeat(20));
    client.paste(&"b".repeat(100));
    let full = "a".repeat(20) + &"b".repeat(28);
    assert_eq!(client.typed(), full);
    client.key("left");
    client.key("left");
    client.cx.simulate_input("b");
    client.cx.simulate_input("z");
    assert_eq!(client.typed(), full);
    client.key("backspace");
    client.cx.simulate_input("xy");
    let edited = "a".repeat(20) + &"b".repeat(25) + "xbb";
    assert_eq!(client.typed(), edited);
    for _ in 0..12 {
        client.key(if cfg!(target_os = "macos") {
            "cmd-z"
        } else {
            "ctrl-z"
        });
    }
    assert_eq!(client.typed(), "");
}

#[gpui::test]
fn text_being_composed_is_only_cut_once_it_is_done(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    let written = "中".repeat(23);
    client.cx.simulate_input(&written);
    for composed in ["ㄋ", "ㄋㄧ", "你", "你ㄏㄠ", "你好"] {
        client.compose_in_the_comment_box(composed);
        assert_eq!(client.typed(), format!("{written}{composed}"));
        assert!(client.shows_columns("2"));
    }
    client.confirm_in_the_comment_box("你好");
    assert_eq!(client.typed(), format!("{written}你"));
    assert!(client.shows_columns("0"));
    client.compose_in_the_comment_box("ㄏㄠ");
    client.compose_in_the_comment_box("");
    assert_eq!(client.typed(), format!("{written}你"));
}

#[gpui::test]
fn the_account_of_the_site_tells_how_much_fits_at_first(cx: &mut TestAppContext) {
    let site = site();
    let options = ConnectOptions::new(site.server.endpoint());
    let account = flowptt::site::Site::ptt().with_login("somebody", false);
    let destination = Destination {
        options,
        site: account.unwrap(),
    };
    let mut client = Client::open_at(destination, cx);
    client.wait_for_page_with("a title");
    client.leave_room_for_one_page_of_comments();
    client.key(TOGGLE);
    client.wait_for_page_with("(100%)");
    assert!(client.shows_columns("52"));
}

#[gpui::test]
fn the_field_ptt_draws_decides_how_much_fits(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    client.send_a_comment("a word");
    assert!(client.shows_columns("52"));
    let longest = "x".repeat(52);
    client.paste(&"x".repeat(53));
    assert_eq!(client.typed(), longest);
    client.key("enter");
    client.finish_sending();
    assert_eq!(client.last_listed(), format!("推 somebody: {longest}"));
    client.click(LIVE_MODE_BUTTON);
    client.key(TOGGLE);
    assert!(client.shows_columns("52"));
}

#[gpui::test]
fn a_comment_longer_than_the_field_goes_back_to_the_box(cx: &mut TestAppContext) {
    let site = site();
    site.prompts(|prompts| {
        prompts.columns_of_the_field = 34;
        prompts.most_columns = 33;
    });
    let mut client = live(&site, cx);
    let content = "x".repeat(40);
    client.write(&content);
    client.finish_sending();
    assert!(client.shows("太長了，還沒送出：這裡一則最多 33 欄"));
    assert!(client.shows_columns("-7"));
    assert_eq!(client.typed(), content);
    let sent = [LEFT, b"X1", ENTER, RIGHT, END].concat();
    assert_eq!(site.sent_since_entering(), sent);
    client.cx.simulate_input("y");
    assert_eq!(client.typed(), content);
    client.key("enter");
    client.settle();
    assert_eq!(site.sent_since_entering(), sent);
    for _ in 0..7 {
        client.key("backspace");
    }
    client.key("enter");
    client.finish_sending();
    assert_eq!(
        client.last_listed(),
        format!("推 somebody: {}", "x".repeat(33))
    );
}

#[gpui::test]
fn names_padded_to_the_same_width_are_no_obstacle(cx: &mut TestAppContext) {
    let site = site();
    site.prompts(|prompts| {
        prompts.name = "somebody    ";
        prompts.columns_of_the_field = 49;
        prompts.most_columns = 48;
    });
    let mut client = live(&site, cx);
    let content = "x".repeat(48);
    client.send_a_comment(&content);
    assert_eq!(client.last_listed(), format!("推 somebody    : {content}"));
}

#[gpui::test]
fn nothing_is_sent_until_the_person_agrees_to_leave_characters_out(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live_with_a_minute_between_updates(&site, cx);
    let before = site.sent_since_entering();
    client.write("a한 b한😀");
    client.pass(LONG_ENOUGH_FOR_A_DIALOG_TO_MOVE);
    client.wait_for_an_update();
    assert!(client.shows(PROMPT));
    assert!(client.shows("한、😀"));
    let with_an_update = [before, one_update()].concat();
    assert_eq!(site.sent_since_entering(), with_an_update);
    client.click(CANCEL_BUTTON);
    client.pass(LONG_ENOUGH_FOR_A_DIALOG_TO_MOVE);
    client.cx.simulate_input("!");
    assert_eq!(client.typed(), "a한 b한😀!");
    client.key("enter");
    client.pass(LONG_ENOUGH_FOR_A_DIALOG_TO_MOVE);
    client.click(LEAVE_OUT_BUTTON);
    client.pass(LONG_ENOUGH_FOR_A_DIALOG_TO_MOVE);
    client.finish_sending();
    assert_eq!(client.last_listed(), "推 somebody: a b!");
    let sent = [with_an_update, one_comment(b"1", "a b!")].concat();
    assert_eq!(site.sent_since_entering(), sent);
    assert_eq!(client.typed(), "");
    client.cx.simulate_input("next");
    assert_eq!(client.typed(), "next");
}

#[gpui::test]
fn the_question_goes_away_with_live_mode(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    client.write("한");
    client.pass(LONG_ENOUGH_FOR_A_DIALOG_TO_MOVE);
    site.server.hang_up();
    client.wait_for_status(ConnectionStatus::Disconnected);
    client.pass(LONG_ENOUGH_FOR_A_DIALOG_TO_MOVE);
    assert!(!client.is_live());
    assert!(!client.shows(PROMPT));
}
