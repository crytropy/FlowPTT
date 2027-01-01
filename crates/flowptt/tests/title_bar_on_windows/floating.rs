use std::path::Path;
use std::time::{Duration, Instant};

use bbs_net::test_support::FakeServer;
use flowptt::settings_store::{SettingsFile, SettingsStore};
use flowptt::titled_window::{TITLE_BAR_HEIGHT, show_title};
use flowptt::win32_window::change_scale;
use flowptt::window_place::WindowPlace;
use gpui::{AppContext, AsyncApp, Keystroke};
use tempfile::TempDir;
use windows::Win32::Foundation::{LPARAM, POINT, RECT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_RETURN, VK_TAB};
use windows::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GWL_EXSTYLE, GetAncestor, GetWindowLongPtrW, HTCAPTION, HTCLOSE, IsIconic, IsWindow,
    IsZoomed, PostMessageW, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, ShowWindow, WINDOW_EX_STYLE,
    WM_CLOSE, WS_EX_TOPMOST, WindowFromPoint,
};

use crate::borrowed_resolution::{BorrowedResolution, other_resolutions};
use crate::live_mode::site;
use crate::real_input::{click, double_click, drag, press};
use crate::test_window::{TestWindow, wait_until};

const FIRST_CLIENT_SIZE: (f32, f32) = (360.0, 600.0);
const SMALLEST_CLIENT_SIZE: (f32, f32) = (240.0, 200.0);
const TRIES_TO_ENTER: usize = 30;
const LONG_ENOUGH_TO_TAKE_ITS_PLACE: Duration = Duration::from_millis(500);
const POLL_INTERVAL: Duration = Duration::from_millis(10);
const LONG_ENOUGH_TO_SETTLE: Duration = Duration::from_millis(80);
const LARGEST_ROUNDING_DIFFERENCE: i32 = 1;
const JUST_INSIDE_THE_EDGE: i32 = 3;
const LONG_ENOUGH_FOR_THE_SCREEN_TO_CHANGE: Duration = Duration::from_secs(3);
const MOST_RESOLUTIONS_TO_TRY: usize = 6;
const MAY_CHANGE_THE_DISPLAY: &str = "PTT_GPUI_MAY_CHANGE_THE_DISPLAY";
const FAR_OUTSIDE_EVERY_SCREEN: i32 = 30_000;

struct Reader {
    window: TestWindow,
    site: FakeServer,
    folder: TempDir,
}

fn size_of_rect(rect: RECT) -> (i32, i32) {
    (rect.right - rect.left, rect.bottom - rect.top)
}

