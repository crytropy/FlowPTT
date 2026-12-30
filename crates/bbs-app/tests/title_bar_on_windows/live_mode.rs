use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use bbs_net::recording::{Chunk, Recording};
use bbs_net::test_support::FakeServer;
use gpui::{AppContext, AsyncApp, Keystroke};
use windows::Win32::UI::WindowsAndMessaging::{IsIconic, SW_MINIMIZE, SW_RESTORE, ShowWindow};

use crate::big5::big5;
use crate::test_window::{TestWindow, wait_until};

const LEFT: &[u8] = b"\x1b[D";
const RIGHT: &[u8] = b"\x1b[C";
const INTERVAL: Duration = Duration::from_secs(3);
const LONG_ENOUGH_FOR_TWO_UPDATES: Duration = Duration::from_secs(7);

const LONG_ENOUGH_TO_ENTER: Duration = Duration::from_secs(20);
const LONG_ENOUGH_FOR_THE_LAST_KEYS: Duration = Duration::from_millis(500);

const ARTICLE: &str = "\x1b[H\x1b[2J 作者  somebody (Some Body)            看板  Test\
    \x1b[2;1H 標題  a title\x1b[3;1H※ 發信站: 批踢踢實業坊(ptt.cc)\
    \x1b[4;1H\x1b[1;37m推 \x1b[33msomebody\x1b[m\x1b[33m: hello\x1b[m\x1b[68G12/30 16:36\
    \x1b[24;1H  瀏覽 第 1/1 頁 (100%)  目前顯示: 第 01~04 行\x1b[24;80H";
const LIST: &str = "\x1b[H\x1b[2J【板主:somebody】 list of articles 看板《Test》\
    \x1b[5;1H●12345 + 112/15 somebody     □ a title\x1b[5;2H";

pub fn site() -> FakeServer {
    let first_page = Recording {
        chunks: vec![Chunk {
            at: Duration::ZERO,
            bytes: big5(ARTICLE),
        }],
    };
    let is_on_the_list = AtomicBool::new(false);
    FakeServer::start_answering(first_page, move |key| {
        match (key, is_on_the_list.load(Ordering::SeqCst)) {
            (LEFT, false) => {
                is_on_the_list.store(true, Ordering::SeqCst);
                big5(LIST)
            }
            (RIGHT, true) => {
                is_on_the_list.store(false, Ordering::SeqCst);
                big5(ARTICLE)
            }
            _ => Vec::new(),
        }
    })
}

fn keys_of(updates: usize) -> Vec<u8> {
    [LEFT, RIGHT].concat().repeat(updates)
}

async fn enter_live_mode(window: &TestWindow, site: &FakeServer, cx: &mut AsyncApp) {
    let deadline = Instant::now() + LONG_ENOUGH_TO_ENTER;
    while site.upstream().is_empty() {
        assert!(Instant::now() < deadline, "live mode never updates");
        cx.update_window(window.gpui, |_, window, cx| {
            window.draw(cx).clear(cx);
            window.dispatch_keystroke(Keystroke::parse("ctrl-shift-l").unwrap(), cx);
        })
        .expect("the window is still open");
        cx.background_executor().timer(INTERVAL * 3 / 2).await;
    }
    wait_until("first update", cx, || {
        site.upstream().len() >= keys_of(1).len()
    })
    .await;
}

pub async fn minimizing_the_window_pauses_live_mode(cx: &mut AsyncApp) {
    let site = site();
    let window = TestWindow::open_connected_in_front(&site, cx).await;
    enter_live_mode(&window, &site, cx).await;

    let _ = unsafe { ShowWindow(window.win32, SW_MINIMIZE) };
    wait_until("minimized window", cx, || {
        unsafe { IsIconic(window.win32) }.as_bool()
    })
    .await;
    cx.background_executor()
        .timer(LONG_ENOUGH_FOR_THE_LAST_KEYS)
        .await;
    let sent = site.upstream();
    cx.background_executor()
        .timer(LONG_ENOUGH_FOR_TWO_UPDATES)
        .await;
    assert_eq!(site.upstream(), sent, "keys were sent while minimized");

    let restored = Instant::now();
    let _ = unsafe { ShowWindow(window.win32, SW_RESTORE) };
    let complete = sent.len().next_multiple_of(keys_of(1).len());
    let expected = complete + keys_of(1).len();
    wait_until("update after the window is restored", cx, || {
        site.upstream().len() >= expected
    })
    .await;
    assert!(
        restored.elapsed() < INTERVAL,
        "the update waited for the interval"
    );
    wait_until("another update after the interval", cx, || {
        site.upstream().len() >= expected + keys_of(1).len()
    })
    .await;
    let sent = site.upstream();
    assert_eq!(sent, keys_of(sent.len() / keys_of(1).len()));
    window.close(cx);
    println!("minimizing the window paused live mode and restoring it updated at once");
}
