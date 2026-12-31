#[cfg(windows)]
#[path = "../article_on_a_site/mod.rs"]
mod article_on_a_site;
#[cfg(windows)]
#[path = "../big5/mod.rs"]
mod big5;
#[cfg(windows)]
mod comment_box;
#[cfg(windows)]
mod fast_typing;
#[cfg(windows)]
mod input_method;
#[cfg(windows)]
mod input_preference;
#[cfg(windows)]
mod latency;
#[cfg(windows)]
mod posted_keys;
#[cfg(windows)]
mod screen_picture;
#[cfg(windows)]
mod test_window;

#[cfg(windows)]
fn main() {
    use std::process::exit;
    use std::time::Duration;

    use comment_box::At;

    const WHOLE_TEST_TIMEOUT: Duration = Duration::from_secs(180);

    std::thread::spawn(|| {
        std::thread::sleep(WHOLE_TEST_TIMEOUT);
        eprintln!("FAILED: still running after {WHOLE_TEST_TIMEOUT:?}");
        exit(1);
    });
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        flowptt::bundled_font::install(cx).expect("the bundled font loads");
        flowptt::mouse_selection::bind_keys(cx);
        cx.spawn(async move |cx| {
            posted_keys::keys_reach_the_site(cx).await;
            posted_keys::paste_shortcuts_paste_and_send_no_key(cx).await;
            posted_keys::copy_shortcuts_copy_and_send_no_key(cx).await;
            posted_keys::reserved_keys_send_nothing(cx).await;
            posted_keys::german_characters_reach_the_site(cx).await;
            input_preference::interceptors_tell_keys_still_becoming_characters(cx).await;
            for font_size in [None, Some(16)] {
                input_method::candidates_keep_off_the_cell_being_composed(font_size, cx).await;
            }
            let is_fast_enough = latency::measure_latency(cx).await;
            input_method::use_the_plain_us_layout();
            fast_typing::english_typed_fast_keeps_its_order("on the plain US layout", cx).await;
            posted_keys::alt_f4_asks_before_closing_a_connected_window(cx).await;
            if input_method::use_microsoft_bopomofo(cx).await {
                fast_typing::english_typed_fast_keeps_its_order("in Microsoft Bopomofo", cx).await;
                input_method::bopomofo_writes_chinese_on_the_grid(cx).await;
                input_method::reconnecting_drops_what_bopomofo_is_composing(cx).await;
                input_method::bopomofo_keeps_the_order_of_fast_typing(cx).await;
                input_method::bopomofo_writes_chinese_in_a_component_library_field(cx).await;
                input_method::leaving_the_grid_takes_no_composition_along(cx).await;
                input_method::opening_the_site_form_takes_no_composition_along(cx).await;
                for place in [At::TheTopOfTheScreen, At::TheBottomOfTheScreen] {
                    comment_box::candidates_keep_off_the_comment_being_composed(place, cx).await;
                }
                comment_box::keys_while_composing_a_comment_belong_to_bopomofo(cx).await;
                comment_box::leaving_live_mode_takes_no_composition_along(cx).await;
                comment_box::typing_on_when_live_mode_ends_by_itself_reaches_nobody(cx).await;
            }
            exit(if is_fast_enough { 0 } else { 1 });
        })
        .detach();
    });
    eprintln!("FAILED: the event loop ended before the test did");
    exit(1);
}

#[cfg(not(windows))]
fn main() {
    println!("skipped: real key messages and their latency are tested on Windows only");
}
