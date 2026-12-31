use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use flowptt::exe_swap::ExeSwap;
use flowptt::this_build;
use tempfile::TempDir;

const RECORD: &str = "waiting-exe.toml";

pub(crate) struct Computer {
    programs: TempDir,
    app_data: TempDir,
}

impl Computer {
    pub(crate) fn new() -> Self {
        let computer = Self {
            programs: tempfile::tempdir().unwrap(),
            app_data: tempfile::tempdir().unwrap(),
        };
        computer.put("flowptt.exe", "this version");
        computer.put("LICENSE-MIT", "MIT of this version");
        computer
    }

    fn put(&self, name: &str, content: &str) {
        fs::write(self.programs.path().join(name), content).unwrap();
    }

    pub(crate) fn swap(&self) -> ExeSwap {
        self.swap_of(self.programs.path().join("flowptt.exe"))
    }

    pub(crate) fn swap_in_a_folder_that_takes_no_files(&self) -> ExeSwap {
        self.swap_of(self.programs.path().join("missing").join("flowptt.exe"))
    }

    fn swap_of(&self, exe: PathBuf) -> ExeSwap {
        ExeSwap::new(
            exe,
            this_build::version(),
            self.app_data.path().join(RECORD),
        )
    }

    pub(crate) fn assert_files(&self, expected: &[(&str, &str)]) {
        let files: BTreeMap<_, _> = fs::read_dir(self.programs.path())
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                let content = fs::read(entry.path()).unwrap();
                (
                    entry.file_name().into_string().unwrap(),
                    String::from_utf8_lossy(&content).into_owned(),
                )
            })
            .collect();
        let expected = expected.iter();
        let expected: BTreeMap<_, _> = expected
            .map(|(name, content)| (name.to_string(), content.to_string()))
            .collect();
        assert_eq!(files, expected);
    }

    pub(crate) fn assert_nothing_waits(&self) {
        self.assert_files(&[
            ("flowptt.exe", "this version"),
            ("LICENSE-MIT", "MIT of this version"),
        ]);
        let left = fs::read_dir(self.app_data.path()).unwrap().count();
        assert_eq!(left, 0, "something is left beside the settings");
    }
}
