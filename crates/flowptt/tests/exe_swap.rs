use std::fs;
use std::ops::ControlFlow;
use std::path::Path;

use flowptt::exe_swap::{ExeSwap, name_before_a_swap};
use tempfile::TempDir;

const THIS: &str = "this program";

fn folder_with(files: &[(&str, &str)]) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("flowptt.exe"), THIS).unwrap();
    for (name, content) in files {
        fs::write(folder.path().join(name), content).unwrap();
    }
    folder
}

fn swap_in(folder: &TempDir, version: &str) -> ExeSwap {
    ExeSwap::new(folder.path().join("flowptt.exe"), version.parse().unwrap())
}

fn files_in(folder: &Path) -> Vec<(String, String)> {
    let mut files: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            (
                entry.file_name().into_string().unwrap(),
                fs::read_to_string(entry.path()).unwrap(),
            )
        })
        .collect();
    files.sort();
    files
}

fn assert_files(folder: &TempDir, expected: &[(&str, &str)]) {
    let expected: Vec<_> = expected
        .iter()
        .map(|(name, content)| (name.to_string(), content.to_string()))
        .collect();
    assert_eq!(files_in(folder.path()), expected);
}

#[test]
fn a_newer_exe_takes_the_name_when_the_program_ends() {
    let folder = folder_with(&[("flowptt.0.4.0.waiting.exe", "newer")]);

    swap_in(&folder, "0.3.0").when_the_program_ends();

    assert_files(
        &folder,
        &[("flowptt.exe", "newer"), ("flowptt.old.exe", THIS)],
    );
}

#[test]
fn the_newest_of_several_waiting_takes_the_name() {
    let folder = folder_with(&[
        ("flowptt.0.9.0.waiting.exe", "newer"),
        ("flowptt.0.10.0.waiting.exe", "newest"),
    ]);

    swap_in(&folder, "0.3.0").when_the_program_ends();

    assert_files(
        &folder,
        &[
            ("flowptt.0.9.0.waiting.exe", "newer"),
            ("flowptt.exe", "newest"),
            ("flowptt.old.exe", THIS),
        ],
    );
}

#[test]
fn an_exe_that_is_not_newer_never_takes_the_name() {
    let files = [
        ("flowptt.0.2.0.waiting.exe", "older"),
        ("flowptt.0.3.0.waiting.exe", "the same"),
        ("flowptt.exe", THIS),
    ];
    let folder = folder_with(&files);

    swap_in(&folder, "0.3.0").when_the_program_ends();

    assert_files(&folder, &files);
}

#[test]
fn starting_deletes_the_old_exe_and_those_that_are_not_newer() {
    let folder = folder_with(&[
        ("flowptt.0.2.0.waiting.exe", "older"),
        ("flowptt.0.3.0.waiting.exe", "the same"),
        ("flowptt.old.exe", "replaced last time"),
    ]);

    let start = swap_in(&folder, "0.3.0").before_a_window_opens();

    assert_eq!(start, ControlFlow::Continue(()));
    assert_files(&folder, &[("flowptt.exe", THIS)]);
}

#[test]
fn files_with_other_names_are_left_alone() {
    let files = [
        ("flowptt-9.0.0.exe", "downloaded by hand"),
        ("flowptt.0.1.0.waiting.exe.part", "being written"),
        ("flowptt.9.0.0.waiting.exe.part", "being written"),
        ("flowptt.exe", THIS),
        ("flowptt.new.waiting.exe", "no version"),
        ("flowptt.waiting.exe", "no version"),
        ("other.0.1.0.waiting.exe", "another program"),
        ("other.9.0.0.waiting.exe", "another program"),
        ("other.old.exe", "another program"),
    ];
    let folder = folder_with(&files);

    let start = swap_in(&folder, "0.3.0").before_a_window_opens();
    swap_in(&folder, "0.3.0").when_the_program_ends();

    assert_eq!(start, ControlFlow::Continue(()));
    assert_files(&folder, &files);
}

#[test]
fn a_newer_exe_that_cannot_start_is_put_back_and_not_tried_again_by_this_program() {
    let files = [
        ("flowptt.0.4.0.waiting.exe", "not a program"),
        ("flowptt.exe", THIS),
    ];
    let folder = folder_with(&files);
    let mut swap = swap_in(&folder, "0.3.0");

    assert_eq!(swap.before_a_window_opens(), ControlFlow::Continue(()));
    assert_files(&folder, &files);
    swap.when_the_program_ends();
    assert_files(&folder, &files);
}

#[test]
fn a_file_waiting_under_the_name_it_gives_out_takes_the_name() {
    let folder = folder_with(&[]);
    let swap = swap_in(&folder, "0.3.0");
    let waiting = swap.waiting(&"0.4.0".parse().unwrap());
    assert_eq!(waiting, folder.path().join("flowptt.0.4.0.waiting.exe"));
    fs::write(waiting, "newer").unwrap();

    swap.when_the_program_ends();

    assert_files(
        &folder,
        &[("flowptt.exe", "newer"), ("flowptt.old.exe", THIS)],
    );
}

#[test]
fn a_program_renamed_by_a_swap_is_known_by_the_name_it_had() {
    assert_eq!(
        name_before_a_swap(r"c:\tools\flowptt.old.exe"),
        r"c:\tools\flowptt.exe"
    );
    assert_eq!(
        name_before_a_swap(r"c:\tools\flowptt.exe"),
        r"c:\tools\flowptt.exe"
    );
}
