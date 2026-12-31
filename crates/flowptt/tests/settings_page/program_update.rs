use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use flowptt::{
    program_update::{CheckFailed, ProgramUpdate},
    settings_page::CHECK_FOR_UPDATES_BUTTON,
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
    let newer = made_up_release(Version::new(100, 2, 3));
    for (answer, told) in [
        (Ok(None), "已是最新版"),
        (Ok(Some(newer)), "找到 v100.2.3"),
        (Err(CheckFailed::NotReached), "檢查失敗：連不到 GitHub"),
        (
            Err(CheckFailed::Limited),
            "檢查失敗：問 GitHub 太多次，請晚一點再試",
        ),
        (Err(CheckFailed::Refused), "檢查失敗：GitHub 沒有給版本資料"),
        (
            Err(CheckFailed::Redirected),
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

        source.answer(answer);
        program.assert_says(told);
    }
    assert_eq!(source.times_asked(), 9);
}

#[gpui::test]
fn a_failed_check_opens_no_dialog(cx: &mut TestAppContext) {
    let source = UpdatesWithoutANetwork::default();
    let update = ProgramUpdate::found_through(source.clone());
    let mut program = Program::start_updating(update, cx);
    program.open_program_update();
    program.click_on(CHECK_FOR_UPDATES_BUTTON);
    program.press("escape");
    std::thread::sleep(std::time::Duration::from_millis(400));
    program.draw();
    assert!(!program.dialogs_open());
    source.answer(Err(CheckFailed::NotReached));
    program.draw();
    assert!(!program.dialogs_open());
    program.open_program_update();
    program.assert_says("檢查失敗：連不到 GitHub");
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
        let update = ProgramUpdate::of_a_build(is_published, true, client);
        let mut program = Program::start_updating(update, cx);
        program.open_program_update();
        assert!(!program.can_check());
        program.click_on(CHECK_FOR_UPDATES_BUTTON);
        program.assert_says(told);
        assert!(!was_asked.load(Ordering::SeqCst));
    }
}
