use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use flowptt::{
    exe_swap::{NotSwapped, WhyNotSwapped},
    program_update::{CheckFailed, DownloadFailed, NoAnswer, ProgramUpdate},
    settings_page::{
        CHECK_FOR_UPDATES_BUTTON, RELEASE_NOTES_LINK, RELEASES_LINK, UPDATE_FROM_SETTINGS_BUTTON,
    },
    updates_without_a_network::{UpdatesWithoutANetwork, made_up_release},
};
use gpui::{TestAppContext, http_client::FakeHttpClient};
use gpui_kit::component::WindowExt;
use gpui_kit::test::TestWindowExt;
use semver::Version;

use crate::Program;

impl Program<'_> {
    fn open_program_update(&mut self) {
        self.open_settings();
        self.click("程式更新");
    }

    fn assert_says(&mut self, expected: &str) {
        let texts = self.texts();
        assert!(
            texts.iter().any(|text| text == expected),
            "no {expected:?} in {texts:?}"
        );
    }

    fn can_check(&mut self) -> bool {
        self.draw();
        let button = self
            .cx
            .update(|window, _| window.find(CHECK_FOR_UPDATES_BUTTON));
        assert!(button.visible());
        button.disabled() != Some(true)
    }

    fn shows_the_releases_link(&mut self) -> bool {
        self.draw();
        self.cx
            .update(|window, _| window.try_find(RELEASES_LINK).is_some())
    }

    fn close_the_page(&mut self) {
        self.press("escape");
        self.cx
            .executor()
            .advance_clock(std::time::Duration::from_millis(400));
        self.draw();
        assert!(!self.dialogs_open());
    }

    fn dialogs_open(&mut self) -> bool {
        self.cx.update(|window, cx| window.has_active_dialog(cx))
    }
}

#[gpui::test]
fn the_button_checks_and_the_line_beside_it_tells_how_it_went(cx: &mut TestAppContext) {
    let source = UpdatesWithoutANetwork::default();
    let update = ProgramUpdate::found_through(source.clone());
    let mut program = Program::start_updating(update, cx);
    program.open_program_update();
    program.assert_says("尚未檢查");
    assert!(!program.shows_the_releases_link());
    for (answer, told) in [
        (Ok(None), "已是最新版"),
        (
            Err(NoAnswer::NotReached.into()),
            "檢查失敗：連不到 GitHub，或連到一半斷線",
        ),
        (
            Err(NoAnswer::Limited.into()),
            "檢查失敗：問 GitHub 太多次，請晚一點再試",
        ),
        (Err(NoAnswer::Refused.into()), "檢查失敗：GitHub 沒有給資料"),
        (
            Err(NoAnswer::Redirected.into()),
            "檢查失敗：GitHub 轉到不認得的網址，所以沒有連過去",
        ),
        (
            Err(CheckFailed::Unreadable),
            "檢查失敗：看不懂 GitHub 給的版本資料",
        ),
        (
            Err(CheckFailed::NoZip),
            "檢查失敗：新版沒有附上可以下載的 zip",
        ),
        (
            Err(CheckFailed::NoDigest),
            "檢查失敗：新版的 zip 沒有 SHA-256",
        ),
    ] {
        assert!(program.can_check());
        program.click_on(CHECK_FOR_UPDATES_BUTTON);
        program.assert_says("檢查中…");
        assert!(!program.can_check());
        let asked = source.times_asked();
        program.click_on(CHECK_FOR_UPDATES_BUTTON);
        assert_eq!(source.times_asked(), asked);

        let failed = answer.is_err();
        source.answer(answer);
        program.assert_says(told);
        assert_eq!(program.shows_the_releases_link(), failed);
    }
    assert_eq!(source.times_asked(), 8);
}

