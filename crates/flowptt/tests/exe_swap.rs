use std::fs;
use std::io::{self, Read};
use std::ops::ControlFlow;
use std::path::Path;

use flowptt::exe_swap::{ExeSwap, Licences, name_before_a_swap};
use semver::Version;
use tempfile::TempDir;

const THIS: &str = "this program";
const RECORD: &str = "waiting-exe.toml";
const SHA256_OF_NEWER: &str = "804f51f71254c4081e37e7c887073560f4a6fa6cdad202e9ac67e032c43ed1e1";
const SHA256_OF_NOT_A_PROGRAM: &str =
    "677c93aa613cf4ca6ad3b1083a7bbec27e691668a5eecb02e08a93ff55049589";

struct Computer {
    programs: TempDir,
    app_data: TempDir,
}

impl Computer {
    fn with(files: &[(&str, &str)]) -> Self {
        let computer = Self {
            programs: tempfile::tempdir().unwrap(),
            app_data: tempfile::tempdir().unwrap(),
        };
        computer.put("flowptt.exe", THIS);
        for (name, content) in files {
            computer.put(name, content);
        }
        computer
    }

    fn put(&self, name: &str, content: &str) {
        fs::write(self.programs.path().join(name), content).unwrap();
    }

    fn and_the_record(self, version: &str, sha256: &str) -> Self {
        let record = format!("version = \"{version}\"\nsha256 = \"{sha256}\"\n");
        fs::write(self.app_data.path().join(RECORD), record).unwrap();
        self
    }

    fn has_a_record(&self) -> bool {
        self.app_data.path().join(RECORD).exists()
    }

    fn swap(&self, version: &str) -> ExeSwap {
        ExeSwap::new(
            self.programs.path().join("flowptt.exe"),
            version.parse().unwrap(),
            self.app_data.path().join(RECORD),
        )
    }

    fn keep_waiting(&self, version: &str, exe: &str, licences: &[(&str, &str)]) {
        let version = version.parse().unwrap();
        self.swap("0.3.0")
            .keep_waiting(&version, licences_of(licences), exe.as_bytes())
            .unwrap();
    }

    fn assert_files(&self, expected: &[(&str, &str)]) {
        let expected: Vec<_> = expected
            .iter()
            .map(|(name, content)| (name.to_string(), content.to_string()))
            .collect();
        assert_eq!(files_in(self.programs.path()), expected);
    }

    fn assert_keeps_this_version(&self, files: &[(&str, &str)]) {
        let start = self.swap("0.3.0").before_a_window_opens();
        assert_eq!(start, ControlFlow::Continue(()));
        self.assert_files(files);
        self.swap("0.3.0").when_the_program_ends();
        self.assert_files(files);
    }
}

