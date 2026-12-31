use std::time::Duration;

use bbs_app::comment_list_view::NEW_COMMENTS_BUTTON;
use bbs_app::grid_view::{GRID, PATIENCE};
use bbs_app::live_mode::LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE;
use bbs_app::live_window::{LIVE_MODE_BUTTON, LIVE_MODE_ENDED_NOTICE};
use gpui::TestAppContext;

use crate::Client;
use crate::big5::big5;
use crate::comment_prompts::Refuses;
use crate::live_mode::{TOGGLE, live};
use crate::long_page::Site;
use crate::sending_comments::{SENDS_AND_THEN_LEAVES, one_comment, site, site_refusing};

const LEFT: &[u8] = b"\x1b[D";
const ENTER: &[u8] = b"\r";
const RIGHT: &[u8] = b"\x1b[C";
const END: &[u8] = b"\x1b[4~";
const LAST_MOVE_OF_THE_CURSOR: &[u8] = b"\x1b[5;2H";
const A_MOMENT: Duration = Duration::from_millis(100);

fn confirming<'a>(site: &Site, cx: &'a mut TestAppContext) -> Client<'a> {
    let mut client = live(site, cx);
    site.stops_answering();
    client.write("a word");
    for keys in [LEFT, b"X", b"1", b"a word\r"] {
        client.gets_the_answer_to(keys, site);
        client.settle();
    }
    site.server
        .wait_for_upstream(|sent| sent.ends_with(b"y\r"), crate::TIMEOUT);
    client
}

fn parts_of_the_list(site: &Site) -> (Vec<u8>, Vec<u8>) {
    let list = site.would_answer(b"y\r");
    let (start, rest) = list.split_at(list.len() - LAST_MOVE_OF_THE_CURSOR.len());
    assert_eq!(rest, LAST_MOVE_OF_THE_CURSOR);
    (start.to_vec(), rest.to_vec())
}

#[gpui::test]
fn a_comment_whose_list_is_still_being_drawn_is_not_refused(cx: &mut TestAppContext) {
    for stall in [A_MOMENT, PATIENCE - A_MOMENT] {
        let site = site();
        let mut client = confirming(&site, cx);
        let (start, rest) = parts_of_the_list(&site);
        client.pass(PATIENCE - A_MOMENT);
        client.page_gets(&start);
        client.pass(stall);
        client.settle();
        site.answers_again();
        client.page_gets(&rest);
        client.finish_sending();
        assert_eq!(client.typed(), "", "{stall:?}");
        assert_eq!(client.last_listed(), "推 somebody: a word");
        assert_eq!(site.sent_since_entering(), one_comment(b"1", "a word"));
    }
}

#[gpui::test]
fn a_list_that_is_never_drawn_to_the_end_brings_no_text_back(cx: &mut TestAppContext) {
    let site = site();
    let mut client = confirming(&site, cx);
    let (start, _) = parts_of_the_list(&site);
    client.page_gets(&start);
    client.pass(PATIENCE);
    client.settle();
    assert!(!client.is_live());
    assert!(client.shows(LIVE_MODE_ENDED_NOTICE));
    let sent = site.sent_since_entering();
    assert_eq!(sent, [LEFT, b"X1a word\ry\r"].concat());
    client.page_gets(&site.would_answer(RIGHT));
    client.key(TOGGLE);
    assert_eq!(client.typed(), "");
}

#[gpui::test]
fn a_row_of_the_list_half_drawn_over_the_question_is_no_refusal(cx: &mut TestAppContext) {
    let site = site();
    let footer = "\x1b[24;1H 文章選讀 (y)回應 (X)推文";
    let mut client = live(&site, cx);
    site.stops_answering();
    client.write("a word");
    let list = [
        site.would_answer(LEFT),
        big5(footer),
        LAST_MOVE_OF_THE_CURSOR.to_vec(),
    ]
    .concat();
    client.page_gets(&list);
    for keys in [&b"X"[..], b"1", b"a word\r"] {
        client.gets_the_answer_to(keys, &site);
        client.settle();
    }
    let sent = site.sent_since_entering();
    client.page_gets(&big5("\x1b[24;1H 文章選讀 (y)"));
    client.pass(PATIENCE);
    client.settle();
    assert_eq!(site.sent_since_entering(), sent);
}