#[gpui::test]
fn a_newer_version_is_downloaded_at_once_and_the_line_tells_how_far_it_is(cx: &mut TestAppContext) {
    let source = UpdatesWithoutANetwork::default();
    let update = ProgramUpdate::found_through(source.clone());
    let mut program = Program::start_updating(update, cx);
    program.open_program_update();
    program.click_on(CHECK_FOR_UPDATES_BUTTON);
    source.answer(Ok(Some(made_up_release(Version::new(100, 2, 3)))));
    program.assert_says("正在下載 v100.2.3…");
    assert!(!program.can_check());
    source.download_reaches(9_056_000, Some(21_564_982));
    program.assert_says("正在下載 v100.2.3（41%）");
    assert!(!program.can_check());
    source.download_ends(Ok(()));
    program.assert_says("已下載 v100.2.3，下次開啟連線的 FlowPTT 時換上");
    assert!(program.can_check());
    assert!(!program.shows_the_releases_link());
}

#[gpui::test]
fn a_failed_download_tells_why_beside_a_link_and_opens_no_dialog(cx: &mut TestAppContext) {
    let source = UpdatesWithoutANetwork::default();
    let update = ProgramUpdate::found_through(source.clone());
    let mut program = Program::start_updating(update, cx);
    program.open_program_update();
    for (why, told) in [
        (
            DownloadFailed::FolderNotWritable,
            "程式所在的資料夾不能寫入",
        ),
        (NoAnswer::NotReached.into(), "連不到 GitHub，或連到一半斷線"),
        (NoAnswer::TimedOut.into(), "等太久了"),
        (NoAnswer::Limited.into(), "問 GitHub 太多次，請晚一點再試"),
        (NoAnswer::Refused.into(), "GitHub 沒有給資料"),
        (
            NoAnswer::Redirected.into(),
            "GitHub 轉到不認得的網址，所以沒有連過去",
        ),
        (DownloadFailed::TooLarge, "檔案太大"),
        (
            DownloadFailed::Different,
            "下載的檔案跟 GitHub 給的 SHA-256 不合",
        ),
        (DownloadFailed::Damaged, "下載的 zip 壞了，解不開"),
        (DownloadFailed::NoExe, "下載的 zip 裡沒有 flowptt.exe"),
        (DownloadFailed::NotSaved, "新版存不進程式所在的資料夾"),
    ] {
        program.click_on(CHECK_FOR_UPDATES_BUTTON);
        source.answer(Ok(Some(made_up_release(Version::new(100, 2, 3)))));
        source.download_ends(Err(why));
        program.assert_says(&format!("下載 v100.2.3 失敗：{told}"));
        assert!(program.shows_the_releases_link());
        assert!(program.can_check());
    }
    program.click_on(RELEASES_LINK);
    assert_eq!(
        program.cx.opened_url().as_deref(),
        Some("https://github.com/crytropy/FlowPTT/releases")
    );
    program.close_the_page();
    program.open_program_update();
    program.click_on(CHECK_FOR_UPDATES_BUTTON);
    program.close_the_page();
    source.answer(Ok(Some(made_up_release(Version::new(100, 2, 3)))));
    source.download_ends(Err(DownloadFailed::Different));
    program.draw();
    assert!(!program.dialogs_open());
}

#[gpui::test]
fn a_version_that_was_not_swapped_in_is_told_with_the_reason_and_no_offer(cx: &mut TestAppContext) {
    let version = Version::new(100, 2, 3);
    for (why, told) in [
        (
            WhyNotSwapped::NotRenamed,
            "這次沒有換上 v100.2.3：程式的檔案改不了名，資料夾可能不能寫入",
        ),
        (
            WhyNotSwapped::DidNotStart,
            "這次沒有換上 v100.2.3：新版開不起來",
        ),
    ] {
        let source = UpdatesWithoutANetwork::default();
        let update =
            ProgramUpdate::found_through(source.clone()).after_not_swapping(Some(NotSwapped {
                version: version.clone(),
                why,
            }));
        let mut program = Program::start_updating(update, cx);
        program.open_program_update();
        let assert_told = |program: &mut Program| {
            program.assert_says(told);
            assert!(program.shows_the_releases_link());
        };
        assert_told(&mut program);

        program.click_on(CHECK_FOR_UPDATES_BUTTON);
        source.answer(Ok(Some(made_up_release(version.clone()))));

        program.assert_says("找到 v100.2.3，但這次換不上");
        assert_told(&mut program);
        let links_to_the_notes = program
            .cx
            .update(|window, _| window.try_find(RELEASE_NOTES_LINK).is_some());
        assert!(!links_to_the_notes);
        program.click_on(CHECK_FOR_UPDATES_BUTTON);
        source.answer(Err(NoAnswer::NotReached.into()));
        assert_told(&mut program);
    }
}

