use std::io::{Cursor, ErrorKind, Write};
use std::sync::{Arc, Mutex};

use flowptt::exe_swap::{ExeSwap, NotSwapped, WhyNotSwapped};
use flowptt::program_update::{DownloadFailed, NoAnswer, ProgramUpdate, UpdateStatus};
use flowptt::updates_without_a_network::{UpdatesWithoutANetwork, made_up_release};
use gpui::{AppContext, Entity, TestAppContext};
use semver::Version;
use sha2::{Digest, Sha256};
use zip::{ZipWriter, write::SimpleFileOptions};

use crate::asking_github::{Answer, Asked, LATEST, github, release_with};
use crate::computer::Computer;

const FOLDER: &str = "FlowPTT-v100.0.0-windows-x64";
const ZIP: &str = "https://github.com/crytropy/FlowPTT/releases/download/v100.0.0/FlowPTT-v100.0.0-windows-x64.zip";
const STORED_AT: &str =
    "https://release-assets.githubusercontent.com/github-production-release-asset/1?sig=secret";
const NEWER: UpdateStatus = UpdateStatus::Downloaded(Version::new(100, 0, 0));
const CENTRAL_HEADER: &[u8] = b"PK\x01\x02";
const SIZE_IN_THE_CENTRAL_HEADER: usize = 24;

fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

pub(crate) fn release_zip(version: &str, exe: &[u8]) -> Vec<u8> {
    let inside = |name: &str| format!("FlowPTT-v{version}-windows-x64/{name}");
    zip_of(&[
        (&inside("flowptt.exe"), exe),
        (&inside("LICENSE-APACHE"), b"newer Apache"),
        (&inside("LICENSE-MIT"), b"newer MIT"),
        (
            &inside("THIRD-PARTY-LICENSES.txt"),
            "更紗等寬黑體\r\n".as_bytes(),
        ),
    ])
}

fn zip_that_says_its_exe_takes(bytes: u32) -> Vec<u8> {
    let mut zip = zip_of(&[(&format!("{FOLDER}/flowptt.exe"), &[7; 5000])]);
    let header = zip
        .windows(CENTRAL_HEADER.len())
        .position(|bytes| bytes == CENTRAL_HEADER)
        .unwrap();
    let size = header + SIZE_IN_THE_CENTRAL_HEADER;
    zip[size..size + 4].copy_from_slice(&bytes.to_le_bytes());
    zip
}

fn zip_with_a_damaged_exe() -> Vec<u8> {
    let exe: Vec<u8> = (0..200_000_u32)
        .flat_map(|number| Sha256::digest(number.to_le_bytes())[..2].to_vec())
        .collect();
    let mut zip = zip_of(&[(&format!("{FOLDER}/flowptt.exe"), &exe)]);
    let near_the_end = zip.len() - 1000;
    zip[near_the_end] ^= 0xff;
    zip
}

