use std::path::Path;
use std::time::Duration;

use bbs_app::article_page::text_in;
use bbs_app::live_window::LiveWindow;
use bbs_app::session::Session;
use bbs_app::settings::LiveSettings;
use bbs_net::test_support::FakeServer;
use bbs_screen::ScreenModel;
use gpui::{AppContext, AsyncApp, Entity, Keystroke};
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
    SystemParametersInfoW,
};

use crate::article_on_a_site::site_showing;
use crate::big5::big5;
use crate::screen_picture::{picture_of_the_screen, share_of_the_writing_gone, share_that_changed};
use crate::test_window::{TestWindow, connected_session, wait_until};

const LONG_ENOUGH_FOR_THE_INPUT_METHOD: Duration = Duration::from_millis(500);
const LONG_ENOUGH_TO_HAVE_STOPPED_TYPING: Duration = Duration::from_millis(1200);
const LONG_ENOUGH_FOR_CANDIDATES_TO_OPEN: Duration = Duration::from_millis(1500);
const A_SECOND: u16 = 1;
const A_MINUTE: u16 = 60;
const WRITES_A_COMMENT: u8 = b'X';
const SMALL_WINDOW: (i32, i32) = (700, 600);
const LEFT_OF_THE_WINDOW: i32 = 300;
const HEIGHT_CANDIDATES_TAKE_AT_LEAST: i32 = 200;
const WIDTH_OF_THE_CARET: i32 = 4;
const AS_GOOD_AS_NOTHING: f32 = 0.02;
const LEAST_OF_THE_SCREEN_CANDIDATES_TAKE: f32 = 0.2;
const NI: [VIRTUAL_KEY; 3] = [VK_S, VK_U, VK_3];
const HAO: [VIRTUAL_KEY; 3] = [VK_C, VK_L, VK_3];

fn article() -> String {
    let comments: String = (4..=23)
        .map(|row| {
            format!(
                "\x1b[{row};1H\x1b[1;37m推 \x1b[33msomebody\x1b[m\x1b[33m: comment {row}\x1b[m\
                 \x1b[68G12/30 16:36"
            )
        })
        .collect();
    format!(
        "\x1b[H\x1b[2J 作者  somebody (Some Body)            看板  Test\
         \x1b[2;1H 標題  a title\x1b[3;1H※ 發信站: 批踢踢實業坊(ptt.cc){comments}\
         \x1b[24;1H  瀏覽 第 1/1 頁 (100%)  目前顯示: 第 01~23 行\x1b[24;80H"
    )
}

#[derive(Clone, Copy, Debug)]
pub enum At {
    TheTopOfTheScreen,
    TheBottomOfTheScreen,
}

struct Typing {
    site: FakeServer,
    session: Entity<Session>,
    window: TestWindow,
    live: Entity<LiveWindow>,
}

impl Typing {
    async fn in_live_mode(seconds_between_updates: u16, cx: &mut AsyncApp) -> Self {
        let site = site_showing(&article());
        let session = connected_session(&site, cx).await;
        let (opened, on_the_line) = (cx.new(|_| None), session.clone());
        let opening = opened.clone();
        let window = TestWindow::open_in_front(cx, move |window, cx| {
            let built = cx.new(|cx| LiveWindow::new(session, window, cx));
            opening.write(cx, Some(built.clone()));
            built
        })
        .await;
        let live = opened.read_with(cx, |live, _| live.clone()).unwrap();
        live.update(cx, |live, cx| {
            live.grid().update(cx, |grid, cx| {
                let settings = LiveSettings {
                    seconds_between_updates,
                    ..LiveSettings::default()
                };
                grid.set_live_settings(settings, cx);
            });
        });
        let typing = Self {
            site,
            session: on_the_line,
            window,
            live,
        };
        wait_until("live mode", cx, |cx| {
            if !typing.is_live(cx) {
                typing.toggle_live_mode(cx);
            }
            typing.is_live(cx)
        })
        .await;
        typing.rest(cx).await;
        typing.window.write_chinese(cx).await;
        typing
    }

    fn toggle_live_mode(&self, cx: &mut AsyncApp) {
        cx.update_window(self.window.gpui, |_, window, cx| {
            window.draw(cx).clear(cx);
            window.dispatch_keystroke(Keystroke::parse("ctrl-shift-l").unwrap(), cx);
        })
        .unwrap();
    }

    fn is_live(&self, cx: &mut AsyncApp) -> bool {
        self.live
            .read_with(cx, |live, _| live.live_mode().is_some())
    }

