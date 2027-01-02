#![cfg(windows)]

mod flowptt_on_the_desktop;
#[cfg(feature = "published-build")]
mod powershell;

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::PathBuf;

use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};
use windows::core::PWSTR;

use flowptt::exe_swap::{ExeSwap, Licences};
use semver::Version;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

use flowptt_on_the_desktop::{
    LONG_ENOUGH_TO_START, Running, assert_ends_by_itself,
    assert_nobody_is_using_the_connected_program, assert_starting_again_brings_forward, close,
    folder_listing_only_an_unreachable_site, one_at_a_time, start_connecting, visible_windows_of,
    wait_until, window_of,
};

const MOST_PROCESSES: usize = 16_384;
const LONGEST_PATH: usize = 32_768;
const MILLISECONDS_TO_END: u32 = 10_000;
const OLD_VERSION: &[u8] = b"replaced before";
const OLDER: &[u8] = b"an older one";
const NEWER: &[u8] = b"a newer one";

struct ProgramFolder {
    programs: TempDir,
    app_data: TempDir,
}

impl ProgramFolder {
    fn new() -> Self {
        let folder = Self {
            programs: tempfile::tempdir().unwrap(),
            app_data: folder_listing_only_an_unreachable_site(),
        };
        fs::copy(env!("CARGO_BIN_EXE_flowptt"), folder.file("flowptt.exe")).unwrap();
        folder
    }

    fn file(&self, name: &str) -> PathBuf {
        self.programs.path().join(name)
    }

    fn put(&self, name: &str, content: &[u8]) {
        fs::write(self.file(name), content).unwrap();
    }

    fn put_one_of_each(&self) {
        self.put("flowptt.old.exe", OLD_VERSION);
        self.put("flowptt.0.0.1.waiting.exe", OLDER);
        self.keep_waiting(NEWER);
    }

    fn keep_waiting(&self, exe: impl Read) {
        self.keep_waiting_with(Licences::new(), exe);
    }

    fn keep_waiting_with(&self, licences: Licences, exe: impl Read) {
        self.swap()
            .keep_waiting(&Version::new(99, 0, 0), licences, exe)
            .unwrap();
    }

    fn swap(&self) -> ExeSwap {
        self.swap_of(Version::new(0, 2, 0))
    }

    fn swap_of(&self, version: Version) -> ExeSwap {
        let record = self
            .app_data
            .path()
            .join("ptt-gpui")
            .join("waiting-exe.toml");
        ExeSwap::new(self.file("flowptt.exe"), version, record)
    }

    fn start(&self) -> Running {
        start_connecting(&self.file("flowptt.exe"), self.app_data.path(), &[])
    }

    fn sha256_of_each_file(&self) -> BTreeMap<String, String> {
        let mut buffer = vec![0u8; 64 * 1024];
        fs::read_dir(self.programs.path())
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                let mut file = File::open(entry.path()).unwrap();
                let mut hasher = Sha256::new();
                loop {
                    let read = file.read(&mut buffer).unwrap();
                    if read == 0 {
                        break;
                    }
                    hasher.update(&buffer[..read]);
                }
                let sha256 = hasher.finalize();
                (
                    entry.file_name().into_string().unwrap(),
                    sha256.iter().map(|byte| format!("{byte:02x}")).collect(),
                )
            })
            .collect()
    }

    fn processes(&self) -> Vec<u32> {
        let programs = fs::canonicalize(self.programs.path()).unwrap();
        let mut processes = vec![0; MOST_PROCESSES];
        let mut bytes = 0;
        unsafe {
            EnumProcesses(
                processes.as_mut_ptr(),
                size_of_val(&processes[..]) as u32,
                &mut bytes,
            )
        }
        .unwrap();
        processes.truncate(bytes as usize / size_of::<u32>());
        processes.retain(|process| {
            program_of(*process)
                .and_then(|program| fs::canonicalize(program.parent()?).ok())
                .is_some_and(|folder| folder == programs)
        });
        processes
    }

    fn windows(&self) -> Vec<(u32, HWND)> {
        self.processes()
            .into_iter()
            .flat_map(|process| {
                visible_windows_of(process)
                    .into_iter()
                    .map(move |window| (process, window))
            })
            .collect()
    }
}

impl Drop for ProgramFolder {
    fn drop(&mut self) {
        for process in self.processes() {
            if let Ok(process) =
                unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, process) }
            {
                let process = unsafe { OwnedHandle::from_raw_handle(process.0) };
                let process = HANDLE(process.as_raw_handle());
                let _ = unsafe { TerminateProcess(process, 1) };
                unsafe { WaitForSingleObject(process, MILLISECONDS_TO_END) };
            }
        }
    }
}