fn sha256_of(file: &[u8]) -> String {
    let hash = Sha256::digest(file);
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn release_of(version: &str, zip: &[u8]) -> Answer {
    release_with(version, &sha256_of(zip))
}

fn update_through(
    answers: &[Answer],
    place: ExeSwap,
    cx: &mut TestAppContext,
) -> (Entity<ProgramUpdate>, Asked) {
    let (client, asked) = github(answers);
    let update = cx.new(|_| ProgramUpdate::of_a_build(true, false, client, Some(place)));
    (update, asked)
}

fn check(update: &Entity<ProgramUpdate>, cx: &mut TestAppContext) -> UpdateStatus {
    update.update(cx, |update, cx| update.check(cx));
    after_that(update, cx)
}

fn after_that(update: &Entity<ProgramUpdate>, cx: &mut TestAppContext) -> UpdateStatus {
    cx.run_until_parked();
    update.read_with(cx, |update, _| {
        let is_busy = matches!(
            update.status(),
            UpdateStatus::Checking | UpdateStatus::Downloading { .. }
        );
        assert_eq!(update.can_check(), !is_busy);
        update.status().clone()
    })
}

fn waiting(update: &Entity<ProgramUpdate>, cx: &mut TestAppContext) -> Option<Version> {
    update.read_with(cx, |update, _| update.waiting().cloned())
}

fn failed(why: DownloadFailed) -> UpdateStatus {
    UpdateStatus::DownloadFailed(Version::new(100, 0, 0), why)
}

#[gpui::test]
fn a_newer_version_is_downloaded_and_takes_the_place_of_this_one_at_the_end(
    cx: &mut TestAppContext,
) {
    let computer = Computer::of_this_build();
    let zip = release_zip("100.0.0", b"newer version");
    let answers = [
        release_of("100.0.0", &zip),
        Answer::Redirect(STORED_AT),
        Answer::File(zip),
    ];
    let (update, asked) = update_through(&answers, computer.swap_of_this_build(), cx);

    assert_eq!(check(&update, cx), NEWER);

    assert_eq!(waiting(&update, cx), Some(Version::new(100, 0, 0)));
    assert_eq!(asked.addresses(), [LATEST, ZIP, STORED_AT]);
    asked.assert_told_only_the_name_of_the_program();
    computer.assert_files(&[
        ("LICENSE-MIT", "MIT of this version"),
        ("flowptt.100.0.0.waiting.exe", "newer version"),
        ("flowptt.exe", "this version"),
    ]);
    computer.swap_of_this_build().when_the_program_ends();
    computer.assert_files(&[
        ("LICENSE-APACHE", "newer Apache"),
        ("LICENSE-MIT", "newer MIT"),
        ("THIRD-PARTY-LICENSES.txt", "更紗等寬黑體\r\n"),
        ("flowptt.exe", "newer version"),
        ("flowptt.old.exe", "this version"),
    ]);
}

#[gpui::test]
fn a_zip_without_licences_is_used_and_the_ones_here_stay(cx: &mut TestAppContext) {
    let computer = Computer::of_this_build();
    let zip = zip_of(&[(&format!("{FOLDER}/flowptt.exe"), b"newer version")]);
    let answers = [release_of("100.0.0", &zip), Answer::File(zip)];
    let (update, _) = update_through(&answers, computer.swap_of_this_build(), cx);
    assert_eq!(check(&update, cx), NEWER);
    computer.swap_of_this_build().when_the_program_ends();
    computer.assert_files(&[
        ("LICENSE-MIT", "MIT of this version"),
        ("flowptt.exe", "newer version"),
        ("flowptt.old.exe", "this version"),
    ]);
}

#[gpui::test]
fn a_download_that_fails_leaves_nothing_and_tells_why(cx: &mut TestAppContext) {
    let good = release_zip("100.0.0", b"newer version");
    let half = good[..good.len() / 2].to_vec();
    for (answer, why) in [
        (Answer::File(half.clone()), DownloadFailed::Different),
        (
            Answer::Announced(100 * 1024 * 1024 + 1),
            DownloadFailed::TooLarge,
        ),
        (Answer::Endless, DownloadFailed::TooLarge),
        (Answer::TimedOut, NoAnswer::TimedOut.into()),
        (
            Answer::BreaksOff(half.clone(), ErrorKind::TimedOut),
            NoAnswer::TimedOut.into(),
        ),
        (
            Answer::BreaksOff(half, ErrorKind::ConnectionReset),
            NoAnswer::NotReached.into(),
        ),
        (Answer::Unreachable, NoAnswer::NotReached.into()),
        (Answer::Status(404, &[]), NoAnswer::Refused.into()),
        (Answer::Status(429, &[]), NoAnswer::Limited.into()),
        (Answer::Redirect(ZIP), NoAnswer::Redirected.into()),
    ] {
        assert_fails(&good, answer, why, cx);
    }
}

#[gpui::test]
fn a_zip_without_a_usable_exe_leaves_nothing_and_tells_why(cx: &mut TestAppContext) {
    let another_name = format!("{FOLDER}/another.exe");
    for (zip, why) in [
        (b"not a zip".to_vec(), DownloadFailed::Damaged),
        (zip_of(&[(&another_name, b"newer")]), DownloadFailed::NoExe),
        (zip_of(&[("flowptt.exe", b"newer")]), DownloadFailed::NoExe),
        (release_zip("99.0.0", b"newer"), DownloadFailed::NoExe),
        (
            zip_that_says_its_exe_takes(256 * 1024 * 1024 + 1),
            DownloadFailed::TooLarge,
        ),
        (zip_that_says_its_exe_takes(4999), DownloadFailed::Damaged),
        (zip_with_a_damaged_exe(), DownloadFailed::Damaged),
    ] {
        assert_fails(&zip, Answer::File(zip.clone()), why, cx);
    }
}

fn assert_fails(zip: &[u8], answer: Answer, why: DownloadFailed, cx: &mut TestAppContext) {
    let computer = Computer::of_this_build();
    let answers = [release_of("100.0.0", zip), answer];
    let (update, _) = update_through(&answers, computer.swap_of_this_build(), cx);
    assert_eq!(check(&update, cx), failed(why));
    assert_eq!(waiting(&update, cx), None);
    computer.assert_nothing_waits();
}

#[gpui::test]
fn a_zip_on_a_host_that_is_not_listed_is_never_asked_for(cx: &mut TestAppContext) {
    let computer = Computer::of_this_build();
    let zip = release_zip("100.0.0", b"newer version");
    let answers = [
        release_of("100.0.0", &zip),
        Answer::Redirect("https://example.invalid/FlowPTT.zip"),
        Answer::File(zip),
    ];
    let (update, asked) = update_through(&answers, computer.swap_of_this_build(), cx);
    assert_eq!(check(&update, cx), failed(NoAnswer::Redirected.into()));
    assert_eq!(asked.addresses(), [LATEST, ZIP]);
    computer.assert_nothing_waits();
}

#[gpui::test]
fn nothing_is_downloaded_into_a_folder_that_takes_no_files(cx: &mut TestAppContext) {
    let computer = Computer::of_this_build();
    let zip = release_zip("100.0.0", b"newer version");
    let answers = [release_of("100.0.0", &zip), Answer::File(zip)];
    let place = computer.swap_in_a_folder_that_takes_no_files();
    let (update, asked) = update_through(&answers, place, cx);
    assert_eq!(
        check(&update, cx),
        failed(DownloadFailed::FolderNotWritable)
    );
    assert_eq!(asked.addresses(), [LATEST]);
    computer.assert_nothing_waits();
}

#[gpui::test]
fn an_even_newer_version_replaces_the_waiting_one_once_it_is_whole(cx: &mut TestAppContext) {
    let computer = Computer::of_this_build();
    let first = release_zip("100.0.0", b"newer version");
    let second = release_zip("101.0.0", b"newest version");
    let answers = [
        release_of("100.0.0", &first),
        Answer::File(first),
        release_of("101.0.0", &second),
        Answer::Unreachable,
        release_of("101.0.0", &second),
        Answer::File(second),
    ];
    let (update, _) = update_through(&answers, computer.swap_of_this_build(), cx);
    let licence = ("LICENSE-MIT", "MIT of this version");
    let this = ("flowptt.exe", "this version");
    assert_eq!(check(&update, cx), NEWER);

    let newest = Version::new(101, 0, 0);
    let unreachable = NoAnswer::NotReached.into();
    assert_eq!(
        check(&update, cx),
        UpdateStatus::DownloadFailed(newest.clone(), unreachable)
    );
    assert_eq!(waiting(&update, cx), Some(Version::new(100, 0, 0)));
    computer.assert_files(&[
        licence,
        ("flowptt.100.0.0.waiting.exe", "newer version"),
        this,
    ]);

    let downloaded = UpdateStatus::Downloaded(newest.clone());
    assert_eq!(check(&update, cx), downloaded);
    assert_eq!(waiting(&update, cx), Some(newest));
    computer.assert_files(&[
        licence,
        ("flowptt.101.0.0.waiting.exe", "newest version"),
        this,
    ]);
}

#[gpui::test]
fn a_version_that_already_waits_is_not_downloaded_again(cx: &mut TestAppContext) {
    let computer = Computer::of_this_build();
    let zip = release_zip("100.0.0", b"newer version");
    let release = release_of("100.0.0", &zip);
    let answers = [release.clone(), Answer::File(zip), release];
    let (update, asked) = update_through(&answers, computer.swap_of_this_build(), cx);
    for _ in 0..2 {
        assert_eq!(check(&update, cx), NEWER);
    }
    assert_eq!(asked.addresses(), [LATEST, ZIP, LATEST]);
}

#[gpui::test]
fn a_version_already_in_place_is_neither_downloaded_nor_offered_again(cx: &mut TestAppContext) {
    let computer = Computer::of_this_build();
    let zip = release_zip("100.0.0", b"newer version");
    let answers = [release_of("100.0.0", &zip), Answer::File(zip)];
    let (update, _) = update_through(&answers, computer.swap_of_this_build(), cx);
    check(&update, cx);
    computer.swap_of_this_build().when_the_program_ends();

    let (still_open, asked) = update_through(&answers, computer.swap_of_this_build(), cx);

    let version = Version::new(100, 0, 0);
    assert_eq!(
        check(&still_open, cx),
        UpdateStatus::AlreadyInPlace(version)
    );
    assert_eq!(waiting(&still_open, cx), None);
    assert_eq!(asked.addresses(), [LATEST]);
}

#[gpui::test]
fn a_version_this_run_could_not_swap_in_is_neither_downloaded_nor_offered(cx: &mut TestAppContext) {
    let (version, even_newer) = (Version::new(100, 0, 0), Version::new(101, 0, 0));
    let source = UpdatesWithoutANetwork::default();
    let not_swapped = NotSwapped {
        version: version.clone(),
        why: WhyNotSwapped::DidNotStart,
    };
    let update = cx.new(|_| {
        ProgramUpdate::found_through(source.clone()).after_not_swapping(Some(not_swapped))
    });
    source.answer(Ok(Some(made_up_release(version.clone()))));

    assert_eq!(check(&update, cx), UpdateStatus::CannotSwapIn(version));

    assert_eq!(waiting(&update, cx), None);
    assert!(source.downloads().is_empty());
    source.answer(Ok(Some(made_up_release(even_newer.clone()))));
    source.download_ends(Ok(()));
    check(&update, cx);
    assert_eq!(waiting(&update, cx), Some(even_newer));
}

#[gpui::test]
fn a_stopped_download_leaves_nothing_and_can_be_started_again(cx: &mut TestAppContext) {
    let computer = Computer::of_this_build();
    let zip = release_zip("100.0.0", b"newer version");
    let answers = [
        release_of("100.0.0", &zip),
        Answer::Stalls(zip[..zip.len() / 4].to_vec(), zip.len() as u64),
        release_of("100.0.0", &zip),
        Answer::File(zip),
    ];
    let (update, _) = update_through(&answers, computer.swap_of_this_build(), cx);
    let UpdateStatus::Downloading { version, percent } = check(&update, cx) else {
        panic!("it did not start");
    };
    assert_eq!(version, Version::new(100, 0, 0));
    assert!(matches!(percent, Some(20..=25)), "{percent:?}");

    update.update(cx, |update, _| update.stop());

    assert_eq!(after_that(&update, cx), UpdateStatus::NotChecked);
    computer.assert_nothing_waits();
    assert_eq!(check(&update, cx), NEWER);
}

#[gpui::test]
fn a_check_stopped_before_its_answer_downloads_nothing(cx: &mut TestAppContext) {
    let source = UpdatesWithoutANetwork::default();
    let update = cx.new(|_| ProgramUpdate::found_through(source.clone()));
    update.update(cx, |update, _| update.stop());
    assert_eq!(check(&update, cx), UpdateStatus::Checking);
    update.update(cx, |update, _| update.stop());
    source.answer(Ok(Some(made_up_release(Version::new(100, 0, 0)))));
    assert_eq!(after_that(&update, cx), UpdateStatus::NotChecked);
    assert!(source.downloads().is_empty());
}

#[gpui::test]
fn what_already_waits_is_told_after_a_stop_or_a_check_that_finds_nothing(cx: &mut TestAppContext) {
    let source = UpdatesWithoutANetwork::default();
    let update = cx.new(|_| ProgramUpdate::found_through(source.clone()));
    source.answer(Ok(Some(made_up_release(Version::new(100, 0, 0)))));
    source.download_ends(Ok(()));
    assert_eq!(check(&update, cx), NEWER);

    source.answer(Ok(Some(made_up_release(Version::new(101, 0, 0)))));
    check(&update, cx);
    assert_eq!(waiting(&update, cx), Some(Version::new(100, 0, 0)));
    update.update(cx, |update, _| update.stop());
    assert_eq!(after_that(&update, cx), NEWER);

    source.answer(Ok(None));
    assert_eq!(check(&update, cx), NEWER);
}

#[gpui::test]
fn progress_is_told_in_whole_percents(cx: &mut TestAppContext) {
    let source = UpdatesWithoutANetwork::default();
    let update = cx.new(|_| ProgramUpdate::found_through(source.clone()));
    source.answer(Ok(Some(made_up_release(Version::new(100, 0, 0)))));
    check(&update, cx);
    let times_told = Arc::new(Mutex::new(0));
    let told = times_told.clone();
    cx.update(|cx| {
        cx.observe(&update, move |_, _| *told.lock().unwrap() += 1)
            .detach();
    });
    for (read, whole, expected, times) in [
        (0, None, None, 0),
        (0, Some(0), None, 0),
        (0, Some(3000), Some(0), 1),
        (29, Some(3000), Some(0), 1),
        (1000, Some(3000), Some(33), 2),
        (3000, Some(3000), Some(100), 3),
        (4000, Some(3000), Some(100), 3),
    ] {
        source.download_reaches(read, whole);
        let expected = UpdateStatus::Downloading {
            version: Version::new(100, 0, 0),
            percent: expected,
        };
        assert_eq!(after_that(&update, cx), expected);
        assert_eq!(*times_told.lock().unwrap(), times);
    }
}
