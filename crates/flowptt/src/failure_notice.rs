use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub use crate::titled_window::TITLE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    WindowDidNotOpen,
    Panicked,
    DidNotUpdate,
    DidNotReopen,
}

pub fn text(failure: Failure, log: Option<&Path>) -> String {
    let what = match failure {
        Failure::WindowDidNotOpen => "視窗開不起來，程式要關掉了。",
        Failure::Panicked => "程式出了錯，可能要重開才能再用。",
        Failure::DidNotUpdate => "這次沒有換成新版。按「確定」以後會重新開啟程式。",
        Failure::DidNotReopen => {
            "程式沒有重新開啟，請自己再開一次。打不開的話，到 GitHub Releases 重新下載。"
        }
    };
    match log {
        Some(log) => format!("{what}\n\n原因記在這個檔案：\n{}", log.display()),
        None => what.to_owned(),
    }
}

pub fn reaches_a_person(desktop_is_visible: bool, started_by_agent_or_ci: bool) -> bool {
    desktop_is_visible && !started_by_agent_or_ci
}

pub fn tell_the_person(failure: Failure, log: Option<&Path>) {
    if reaches_a_person(desktop_is_visible(), bbs_net::started_by_agent_or_ci()) {
        show(&text(failure, log));
    }
}

pub fn tell_the_person_about_panics(log: Option<PathBuf>) {
    static ALREADY_TOLD: AtomicBool = AtomicBool::new(false);
    let earlier_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        earlier_hook(panic);
        if !ALREADY_TOLD.swap(true, Ordering::SeqCst) {
            tell_the_person(Failure::Panicked, log.as_deref());
        }
    }));
}

#[cfg(windows)]
pub fn desktop_is_visible() -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::StationsAndDesktops::{
        GetProcessWindowStation, GetUserObjectInformationW, UOI_FLAGS, USEROBJECTFLAGS,
    };
    use windows::Win32::UI::WindowsAndMessaging::WSF_VISIBLE;

    let mut flags = USEROBJECTFLAGS::default();
    let asked = unsafe {
        GetProcessWindowStation().and_then(|station| {
            GetUserObjectInformationW(
                HANDLE(station.0),
                UOI_FLAGS,
                Some((&raw mut flags).cast()),
                size_of::<USEROBJECTFLAGS>() as u32,
                None,
            )
        })
    };
    asked.is_ok() && flags.dwFlags & WSF_VISIBLE.cast_unsigned() != 0
}

#[cfg(not(windows))]
pub fn desktop_is_visible() -> bool {
    false
}

#[cfg(windows)]
pub fn show(text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{
        MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW,
    };
    use windows::core::HSTRING;

    let (text, title) = (HSTRING::from(text), HSTRING::from(TITLE));
    let on_a_thread_without_the_windows_of_the_program = std::thread::Builder::new()
        .name("failure-notice".to_owned())
        .spawn(move || unsafe {
            MessageBoxW(None, &text, &title, MB_OK | MB_ICONERROR | MB_SETFOREGROUND);
        });
    if let Ok(shown) = on_a_thread_without_the_windows_of_the_program {
        let _ = shown.join();
    }
}

#[cfg(not(windows))]
pub fn show(_text: &str) {}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Failure, reaches_a_person, text};

    #[test]
    fn a_person_at_a_desktop_is_told() {
        assert!(reaches_a_person(true, false));
    }

    #[test]
    fn an_agent_or_ci_is_not_told_even_on_a_desktop_that_shows() {
        assert!(!reaches_a_person(true, true));
    }

    #[test]
    fn nobody_is_told_on_a_desktop_that_does_not_show() {
        assert!(!reaches_a_person(false, false));
    }

    #[test]
    fn the_text_says_what_failed_and_where_the_reason_is_written() {
        let log = Path::new("logs").join("flowptt.log");
        for (failure, what) in [
            (Failure::WindowDidNotOpen, "視窗開不起來"),
            (Failure::Panicked, "程式出了錯"),
            (Failure::DidNotUpdate, "這次沒有換成新版"),
            (Failure::DidNotReopen, "程式沒有重新開啟"),
        ] {
            let text = text(failure, Some(&log));
            assert!(text.starts_with(what), "{text}");
            assert!(text.ends_with(&log.display().to_string()), "{text}");
        }
    }

    #[test]
    fn without_a_log_file_the_text_points_at_none() {
        let text = text(Failure::WindowDidNotOpen, None);
        assert_eq!(text, "視窗開不起來，程式要關掉了。");
    }
}
