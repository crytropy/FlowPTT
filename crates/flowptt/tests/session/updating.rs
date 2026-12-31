use flowptt::close_prompt::{CLOSE_BUTTON, KEEP_OPEN_BUTTON, PROMPT};

use flowptt::live_window::{LIVE_MODE_BUTTON, UPDATE_BUTTON};
use flowptt::passwords::Passwords;
use flowptt::passwords_in_memory::PasswordsInMemory;
use flowptt::program_update::{NoAnswer, ProgramUpdate, UpdateStatus};
use flowptt::settings_page::{RELEASE_NOTES_LINK, SETTINGS_BUTTON, UPDATE_FROM_SETTINGS_BUTTON};
use flowptt::settings_store::{SettingsFile, SettingsStore};
use flowptt::updates_without_a_network::{UpdatesWithoutANetwork, made_up_release};
use gpui::Focusable;
use gpui_kit::component::WindowExt;
use gpui_kit::test::{TestQueryExt, TestWindowExt};
use semver::Version;
use tempfile::TempDir;

use crate::live_mode::long_thread;
use crate::long_page::Site;

use super::*;

struct Updating<'a> {
    client: Client<'a>,
    source: UpdatesWithoutANetwork,
    update: Entity<ProgramUpdate>,
    asked_to_reopen: Rc<Cell<usize>>,
    folder: TempDir,
}

impl<'a> Updating<'a> {
    fn of(server: &FakeServer, cx: &'a mut TestAppContext) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.toml");
        let store = cx.new(|_| SettingsStore::open(Some(path)));
        let passwords = cx.new(|_| Passwords::kept_in(PasswordsInMemory::default()));
        let source = UpdatesWithoutANetwork::default();
        let update = cx.new(|_| ProgramUpdate::found_through(source.clone()));
        let asked_to_reopen = Rc::new(Cell::new(0));
        let (given, asked) = (update.clone(), asked_to_reopen.clone());
        let mut client = Client::open_prepared(
            to(ConnectOptions::new(server.endpoint())),
            move |live, cx| {
                live.give_settings(store, passwords, given, cx);
                live.reopen_through(move || asked.set(asked.get() + 1), cx);
            },
            cx,
        );
        client.wait_for_status(ConnectionStatus::Connected);
        Self {
            client,
            source,
            update,
            asked_to_reopen,
            folder,
        }
    }

    fn with_a_newer_version(server: &FakeServer, cx: &'a mut TestAppContext) -> Self {
        let mut updating = Self::of(server, cx);
        updating.find_a_newer_version();
        updating.client.cx.run_until_parked();
        updating
    }

    fn find_a_newer_version(&mut self) {
        self.update
            .update(self.client.cx, |update, cx| update.check(cx));
        let release = made_up_release(Version::new(100, 2, 3));
        self.source.answer(Ok(Some(release)));
        self.source.download_ends(Ok(()));
    }

    fn labels(&mut self) -> Vec<String> {
        self.client.cx.run_until_parked();
        self.client.cx.update(|window, _| {
            let elements = window.elements();
            let labels = elements.iter().filter_map(|element| element.label());
            labels.map(str::to_owned).collect()
        })
    }

    fn open_the_update_page(&mut self) {
        self.client.click(SETTINGS_BUTTON);
        std::thread::sleep(LONG_ENOUGH_FOR_A_DIALOG_TO_MOVE);
        self.draw();
        let page = self.client.cx.update(|window, _| {
            let page = window.try_find_by_label("程式更新").expect("the page");
            page.bounds().center()
        });
        self.client.cx.simulate_click(page, Modifiers::none());
        self.draw();
    }

    fn click_on(&mut self, id: &'static str) {
        self.draw();
        self.client.cx.update(|window, cx| window.click(id, cx));
        self.draw();
    }

    fn draw(&mut self) {
        self.client.cx.run_until_parked();
        self.client.cx.update(|window, cx| window.render_frame(cx));
        self.client.cx.run_until_parked();
    }

    fn window_is_open(&mut self) -> bool {
        self.client.cx.run_until_parked();
        !self.client.cx.windows().is_empty()
    }
}

