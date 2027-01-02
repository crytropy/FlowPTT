use bbs_net::ConnectOptions;
use bbs_screen::Position;
use gpui::{Modifiers, MouseExitEvent, TestAppContext, point, px};

use crate::long_page::{Pager, Site};
use crate::{Client, site_sending};

const PAGE_WITH_A_LINK: &[u8] = b"\x1b[3;1Hsee https://a.example/b now";
const ON_THE_LINK: Position = Position { row: 2, column: 8 };

impl Client<'_> {
    fn click_cell(&mut self, cell: Position) {
        let point = self.middle_of(cell);
        self.cx.simulate_click(point, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn hover_cell(&mut self, cell: Position) {
        let point = self.middle_of(cell);
        self.cx.simulate_mouse_move(point, None, Modifiers::none());
        self.cx.run_until_parked();
    }
}

#[gpui::test]
fn hovering_a_link_previews_it_in_the_status_bar_until_the_mouse_moves_away(
    cx: &mut TestAppContext,
) {
    let site = site_sending(&[(0, PAGE_WITH_A_LINK)]);
    let mut client = Client::open(ConnectOptions::new(site.endpoint()), cx);
    client.wait_for_page_with("a.example");
    assert!(client.shows("已連線"));
    assert!(!client.shows("https://a.example/b"));

    client.hover_cell(ON_THE_LINK);
    assert!(client.shows("https://a.example/b"));

    client.hover_cell(Position { row: 2, column: 1 });
    assert!(!client.shows("https://a.example/b"));
    assert!(client.shows("已連線"));

    client.hover_cell(ON_THE_LINK);
    assert!(client.shows("https://a.example/b"));
    client.cx.simulate_event(MouseExitEvent {
        position: point(px(-1.0), px(-1.0)),
        pressed_button: None,
        modifiers: Modifiers::none(),
    });
    client.cx.run_until_parked();
    assert!(!client.shows("https://a.example/b"));
    assert!(client.shows("已連線"));
}

#[gpui::test]
fn scrolling_past_a_hovered_link_clears_its_preview(cx: &mut TestAppContext) {
    let site = Site::with(Pager::new((1..=60).map(|number| {
        if number == 3 {
            vec!["see https://a.example/b now".to_owned()]
        } else {
            vec![format!("line {number}")]
        }
    })));
    let mut client = site.reader(cx);
    client.hover_cell(ON_THE_LINK);
    assert!(client.shows("https://a.example/b"));

    client.key("down");
    client.settle();
    assert!(!client.shows("https://a.example/b"));
    assert!(client.shows("已連線"));

    client.hover_cell(Position { row: 1, column: 8 });
    assert!(client.shows("https://a.example/b"));
    client.key("left");
    client.wait_for_page_with("list of");
    client.settle();
    assert!(!client.shows("https://a.example/b"));
    assert!(client.shows("已連線"));
}

#[gpui::test]
fn hovering_a_wrapped_link_previews_the_whole_address(cx: &mut TestAppContext) {
    let start = format!("https://a.example/{}", "b".repeat(60));
    let marked = format!("{start}\x1b[0;1;37m\\\x1b[m");
    let site = Site::with(Pager::new((1..=100).map(|number| {
        if number == 40 {
            vec![marked.clone(), "the-end".to_owned()]
        } else {
            vec![format!("line {number}")]
        }
    })));
    let mut client = site.reader(cx);
    client.press_until("down", "the-end");
    let row = client
        .text()
        .iter()
        .position(|line| line == "the-end")
        .unwrap();
    let full: &'static str = format!("{start}the-end").leak();
    for row in [row, row - 1] {
        client.hover_cell(Position { row, column: 2 });
        assert!(client.shows(full), "{row}");
    }
    client.hover_cell(Position { row: 0, column: 0 });
    assert!(!client.shows(full));
}

#[gpui::test]
fn a_click_on_an_address_opens_it_and_a_click_beside_it_does_not(cx: &mut TestAppContext) {
    let site = site_sending(&[(0, PAGE_WITH_A_LINK)]);
    let mut client = Client::open(ConnectOptions::new(site.endpoint()), cx);
    client.wait_for_page_with("a.example");
    client.click_cell(Position { row: 2, column: 1 });
    client.click_cell(Position { row: 2, column: 24 });
    assert_eq!(client.cx.opened_url(), None);
    client.click_cell(ON_THE_LINK);
    assert_eq!(
        client.cx.opened_url().as_deref(),
        Some("https://a.example/b")
    );
    assert_eq!(site.upstream(), b"");
}

#[gpui::test]
fn dragging_over_an_address_selects_it_without_opening_it(cx: &mut TestAppContext) {
    let site = site_sending(&[(0, PAGE_WITH_A_LINK)]);
    let mut client = Client::open(ConnectOptions::new(site.endpoint()), cx);
    client.wait_for_page_with("a.example");
    client.drag(
        Position { row: 2, column: 4 },
        Position { row: 2, column: 22 },
    );
    assert_eq!(client.copied().as_deref(), Some("https://a.example/b"));
    client.drag(
        Position { row: 2, column: 22 },
        Position { row: 2, column: 4 },
    );
    assert_eq!(client.cx.opened_url(), None);
}

#[gpui::test]
fn a_scrolled_and_wrapped_address_opens_whole(cx: &mut TestAppContext) {
    let start = format!("https://a.example/{}", "b".repeat(60));
    let marked = format!("{start}\x1b[0;1;37m\\\x1b[m");
    let site = Site::with(Pager::new((1..=100).map(|number| {
        if number == 40 {
            vec![marked.clone(), "the-end".to_owned()]
        } else {
            vec![format!("line {number}")]
        }
    })));
    let mut client = site.reader(cx);
    client.press_until("down", "the-end");
    let row = client
        .text()
        .iter()
        .position(|line| line == "the-end")
        .unwrap();
    for row in [row, row - 1] {
        client.click_cell(Position { row, column: 2 });
        assert_eq!(client.cx.opened_url(), Some(format!("{start}the-end")));
    }
}
