use flowptt::comment_list_view::COMMENT_LIST;
use gpui::{TestAppContext, WindowVisibility};

use crate::Client;
use crate::live_mode::{TOGGLE, comment, live, long_thread, numbered, thread};
use crate::live_updates::{INTERVAL, one_update};
use crate::long_page::Site;

const PAGE_UP: &[u8] = b"\x1b[5~";
const TALL: f32 = 900.0;

fn live_in_a_tall_window<'a>(site: &Site, cx: &'a mut TestAppContext) -> Client<'a> {
    let mut client = live(site, cx);
    client.resize_the_window(800.0, TALL);
    client.finish_the_update();
    client
}

impl Client<'_> {
    pub(crate) fn space_above_the_comments(&mut self) -> f32 {
        let rows = self.listed().len() as f32;
        let height = self.cx.debug_bounds(COMMENT_LIST).unwrap().size.height;
        f32::from(height) - rows * self.line_height_of_the_list()
    }
}

#[gpui::test]
fn a_window_made_taller_is_filled_with_older_comments(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    assert_eq!(client.whole_list(), numbered(38..=60));
    client.resize_the_window(800.0, TALL);
    client.finish_the_update();
    assert_eq!(client.whole_list(), numbered(16..=60));
    assert!(client.space_above_the_comments() <= 0.0);
    assert_eq!(client.listed().last(), numbered(60..=60).last());
    assert_eq!(site.sent_since_entering(), PAGE_UP);
    site.gets_comments(61..=61);
    client.wait_for_an_update();
    client.wait_for_an_update();
    assert_eq!(client.whole_list(), numbered(16..=61));
    assert_eq!(site.got(PAGE_UP), 1);
}

#[gpui::test]
fn an_article_with_too_few_comments_is_read_up_to_its_first_one_only_once(cx: &mut TestAppContext) {
    let site = Site::with(thread((1..=30).map(comment)));
    let mut client = live_in_a_tall_window(&site, cx);
    assert_eq!(client.whole_list(), numbered(1..=30));
    assert!(client.space_above_the_comments() > 0.0);
    client.wait_for_an_update();
    client.wait_for_an_update();
    assert_eq!(site.got(PAGE_UP), 1);
}

#[gpui::test]
fn comments_that_fit_on_the_last_page_need_no_other_key(cx: &mut TestAppContext) {
    let site = Site::with(thread((1..=3).map(comment)));
    let mut client = live_in_a_tall_window(&site, cx);
    client.wait_for_an_update();
    assert_eq!(client.whole_list(), numbered(1..=3));
    assert_eq!(site.sent_since_entering(), one_update());
}

#[gpui::test]
fn a_window_made_taller_later_is_filled_at_the_next_update(cx: &mut TestAppContext) {
    let site = Site::with(thread((1..=200).map(comment)));
    let mut client = live_in_a_tall_window(&site, cx);
    let before = client.whole_list().len();
    client.resize_the_window(800.0, TALL * 2.0);
    client.settle();
    assert_eq!(client.whole_list().len(), before);
    client.wait_for_an_update();
    assert!(client.space_above_the_comments() <= 0.0);
    let filled = client.whole_list();
    assert_eq!(filled, numbered(201 - filled.len()..=200));
}

#[gpui::test]
fn ten_pages_are_the_most_that_fill_the_window(cx: &mut TestAppContext) {
    let site = Site::with(thread((1..=600).map(comment)));
    let mut client = live(&site, cx);
    client.resize_the_window(800.0, 9000.0);
    client.finish_the_update();
    assert_eq!(client.whole_list(), numbered(358..=600));
    client.wait_for_an_update();
    assert_eq!(site.got(PAGE_UP), 10);
}

#[gpui::test]
fn an_article_edited_in_between_is_still_filled(cx: &mut TestAppContext) {
    for added in [1, 30] {
        let site = Site::with(long_thread());
        let mut client = live(&site, cx);
        let lines = (0..added).map(|line| vec![format!("added {line}")]);
        site.pager.lock().unwrap().lines.splice(3..3, lines);
        client.wait_for_an_update();
        client.resize_the_window(800.0, TALL);
        client.finish_the_update();
        assert_eq!(client.whole_list(), numbered(16..=60), "{added}");
    }
}

#[gpui::test]
fn a_paused_list_is_not_filled(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    client
        .cx
        .simulate_visibility_change(WindowVisibility::Hidden);
    client.resize_the_window(800.0, TALL);
    client.pass(INTERVAL * 5);
    client.settle();
    assert_eq!(site.sent_since_entering(), b"");
    client
        .cx
        .simulate_visibility_change(WindowVisibility::Visible);
    client.finish_the_update();
    assert_eq!(client.whole_list(), numbered(16..=60));
}

#[gpui::test]
fn leaving_a_filled_list_ends_at_the_end_of_the_article(cx: &mut TestAppContext) {
    for is_filled in [false, true] {
        let site = Site::with(long_thread());
        let mut client = live(&site, cx);
        if !is_filled {
            site.stops_answering();
        }
        client.resize_the_window(800.0, TALL);
        if is_filled {
            client.finish_the_update();
        }
        client.key(TOGGLE);
        assert!(!client.is_live());
        if !is_filled {
            site.answers_again();
            let page = site.would_answer(PAGE_UP);
            client.page_gets(&page);
        }
        client.settle();
        assert!(client.text()[22].contains("comment 60"), "{is_filled}");
        client.press_until("pageup", "line 3");
    }
}