#[gpui::test]
fn a_downloaded_version_is_offered_without_a_dialog_or_the_keyboard(cx: &mut TestAppContext) {
    let site = site_sending(&[(0, b"hello")]);
    let mut updating = Updating::of(&site, cx);
    assert!(!updating.client.shows(UPDATE_BUTTON));

    updating.find_a_newer_version();

    assert!(updating.client.shows(UPDATE_BUTTON));
    assert!(updating.labels().contains(&"更新至 v100.2.3".to_owned()));
    let has_the_keyboard = updating
        .client
        .with_grid(|grid, window, cx| grid.focus_handle(cx).is_focused(window));
    assert!(has_the_keyboard);
    let has_a_dialog = updating
        .client
        .cx
        .update(|window, cx| window.has_active_dialog(cx));
    assert!(!has_a_dialog);
    updating.client.cx.simulate_input("x");
    site.wait_for_upstream(|bytes| bytes == b"x", TIMEOUT);
}

#[gpui::test]
fn a_window_without_room_for_the_offer_keeps_every_other_button_in_sight(cx: &mut TestAppContext) {
    let site = site_sending(&[(0, b"hello")]);
    let mut updating = Updating::with_a_newer_version(&site, cx);
    let mut shown_at = Vec::new();
    for width in (400..=900).rev().step_by(20) {
        updating.client.resize_the_window(width as f32, 640.0);
        let settings = updating.client.cx.debug_bounds(SETTINGS_BUTTON).unwrap();
        let space_after_it = width as f32 - f32::from(settings.right());
        assert!((0.0..=16.0).contains(&space_after_it), "{width}");
        if updating.client.shows(UPDATE_BUTTON) {
            shown_at.push(width);
        }
    }
    assert!(shown_at.contains(&900));
    assert!(!shown_at.contains(&400));
    let narrowest = *shown_at.last().unwrap();
    assert_eq!(shown_at.len(), (900 - narrowest) / 20 + 1);
    updating.client.resize_the_window(900.0, 640.0);
    assert!(updating.client.shows(UPDATE_BUTTON));
}

#[gpui::test]
fn live_mode_hides_the_offer_until_it_ends(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut updating = Updating::with_a_newer_version(&site.server, cx);
    updating.client.wait_for_page_with("a title");
    assert!(updating.client.shows(UPDATE_BUTTON));

    updating.client.click(LIVE_MODE_BUTTON);
    assert!(updating.client.is_live());
    assert!(!updating.client.shows(UPDATE_BUTTON));

    updating.client.click(LIVE_MODE_BUTTON);
    assert!(!updating.client.is_live());
    assert!(updating.client.shows(UPDATE_BUTTON));
}

#[gpui::test]
fn updating_while_connected_asks_first_and_can_be_cancelled(cx: &mut TestAppContext) {
    let site = site_sending(&[(0, b"hello")]);
    let mut updating = Updating::with_a_newer_version(&site, cx);

    updating.client.click(UPDATE_BUTTON);

    assert!(updating.client.shows(PROMPT));
    assert!(updating.client.shows("關閉並更新？"));
    let text = "更新至 v100.2.3 會中斷連線並重新開啟程式。";
    assert!(updating.client.shows(text));
    let labels = updating.labels();
    for expected in ["取消", "更新並重開"] {
        assert!(labels.iter().any(|label| label == expected), "{labels:?}");
    }

    updating.client.click(KEEP_OPEN_BUTTON);

    assert!(!updating.client.shows(PROMPT));
    assert!(updating.window_is_open());
    assert_eq!(updating.client.status(), ConnectionStatus::Connected);
    assert_eq!(updating.asked_to_reopen.get(), 0);
    updating.client.click(UPDATE_BUTTON);
    assert!(updating.client.shows(PROMPT));
}

#[gpui::test]
fn agreeing_to_update_closes_the_window_and_asks_to_reopen(cx: &mut TestAppContext) {
    let site = site_sending(&[(0, b"hello")]);
    let mut updating = Updating::with_a_newer_version(&site, cx);
    updating.client.click(UPDATE_BUTTON);

    updating.client.click(CLOSE_BUTTON);

    assert!(!updating.window_is_open());
    assert_eq!(updating.asked_to_reopen.get(), 1);
}