impl Reader {
    async fn open(settings: &str, cx: &mut AsyncApp) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.toml");
        std::fs::write(&path, settings).unwrap();
        let store = cx.new(|_| SettingsStore::open(Some(path)));
        let site = site();
        let window = TestWindow::open_connected_with(&site, Some(store), cx).await;
        Self {
            window,
            site,
            folder,
        }
    }

    fn remembered(&self) -> Option<WindowPlace> {
        let path = self.folder.path().join("settings.toml");
        SettingsFile::at(path).load().0.live.window
    }

    fn is_on_top(&self) -> bool {
        let style = unsafe { GetWindowLongPtrW(self.window.win32, GWL_EXSTYLE) };
        WINDOW_EX_STYLE(style as u32).contains(WS_EX_TOPMOST)
    }

    fn press(&self, key: &'static str, cx: &mut AsyncApp) {
        let keystroke = Keystroke::parse(key).unwrap();
        cx.update_window(self.window.gpui, |_, window, cx| {
            window.draw(cx).clear(cx);
            window.dispatch_keystroke(keystroke, cx);
        })
        .expect("the window is still open");
    }

    async fn enter(&self, cx: &mut AsyncApp) {
        for _ in 0..TRIES_TO_ENTER {
            self.press("ctrl-shift-l", cx);
            let deadline = Instant::now() + LONG_ENOUGH_TO_TAKE_ITS_PLACE;
            while Instant::now() < deadline {
                if self.is_on_top() {
                    return;
                }
                cx.background_executor().timer(POLL_INTERVAL).await;
            }
        }
        panic!("live mode never put the window on top");
    }

    async fn leave(&self, cx: &mut AsyncApp) {
        self.press("ctrl-shift-l", cx);
        wait_until("leaving live mode", cx, || !self.is_on_top()).await;
    }

    fn client_of(&self, (width, height): (f32, f32)) -> (i32, i32) {
        (self.window.scaled(width), self.window.scaled(height))
    }

    fn title_bar(&self) -> POINT {
        let (width, _) = self.window.client_size();
        let middle = self.window.scaled(TITLE_BAR_HEIGHT / 2.0);
        self.window.on_screen(width / 3, middle)
    }

    fn corner(&self) -> POINT {
        let outer = self.window.outer();
        POINT {
            x: outer.right - JUST_INSIDE_THE_EDGE,
            y: outer.bottom - JUST_INSIDE_THE_EDGE,
        }
    }

    fn comes_into_sight(&self) {
        let (outer, screen) = (self.window.outer(), self.window.work_area());
        let (x, y) = (
            (outer.left + outer.right) / 2,
            (outer.top + outer.bottom) / 2,
        );
        let is_in_sight =
            (screen.left..screen.right).contains(&x) && (screen.top..screen.bottom).contains(&y);
        let leaves_room_for_a_click = outer.right < screen.right - self.window.scaled(100.0);
        if !is_in_sight || !leaves_room_for_a_click {
            self.window
                .place_at((screen.left, screen.top), size_of_rect(outer));
            println!("the window was at {outer:?} on {screen:?}, so the test moved it");
        }
    }

    fn has_state(&self) -> &'static str {
        if unsafe { IsIconic(self.window.win32) }.as_bool() {
            "minimized"
        } else if unsafe { IsZoomed(self.window.win32) }.as_bool() {
            "maximized"
        } else {
            "restored"
        }
    }
}

struct Browser(TestWindow);

impl Browser {
    async fn filling_the_screen(cx: &mut AsyncApp) -> Self {
        let options = cx.update(|cx| flowptt::titled_window::options(cx));
        let window = TestWindow::open_in_front(options, cx).await;
        let browser = Self(window);
        browser.fills_the_screen();
        browser
    }

    fn fills_the_screen(&self) {
        let screen = self.0.work_area();
        self.0
            .place_at((screen.left, screen.top), size_of_rect(screen));
    }

    async fn covers_everything_but(&self, reader: &Reader, after: &str, cx: &mut AsyncApp) {
        self.is_clicked(cx).await;
        let shown = self.window_over(reader);
        assert!(
            shown == reader.window.win32 && reader.is_on_top(),
            "after {after}, a click on another window covers live mode"
        );
        println!("live mode stays on top after {after}");
    }

    async fn covers(&self, reader: &Reader, cx: &mut AsyncApp) {
        self.is_clicked(cx).await;
        assert_eq!(self.window_over(reader), self.0.win32);
    }

    async fn is_clicked(&self, cx: &mut AsyncApp) {
        let screen = self.0.work_area();
        let near_the_corner = POINT {
            x: screen.right - self.0.scaled(60.0),
            y: screen.bottom - self.0.scaled(60.0),
        };
        click(near_the_corner, cx).await;
        wait_until("other window in front", cx, || self.0.is_in_front()).await;
        cx.background_executor().timer(LONG_ENOUGH_TO_SETTLE).await;
    }

    fn window_over(&self, reader: &Reader) -> windows::Win32::Foundation::HWND {
        let outer = reader.window.outer();
        let middle = POINT {
            x: (outer.left + outer.right) / 2,
            y: (outer.top + outer.bottom) / 2,
        };
        unsafe { GetAncestor(WindowFromPoint(middle), GA_ROOT) }
    }
}

