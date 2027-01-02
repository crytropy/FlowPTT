use flowptt::close_prompt::{CLOSE_BUTTON, KEEP_OPEN_BUTTON, PROMPT};
use flowptt::comment_box::{COMMENT_COLUMNS, COMMENT_FIELD, COMMENT_KIND_BUTTON};
use flowptt::comment_list_view::COMMENT_LIST;
use flowptt::live_window::LIVE_MODE_BUTTON;
use flowptt::passwords::Passwords;
use flowptt::passwords_in_memory::PasswordsInMemory;
use flowptt::program_update::ProgramUpdate;
use flowptt::settings_page::SETTINGS_BUTTON;
use flowptt::settings_store::{SettingsFile, SettingsStore};
use flowptt::titled_window::TITLE;
use gpui::{Pixels, Size, px, size};
use tempfile::TempDir;

use crate::live_mode::long_thread;
use crate::long_page::{Pager, Site};

use super::*;

const FULL_TITLE: &str = "Re: [閒聊] a title that is quite long";
const FIRST_SIZE: Size<Pixels> = size(px(360.0), px(600.0));

struct Reader<'a> {
    client: Client<'a>,
    folder: TempDir,
}

impl<'a> Reader<'a> {
    fn of(site: &Site, text: &str, settings: &str, cx: &'a mut TestAppContext) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.toml");
        std::fs::write(&path, settings).unwrap();
        let store = cx.new(|_| SettingsStore::open(Some(path)));
        let passwords = cx.new(|_| Passwords::kept_in(PasswordsInMemory::default()));
        let update = cx.new(|_| ProgramUpdate::default());
        let mut client = Client::open_prepared(
            to(ConnectOptions::new(site.server.endpoint())),
            |live, cx| live.give_settings(store, passwords, update, cx),
            cx,
        );
        client.wait_for_page_with(text);
        Self { client, folder }
    }

    fn of_a_thread(site: &Site, settings: &str, cx: &'a mut TestAppContext) -> Self {
        Self::of(site, "a title", settings, cx)
    }

    fn enter(&mut self) {
        self.client.click(LIVE_MODE_BUTTON);
        assert!(self.client.is_live());
    }

    fn leave(&mut self) {
        self.client.click(LIVE_MODE_BUTTON);
        assert!(!self.client.is_live());
    }

    fn size(&mut self) -> Size<Pixels> {
        self.client.cx.run_until_parked();
        self.client.cx.update(|window, _| window.bounds().size)
    }

    fn remembered(&self) -> Option<(i32, i32)> {
        let path = self.folder.path().join("settings.toml");
        let (settings, problem) = SettingsFile::at(path).load();
        assert_eq!(problem, None);
        settings
            .live
            .window
            .map(|place| (place.width_at_100_percent, place.height_at_100_percent))
    }
}

#[gpui::test]
fn the_window_changes_its_size_for_live_mode_and_back(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut reader = Reader::of_a_thread(&site, "", cx);
    reader.client.resize_the_window(1100.0, 900.0);

    reader.enter();
    assert_eq!(reader.size(), FIRST_SIZE);
    reader.client.resize_the_window(410.0, 720.0);
    reader.leave();
    assert_eq!(reader.size(), size(px(1100.0), px(900.0)));

    reader.enter();
    assert_eq!(reader.size(), size(px(410.0), px(720.0)));
    reader.leave();
    assert_eq!(reader.size(), size(px(1100.0), px(900.0)));
}

#[gpui::test]
fn the_size_in_the_settings_file_is_used_but_not_below_the_smallest(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let settings = "[live.window]\nx = 10\ny = 20\nwidth = 500\nheight = -7\n";
    let mut reader = Reader::of_a_thread(&site, settings, cx);
    reader.enter();
    assert_eq!(reader.size(), size(px(500.0), px(200.0)));
}

#[gpui::test]
fn the_place_is_saved_on_leaving_and_not_while_the_window_is_resized(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut reader = Reader::of_a_thread(&site, "", cx);
    reader.enter();
    for width in [380.0, 390.0, 400.0] {
        reader.client.resize_the_window(width, 650.0);
        assert_eq!(reader.remembered(), None);
    }
    reader.leave();
    assert_eq!(reader.remembered(), Some((400, 650)));
    reader.client.resize_the_window(1000.0, 800.0);
    assert_eq!(reader.remembered(), Some((400, 650)));
}