#[gpui::test]
fn updating_after_a_hang_up_does_not_ask(cx: &mut TestAppContext) {
    let site = site_sending(&[(0, b"hello")]);
    let mut updating = Updating::with_a_newer_version(&site, cx);
    site.hang_up();
    updating
        .client
        .wait_for_status(ConnectionStatus::Disconnected);

    updating.client.click(UPDATE_BUTTON);

    assert!(!updating.window_is_open());
    assert_eq!(updating.asked_to_reopen.get(), 1);
}

#[gpui::test]
fn closing_the_window_instead_does_not_ask_to_reopen(cx: &mut TestAppContext) {
    let site = site_sending(&[(0, b"hello")]);
    let mut updating = Updating::with_a_newer_version(&site, cx);
    updating.client.click(UPDATE_BUTTON);
    updating.client.click(KEEP_OPEN_BUTTON);

    assert!(!updating.client.cx.simulate_close());
    updating.client.click(CLOSE_BUTTON);

    assert!(!updating.window_is_open());
    assert_eq!(updating.asked_to_reopen.get(), 0);
}

#[gpui::test]
fn the_settings_page_offers_the_same_update_and_its_release_notes(cx: &mut TestAppContext) {
    let site = site_sending(&[(0, b"hello")]);
    let mut updating = Updating::of(&site, cx);
    updating.open_the_update_page();
    for id in [UPDATE_FROM_SETTINGS_BUTTON, RELEASE_NOTES_LINK] {
        let is_shown = updating
            .client
            .cx
            .update(|window, _| window.try_find(id).is_some());
        assert!(!is_shown, "{id}");
    }

    updating.find_a_newer_version();
    updating.click_on(RELEASE_NOTES_LINK);

    assert_eq!(
        updating.client.cx.opened_url().as_deref(),
        Some("https://github.com/crytropy/FlowPTT/releases/tag/v100.2.3")
    );
    updating.click_on(UPDATE_FROM_SETTINGS_BUTTON);
    assert!(updating.client.shows(PROMPT));
    updating.client.click(CLOSE_BUTTON);
    assert!(!updating.window_is_open());
    assert_eq!(updating.asked_to_reopen.get(), 1);
}

#[gpui::test]
fn updating_from_the_settings_in_live_mode_saves_the_place(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut updating = Updating::with_a_newer_version(&site.server, cx);
    updating.client.wait_for_page_with("a title");
    updating.client.click(LIVE_MODE_BUTTON);
    assert!(updating.client.is_live());
    updating.client.resize_the_window(820.0, 640.0);
    updating.open_the_update_page();
    updating.click_on(UPDATE_FROM_SETTINGS_BUTTON);

    updating.client.click(CLOSE_BUTTON);

    assert!(!updating.window_is_open());
    assert_eq!(updating.asked_to_reopen.get(), 1);
    let (settings, _) = SettingsFile::at(updating.folder.path().join("settings.toml")).load();
    let place = settings.live.window.expect("a place");
    assert_eq!(
        (place.width_at_100_percent, place.height_at_100_percent),
        (820, 640)
    );
}

#[gpui::test]
fn a_later_check_that_fails_leaves_the_offer_in_both_places(cx: &mut TestAppContext) {
    let site = site_sending(&[(0, b"hello")]);
    let mut updating = Updating::with_a_newer_version(&site, cx);
    updating
        .update
        .update(updating.client.cx, |update, cx| update.check(cx));
    updating.source.answer(Err(NoAnswer::NotReached.into()));

    assert!(updating.client.shows(UPDATE_BUTTON));
    let status = updating
        .update
        .read_with(updating.client.cx, |update, _| update.status().clone());
    assert_eq!(
        status,
        UpdateStatus::CheckFailed(NoAnswer::NotReached.into())
    );
    updating.open_the_update_page();
    updating.click_on(RELEASE_NOTES_LINK);
    assert!(updating.client.cx.opened_url().is_some());
    updating.click_on(UPDATE_FROM_SETTINGS_BUTTON);
    assert!(updating.client.shows(PROMPT));
}
