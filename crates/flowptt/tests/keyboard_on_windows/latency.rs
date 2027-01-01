use std::time::{Duration, Instant};

use bbs_net::recording::Recording;
use bbs_net::replay::replay_until;
use bbs_net::test_support::{FakeServer, RecordedPage, login_recording};
use flowptt::grid_view::GridView;
use gpui::{AppContext, AsyncApp, Focusable};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_A, VK_DOWN};

use crate::test_window::{TestWindow, connected_session, wait_for_event};

const KEYS_PER_MEASUREMENT: usize = 300;
const SLOWEST_99TH_PERCENTILE: Duration = Duration::from_millis(16);

fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    sorted[(sorted.len() - 1) * percent / 100]
}

pub async fn measure_latency(cx: &mut AsyncApp) -> bool {
    let site = FakeServer::start(Recording::default());
    let session = connected_session(&site, cx).await;
    let recording = login_recording();
    let pages = [RecordedPage::MAIN_MENU, RecordedPage::BOARD_LIST]
        .map(|page| Box::new(replay_until(&recording, page.at).model));
    let model = cx.new(|_| pages[0].as_ref().clone());
    let (handed_over_tx, handed_over_rx) = async_channel::unbounded();
    let window = {
        let model = model.clone();
        TestWindow::open_hidden(cx, move |window, cx| {
            let grid = cx.new(|cx| {
                GridView::new(model, cx).on_typed(move |bytes, cx| {
                    session.update(cx, |session, _| session.send(bytes));
                    let _ = handed_over_tx.try_send(Instant::now());
                })
            });
            window.focus(&grid.focus_handle(cx), cx);
            grid
        })
        .await
    };

    let mut is_fast_enough = true;
    for (key, key_name) in [(VK_A, "a character"), (VK_DOWN, "an arrow key")] {
        for (redraws, situation) in [(false, "nothing to draw"), (true, "a new page to draw")] {
            let mut latencies = Vec::new();
            for round in 0..KEYS_PER_MEASUREMENT {
                if redraws {
                    model.update(cx, |model, cx| {
                        model.clone_from(&pages[round % 2]);
                        cx.notify();
                    });
                }
                let pressed = Instant::now();
                window.post(key, &[]);
                let sent_at = wait_for_event(key_name, &handed_over_rx, cx).await;
                latencies.push(sent_at - pressed);
            }
            let (slowest_round, slowest) = latencies
                .iter()
                .copied()
                .enumerate()
                .max_by_key(|(_, latency)| *latency)
                .unwrap();
            latencies.sort();
            println!(
                "key message to bytes handed to the connection, {key_name}, {situation}: median {:?}, 99% {:?}, slowest {slowest:?} (key {} of {KEYS_PER_MEASUREMENT})",
                percentile(&latencies, 50),
                percentile(&latencies, 99),
                slowest_round + 1,
            );
            if percentile(&latencies, 99) > SLOWEST_99TH_PERCENTILE {
                eprintln!("FAILED: the 99th percentile is over {SLOWEST_99TH_PERCENTILE:?}");
                is_fast_enough = false;
            }
        }
    }
    is_fast_enough
}