    fn place(&self, place: At) {
        let mut work_area = RECT::default();
        let (width, height) = SMALL_WINDOW;
        unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&raw mut work_area).cast()),
                Default::default(),
            )
            .unwrap();
            let top = match place {
                At::TheTopOfTheScreen => 0,
                At::TheBottomOfTheScreen => work_area.bottom - height,
            };
            let keep_order = SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(
                self.window.win32,
                None,
                LEFT_OF_THE_WINDOW,
                top,
                width,
                height,
                keep_order,
            )
            .unwrap();
        }
    }

    fn written(&self, cx: &mut AsyncApp) -> String {
        self.live.read_with(cx, |live, cx| {
            let live = live.live_mode().expect("live mode is on").read(cx);
            live.comment_box().read(cx).text(cx).to_string()
        })
    }

    fn is_composing(&self, cx: &mut AsyncApp) -> bool {
        self.live.read_with(cx, |live, cx| {
            let live = live.live_mode().expect("live mode is on").read(cx);
            live.comment_box().read(cx).field().read(cx).is_composing()
        })
    }

    fn first_comment_in_sight(&self, cx: &mut AsyncApp) -> String {
        self.live.read_with(cx, |live, cx| {
            let view = live.comments_in_live_mode(cx).unwrap().read(cx);
            let (_, row) = view.rows_in_sight(cx).next().unwrap();
            text_in(view.list().cells(row))
        })
    }

    async fn rest(&self, cx: &mut AsyncApp) {
        cx.background_executor()
            .timer(LONG_ENOUGH_FOR_THE_INPUT_METHOD)
            .await;
    }

    async fn press(&self, keys: &[VIRTUAL_KEY], cx: &mut AsyncApp) {
        let keys: Vec<_> = keys.iter().map(|key| (*key, None)).collect();
        self.window.type_at_once(&keys);
        self.rest(cx).await;
    }

    fn site_shows_an_unknown_page(&self, cx: &mut AsyncApp) {
        let page = self
            .session
            .read_with(cx, |session, _| session.model().clone());
        page.update(cx, |page, cx| {
            *page = ScreenModel::new();
            cx.notify();
        });
    }

    fn picture_of_the_window(&self) -> image::RgbaImage {
        let mut outer = RECT::default();
        unsafe { GetWindowRect(self.window.win32, &mut outer) }.unwrap();
        picture_of_the_screen(outer)
    }

    fn written_on_the_screen(&self, cx: &mut AsyncApp) -> RECT {
        let (bounds, scale) = cx
            .update_window(self.window.gpui, |_, window, cx| {
                let live = self.live.read(cx).live_mode().unwrap().read(cx);
                let field = live.comment_box().read(cx).field().read(cx);
                let everything = 0..field.value().len();
                let bounds = field.range_to_bounds(&everything).expect("text is drawn");
                (bounds, window.scale_factor())
            })
            .unwrap();
        let mut corner = POINT::default();
        assert!(unsafe { ClientToScreen(self.window.win32, &mut corner) }.as_bool());
        let pixels = |length: gpui::Pixels| (f32::from(length) * scale).round() as i32;
        RECT {
            left: corner.x + pixels(bounds.left()),
            top: corner.y + pixels(bounds.top()),
            right: corner.x + pixels(bounds.right()),
            bottom: corner.y + pixels(bounds.bottom()),
        }
    }
}

pub async fn candidates_keep_off_the_comment_being_composed(place: At, cx: &mut AsyncApp) {
    let typing = Typing::in_live_mode(A_MINUTE, cx).await;
    typing.place(place);
    typing.rest(cx).await;
    typing.press(&[NI, HAO].concat(), cx).await;
    assert_eq!(typing.written(cx), "你好", "composing at {place:?}");
    let written = typing.written_on_the_screen(cx);
    let text = RECT {
        right: written.right - WIDTH_OF_THE_CARET,
        ..written
    };
    let beside = match place {
        At::TheTopOfTheScreen => RECT {
            top: text.bottom,
            bottom: text.bottom + HEIGHT_CANDIDATES_TAKE_AT_LEAST,
            ..text
        },
        At::TheBottomOfTheScreen => RECT {
            top: text.top - HEIGHT_CANDIDATES_TAKE_AT_LEAST,
            bottom: text.top,
            ..text
        },
    };
    let before = [text, beside].map(picture_of_the_screen);
    typing.press(&[VK_DOWN], cx).await;
    cx.background_executor()
        .timer(LONG_ENOUGH_FOR_CANDIDATES_TO_OPEN)
        .await;
    let after = [text, beside].map(picture_of_the_screen);
    let covered = share_of_the_writing_gone(&before[0], &after[0]);
    let opened = share_that_changed(&before[1], &after[1]);
    assert!(
        opened > LEAST_OF_THE_SCREEN_CANDIDATES_TAKE,
        "candidates open beside the text at {place:?}: {opened} of {beside:?} changed"
    );
    assert!(
        covered < AS_GOOD_AS_NOTHING,
        "candidates cover {covered} of what is written at {text:?}, {place:?}"
    );
    println!(
        "candidates at {place:?} changed {opened} beside the comment and cover {covered} of it"
    );
}