fn licences_of(licences: &[(&str, &str)]) -> Licences {
    licences
        .iter()
        .map(|(name, text)| (name.to_string(), text.to_string()))
        .collect()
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

#[test]
fn a_newer_exe_that_matches_its_record_takes_the_name_when_the_program_ends() {
    let computer = Computer::with(&[("flowptt.0.4.0.waiting.exe", "newer")])
        .and_the_record("0.4.0", SHA256_OF_NEWER);

    computer.swap("0.3.0").when_the_program_ends();

    computer.assert_files(&[("flowptt.exe", "newer"), ("flowptt.old.exe", THIS)]);
    assert!(!computer.has_a_record());
}

#[test]
fn a_newer_exe_without_a_record_never_takes_the_name() {
    let files = [
        ("flowptt.0.4.0.waiting.exe", "newer"),
        ("flowptt.exe", THIS),
    ];

    Computer::with(&files).assert_keeps_this_version(&files);
}

#[test]
fn a_newer_exe_that_differs_from_its_record_never_takes_the_name() {
    let files = [
        ("flowptt.0.4.0.waiting.exe", "something else"),
        ("flowptt.exe", THIS),
    ];

    Computer::with(&files)
        .and_the_record("0.4.0", SHA256_OF_NEWER)
        .assert_keeps_this_version(&files);
}

#[test]
fn a_newer_exe_recorded_as_another_version_never_takes_the_name() {
    let files = [
        ("flowptt.0.4.0.waiting.exe", "newer"),
        ("flowptt.exe", THIS),
    ];

    Computer::with(&files)
        .and_the_record("0.5.0", SHA256_OF_NEWER)
        .assert_keeps_this_version(&files);
}

#[test]
fn a_record_that_cannot_be_read_keeps_this_version() {
    let files = [
        ("flowptt.0.4.0.waiting.exe", "newer"),
        ("flowptt.exe", THIS),
    ];

    Computer::with(&files)
        .and_the_record("0.4.0\nbroken", SHA256_OF_NEWER)
        .assert_keeps_this_version(&files);
}

#[test]
fn an_even_newer_exe_without_a_record_does_not_hold_back_the_recorded_one() {
    let computer = Computer::with(&[
        ("flowptt.0.10.0.waiting.exe", "saved by a browser"),
        ("flowptt.0.4.0.waiting.exe", "newer"),
    ])
    .and_the_record("0.4.0", SHA256_OF_NEWER);

    computer.swap("0.3.0").when_the_program_ends();

    computer.assert_files(&[
        ("flowptt.0.10.0.waiting.exe", "saved by a browser"),
        ("flowptt.exe", "newer"),
        ("flowptt.old.exe", THIS),
    ]);
}

#[test]
fn an_exe_that_is_not_newer_never_takes_the_name() {
    for version in ["0.4.0", "0.10.0"] {
        let files = [
            ("flowptt.0.4.0.waiting.exe", "newer"),
            ("flowptt.exe", THIS),
        ];
        let computer = Computer::with(&files).and_the_record("0.4.0", SHA256_OF_NEWER);

        computer.swap(version).when_the_program_ends();

        computer.assert_files(&files);
    }
}

#[test]
fn starting_deletes_the_old_exe_and_those_that_are_not_newer_with_their_record() {
    let computer = Computer::with(&[
        ("flowptt.0.2.0.waiting.exe", "older"),
        ("flowptt.0.4.0.waiting.exe", "newer"),
        ("flowptt.old.exe", "replaced last time"),
    ])
    .and_the_record("0.4.0", SHA256_OF_NEWER);

    let start = computer.swap("0.4.0").before_a_window_opens();

    assert_eq!(start, ControlFlow::Continue(()));
    computer.assert_files(&[("flowptt.exe", THIS)]);
    assert!(!computer.has_a_record());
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

    Computer::with(&files).assert_keeps_this_version(&files);
}

#[test]
fn a_newer_exe_that_cannot_start_is_put_back_and_not_tried_again_by_this_program() {
    let files = [
        ("flowptt.0.4.0.waiting.exe", "not a program"),
        ("flowptt.exe", THIS),
    ];
    let computer = Computer::with(&files).and_the_record("0.4.0", SHA256_OF_NOT_A_PROGRAM);
    let mut swap = computer.swap("0.3.0");

    assert_eq!(swap.before_a_window_opens(), ControlFlow::Continue(()));
    computer.assert_files(&files);
    swap.when_the_program_ends();
    computer.assert_files(&files);
    assert!(computer.has_a_record());
}

#[test]
fn an_exe_kept_to_wait_takes_the_name_when_the_program_ends() {
    let computer = Computer::with(&[]);
    let swap = computer.swap("0.3.0");

    computer.keep_waiting("0.4.0", "newer", &[]);

    computer.assert_files(&[
        ("flowptt.0.4.0.waiting.exe", "newer"),
        ("flowptt.exe", THIS),
    ]);
    swap.when_the_program_ends();
    computer.assert_files(&[("flowptt.exe", "newer"), ("flowptt.old.exe", THIS)]);
}

struct BreaksOff<'a>(&'a [u8]);

impl Read for BreaksOff<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self.0.read(buffer)? {
            0 => Err(io::ErrorKind::InvalidData.into()),
            read => Ok(read),
        }
    }
}

#[test]
fn an_exe_that_breaks_off_leaves_nothing_behind() {
    let computer = Computer::with(&[]);

    let kept = computer.swap("0.3.0").keep_waiting(
        &Version::new(0, 4, 0),
        Licences::new(),
        BreaksOff(b"new"),
    );

    assert_eq!(kept.unwrap_err().kind(), io::ErrorKind::InvalidData);
    computer.assert_files(&[("flowptt.exe", THIS)]);
    assert!(!computer.has_a_record());
}

#[test]
fn an_exe_that_cannot_be_recorded_leaves_nothing_behind() {
    let computer = Computer::with(&[]);
    fs::create_dir(computer.app_data.path().join(RECORD)).unwrap();

    let kept = computer.swap("0.3.0").keep_waiting(
        &Version::new(0, 4, 0),
        Licences::new(),
        "newer".as_bytes(),
    );

    assert!(kept.is_err());
    computer.assert_files(&[("flowptt.exe", THIS)]);
}

#[test]
fn licences_change_together_with_the_exe() {
    let computer = Computer::with(&[
        ("LICENSE-APACHE", "Apache of this version"),
        ("LICENSE-MIT", "MIT of this version"),
    ]);
    let third_parties = "\r\n更紗等寬黑體 \"TC\"\r\n\n\\ \t\n";
    computer.keep_waiting(
        "0.4.0",
        "newer",
        &[
            ("LICENSE-MIT", "newer MIT"),
            ("THIRD-PARTY-LICENSES.txt", third_parties),
        ],
    );
    computer.assert_files(&[
        ("LICENSE-APACHE", "Apache of this version"),
        ("LICENSE-MIT", "MIT of this version"),
        ("flowptt.0.4.0.waiting.exe", "newer"),
        ("flowptt.exe", THIS),
    ]);

    computer.swap("0.3.0").when_the_program_ends();

    computer.assert_files(&[
        ("LICENSE-APACHE", "Apache of this version"),
        ("LICENSE-MIT", "newer MIT"),
        ("THIRD-PARTY-LICENSES.txt", third_parties),
        ("flowptt.exe", "newer"),
        ("flowptt.old.exe", THIS),
    ]);
}

