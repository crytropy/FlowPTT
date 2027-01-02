use std::net::TcpListener;

use bbs_net::ConnectOptions;
use flowptt::destination::Destination;
use flowptt::grid_view::{GRID, PATIENCE};
use flowptt::live_mode::LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE;
use flowptt::live_window::{
    LIVE_MODE_BUTTON, LIVE_MODE_ENDED_NOTICE, RESUME_TYPING_BUTTON, TYPING_IS_IGNORED_NOTICE,
};
use flowptt::session::ConnectionStatus;
use flowptt::site::Site as SiteToConnectTo;
use gpui::{ClipboardItem, TestAppContext};

use crate::big5::big5;
use crate::live_mode::{TOGGLE, live};
use crate::live_updates::INTERVAL;
use crate::long_page::Site;
use crate::sending_comments::site;
use crate::{Client, LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY};

const LEFT: &[u8] = b"\x1b[D";

#[derive(Clone, Copy, Debug)]
enum Ends {
    AnotherArticle,
    UnknownPage,
    AnotherComment,
}

const EVERY_END: [Ends; 3] = [
    Ends::AnotherArticle,
    Ends::UnknownPage,
    Ends::AnotherComment,
];

fn typing_while_live_mode_ends<'a>(
    ends: Ends,
    site: &Site,
    cx: &'a mut TestAppContext,
) -> Client<'a> {
    let mut client = live(site, cx);
    match ends {
        Ends::AnotherArticle => {
            client.cx.simulate_input("half a ");
            site.pager.lock().unwrap().listed_author = "nobody";
            client.pass(INTERVAL);
        }
        Ends::UnknownPage => {
            client.cx.simulate_input("half a ");
            client.page_gets(b"\x1b[H\x1b[2Ja page nobody knows");
        }
        Ends::AnotherComment => {
            site.prompts(|prompts| prompts.most_columns = 5);
            client.write("a word");
            client.cx.simulate_input("half a ");
        }
    }
    client.wait_until("end of live mode", |client| {
        client
            .live
            .read_with(client.cx, |live, _| live.live_mode().is_none())
    });
    client.settle();
    client
}

impl Client<'_> {
    fn stops_typing(&mut self) {
        self.pass(LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE);
    }
}

#[gpui::test]
fn what_is_typed_on_after_live_mode_ends_by_itself_reaches_nobody(cx: &mut TestAppContext) {
    for ends in EVERY_END {
        let site = site();
        let mut client = typing_while_live_mode_ends(ends, &site, cx);
        let sent = site.sent_since_entering();
        client.cx.simulate_input("thought, yes");
        for key in ["enter", "y", "enter", "up", "left", "space", "ctrl-p"] {
            client.key(key);
        }
        client.key("escape");
        client.cx.simulate_input("y");
        client.key("enter");
        client.confirm("好");
        let clipboard = ClipboardItem::new_string("pasted".to_owned());
        client.cx.write_to_clipboard(clipboard);
        client.key("ctrl-shift-v");
        assert!(!client.accepts_text_input(), "{ends:?}");
        client.keep_running_for(LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY);
        assert_eq!(site.sent_since_entering(), sent, "{ends:?}");
        assert!(client.shows(LIVE_MODE_ENDED_NOTICE), "{ends:?}");
    }
}

#[gpui::test]
fn a_click_or_a_single_escape_gives_the_keyboard_back_to_the_site(cx: &mut TestAppContext) {
    for ends in EVERY_END {
        for clicks in [true, false] {
            let site = site();
            let mut client = typing_while_live_mode_ends(ends, &site, cx);
            let sent = site.sent_since_entering();
            client.cx.simulate_input("thought");
            if clicks {
                client.click(GRID);
            } else {
                client.stops_typing();
                client.key("escape");
            }
            assert!(client.accepts_text_input());
            client.settle();
            assert_eq!(site.sent_since_entering(), sent, "{ends:?}");
            client.key("n");
            client.settle();
            let expected = [&sent[..], b"n"].concat();
            assert_eq!(site.sent_since_entering(), expected, "{ends:?}");
        }
    }
}

