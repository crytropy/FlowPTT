use std::time::Duration;

use flowptt::automatic_check::follows_the_switch;
use flowptt::launch::LaunchMode;
use flowptt::program_update::{NoAnswer, ProgramUpdate, UpdateStatus};
use flowptt::settings::{AppUpdateSettings, Settings};
use flowptt::settings_store::SettingsStore;
use flowptt::updates_without_a_network::{UpdatesWithoutANetwork, made_up_release};
use gpui::{AppContext, Entity, TestAppContext};
use semver::Version;

use crate::asking_github::{Answer, LATEST, github, release_of};
use crate::computer::Computer;
use crate::downloading::{release_of as release_with_zip, release_zip};

const HOUR: Duration = Duration::from_hours(1);
const DAY: Duration = Duration::from_hours(24);
const MOMENT: Duration = Duration::from_secs(1);

struct Opened {
    update: Entity<ProgramUpdate>,
    store: Entity<SettingsStore>,
}

impl Opened {
    fn with(
        update: ProgramUpdate,
        mode: LaunchMode,
        automatic: bool,
        cx: &mut TestAppContext,
    ) -> Self {
        let settings = Settings {
            app_update: AppUpdateSettings { automatic },
            ..Settings::default()
        };
        let store = cx.new(|_| SettingsStore::unsaved(settings));
        let update = cx.new(|_| update);
        cx.update(|cx| follows_the_switch(&update, &store, mode, cx));
        cx.run_until_parked();
        Self { update, store }
    }

    fn connected(
        source: &UpdatesWithoutANetwork,
        automatic: bool,
        cx: &mut TestAppContext,
    ) -> Self {
        let update = ProgramUpdate::found_through(source.clone());
        Self::with(update, LaunchMode::Connected, automatic, cx)
    }

    fn switch(&self, automatic: bool, cx: &mut TestAppContext) {
        self.store.update(cx, |store, cx| {
            store.change(|settings| settings.app_update.automatic = automatic, cx);
        });
        cx.run_until_parked();
    }

    fn status(&self, cx: &mut TestAppContext) -> UpdateStatus {
        cx.run_until_parked();
        self.update
            .read_with(cx, |update, _| update.status().clone())
    }

    fn check_by_hand(&self, cx: &mut TestAppContext) -> UpdateStatus {
        self.update.update(cx, |update, cx| update.check(cx));
        self.status(cx)
    }
}

fn after(time: Duration, cx: &mut TestAppContext) {
    cx.executor().advance_clock(time);
    cx.run_until_parked();
}

fn newer() -> Version {
    Version::new(100, 0, 0)
}

#[gpui::test]
fn a_newer_version_is_found_and_downloaded_without_being_asked(cx: &mut TestAppContext) {
    let source = UpdatesWithoutANetwork::default();
    source.answer(Ok(Some(made_up_release(newer()))));
    source.download_ends(Ok(()));
    let opened = Opened::connected(&source, true, cx);
    assert_eq!(opened.status(cx), UpdateStatus::Downloaded(newer()));
    assert_eq!(source.times_asked(), 1);
    assert_eq!(source.downloads(), [newer()]);
}

#[gpui::test]
fn github_is_asked_only_when_all_four_conditions_hold(cx: &mut TestAppContext) {
    use LaunchMode::{Connected, FakePage, TypingTrial};

    let computer = Computer::of_this_build();
    for (is_published, mode, by_agent_or_ci, automatic, times) in [
        (true, Connected, false, true, 1),
        (false, Connected, false, true, 0),
        (true, FakePage, false, true, 0),
        (true, TypingTrial, false, true, 0),
        (true, Connected, true, true, 0),
        (true, Connected, false, false, 0),
    ] {
        let answer = release_of(env!("CARGO_PKG_VERSION"));
        let (client, asked) = github(&[answer.clone(), answer]);
        let place = Some(computer.swap_of_this_build());
        let update = ProgramUpdate::of_a_build(is_published, by_agent_or_ci, client, place);
        let _opened = Opened::with(update, mode, automatic, cx);
        let case = (is_published, mode, by_agent_or_ci, automatic);
        assert_eq!(asked.addresses(), vec![LATEST; times], "{case:?}");
        after(DAY, cx);
        assert_eq!(asked.addresses(), vec![LATEST; times * 2], "{case:?}");
    }
}

#[gpui::test]
fn it_is_checked_again_every_24_hours_and_not_before(cx: &mut TestAppContext) {
    let source = UpdatesWithoutANetwork::default();
    let opened = Opened::connected(&source, true, cx);
    for days in 1..=3 {
        let failed = UpdateStatus::CheckFailed(NoAnswer::NotReached.into());
        source.answer(Err(NoAnswer::NotReached.into()));
        assert_eq!(opened.status(cx), failed);
        assert_eq!(source.times_asked(), days);
        after(DAY - MOMENT, cx);
        assert_eq!(source.times_asked(), days);
        assert_eq!(opened.status(cx), failed);
        after(MOMENT, cx);
        assert_eq!(source.times_asked(), days + 1);
        assert_eq!(opened.status(cx), UpdateStatus::Checking);
    }
}