#[test]
fn licences_stay_with_the_exe_that_stays() {
    let computer = Computer::with(&[("LICENSE-MIT", "MIT of this version")]);
    computer.keep_waiting("0.4.0", "not a program", &[("LICENSE-MIT", "newer MIT")]);

    assert!(!computer.swap("0.3.0").swap_and_start_again());

    computer.assert_files(&[
        ("LICENSE-MIT", "MIT of this version"),
        ("flowptt.0.4.0.waiting.exe", "not a program"),
        ("flowptt.exe", THIS),
    ]);
}

#[test]
fn a_licence_that_cannot_be_replaced_does_not_hold_back_the_exe() {
    let computer = Computer::with(&[]);
    let in_the_way = computer.programs.path().join("LICENSE-MIT");
    fs::create_dir(&in_the_way).unwrap();
    computer.keep_waiting("0.4.0", "newer", &[("LICENSE-MIT", "newer MIT")]);

    computer.swap("0.3.0").when_the_program_ends();

    fs::remove_dir(&in_the_way).unwrap();
    computer.assert_files(&[("flowptt.exe", "newer"), ("flowptt.old.exe", THIS)]);
}

#[test]
fn only_the_last_one_kept_is_left_waiting() {
    for (first, last) in [("0.4.0", "0.5.0"), ("0.5.0", "0.4.0")] {
        let saved_by_a_browser = ("flowptt.9.0.0.waiting.exe", "saved by a browser");
        let computer = Computer::with(&[saved_by_a_browser]);
        computer.keep_waiting(first, "first", &[]);

        computer.keep_waiting(last, "last", &[]);

        computer.assert_files(&[
            (&format!("flowptt.{last}.waiting.exe"), "last"),
            saved_by_a_browser,
            ("flowptt.exe", THIS),
        ]);
        let swap = computer.swap("0.3.0");
        assert!(swap.is_waiting(&last.parse().unwrap()));
        assert!(!swap.is_waiting(&first.parse().unwrap()));
    }
}

#[test]
fn one_that_cannot_take_its_place_leaves_the_earlier_one_waiting() {
    let computer = Computer::with(&[("LICENSE-MIT", "MIT of this version")]);
    computer.keep_waiting("0.4.0", "newer", &[("LICENSE-MIT", "newer MIT")]);
    let in_the_way = computer.programs.path().join("flowptt.0.5.0.waiting.exe");
    fs::create_dir(&in_the_way).unwrap();

    let kept = computer.swap("0.3.0").keep_waiting(
        &Version::new(0, 5, 0),
        licences_of(&[("LICENSE-MIT", "newest MIT")]),
        "newest".as_bytes(),
    );

    assert!(kept.is_err());
    fs::remove_dir(&in_the_way).unwrap();
    computer.swap("0.3.0").when_the_program_ends();
    computer.assert_files(&[
        ("LICENSE-MIT", "newer MIT"),
        ("flowptt.exe", "newer"),
        ("flowptt.old.exe", THIS),
    ]);
}

#[test]
fn one_waits_only_while_it_matches_its_record() {
    let computer = Computer::with(&[]);
    let version = Version::new(0, 4, 0);
    assert!(!computer.swap("0.3.0").is_waiting(&version));
    computer.keep_waiting("0.4.0", "newer", &[]);
    assert!(computer.swap("0.3.0").is_waiting(&version));
    computer.put("flowptt.0.4.0.waiting.exe", "something else");
    assert!(!computer.swap("0.3.0").is_waiting(&version));
}

#[test]
fn making_room_deletes_what_a_crash_left_half_written() {
    let computer = Computer::with(&[
        ("flowptt.0.4.0.waiting.exe.part", "half"),
        ("flowptt.0.5.0.waiting.exe.part", "half"),
        ("flowptt.mine.waiting.exe.part", "no version"),
    ]);

    computer
        .swap("0.3.0")
        .make_room_for(&Version::new(0, 5, 0))
        .unwrap();

    computer.assert_files(&[
        ("flowptt.exe", THIS),
        ("flowptt.mine.waiting.exe.part", "no version"),
    ]);
}

#[test]
fn a_folder_that_takes_no_files_has_no_room() {
    let folder = tempfile::tempdir().unwrap();
    let swap = ExeSwap::new(
        folder.path().join("missing").join("flowptt.exe"),
        Version::new(0, 3, 0),
        folder.path().join(RECORD),
    );

    assert!(swap.make_room_for(&Version::new(0, 4, 0)).is_err());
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
