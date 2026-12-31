#![cfg(windows)]

mod flowptt_on_the_desktop;

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

use flowptt::launch::LaunchMode;
use flowptt::single_instance::names_of;
use tempfile::TempDir;

use flowptt_on_the_desktop::{
    Running, assert_ends_by_itself, assert_nobody_is_using_the_connected_program,
    assert_starting_again_brings_forward, close, folder_listing_only_an_unreachable_site,
    one_at_a_time, visible_windows_of, window_of,
};

const WHERE_THE_PE_HEADER_IS_WRITTEN: usize = 0x3c;
const PE_SIGNATURE: &[u8] = b"PE\0\0";
const FROM_THE_PE_HEADER_TO_THE_SUBSYSTEM: usize = 24 + 68;
const PROGRAM_WITHOUT_A_CONSOLE: u16 = 2;

fn start_the_fake_page() -> Running {
    Running(
        Command::new(env!("CARGO_BIN_EXE_flowptt"))
            .args(["--fake-page", "--steady-cursor"])
            .spawn()
            .unwrap(),
    )
}

fn start_connecting(app_data: &TempDir) -> Running {
    flowptt_on_the_desktop::start_connecting(
        Path::new(env!("CARGO_BIN_EXE_flowptt")),
        app_data.path(),
        &[],
    )
}

#[test]
fn starting_again_and_again_brings_the_first_window_forward_instead_of_opening_another() {
    let _desktop = one_at_a_time();
    let first = start_the_fake_page();
    let window = window_of(&first);

    for _ in 0..3 {
        assert_starting_again_brings_forward(window, first.0.id(), start_the_fake_page);
    }
}

#[test]
fn closing_the_window_ends_the_program_and_the_next_start_opens_a_new_one() {
    let _desktop = one_at_a_time();
    let first = start_the_fake_page();
    close(window_of(&first));
    let second = start_the_fake_page();

    assert_ends_by_itself(first);
    let window = window_of(&second);
    assert_starting_again_brings_forward(window, second.0.id(), start_the_fake_page);
}

#[test]
fn starting_the_connected_program_again_opens_no_second_window() {
    let _desktop = one_at_a_time();
    assert_nobody_is_using_the_connected_program();
    let app_data = folder_listing_only_an_unreachable_site();
    let first = start_connecting(&app_data);
    let window = window_of(&first);

    assert_starting_again_brings_forward(window, first.0.id(), || start_connecting(&app_data));
}

#[test]
fn a_fake_page_opens_beside_the_connected_window() {
    let _desktop = one_at_a_time();
    assert_nobody_is_using_the_connected_program();
    let app_data = folder_listing_only_an_unreachable_site();
    let connected = start_connecting(&app_data);
    let window = window_of(&connected);

    let fake_page = start_the_fake_page();

    window_of(&fake_page);
    assert_eq!(visible_windows_of(connected.0.id()), [window]);
}

fn squat_on_the_fake_page_door() -> Running {
    let names = names_of(LaunchMode::FakePage.instance_name()).unwrap();
    let pipe = names.pipe.strip_prefix(r"\\.\pipe\").unwrap();
    let script = format!(
        "$m = New-Object System.Threading.Mutex($false, '{}')\n\
         $p = New-Object System.IO.Pipes.NamedPipeServerStream('{pipe}', 'InOut', 1)\n\
         'ready'\n\
         $p.WaitForConnection()\n\
         Start-Sleep 60",
        names.mutex
    );
    let mut squatter = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = String::new();
    BufReader::new(squatter.stdout.as_mut().unwrap())
        .read_line(&mut said)
        .unwrap();
    assert_eq!(said.trim(), "ready");
    Running(squatter)
}

#[test]
fn a_door_held_by_another_program_does_not_keep_the_window_from_opening() {
    let _desktop = one_at_a_time();
    let _squatter = squat_on_the_fake_page_door();

    let started = start_the_fake_page();

    window_of(&started);
}

#[test]
fn starting_the_program_opens_no_console_window_beside_it() {
    let program = std::fs::read(env!("CARGO_BIN_EXE_flowptt")).unwrap();
    let position = program[WHERE_THE_PE_HEADER_IS_WRITTEN..]
        .first_chunk()
        .unwrap();
    let header = &program[u32::from_le_bytes(*position) as usize..];
    assert!(header.starts_with(PE_SIGNATURE));
    let subsystem = header[FROM_THE_PE_HEADER_TO_THE_SUBSYSTEM..]
        .first_chunk()
        .unwrap();
    assert_eq!(u16::from_le_bytes(*subsystem), PROGRAM_WITHOUT_A_CONSOLE);
}