#[gpui::test]
fn a_version_already_in_place_is_said_to_open_next_time(cx: &mut TestAppContext) {
    let source = UpdatesWithoutANetwork::default();
    let update = ProgramUpdate::found_through(source.clone());
    let mut program = Program::start_updating(update, cx);
    program.open_program_update();
    program.click_on(CHECK_FOR_UPDATES_BUTTON);
    source.answer(Ok(Some(made_up_release(Version::new(100, 2, 3)))));
    source.is_already_in_place();

    program.assert_says("v100.2.3 已經換好，下次開程式就是這一版");
}

#[gpui::test]
fn a_failed_check_opens_no_dialog(cx: &mut TestAppContext) {
    let source = UpdatesWithoutANetwork::default();
    let update = ProgramUpdate::found_through(source.clone());
    let mut program = Program::start_updating(update, cx);
    program.open_program_update();
    program.click_on(CHECK_FOR_UPDATES_BUTTON);
    program.close_the_page();
    source.answer(Err(NoAnswer::NotReached.into()));
    program.draw();
    assert!(!program.dialogs_open());
    program.open_program_update();
    program.assert_says("檢查失敗：連不到 GitHub，或連到一半斷線");
}

#[gpui::test]
fn a_build_that_may_not_check_says_so_and_sends_nothing(cx: &mut TestAppContext) {
    for (is_published, told) in [
        (false, "開發版本不支援檢查更新"),
        (true, "由 agent 或 CI 開啟，不支援檢查更新"),
    ] {
        let was_asked = Arc::new(AtomicBool::new(false));
        let asked = was_asked.clone();
        let client = FakeHttpClient::create(move |_| {
            asked.store(true, Ordering::SeqCst);
            async { Err(std::io::Error::other("nothing may be sent").into()) }
        });
        let update = ProgramUpdate::of_a_build(is_published, true, client, None);
        let mut program = Program::start_updating(update, cx);
        program.open_program_update();
        assert!(!program.can_check());
        program.click_on(CHECK_FOR_UPDATES_BUTTON);
        program.assert_says(told);
        assert!(!was_asked.load(Ordering::SeqCst));
    }
}

#[gpui::test]
fn a_page_that_never_swaps_says_when_the_downloaded_version_is_used_and_offers_no_button(
    cx: &mut TestAppContext,
) {
    let source = UpdatesWithoutANetwork::default();
    let update = ProgramUpdate::found_through(source.clone());
    let mut program = Program::start_updating(update, cx);
    program.open_program_update();
    program.click_on(CHECK_FOR_UPDATES_BUTTON);
    source.answer(Ok(Some(made_up_release(Version::new(100, 2, 3)))));
    source.download_ends(Ok(()));

    program.assert_says("已下載 v100.2.3，下次開啟連線的 FlowPTT 時換上");
    let (offers_to_update, links_to_the_notes) = program.cx.update(|window, _| {
        (
            window.try_find(UPDATE_FROM_SETTINGS_BUTTON).is_some(),
            window.try_find(RELEASE_NOTES_LINK).is_some(),
        )
    });
    assert!(!offers_to_update);
    assert!(links_to_the_notes);
}

#[gpui::test]
fn the_switch_is_on_at_first_and_off_still_lets_the_button_check(cx: &mut TestAppContext) {
    let source = UpdatesWithoutANetwork::default();
    let update = ProgramUpdate::found_through(source.clone());
    let mut program = Program::start_updating(update, cx);
    program.open_program_update();
    assert!(program.settings().app_update.automatic);
    for automatic in [false, true, false] {
        program.click("自動檢查並下載新版");
        assert_eq!(program.settings().app_update.automatic, automatic);
        assert_eq!(program.after_a_restart().app_update.automatic, automatic);
    }
    assert_eq!(source.times_asked(), 0);

    program.click_on(CHECK_FOR_UPDATES_BUTTON);
    assert_eq!(source.times_asked(), 1);
    source.answer(Ok(None));
    program.assert_says("已是最新版");
}