#[gpui::test]
fn closing_the_window_in_live_mode_asks_first_and_saves_the_place(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut reader = Reader::of_a_thread(&site, "", cx);
    reader.enter();
    reader.client.resize_the_window(420.0, 640.0);

    assert!(!reader.client.cx.simulate_close());
    reader.client.click(KEEP_OPEN_BUTTON);
    assert!(reader.client.is_live());
    assert_eq!(reader.remembered(), None);

    assert!(!reader.client.cx.simulate_close());
    assert!(reader.client.shows(PROMPT));
    reader.client.click(CLOSE_BUTTON);
    assert!(reader.client.cx.windows().is_empty());
    assert_eq!(reader.remembered(), Some((420, 640)));
}

#[gpui::test]
fn closing_the_window_outside_live_mode_saves_no_place(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut reader = Reader::of_a_thread(&site, "", cx);
    assert!(!reader.client.cx.simulate_close());
    reader.client.click(CLOSE_BUTTON);
    assert!(reader.client.cx.windows().is_empty());
    assert_eq!(reader.remembered(), None);
}

#[gpui::test]
fn a_hang_up_gives_the_window_its_size_back(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut reader = Reader::of_a_thread(&site, "", cx);
    reader.client.resize_the_window(1100.0, 900.0);
    reader.enter();
    reader.client.resize_the_window(410.0, 720.0);
    site.server.hang_up();
    reader
        .client
        .wait_for_status(ConnectionStatus::Disconnected);
    assert_eq!(reader.size(), size(px(1100.0), px(900.0)));
    assert_eq!(reader.remembered(), Some((410, 720)));
}

#[gpui::test]
fn the_window_is_named_after_the_article_while_reading_and_in_live_mode(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut reader = Reader::of_a_thread(&site, "", cx);
    let reading_title = format!("{TITLE} — {FULL_TITLE}");
    assert_eq!(
        reader.client.cx.window_title().as_deref(),
        Some(reading_title.as_str())
    );
    reader.enter();
    assert_eq!(reader.client.cx.window_title().as_deref(), Some(FULL_TITLE));
    reader.leave();
    assert_eq!(
        reader.client.cx.window_title().as_deref(),
        Some(reading_title.as_str())
    );
    reader.client.key("left");
    reader.client.wait_for_page_with("list of");
    reader.client.settle();
    assert_eq!(reader.client.cx.window_title().as_deref(), Some(TITLE));
}

#[gpui::test]
fn an_article_without_a_header_leaves_the_window_as_it_was(cx: &mut TestAppContext) {
    let site = Site::with(Pager::with_lines(60));
    let mut reader = Reader::of(&site, "line 1", "", cx);
    reader.client.resize_the_window(1100.0, 900.0);
    reader.client.click(LIVE_MODE_BUTTON);
    reader
        .client
        .wait_until("the last page", |client| client.page().contains("line 60"));
    reader.client.settle();
    assert!(!reader.client.is_live());
    assert_eq!(reader.size(), size(px(1100.0), px(900.0)));
    assert_eq!(reader.client.cx.window_title().as_deref(), Some(TITLE));
}

#[gpui::test]
fn the_comment_field_and_the_buttons_are_inside_the_window_at_every_size(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut reader = Reader::of_a_thread(&site, "", cx);
    for button in [LIVE_MODE_BUTTON, SETTINGS_BUTTON] {
        let place = reader.client.cx.debug_bounds(button).expect(button);
        assert_eq!(place.size, size(px(24.0), px(24.0)), "{button}");
    }
    reader.enter();
    assert!(reader.client.shows("title-badge:3s"));
    assert!(reader.client.shows("實況模式"));
    assert!(!reader.client.shows("已連線"));
    assert!(!reader.client.shows("ws.ptt.cc"));
    for (width, height) in [(360.0, 600.0), (240.0, 200.0)] {
        reader.client.resize_the_window(width, height);
        for what in [
            COMMENT_LIST,
            COMMENT_FIELD,
            COMMENT_COLUMNS,
            COMMENT_KIND_BUTTON,
            "實況模式",
            LIVE_MODE_BUTTON,
            SETTINGS_BUTTON,
        ] {
            let place = reader.client.cx.debug_bounds(what).expect(what);
            let is_inside = place.size.width > px(0.0)
                && place.size.height > px(0.0)
                && place.left() >= px(0.0)
                && place.right() <= px(width)
                && place.top() >= px(0.0)
                && place.bottom() <= px(height);
            assert!(is_inside, "{what}: {place:?} in {width}x{height}");
        }
        let leave = reader.client.cx.debug_bounds(LIVE_MODE_BUTTON).unwrap();
        let settings = reader.client.cx.debug_bounds(SETTINGS_BUTTON).unwrap();
        assert!(leave.right() <= settings.left(), "{width}x{height}");
    }
}