#[gpui::test]
fn no_enter_is_sent_while_the_row_of_the_question_is_empty(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    site.stops_answering();
    client.write("a word");
    client.gets_the_answer_to(LEFT, &site);
    client.gets_the_answer_to(b"X", &site);
    client.page_gets(b"\x1b[24;1H\x1b[K");
    client.pass(LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE);
    client.settle();
    site.answers_again();
    client.page_gets(&site.would_answer(b"1"));
    client.finish_sending();
    assert_eq!(client.typed(), "");
    assert_eq!(client.last_listed(), "推 somebody: a word");
    assert_eq!(site.sent_since_entering(), one_comment(b"1", "a word"));
}

#[gpui::test]
fn half_a_question_is_no_refusal(cx: &mut TestAppContext) {
    for half in ["您覺得這", "推", "推 some"] {
        let site = site();
        let mut client = live(&site, cx);
        site.stops_answering();
        client.write("a word");
        client.gets_the_answer_to(LEFT, &site);
        client.page_gets(&big5(&format!("\x1b[24;1H\x1b[K{half}")));
        client.pass(LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE);
        client.settle();
        assert_eq!(site.sent_since_entering(), [LEFT, b"X"].concat(), "{half}");
    }
}

#[gpui::test]
fn a_field_drawn_before_ptt_read_enter_gets_no_second_one(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    site.stops_answering();
    client.write("a word");
    client.gets_the_answer_to(LEFT, &site);
    client.gets_the_answer_to(b"X", &site);
    client.page_gets(&big5("\x1b[24;1H\x1b[K請稍候"));
    client.pass(LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE);
    client.settle();
    client.page_gets(&site.would_answer(b"1"));
    client.settle();
    site.answers_again();
    client.page_gets(&site.would_answer(ENTER));
    client.finish_sending();
    assert!(client.is_live());
    assert_eq!(client.typed(), "a word");
    let sent = [LEFT, b"X1", ENTER, RIGHT, END].concat();
    assert_eq!(site.sent_since_entering(), sent);
}

#[gpui::test]
fn a_refused_comment_leaves_the_list_where_it_is(cx: &mut TestAppContext) {
    let site = site_refusing(Refuses::AtOnce);
    let mut client = live(&site, cx);
    client.resize_the_window(800.0, 300.0);
    client.key("home");
    let listed = client.listed();
    site.gets_comments(61..=61);
    client.write("a word");
    client.wait_for_page_with("禁止推薦");
    client.pass(LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE);
    client.finish_sending();
    assert_eq!(client.typed(), "a word");
    assert_eq!(client.listed()[0], listed[0]);
    assert!(client.shows(NEW_COMMENTS_BUTTON));
}

#[gpui::test]
fn the_status_says_when_live_mode_ends_once_the_comment_is_sent(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    site.stops_answering();
    client.write("a word");
    assert!(!client.shows(SENDS_AND_THEN_LEAVES));
    client.click(LIVE_MODE_BUTTON);
    assert!(client.is_live());
    assert!(client.shows(SENDS_AND_THEN_LEAVES));
}

#[gpui::test]
fn text_the_person_confirmed_by_hand_does_not_come_back(cx: &mut TestAppContext) {
    for (answer, expected) in [("y", ""), ("n", "a word")] {
        let site = site();
        let mut client = live(&site, cx);
        site.stops_answering();
        client.write("a word");
        for keys in [LEFT, b"X", b"1"] {
            client.gets_the_answer_to(keys, &site);
            client.settle();
        }
        client.click(LIVE_MODE_BUTTON);
        client.click(LIVE_MODE_BUTTON);
        assert!(!client.is_live());
        site.server
            .wait_for_upstream(|sent| sent.ends_with(b"a word\r"), crate::TIMEOUT);
        site.answers_again();
        client.page_gets(&site.would_answer(b"a word\r"));
        client.click(GRID);
        client.key(answer);
        client.wait_until("the answer", |client| {
            client.page().contains(&format!("確定[y/N]:{answer}"))
        });
        client.key("enter");
        client.wait_until("the list", |client| client.page().contains("list of"));
        client.settle();
        client.key("right");
        client.wait_until("the article", |client| client.page().contains("a title"));
        client.settle();
        client.key(TOGGLE);
        assert_eq!(client.typed(), expected, "{answer}");
    }
}
