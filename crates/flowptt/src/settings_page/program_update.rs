use gpui::{AnyElement, App, IntoElement, ParentElement, SharedString, Styled, div};
use gpui_kit::component::{
    ActiveTheme, Disableable, Sizable,
    button::{Button, ButtonVariants},
    label::Label,
};
use semver::Version;

use super::{
    CHECK_FOR_UPDATES_BUTTON, RELEASE_NOTES_LINK, RELEASES_LINK, SettingsPage,
    UPDATE_FROM_SETTINGS_BUTTON,
    controls::{Row, group},
};
use crate::{
    exe_swap::{NotSwapped, WhyNotSwapped},
    program_update::{
        CheckFailed, DownloadFailed, NoAnswer, ProgramUpdate, Unsupported, UpdateStatus,
    },
    this_build,
};

const RELEASES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");
const WHAT_GITHUB_SEES: &str =
    "開程式時和每 24 小時檢查，結束程式時換上。GitHub 看得到你的 IP 和時間";

impl SettingsPage {
    pub(super) fn program_update(&self, cx: &App) -> AnyElement {
        let update = self.update.read(cx);
        let version = Row::new("目前版本").control(
            Label::new(format!("v{}", this_build::VERSION))
                .text_sm()
                .font_family(cx.theme().mono_font_family.clone()),
        );
        let version = if update.unsupported() == Some(Unsupported::DevelopmentBuild) {
            version.description("開發版本，不會自己更新")
        } else {
            version
        };
        let automatic = self.switch(
            "自動檢查並下載新版",
            |settings| settings.app_update.automatic,
            |settings, automatic| settings.app_update.automatic = automatic,
            cx,
        );
        let checked = self.update.clone();
        let check = Button::new(CHECK_FOR_UPDATES_BUTTON)
            .label("檢查更新")
            .disabled(!update.can_check())
            .on_click(move |_, _, cx| checked.update(cx, |update, cx| update.check(cx)));
        let mut newer = vec![
            Row::new("自動檢查並下載新版")
                .description(WHAT_GITHUB_SEES)
                .control(automatic),
            Row::new(update_status(update, self.access.reopen.is_some())).control(check),
        ];
        if let Some(version) = update.waiting() {
            newer.extend(self.offer(version, cx));
        }
        if let Some(NotSwapped { version, why }) = update.not_swapped() {
            newer.push(
                Row::new(format!(
                    "這次沒有換上 v{version}：{}",
                    why_it_was_not_swapped(*why)
                ))
                .description("下次開程式會再試一次"),
            );
        }
        let failed = matches!(
            update.status(),
            UpdateStatus::CheckFailed(_) | UpdateStatus::DownloadFailed(..)
        );
        if failed || update.not_swapped().is_some() {
            newer.push(Row::new("可以自己下載新版").control(link(
                RELEASES_LINK,
                "GitHub Releases",
                RELEASES,
            )));
        }
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(group("版本", [version], cx))
            .child(group("新版", newer, cx))
            .into_any_element()
    }

    fn offer(&self, version: &Version, cx: &App) -> Vec<Row> {
        let update = self
            .access
            .update_button(UPDATE_FROM_SETTINGS_BUTTON, cx)
            .map(|button| {
                Row::new("現在就換上新版")
                    .description("會關掉程式再重新開啟")
                    .control(button.small().primary())
            });
        let notes = Row::new("這一版改了什麼").control(link(
            RELEASE_NOTES_LINK,
            "更新說明",
            format!("{RELEASES}/tag/v{version}"),
        ));
        update.into_iter().chain([notes]).collect()
    }
}

fn link(
    id: &'static str,
    name: &'static str,
    address: impl Into<SharedString>,
) -> impl IntoElement {
    let address = address.into();
    Button::new(id)
        .small()
        .link()
        .label(name)
        .on_click(move |_, _, cx| cx.open_url(&address))
}

fn update_status(update: &ProgramUpdate, swaps_when_it_ends: bool) -> String {
    match update.unsupported() {
        Some(Unsupported::DevelopmentBuild) => return "開發版本不支援檢查更新".to_owned(),
        Some(Unsupported::StartedByAgentOrCi) => {
            return "由 agent 或 CI 開啟，不支援檢查更新".to_owned();
        }
        Some(Unsupported::NowhereToKeep) => {
            return "找不到放新版的地方，不支援檢查更新".to_owned();
        }
        None => {}
    }
    match update.status() {
        UpdateStatus::NotChecked => "尚未檢查".to_owned(),
        UpdateStatus::Checking => "檢查中…".to_owned(),
        UpdateStatus::UpToDate => "已是最新版".to_owned(),
        UpdateStatus::Downloading {
            version,
            percent: Some(percent),
        } => format!("正在下載 v{version}（{percent}%）"),
        UpdateStatus::Downloading {
            version,
            percent: None,
        } => format!("正在下載 v{version}…"),
        UpdateStatus::Downloaded(version) if swaps_when_it_ends => {
            format!("已下載 v{version}，結束程式時換上")
        }
        UpdateStatus::Downloaded(version) => {
            format!("已下載 v{version}，下次開啟連線的 FlowPTT 時換上")
        }
        UpdateStatus::AlreadyInPlace(version) => {
            format!("v{version} 已經換好，下次開程式就是這一版")
        }
        UpdateStatus::CannotSwapIn(version) => format!("找到 v{version}，但這次換不上"),
        UpdateStatus::CheckFailed(why) => format!("檢查失敗：{}", why_the_check_failed(*why)),
        UpdateStatus::DownloadFailed(version, why) => {
            format!("下載 v{version} 失敗：{}", why_the_download_failed(*why))
        }
    }
}

fn why_the_check_failed(why: CheckFailed) -> &'static str {
    match why {
        CheckFailed::NoAnswer(why) => why_there_was_no_answer(why),
        CheckFailed::Unreadable => "看不懂 GitHub 給的版本資料",
        CheckFailed::NoZip => "新版沒有附上可以下載的 zip",
        CheckFailed::NoDigest => "新版的 zip 沒有 SHA-256",
    }
}

fn why_there_was_no_answer(why: NoAnswer) -> &'static str {
    match why {
        NoAnswer::NotReached => "連不到 GitHub，或連到一半斷線",
        NoAnswer::TimedOut => "等太久了",
        NoAnswer::Limited => "問 GitHub 太多次，請晚一點再試",
        NoAnswer::Refused => "GitHub 沒有給資料",
        NoAnswer::Redirected => "GitHub 轉到不認得的網址，所以沒有連過去",
    }
}

fn why_it_was_not_swapped(why: WhyNotSwapped) -> &'static str {
    match why {
        WhyNotSwapped::NotRenamed => "程式的檔案改不了名，資料夾可能不能寫入",
        WhyNotSwapped::DidNotStart => "新版開不起來",
    }
}

fn why_the_download_failed(why: DownloadFailed) -> &'static str {
    match why {
        DownloadFailed::FolderNotWritable => "程式所在的資料夾不能寫入",
        DownloadFailed::NoAnswer(why) => why_there_was_no_answer(why),
        DownloadFailed::TooLarge => "檔案太大",
        DownloadFailed::Different => "下載的檔案跟 GitHub 給的 SHA-256 不合",
        DownloadFailed::Damaged => "下載的 zip 壞了，解不開",
        DownloadFailed::NoExe => "下載的 zip 裡沒有 flowptt.exe",
        DownloadFailed::NotSaved => "新版存不進程式所在的資料夾",
    }
}
