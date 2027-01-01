use std::net::TcpListener;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::process::{Child, Command};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, WAIT_TIMEOUT, WPARAM};
use windows::Win32::System::Threading::{
    OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    PostMessageW, SW_MINIMIZE, ShowWindow, WM_CLOSE,
};
use windows::core::{BOOL, HSTRING};

use flowptt::launch::LaunchMode;
use flowptt::settings::Settings;
use flowptt::settings_store::SettingsFile;
use flowptt::single_instance::names_of;
use flowptt::site::Site;
use tempfile::TempDir;

pub const LONG_ENOUGH_TO_START: Duration = Duration::from_secs(30);
const LONG_ENOUGH_TO_COME_FORWARD: Duration = Duration::from_secs(10);
const LONG_ENOUGH_TO_GIVE_UP_CONNECTING_AND_CLOSE: Duration = Duration::from_secs(30);
const PAUSE_BETWEEN_CLOSES: Duration = Duration::from_millis(50);
const POLL_INTERVAL: Duration = Duration::from_millis(15);

static THE_DESKTOP: Mutex<()> = Mutex::new(());
static SITE_THAT_HANGS_UP: LazyLock<String> = LazyLock::new(|| {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for incoming in listener.incoming() {
            drop(incoming);
        }
    });
    format!("wss://{address}/bbs")
});

pub fn one_at_a_time() -> MutexGuard<'static, ()> {
    THE_DESKTOP
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub struct Running(pub Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn folder_listing_only_an_unreachable_site() -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    let settings = Settings {
        sites: vec![Site::websocket(&SITE_THAT_HANGS_UP).unwrap()],
        ..Default::default()
    };
    SettingsFile::at(folder.path().join("ptt-gpui").join("settings.toml"))
        .save(&settings)
        .unwrap();
    folder
}

pub fn start_connecting(program: &Path, app_data: &Path, also: &[(&str, &str)]) -> Running {
    Running(
        Command::new(program)
            .arg("--steady-cursor")
            .env("APPDATA", app_data)
            .env("LOCALAPPDATA", app_data)
            .env("CI", "1")
            .envs(also.iter().copied())
            .spawn()
            .unwrap(),
    )
}

pub fn assert_nobody_is_using_the_connected_program() {
    let mutex = HSTRING::from(
        names_of(LaunchMode::Connected.instance_name())
            .unwrap()
            .mutex,
    );
    let claimed = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &mutex) };
    assert!(
        claimed.is_err(),
        "close the connected flowptt on this computer first: this test would ring it"
    );
}

pub fn visible_windows_of(process: u32) -> Vec<HWND> {
    struct Search {
        process: u32,
        found: Vec<HWND>,
    }
    unsafe extern "system" fn look_at(window: HWND, search: LPARAM) -> BOOL {
        let search = unsafe { &mut *(search.0 as *mut Search) };
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut owner)) };
        if owner == search.process && unsafe { IsWindowVisible(window) }.as_bool() {
            search.found.push(window);
        }
        true.into()
    }
    let mut search = Search {
        process,
        found: Vec::new(),
    };
    let _ = unsafe { EnumWindows(Some(look_at), LPARAM(&mut search as *mut Search as isize)) };
    search.found
}

pub fn wait_until(what: &str, within: Duration, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + within;
    while !done() {
        assert!(Instant::now() < deadline, "{what} never happened");
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn is_running(program: &Running) -> bool {
    unsafe { WaitForSingleObject(HANDLE(program.0.as_raw_handle()), 0) == WAIT_TIMEOUT }
}

pub fn window_of(program: &Running) -> HWND {
    let mut window = None;
    wait_until("the window", LONG_ENOUGH_TO_START, || {
        window = visible_windows_of(program.0.id()).first().copied();
        assert!(
            window.is_some() || is_running(program),
            "the program ended without opening a window"
        );
        window.is_some()
    });
    window.unwrap()
}

pub fn close(window: HWND) {
    let deadline = Instant::now() + LONG_ENOUGH_TO_GIVE_UP_CONNECTING_AND_CLOSE;
    while unsafe { IsWindowVisible(window) }.as_bool() {
        assert!(Instant::now() < deadline, "the window never closed");
        let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        std::thread::sleep(PAUSE_BETWEEN_CLOSES);
    }
}

pub fn assert_ends_by_itself(mut program: Running) {
    let mut exit = None;
    wait_until("the program ending", LONG_ENOUGH_TO_START, || {
        exit = program.0.try_wait().unwrap();
        exit.is_some()
    });
    assert!(exit.unwrap().success());
}

pub fn assert_ends_without_a_window(mut program: Running) {
    let mut windows = 0;
    let mut exit = None;
    wait_until("the later start ending", LONG_ENOUGH_TO_START, || {
        windows += visible_windows_of(program.0.id()).len();
        exit = program.0.try_wait().unwrap();
        exit.is_some()
    });
    assert!(exit.unwrap().success());
    assert_eq!(windows, 0);
}

pub fn assert_starting_again_brings_forward(
    window: HWND,
    process: u32,
    start_again: impl Fn() -> Running,
) {
    let _ = unsafe { ShowWindow(window, SW_MINIMIZE) };
    wait_until("minimizing", LONG_ENOUGH_TO_COME_FORWARD, || unsafe {
        IsIconic(window).as_bool()
    });

    assert_ends_without_a_window(start_again());

    wait_until(
        "the first window coming forward",
        LONG_ENOUGH_TO_COME_FORWARD,
        || unsafe { !IsIconic(window).as_bool() && GetForegroundWindow() == window },
    );
    assert_eq!(visible_windows_of(process), [window]);
}