pub async fn live_mode_stays_on_top_and_gives_the_place_back(cx: &mut AsyncApp) {
    let reader = Reader::open("", cx).await;
    let live = &reader.window;
    let screen = live.work_area();
    live.place_at(
        (screen.left + 40, screen.top + 20),
        (live.scaled(700.0), live.scaled(500.0)),
    );
    let before = live.outer();
    reader.enter(cx).await;
    assert_eq!(live.client_size(), reader.client_of(FIRST_CLIENT_SIZE));
    assert_eq!(
        (live.outer().left, live.outer().top),
        (before.left, before.top)
    );
    assert_eq!(reader.remembered(), None);
    let picture = Path::new(env!("CARGO_TARGET_TMPDIR")).join("live-mode-at-its-first-size.png");
    live.picture(cx).save(&picture).unwrap();

    let browser = Browser::filling_the_screen(cx).await;
    browser
        .covers_everything_but(&reader, "entering live mode", cx)
        .await;

    let at = live.outer();
    drag(reader.title_bar(), (70, 30), cx).await;
    wait_until("move of the window", cx, || {
        (live.outer().left, live.outer().top) == (at.left + 70, at.top + 30)
    })
    .await;
    browser
        .covers_everything_but(&reader, "a drag of the title bar", cx)
        .await;

    let (width, height) = size_of_rect(live.outer());
    drag(reader.corner(), (60, -50), cx).await;
    wait_until("larger window", cx, || {
        size_of_rect(live.outer()) == (width + 60, height - 50)
    })
    .await;
    browser
        .covers_everything_but(&reader, "a drag of the corner", cx)
        .await;

    for (hides, shows, state) in [
        (SW_MINIMIZE, SW_RESTORE, "minimized"),
        (SW_MAXIMIZE, SW_RESTORE, "maximized"),
    ] {
        let at = live.outer();
        let _ = unsafe { ShowWindow(live.win32, hides) };
        wait_until(state, cx, || reader.has_state() == state).await;
        cx.background_executor().timer(LONG_ENOUGH_TO_SETTLE).await;
        let _ = unsafe { ShowWindow(live.win32, shows) };
        wait_until("restored window", cx, || {
            reader.has_state() == "restored" && live.outer() == at
        })
        .await;
        browser
            .covers_everything_but(&reader, &format!("being {state} and restored"), cx)
            .await;
    }

    double_click(reader.title_bar(), cx).await;
    wait_until("maximized window", cx, || reader.has_state() == "maximized").await;
    double_click(reader.title_bar(), cx).await;
    wait_until("restored window", cx, || reader.has_state() == "restored").await;
    browser
        .covers_everything_but(&reader, "two double clicks on the title bar", cx)
        .await;

    let own_scale = live.scaled(100.0) as f32 / 100.0;
    let at = live.outer();
    for scale in [1.0, 1.5, 1.25, own_scale] {
        change_scale(live.win32, scale, at);
        browser
            .covers_everything_but(&reader, &format!("WM_DPICHANGED for {scale}"), cx)
            .await;
    }

    let _ = unsafe { ShowWindow(live.win32, SW_MINIMIZE) };
    wait_until("minimized window", cx, || reader.has_state() == "minimized").await;
    cx.update_window(live.gpui, |_, window, _| window.activate_window())
        .expect("the window is still open");
    wait_until("window called forward", cx, || {
        reader.has_state() == "restored" && live.is_in_front()
    })
    .await;
    browser
        .covers_everything_but(&reader, "coming forward for a second start", cx)
        .await;

    let floating = live.outer();
    assert_eq!(reader.remembered(), None);
    reader.leave(cx).await;
    assert_eq!(live.outer(), before);
    let place = reader.remembered().expect("the place is saved");
    assert_eq!(
        (place.left_in_pixels, place.top_in_pixels),
        (floating.left, floating.top)
    );
    assert_eq!(
        browser.window_over(&reader),
        browser.0.win32,
        "leaving live mode in the background covers the window in front"
    );
    live.bring_to_front(cx).await;
    assert_eq!(browser.window_over(&reader), live.win32);
    browser.covers(&reader, cx).await;
    println!("the window left live mode at {before:?} and other windows cover it again");

    reader.enter(cx).await;
    let again = live.outer();
    assert_eq!((again.left, again.top), (floating.left, floating.top));
    let ((width, height), (width_again, height_again)) =
        (size_of_rect(floating), size_of_rect(again));
    assert!(
        (width - width_again).abs() <= LARGEST_ROUNDING_DIFFERENCE
            && (height - height_again).abs() <= LARGEST_ROUNDING_DIFFERENCE,
        "live mode was {floating:?} and came back as {again:?}"
    );
    drag(reader.corner(), (-2000, -2000), cx).await;
    wait_until("smallest window", cx, || {
        live.client_size() == reader.client_of(SMALLEST_CLIENT_SIZE)
    })
    .await;
    browser
        .covers_everything_but(&reader, "shrinking to the smallest size", cx)
        .await;
    println!("the smallest window is {:?}", live.client_size());
    cx.update_window(live.gpui, |_, window, cx| {
        show_title(&"a very long title ".repeat(20), window, cx);
        window.draw(cx).clear(cx);
    })
    .expect("the window is still open");
    assert_eq!(live.part_under_the_mouse(reader.title_bar()), HTCAPTION);
    let (width, _) = live.client_size();
    let above_the_middle = live.scaled(TITLE_BAR_HEIGHT / 2.0);
    let in_the_last_button = live.on_screen(width - live.scaled(15.0), above_the_middle);
    assert_eq!(live.part_under_the_mouse(in_the_last_button), HTCLOSE);

    let smallest = live.outer();
    unsafe { PostMessageW(Some(live.win32), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
    let asking = cx.clone();
    wait_until("question before closing", cx, || live.has_a_dialog(&asking)).await;
    assert!(unsafe { IsWindow(Some(live.win32)) }.as_bool());
    wait_until("question in front", cx, || live.is_in_front()).await;
    cx.background_executor().timer(LONG_ENOUGH_TO_SETTLE).await;
    for key in [VK_TAB, VK_RETURN] {
        press(key);
    }
    wait_until("closed window", cx, || {
        !unsafe { IsWindow(Some(live.win32)) }.as_bool()
    })
    .await;
    let place = reader.remembered().expect("the place is saved");
    assert_eq!(
        (
            place.left_in_pixels,
            place.top_in_pixels,
            place.width_at_100_percent,
            place.height_at_100_percent,
        ),
        (smallest.left, smallest.top, 240, 200)
    );
    println!("closing in live mode asked first and saved {place:?}");
    browser.0.close(cx);
}

pub async fn a_remembered_place_off_every_screen_comes_back(cx: &mut AsyncApp) {
    for (x, y) in [
        (FAR_OUTSIDE_EVERY_SCREEN, 100),
        (-FAR_OUTSIDE_EVERY_SCREEN, -FAR_OUTSIDE_EVERY_SCREEN),
        (100, FAR_OUTSIDE_EVERY_SCREEN),
    ] {
        let settings = format!("[live.window]\nx = {x}\ny = {y}\nwidth = 300\nheight = 400\n");
        let reader = Reader::open(&settings, cx).await;
        let (before, dpi_before) = (reader.window.outer(), reader.window.dpi());
        reader.enter(cx).await;
        let dpi = reader.window.dpi();
        let (outer, screen) = (reader.window.outer(), reader.window.work_area());
        assert!(
            outer.left >= screen.left
                && outer.top >= screen.top
                && outer.right <= screen.right
                && outer.bottom <= screen.bottom,
            "{outer:?} is not on {screen:?}"
        );
        assert_eq!(
            reader.window.client_size(),
            reader.client_of((300.0, 400.0))
        );
        reader.leave(cx).await;
        assert_eq!(reader.window.outer(), before);
        println!(
            "a place at {x},{y} came back to {outer:?} at {dpi} dpi, from {dpi_before} dpi and back"
        );
        reader.window.close(cx);
    }
}

pub async fn a_maximized_window_is_maximized_again_after_live_mode(cx: &mut AsyncApp) {
    let reader = Reader::open("", cx).await;
    let restored = reader.window.outer();
    let _ = unsafe { ShowWindow(reader.window.win32, SW_MAXIMIZE) };
    wait_until("maximized window", cx, || reader.has_state() == "maximized").await;
    reader.enter(cx).await;
    assert_eq!(reader.has_state(), "restored");
    assert_eq!(
        reader.window.client_size(),
        reader.client_of(FIRST_CLIENT_SIZE)
    );
    reader.leave(cx).await;
    assert_eq!(reader.has_state(), "maximized");
    let _ = unsafe { ShowWindow(reader.window.win32, SW_RESTORE) };
    wait_until("window at its old place", cx, || {
        reader.window.outer() == restored
    })
    .await;
    reader.window.close(cx);
    println!("a maximized window was maximized again after live mode");
}

pub async fn a_hang_up_while_minimized_gives_the_place_back_once_restored(cx: &mut AsyncApp) {
    let reader = Reader::open("", cx).await;
    let before = reader.window.outer();
    reader.enter(cx).await;
    let floating = reader.window.outer();
    let _ = unsafe { ShowWindow(reader.window.win32, SW_MINIMIZE) };
    wait_until("minimized window", cx, || reader.has_state() == "minimized").await;
    reader.site.hang_up();
    wait_until("end of live mode", cx, || !reader.is_on_top()).await;
    cx.background_executor().timer(LONG_ENOUGH_TO_SETTLE).await;
    assert_eq!(reader.has_state(), "minimized");
    let place = reader.remembered().expect("the place is saved");
    assert_eq!(
        (place.left_in_pixels, place.top_in_pixels),
        (floating.left, floating.top)
    );
    assert_eq!(
        (place.width_at_100_percent, place.height_at_100_percent),
        (360, 600)
    );
    let _ = unsafe { ShowWindow(reader.window.win32, SW_RESTORE) };
    wait_until("window at its old place", cx, || {
        reader.window.outer() == before
    })
    .await;
    reader.window.close(cx);
    println!("a hang-up while minimized left the window minimized and gave its place back");
}

pub async fn a_real_change_of_the_display_scale_keeps_live_mode_on_top(cx: &mut AsyncApp) {
    if std::env::var_os(MAY_CHANGE_THE_DISPLAY).is_none() {
        println!("skipped: only {MAY_CHANGE_THE_DISPLAY}=1 lets a test change the resolution");
        return;
    }
    let reader = Reader::open("", cx).await;
    reader.enter(cx).await;
    let browser = Browser::filling_the_screen(cx).await;
    let live = &reader.window;
    let (own_dpi, own_client) = (live.dpi(), live.client_size());
    let own_screen = live.work_area();
    let mut dpis = vec![own_dpi];
    for (width, height) in other_resolutions()
        .into_iter()
        .take(MOST_RESOLUTIONS_TO_TRY)
    {
        let Some(borrowed) = BorrowedResolution::until_dropped((width, height)) else {
            println!("Windows refused {width}x{height}");
            continue;
        };
        cx.background_executor()
            .timer(LONG_ENOUGH_FOR_THE_SCREEN_TO_CHANGE)
            .await;
        let dpi = live.dpi();
        println!(
            "at {width}x{height} the window has {dpi} dpi, was {own_dpi}; {:?}, client {:?}",
            live.outer(),
            live.client_size()
        );
        if !dpis.contains(&dpi) {
            dpis.push(dpi);
            browser.fills_the_screen();
            reader.comes_into_sight();
            browser
                .covers_everything_but(
                    &reader,
                    &format!("a real change from {own_dpi} to {dpi} dpi"),
                    cx,
                )
                .await;
        }
        drop(borrowed);
        wait_until("own resolution", cx, || {
            live.dpi() == own_dpi && live.work_area() == own_screen
        })
        .await;
        cx.background_executor()
            .timer(LONG_ENOUGH_FOR_THE_SCREEN_TO_CHANGE)
            .await;
        if dpi != own_dpi {
            browser.fills_the_screen();
            reader.comes_into_sight();
            browser
                .covers_everything_but(
                    &reader,
                    &format!("a real change from {dpi} back to {own_dpi} dpi"),
                    cx,
                )
                .await;
            println!("client {:?}, was {own_client:?}", live.client_size());
        }
        if dpi != own_dpi {
            break;
        }
    }
    println!("the display really had {dpis:?} dpi");
    reader.leave(cx).await;
    reader.window.close(cx);
    browser.0.close(cx);
}
