#[cfg(windows)]
#[path = "../article_on_a_site/mod.rs"]
mod article_on_a_site;
#[cfg(windows)]
#[path = "../big5/mod.rs"]
mod big5;
#[cfg(windows)]
mod borrowed_resolution;
#[cfg(windows)]
mod changing_scale;
#[cfg(windows)]
mod floating;
#[cfg(windows)]
mod hit_test;
#[cfg(windows)]
mod live_mode;
#[cfg(windows)]
mod mouse_and_keys;
#[cfg(windows)]
mod real_input;
#[cfg(windows)]
mod test_window;

#[cfg(windows)]
fn main() {
    use std::process::exit;
    use std::time::Duration;

    use test_window::Dialog;

    const WHOLE_TEST_TIMEOUT: Duration = Duration::from_secs(300);

    std::thread::spawn(|| {
        std::thread::sleep(WHOLE_TEST_TIMEOUT);
        eprintln!("FAILED: still running after {WHOLE_TEST_TIMEOUT:?}");
        exit(1);
    });
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        bbs_app::bundled_font::install(cx).expect("the bundled font loads");
        cx.spawn(async move |cx| {
            hit_test::windows_knows_every_part_of_the_title_bar(cx).await;
            hit_test::the_buttons_stay_above_every_dialog(cx).await;
            hit_test::the_window_resizes_at_every_edge(cx).await;
            changing_scale::the_grid_is_the_same_after_moving_between_screens(cx).await;
            mouse_and_keys::dragging_the_title_bar_moves_the_window(cx).await;
            mouse_and_keys::double_clicking_the_title_bar_maximizes_and_restores(cx).await;
            mouse_and_keys::two_separate_clicks_on_the_title_bar_are_not_a_double_click(cx).await;
            for dialog in [None, Some(Dialog::Settings), Some(Dialog::SiteRemoval)] {
                mouse_and_keys::the_buttons_minimize_maximize_restore_and_close(dialog, cx).await;
            }
            for dialog in [None, Some(Dialog::Settings)] {
                mouse_and_keys::right_clicking_the_title_bar_shows_the_system_menu(dialog, cx)
                    .await;
            }
            mouse_and_keys::the_system_menu_offers_only_what_the_window_can_do(cx).await;
            mouse_and_keys::the_system_menu_maximizes_restores_moves_and_closes(cx).await;
            mouse_and_keys::closing_a_connected_window_asks_first(cx).await;
            live_mode::minimizing_the_window_pauses_live_mode(cx).await;
            floating::live_mode_stays_on_top_and_gives_the_place_back(cx).await;
            floating::a_remembered_place_off_every_screen_comes_back(cx).await;
            floating::a_maximized_window_is_maximized_again_after_live_mode(cx).await;
            floating::a_hang_up_while_minimized_gives_the_place_back_once_restored(cx).await;
            floating::a_real_change_of_the_display_scale_keeps_live_mode_on_top(cx).await;
            mouse_and_keys::windows_key_and_arrows_work_as_with_a_system_title_bar(cx).await;
            exit(0);
        })
        .detach();
    });
    eprintln!("FAILED: the event loop ended before the test did");
    exit(1);
}

#[cfg(not(windows))]
fn main() {
    println!("skipped: the title bar is tested on Windows only");
}