#[gpui::test]
fn switching_it_on_checks_at_once_and_counts_24_hours_from_there(cx: &mut TestAppContext) {
    let source = UpdatesWithoutANetwork::default();
    let opened = Opened::connected(&source, false, cx);
    after(DAY + HOUR, cx);
    assert_eq!(source.times_asked(), 0);

    opened.switch(true, cx);
    assert_eq!(source.times_asked(), 1);
    source.answer(Ok(None));
    after(HOUR, cx);

    opened.switch(false, cx);
    assert_eq!(opened.status(cx), UpdateStatus::UpToDate);
    after(DAY, cx);
    assert_eq!(source.times_asked(), 1);

    opened.switch(true, cx);
    assert_eq!(source.times_asked(), 2);
    source.answer(Ok(None));
    after(DAY - MOMENT, cx);
    assert_eq!(source.times_asked(), 2);
    after(MOMENT, cx);
    assert_eq!(source.times_asked(), 3);
}

#[gpui::test]
fn another_setting_starts_and_stops_nothing(cx: &mut TestAppContext) {
    let source = UpdatesWithoutANetwork::default();
    let opened = Opened::connected(&source, true, cx);
    opened.store.update(cx, |store, cx| {
        store.change(|settings| settings.cursor_blinks = false, cx);
    });
    assert_eq!(opened.status(cx), UpdateStatus::Checking);
    source.answer(Ok(None));
    assert_eq!(opened.status(cx), UpdateStatus::UpToDate);
    assert_eq!(source.times_asked(), 1);
}

#[gpui::test]
fn switching_it_off_stops_the_download_and_leaves_no_file(cx: &mut TestAppContext) {
    let computer = Computer::of_this_build();
    let zip = release_zip("100.0.0", b"newer version");
    let answers = [
        release_with_zip("100.0.0", &zip),
        Answer::Stalls(zip[..zip.len() / 4].to_vec(), zip.len() as u64),
        release_with_zip("100.0.0", &zip),
        Answer::File(zip),
    ];
    let (client, asked) = github(&answers);
    let update =
        ProgramUpdate::of_a_build(true, false, client, Some(computer.swap_of_this_build()));
    let opened = Opened::with(update, LaunchMode::Connected, true, cx);
    let status = opened.status(cx);
    assert!(
        matches!(status, UpdateStatus::Downloading { .. }),
        "{status:?}"
    );

    opened.switch(false, cx);
    assert_eq!(opened.status(cx), UpdateStatus::NotChecked);
    computer.assert_nothing_waits();
    after(DAY, cx);
    assert_eq!(asked.addresses().len(), 2);

    assert_eq!(opened.check_by_hand(cx), UpdateStatus::Downloaded(newer()));
}

#[gpui::test]
fn switching_it_off_keeps_what_is_already_downloaded(cx: &mut TestAppContext) {
    let computer = Computer::of_this_build();
    let zip = release_zip("100.0.0", b"newer version");
    let answers = [release_with_zip("100.0.0", &zip), Answer::File(zip)];
    let (client, _) = github(&answers);
    let update =
        ProgramUpdate::of_a_build(true, false, client, Some(computer.swap_of_this_build()));
    let opened = Opened::with(update, LaunchMode::Connected, true, cx);
    assert_eq!(opened.status(cx), UpdateStatus::Downloaded(newer()));

    opened.switch(false, cx);
    assert_eq!(opened.status(cx), UpdateStatus::Downloaded(newer()));
    computer.assert_files(&[
        ("LICENSE-MIT", "MIT of this version"),
        ("flowptt.100.0.0.waiting.exe", "newer version"),
        ("flowptt.exe", "this version"),
    ]);
}

#[gpui::test]
fn a_check_by_hand_goes_on_while_it_is_off_and_ends_when_it_is_switched_off(
    cx: &mut TestAppContext,
) {
    let source = UpdatesWithoutANetwork::default();
    let opened = Opened::connected(&source, false, cx);
    source.answer(Ok(Some(made_up_release(newer()))));
    source.download_ends(Ok(()));
    assert_eq!(opened.check_by_hand(cx), UpdateStatus::Downloaded(newer()));

    opened.switch(true, cx);
    source.answer(Ok(None));
    assert_eq!(opened.status(cx), UpdateStatus::Downloaded(newer()));
    source.answer(Ok(Some(made_up_release(Version::new(101, 0, 0)))));
    let downloading = opened.check_by_hand(cx);
    assert!(matches!(downloading, UpdateStatus::Downloading { .. }));
    opened.switch(false, cx);
    assert_eq!(opened.status(cx), UpdateStatus::Downloaded(newer()));
}
