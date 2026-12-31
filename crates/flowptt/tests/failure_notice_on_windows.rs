#![cfg(windows)]

use std::path::Path;
use std::time::{Duration, Instant};

use flowptt::failure_notice::{self, Failure};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    PostMessageW, WM_CLOSE,
};
use windows::core::BOOL;

const LONG_ENOUGH_TO_SHOW_OR_CLOSE: Duration = Duration::from_secs(30);
const LONGEST_TEXT: usize = 1024;

unsafe extern "system" fn keep(window: HWND, kept: LPARAM) -> BOOL {
    let kept = unsafe { &mut *(kept.0 as *mut Vec<HWND>) };
    kept.push(window);
    true.into()
}

fn visible_windows_of_this_program() -> Vec<HWND> {
    let mut windows: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(keep), LPARAM(&raw mut windows as isize)) };
    windows.retain(|window| {
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(*window, Some(&mut owner)) };
        owner == std::process::id() && unsafe { IsWindowVisible(*window) }.as_bool()
    });
    windows
}

fn text_of(window: HWND) -> String {
    let mut text = [0; LONGEST_TEXT];
    let length = unsafe { GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(&text[..usize::try_from(length).unwrap()]).replace("\r\n", "\n")
}

fn texts_inside(window: HWND) -> Vec<String> {
    let mut parts: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumChildWindows(Some(window), Some(keep), LPARAM(&raw mut parts as isize)) };
    parts.into_iter().map(text_of).collect()
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + LONG_ENOUGH_TO_SHOW_OR_CLOSE;
    while !done() {
        assert!(Instant::now() < deadline, "{what} never happened");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn wait_for_the_message_box() -> HWND {
    let mut shown = None;
    wait_until("the message box showing", || {
        shown = visible_windows_of_this_program().first().copied();
        shown.is_some()
    });
    shown.unwrap()
}

#[test]
fn the_message_box_shows_the_text_and_stays_until_it_is_answered() {
    let log = Path::new(r"C:\somewhere\flowptt.log");
    let text = failure_notice::text(Failure::WindowDidNotOpen, Some(log));
    let shown = text.clone();
    let showing = std::thread::spawn(move || failure_notice::show(&shown));

    let message_box = wait_for_the_message_box();
    assert_eq!(text_of(message_box), failure_notice::TITLE);
    let said = texts_inside(message_box);
    assert!(said.contains(&text), "{said:?}");
    assert!(!showing.is_finished());

    unsafe { PostMessageW(Some(message_box), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
    wait_until("the call returning", || showing.is_finished());
    showing.join().unwrap();
    assert!(visible_windows_of_this_program().is_empty());
}

#[test]
fn the_desktop_the_tests_run_on_is_one_a_person_sees() {
    assert!(failure_notice::desktop_is_visible());
}