pub async fn keys_while_composing_a_comment_belong_to_bopomofo(cx: &mut AsyncApp) {
    let typing = Typing::in_live_mode(A_SECOND, cx).await;
    typing.place(At::TheTopOfTheScreen);
    typing.rest(cx).await;
    typing.press(&NI, cx).await;
    typing.press(&[VK_RETURN], cx).await;
    assert_eq!(typing.written(cx), "你");
    assert!(!typing.is_composing(cx), "Enter confirms the composition");

    let first = typing.first_comment_in_sight(cx);
    typing.press(&HAO, cx).await;
    for key in [
        VK_LEFT, VK_RIGHT, VK_HOME, VK_END, VK_UP, VK_PRIOR, VK_NEXT, VK_DOWN, VK_UP, VK_PRIOR,
        VK_ESCAPE,
    ] {
        typing.press(&[key], cx).await;
        assert_eq!(typing.first_comment_in_sight(cx), first, "{key:?}");
        assert!(typing.is_composing(cx), "{key:?} ended the composition");
        assert!(typing.written(cx).starts_with('你'), "{key:?}");
    }
    typing.press(&[VK_RETURN], cx).await;
    let confirmed = typing.written(cx);
    assert!(!typing.is_composing(cx), "Enter confirms the composition");
    assert_eq!(confirmed.chars().count(), 2, "{confirmed}");

    for composed in [&HAO[..2], &HAO[..]] {
        typing.press(composed, cx).await;
        assert!(typing.is_composing(cx));
        assert_ne!(typing.written(cx), confirmed);
        typing.press(&[VK_ESCAPE], cx).await;
        assert_eq!(typing.written(cx), confirmed, "Esc drops the composition");
        assert!(!typing.is_composing(cx));
    }
    assert!(typing.is_live(cx), "Esc stays in live mode");
    assert!(
        !typing.site.upstream().contains(&WRITES_A_COMMENT),
        "a comment was sent while composing"
    );

    typing.press(&[VK_UP, VK_UP], cx).await;
    assert_ne!(typing.first_comment_in_sight(cx), first, "Up scrolls again");
    typing.press(&[VK_BACK], cx).await;
    assert_eq!(typing.written(cx), "你");
    typing.press(&[VK_RETURN], cx).await;
    wait_until("comment", cx, |_| {
        typing.site.upstream().contains(&WRITES_A_COMMENT)
    })
    .await;
    println!("keys belonged to Microsoft Bopomofo while it composed a comment");
}

pub async fn leaving_live_mode_takes_no_composition_along(cx: &mut AsyncApp) {
    let typing = Typing::in_live_mode(A_MINUTE, cx).await;
    typing.press(&NI, cx).await;
    assert!(typing.is_composing(cx));
    let sent = typing.site.upstream();
    typing.toggle_live_mode(cx);
    typing.rest(cx).await;
    assert!(!typing.is_live(cx));
    typing.press(&[VK_RETURN], cx).await;
    assert_eq!(
        typing.site.upstream().escape_ascii().to_string(),
        [&sent[..], b"\r"].concat().escape_ascii().to_string(),
        "only Enter reaches the site"
    );
    println!("leaving live mode took nothing Microsoft Bopomofo was composing along");
}

pub async fn typing_on_when_live_mode_ends_by_itself_reaches_nobody(cx: &mut AsyncApp) {
    let typing = Typing::in_live_mode(A_MINUTE, cx).await;
    typing.press(&NI, cx).await;
    assert!(typing.is_composing(cx));
    let sent = typing.site.upstream();
    typing.site_shows_an_unknown_page(cx);
    let rest_of_the_typing = [&HAO[..], &[VK_RETURN, VK_Y, VK_RETURN, VK_ESCAPE, VK_1]].concat();
    typing.press(&rest_of_the_typing, cx).await;
    assert!(!typing.is_live(cx));
    typing.press(&[VK_RETURN], cx).await;
    let picture = Path::new(env!("CARGO_TARGET_TMPDIR")).join("live-mode-ended-by-itself.png");
    typing.picture_of_the_window().save(&picture).unwrap();
    assert_eq!(typing.site.upstream(), sent, "typing reached the site");

    cx.background_executor()
        .timer(LONG_ENOUGH_TO_HAVE_STOPPED_TYPING)
        .await;
    typing.press(&[VK_ESCAPE], cx).await;
    assert_eq!(typing.site.upstream(), sent, "Esc reached the site");
    typing.press(&NI, cx).await;
    let is_composing = typing
        .live
        .read_with(cx, |live, cx| live.grid().read(cx).is_composing());
    assert!(is_composing, "Bopomofo composes on the grid again");
    typing.press(&[VK_RETURN], cx).await;
    assert_eq!(
        typing.site.upstream().escape_ascii().to_string(),
        [sent, big5("你")].concat().escape_ascii().to_string()
    );
    println!("typing on when live mode ended by itself reached nobody until Esc");
}