#[gpui::test]
fn the_status_bar_says_how_to_go_on_until_the_person_does(cx: &mut TestAppContext) {
    let site = site();
    let mut client = typing_while_live_mode_ends(Ends::UnknownPage, &site, cx);
    assert!(client.shows(TYPING_IS_IGNORED_NOTICE));
    assert!(client.shows(RESUME_TYPING_BUTTON));
    client.page_gets(&site.would_answer(LEFT));
    assert!(client.shows(TYPING_IS_IGNORED_NOTICE));
    assert!(client.shows(LIVE_MODE_ENDED_NOTICE));
    client.click(GRID);
    assert!(!client.shows(TYPING_IS_IGNORED_NOTICE));
    assert!(!client.shows(RESUME_TYPING_BUTTON));
}

#[gpui::test]
fn clicking_resume_typing_gives_the_keyboard_back_to_the_site(cx: &mut TestAppContext) {
    let site = site();
    let mut client = typing_while_live_mode_ends(Ends::UnknownPage, &site, cx);
    let sent = site.sent_since_entering();
    assert!(client.shows(RESUME_TYPING_BUTTON));
    client.click(RESUME_TYPING_BUTTON);
    assert!(!client.shows(TYPING_IS_IGNORED_NOTICE));
    assert!(!client.shows(RESUME_TYPING_BUTTON));
    assert!(client.accepts_text_input());
    client.key("n");
    client.settle();
    assert_eq!(site.sent_since_entering(), [&sent[..], b"n"].concat());
}

#[gpui::test]
fn text_in_the_box_is_kept_when_live_mode_ends_by_itself(cx: &mut TestAppContext) {
    let site = site();
    let mut client = typing_while_live_mode_ends(Ends::UnknownPage, &site, cx);
    client.cx.simulate_input("thought");
    client.page_gets(&[site.would_answer(LEFT), site.would_answer(b"\x1b[C")].concat());
    client.key(TOGGLE);
    assert_eq!(client.typed(), "half a ");
    client.click(LIVE_MODE_BUTTON);
    assert!(client.accepts_text_input());
}

#[gpui::test]
fn leaving_by_hand_gives_the_keyboard_back_at_once(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    client.click(LIVE_MODE_BUTTON);
    assert!(!client.shows(TYPING_IS_IGNORED_NOTICE));
    client.key("n");
    client.settle();
    assert_eq!(site.sent_since_entering(), b"n");
}

#[gpui::test]
fn a_message_that_stays_after_enter_keeps_the_keyboard_too(cx: &mut TestAppContext) {
    let site = site();
    let mut client = live(&site, cx);
    site.stops_answering();
    client.write("a word");
    client.gets_the_answer_to(LEFT, &site);
    client.page_gets(&big5("\x1b[24;1H\x1b[K something else [按任意鍵繼續]"));
    client.pass(LONG_ENOUGH_FOR_THE_REST_OF_A_PAGE);
    client.settle();
    client.pass(PATIENCE);
    assert!(!client.is_live());
    let sent = site.sent_since_entering();
    client.key("y");
    client.key("enter");
    client.settle();
    assert_eq!(site.sent_since_entering(), sent);
}

#[gpui::test]
fn text_not_sent_comes_back_only_on_the_same_site(cx: &mut TestAppContext) {
    let nobody_answers = [(); 2].map(|()| TcpListener::bind("127.0.0.1:0").unwrap());
    let [first, second] = nobody_answers.each_ref().map(|listener| {
        let address = format!("wss://{}/bbs", listener.local_addr().unwrap());
        SiteToConnectTo::websocket(&address).unwrap()
    });
    for (next, expected) in [(&first, "half a thought"), (&second, "")] {
        let site = site();
        let at = |to: &SiteToConnectTo| Destination {
            options: ConnectOptions::new(site.server.endpoint()),
            site: to.clone(),
        };
        let mut client = Client::open_at(at(&first), cx);
        client.wait_for_page_with("a title");
        client.leave_room_for_one_page_of_comments();
        client.key(TOGGLE);
        client.wait_for_page_with("(100%)");
        client.settle();
        client.cx.simulate_input("half a thought");
        let live = client.live.clone();
        client.cx.update(|window, cx| {
            live.update(cx, |live, cx| live.connect_to(next, window, cx));
        });
        let next = at(next);
        client
            .session
            .update(client.cx, |session, cx| session.connect_to(next, cx));
        client.wait_for_status(ConnectionStatus::Connected);
        client.wait_for_page_with("a title");
        client.key(TOGGLE);
        assert!(client.is_live());
        assert_eq!(client.typed(), expected);
    }
}