fn program_of(process: u32) -> Option<PathBuf> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) }.ok()?;
    let process = unsafe { OwnedHandle::from_raw_handle(process.0) };
    let mut path = vec![0u16; LONGEST_PATH];
    let mut length = path.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            HANDLE(process.as_raw_handle()),
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()?;
    Some(String::from_utf16(&path[..length as usize]).ok()?.into())
}

#[cfg(not(feature = "published-build"))]
#[test]
fn a_development_build_swaps_and_deletes_nothing() {
    let _desktop = one_at_a_time();
    assert_nobody_is_using_the_connected_program();
    let folder = ProgramFolder::new();
    folder.put_one_of_each();
    let before = folder.sha256_of_each_file();

    let program = folder.start();
    let window = window_of(&program);
    assert_starting_again_brings_forward(window, program.0.id(), || folder.start());
    assert_eq!(folder.windows(), [(program.0.id(), window)]);
    close(window);
    assert_ends_by_itself(program);

    wait_until("every program ending", LONG_ENOUGH_TO_START, || {
        folder.processes().is_empty()
    });
    assert_eq!(folder.sha256_of_each_file(), before);
}

#[cfg(feature = "published-build")]
mod a_published_build {
    use std::io::{self, Seek, SeekFrom};
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{LPARAM, LUID, RECT, WPARAM};
    use windows::Win32::Security::{
        AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_RESTORE_NAME,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_PRIVILEGES_ATTRIBUTES,
    };
    use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetThreadDpiAwarenessContext,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClientRect, IsWindowVisible, PostMessageW, USER_DEFAULT_SCREEN_DPI, WM_KEYDOWN,
        WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    };

    use super::*;
    use flowptt::updates_without_a_network::DOWNLOADED_VERSION;
    use flowptt_on_the_desktop::assert_ends_without_a_window;

    const LONGEST_MARK_OF_A_VERSION: u64 = 16;
    const NEWEST: &[u8] = b"the newest one";
    const EVERYONE_MAY_NOT_ADD_OR_REMOVE_FILES: &str = "*S-1-1-0:(WD,AD,DC)";
    const EVERYONE: &str = "*S-1-1-0";
    const FROM_THE_BOTTOM_TO_THE_STATUS_BAR: i32 = 12;
    const NARROWER_THAN_A_BUTTON: usize = 24;
    const LONG_ENOUGH_TO_ANSWER_A_CLICK: Duration = Duration::from_millis(25);
    const LONG_ENOUGH_TO_CLOSE_A_DIALOG: Duration = Duration::from_millis(50);
    const LONG_ENOUGH_TO_FIND_THE_BUTTON: Duration = Duration::from_secs(60);

    impl ProgramFolder {
        fn put_a_newer_program(&self) {
            self.keep_waiting(newer_program());
        }

        fn start_without_connecting(&self, arguments: &[&str]) -> Running {
            Running(
                Command::new(self.file("flowptt.exe"))
                    .args(arguments)
                    .env("APPDATA", self.app_data.path())
                    .env("LOCALAPPDATA", self.app_data.path())
                    .spawn()
                    .unwrap(),
            )
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(self.programs.path())
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }

        fn assert_the_newer_one_is_in_place(&self) {
            assert!(ending_of(&self.file("flowptt.exe")).ends_with(NEWER));
            assert!(!self.file("flowptt.99.0.0.waiting.exe").exists());
        }

        fn assert_only_the_first_one_is_left(&self) {
            assert_eq!(self.names(), ["flowptt.exe"]);
            assert!(!ending_of(&self.file("flowptt.exe")).ends_with(NEWER));
        }

        fn wait_until_the_old_one_is_deleted(&self) {
            wait_until("deleting the old exe", LONG_ENOUGH_TO_START, || {
                !self.file("flowptt.old.exe").exists()
            });
        }

        fn wait_for_the_window(&self) -> (u32, HWND) {
            let mut windows = Vec::new();
            wait_until("the window", LONG_ENOUGH_TO_START, || {
                windows = self.windows();
                !windows.is_empty()
            });
            assert_eq!(windows.len(), 1);
            windows[0]
        }

        fn wait_until_nothing_runs(&self) {
            wait_until("every program ending", LONG_ENOUGH_TO_START, || {
                self.processes().is_empty()
            });
        }

        fn start_with_the_update_button(&self) -> Running {
            start_connecting(
                &self.file("flowptt.exe"),
                self.app_data.path(),
                &[(DOWNLOADED_VERSION, "99.0.0")],
            )
        }

        fn wait_for_the_only_program(&self) -> (u32, HWND) {
            let mut only = None;
            wait_until("one program with one window", LONG_ENOUGH_TO_START, || {
                let windows = self.windows();
                assert!(windows.len() <= 1, "{} windows are open", windows.len());
                only = windows.first().copied();
                only.is_some() && self.processes().len() == 1
            });
            only.unwrap()
        }

        fn log(&self) -> String {
            fs::read_to_string(self.app_data.path().join("ptt-gpui").join("flowptt.log")).unwrap()
        }
    }

    struct ReadOnly<'a>(&'a ProgramFolder);

    impl<'a> ReadOnly<'a> {
        fn until_dropped(folder: &'a ProgramFolder) -> Self {
            stop_ignoring_permissions_as_a_restoring_administrator();
            let read_only = Self(folder);
            read_only.icacls(&["/deny", EVERYONE_MAY_NOT_ADD_OR_REMOVE_FILES]);
            assert!(File::create(folder.file("new.txt")).is_err());
            let renamed = fs::rename(folder.file("flowptt.exe"), folder.file("renamed.exe"));
            assert!(
                renamed.is_err(),
                "a rename gets past the permissions of the folder"
            );
            read_only
        }

        fn icacls(&self, change: &[&str]) {
            let status = Command::new("icacls")
                .arg(self.0.programs.path())
                .args(change)
                .stdout(Stdio::null())
                .status()
                .unwrap();
            assert!(status.success());
        }
    }

    impl Drop for ReadOnly<'_> {
        fn drop(&mut self) {
            self.icacls(&["/remove:d", EVERYONE]);
        }
    }

    fn stop_ignoring_permissions_as_a_restoring_administrator() {
        let mut token = HANDLE::default();
        unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token) }
            .unwrap();
        let token = unsafe { OwnedHandle::from_raw_handle(token.0) };
        let mut restoring = LUID::default();
        unsafe { LookupPrivilegeValueW(None, SE_RESTORE_NAME, &mut restoring) }.unwrap();
        let without_restoring = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: restoring,
                Attributes: TOKEN_PRIVILEGES_ATTRIBUTES(0),
            }],
        };
        unsafe {
            AdjustTokenPrivileges(
                HANDLE(token.as_raw_handle()),
                false,
                Some(&without_restoring),
                0,
                None,
                None,
            )
        }
        .unwrap();
    }

    fn ending_of(path: &Path) -> Vec<u8> {
        let mut file = File::open(path).unwrap();
        let length = file.metadata().unwrap().len();
        file.seek(SeekFrom::Start(
            length.saturating_sub(LONGEST_MARK_OF_A_VERSION),
        ))
        .unwrap();
        let mut ending = Vec::new();
        file.read_to_end(&mut ending).unwrap();
        ending
    }

    fn newer_program() -> impl Read {
        File::open(env!("CARGO_BIN_EXE_flowptt"))
            .unwrap()
            .chain(NEWER)
    }

    fn command_line_of(process: u32) -> String {
        powershell::answer_to(&format!(
            "(Get-CimInstance Win32_Process -Filter 'ProcessId = {process}').CommandLine"
        ))
    }

    fn post(window: HWND, message: u32, wparam: usize, lparam: i32) {
        let _ = unsafe {
            PostMessageW(
                Some(window),
                message,
                WPARAM(wparam),
                LPARAM(lparam as isize),
            )
        };
    }

    fn click(window: HWND, x: i32, y: i32) {
        const LEFT_BUTTON_IS_DOWN: usize = 1;
        let place = (y << 16) | x;
        post(window, WM_MOUSEMOVE, 0, place);
        post(window, WM_LBUTTONDOWN, LEFT_BUTTON_IS_DOWN, place);
        post(window, WM_LBUTTONUP, 0, place);
    }

    fn close_any_dialog(window: HWND) {
        post(window, WM_KEYDOWN, VK_ESCAPE.0.into(), 1);
        post(window, WM_KEYUP, VK_ESCAPE.0.into(), 1);
        std::thread::sleep(LONG_ENOUGH_TO_CLOSE_A_DIALOG);
    }

    fn click_along_the_status_bar_until_the_window_closes(window: HWND) {
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let is_open = || unsafe { IsWindowVisible(window) }.as_bool();
        let deadline = Instant::now() + LONG_ENOUGH_TO_FIND_THE_BUTTON;
        while is_open() {
            close_any_dialog(window);
            let mut inside = RECT::default();
            if unsafe { GetClientRect(window, &mut inside) }.is_err() {
                continue;
            }
            let scaled = |length: i32| {
                length * unsafe { GetDpiForWindow(window) } as i32 / USER_DEFAULT_SCREEN_DPI as i32
            };
            let y = inside.bottom - scaled(FROM_THE_BOTTOM_TO_THE_STATUS_BAR);
            for x in (inside.right / 3..inside.right).step_by(NARROWER_THAN_A_BUTTON) {
                assert!(Instant::now() < deadline, "no click closed the window");
                click(window, x, y);
                std::thread::sleep(LONG_ENOUGH_TO_ANSWER_A_CLICK);
                if !is_open() {
                    return;
                }
            }
        }
    }

    #[test]
    fn the_update_button_opens_the_newer_one_in_a_single_window_with_the_same_arguments() {
        let _desktop = one_at_a_time();
        assert_nobody_is_using_the_connected_program();
        let folder = ProgramFolder::new();
        let first = folder.start_with_the_update_button();
        let window = window_of(&first);
        folder.put_a_newer_program();

        click_along_the_status_bar_until_the_window_closes(window);
        assert_ends_by_itself(first);

        let (process, window) = folder.wait_for_the_only_program();
        folder.assert_the_newer_one_is_in_place();
        assert!(command_line_of(process).ends_with(" --steady-cursor"));
        folder.wait_until_the_old_one_is_deleted();
        assert_starting_again_brings_forward(window, process, || folder.start());
        assert_eq!(folder.windows(), [(process, window)]);
    }

    #[test]
    fn starting_again_while_the_newer_one_opens_still_ends_in_a_single_window() {
        let _desktop = one_at_a_time();
        assert_nobody_is_using_the_connected_program();
        let folder = ProgramFolder::new();
        let first = folder.start_with_the_update_button();
        let window = window_of(&first);
        folder.put_a_newer_program();

        click_along_the_status_bar_until_the_window_closes(window);
        let _started_by_the_person = folder.start();
        assert_ends_by_itself(first);

        let (process, window) = folder.wait_for_the_only_program();
        folder.assert_the_newer_one_is_in_place();
        assert_starting_again_brings_forward(window, process, || folder.start());
        assert_eq!(folder.windows(), [(process, window)]);
    }

    #[test]
    fn the_update_button_opens_this_version_again_when_the_newer_one_does_not_start() {
        let _desktop = one_at_a_time();
        assert_nobody_is_using_the_connected_program();
        let folder = ProgramFolder::new();
        let first = folder.start_with_the_update_button();
        let window = window_of(&first);
        folder.keep_waiting(NEWER);
        let before = folder.sha256_of_each_file();

        click_along_the_status_bar_until_the_window_closes(window);
        assert_ends_by_itself(first);

        let (process, _) = folder.wait_for_the_only_program();
        assert!(command_line_of(process).ends_with(" --steady-cursor"));
        assert_eq!(folder.sha256_of_each_file(), before);
        assert!(folder.log().contains("this version opens again"));
    }

    #[test]
    fn the_update_button_opens_this_version_again_when_the_newer_one_is_gone() {
        let _desktop = one_at_a_time();
        assert_nobody_is_using_the_connected_program();
        let folder = ProgramFolder::new();
        let first = folder.start_with_the_update_button();
        let window = window_of(&first);

        click_along_the_status_bar_until_the_window_closes(window);
        assert_ends_by_itself(first);

        let (process, _) = folder.wait_for_the_only_program();
        assert!(command_line_of(process).ends_with(" --steady-cursor"));
        folder.assert_only_the_first_one_is_left();
    }

    #[test]
    fn a_newer_one_waiting_at_start_up_opens_instead_in_a_single_window() {
        let _desktop = one_at_a_time();
        assert_nobody_is_using_the_connected_program();
        let folder = ProgramFolder::new();
        folder.put_a_newer_program();

        assert_ends_without_a_window(folder.start());

        let (process, window) = folder.wait_for_the_window();
        folder.assert_the_newer_one_is_in_place();
        assert!(command_line_of(process).ends_with(" --steady-cursor"));
        folder.wait_until_the_old_one_is_deleted();
        assert_starting_again_brings_forward(window, process, || folder.start());
        assert_eq!(folder.windows(), [(process, window)]);
    }

    #[test]
    fn a_newer_one_that_arrives_while_the_program_runs_is_in_place_once_it_ends() {
        let _desktop = one_at_a_time();
        assert_nobody_is_using_the_connected_program();
        let folder = ProgramFolder::new();
        let first = folder.start();
        let window = window_of(&first);
        folder.put("LICENSE-MIT", b"MIT of this version");
        let licences = Licences::from([("LICENSE-MIT".to_owned(), "newer MIT".to_owned())]);
        folder.keep_waiting_with(licences, newer_program());

        close(window);
        assert_ends_by_itself(first);

        folder.assert_the_newer_one_is_in_place();
        assert_eq!(ending_of(&folder.file("LICENSE-MIT")), b"newer MIT");
        assert!(folder.processes().is_empty());
        let next = folder.start();
        window_of(&next);
        folder.wait_until_the_old_one_is_deleted();
        assert_eq!(folder.names(), ["LICENSE-MIT", "flowptt.exe"]);
    }

    #[test]
    fn starting_right_after_the_window_closed_opens_one_window_that_later_starts_find() {
        let _desktop = one_at_a_time();
        assert_nobody_is_using_the_connected_program();
        let folder = ProgramFolder::new();
        let first = folder.start();
        let window = window_of(&first);
        folder.put_a_newer_program();
        close(window);
        wait_until("the swap", LONG_ENOUGH_TO_START, || {
            folder.file("flowptt.old.exe").exists() && folder.file("flowptt.exe").exists()
        });

        let next = folder.start();

        let window = window_of(&next);
        assert_starting_again_brings_forward(window, next.0.id(), || folder.start());
        assert_eq!(folder.windows(), [(next.0.id(), window)]);
    }

    #[test]
    fn a_window_that_stays_open_during_a_swap_is_found_by_a_later_start() {
        let _desktop = one_at_a_time();
        let folder = ProgramFolder::new();
        let first = folder.start_without_connecting(&["--fake-page"]);
        let window = window_of(&first);
        folder.put_a_newer_program();
        fs::rename(folder.file("flowptt.exe"), folder.file("flowptt.old.exe")).unwrap();
        fs::rename(
            folder.file("flowptt.99.0.0.waiting.exe"),
            folder.file("flowptt.exe"),
        )
        .unwrap();

        assert_starting_again_brings_forward(window, first.0.id(), || {
            folder.start_without_connecting(&["--fake-page"])
        });
        assert_eq!(folder.windows(), [(first.0.id(), window)]);
    }

    #[test]
    fn a_window_left_open_since_an_earlier_swap_does_not_hold_back_the_next_one() {
        let _desktop = one_at_a_time();
        let folder = ProgramFolder::new();
        let left_open = folder.start_without_connecting(&["--fake-page"]);
        let window = window_of(&left_open);
        folder.put_a_newer_program();
        folder.swap().when_the_program_ends();
        folder.assert_the_newer_one_is_in_place();

        let mut next = folder.swap_of(Version::new(99, 0, 0));
        next.keep_waiting(
            &Version::new(99, 1, 0),
            Licences::new(),
            newer_program().chain(NEWEST),
        )
        .unwrap();
        next.when_the_program_ends();

        assert!(ending_of(&folder.file("flowptt.exe")).ends_with(NEWEST));
        assert_starting_again_brings_forward(window, left_open.0.id(), || {
            folder.start_without_connecting(&["--fake-page"])
        });
        assert_eq!(folder.windows(), [(left_open.0.id(), window)]);
    }

    #[test]
    fn one_waiting_that_is_not_newer_is_deleted() {
        let _desktop = one_at_a_time();
        assert_nobody_is_using_the_connected_program();
        let folder = ProgramFolder::new();
        folder.put("flowptt.0.0.1.waiting.exe", OLDER);
        folder.put(
            concat!("flowptt.", env!("CARGO_PKG_VERSION"), ".waiting.exe"),
            OLDER,
        );

        let program = folder.start();

        let window = window_of(&program);
        assert_eq!(folder.windows(), [(program.0.id(), window)]);
        folder.assert_only_the_first_one_is_left();
        close(window);
        assert_ends_by_itself(program);
        folder.assert_only_the_first_one_is_left();
    }

    #[test]
    fn starting_again_beside_a_newer_one_brings_the_first_window_forward_and_swaps_nothing() {
        let _desktop = one_at_a_time();
        assert_nobody_is_using_the_connected_program();
        let folder = ProgramFolder::new();
        let first = folder.start();
        let window = window_of(&first);
        folder.put_a_newer_program();
        let before = folder.sha256_of_each_file();

        assert_starting_again_brings_forward(window, first.0.id(), || folder.start());

        assert_eq!(folder.windows(), [(first.0.id(), window)]);
        assert_eq!(folder.sha256_of_each_file(), before);
    }

    #[test]
    fn a_newer_one_without_a_record_never_opens() {
        let _desktop = one_at_a_time();
        assert_nobody_is_using_the_connected_program();
        let folder = ProgramFolder::new();
        let mut saved_by_a_browser =
            File::create(folder.file("flowptt.99.0.0.waiting.exe")).unwrap();
        io::copy(&mut newer_program(), &mut saved_by_a_browser).unwrap();
        drop(saved_by_a_browser);
        let before = folder.sha256_of_each_file();

        let program = folder.start();

        let window = window_of(&program);
        assert_eq!(folder.windows(), [(program.0.id(), window)]);
        close(window);
        assert_ends_by_itself(program);
        assert_eq!(folder.sha256_of_each_file(), before);
        assert!(folder.log().contains("no record"));
    }

    #[test]
    fn a_folder_that_cannot_be_written_keeps_the_version_it_has() {
        let _desktop = one_at_a_time();
        assert_nobody_is_using_the_connected_program();
        let folder = ProgramFolder::new();
        folder.put_a_newer_program();
        let before = folder.sha256_of_each_file();
        let _read_only = ReadOnly::until_dropped(&folder);
        let room = folder.swap().make_room_for(&Version::new(99, 1, 0));
        assert!(room.is_err());

        let program = folder.start();

        let window = window_of(&program);
        assert_eq!(folder.windows(), [(program.0.id(), window)]);
        assert_eq!(folder.sha256_of_each_file(), before);
        close(window);
        assert_ends_by_itself(program);
        assert_eq!(folder.sha256_of_each_file(), before);
    }

    #[test]
    fn a_newer_one_that_cannot_be_renamed_leaves_the_first_one_in_place() {
        let _desktop = one_at_a_time();
        assert_nobody_is_using_the_connected_program();
        let folder = ProgramFolder::new();
        let program = folder.start();
        let window = window_of(&program);
        folder.put_a_newer_program();
        let before = folder.sha256_of_each_file();
        let _held = File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ.0)
            .open(folder.file("flowptt.99.0.0.waiting.exe"))
            .unwrap();

        close(window);
        assert_ends_by_itself(program);

        assert_eq!(folder.sha256_of_each_file(), before);
        assert!(folder.log().contains("could not put 99.0.0 in place"));
    }

    #[test]
    fn a_newer_one_that_does_not_start_leaves_the_first_one_in_place() {
        let _desktop = one_at_a_time();
        assert_nobody_is_using_the_connected_program();
        let folder = ProgramFolder::new();
        folder.keep_waiting(NEWER);
        let before = folder.sha256_of_each_file();

        let program = folder.start();

        close(window_of(&program));
        assert_ends_by_itself(program);
        assert_eq!(folder.sha256_of_each_file(), before);
    }

    #[test]
    fn starting_twice_at_once_beside_a_newer_one_opens_a_single_window() {
        let _desktop = one_at_a_time();
        for newer_one_starts in [true, false] {
            assert_nobody_is_using_the_connected_program();
            let folder = ProgramFolder::new();
            if newer_one_starts {
                folder.put_a_newer_program();
            } else {
                folder.keep_waiting(NEWER);
            }
            let before = folder.sha256_of_each_file();

            let _both = [folder.start(), folder.start()];

            let (process, window) = folder.wait_for_the_only_program();
            assert_starting_again_brings_forward(window, process, || folder.start());
            assert_eq!(folder.windows(), [(process, window)]);
            if newer_one_starts {
                folder.assert_the_newer_one_is_in_place();
            } else {
                assert_eq!(folder.sha256_of_each_file(), before);
            }
        }
    }

    #[test]
    fn programs_that_never_connect_swap_and_delete_nothing() {
        let _desktop = one_at_a_time();
        let folder = ProgramFolder::new();
        folder.put_one_of_each();
        let before = folder.sha256_of_each_file();

        for arguments in [&["--fake-page"][..], &["--fake-page", "--try-typing"]] {
            let program = folder.start_without_connecting(arguments);
            close(window_of(&program));
            assert_ends_by_itself(program);
            folder.wait_until_nothing_runs();
            assert_eq!(folder.sha256_of_each_file(), before);
        }
    }
}
