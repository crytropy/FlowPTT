use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use flowptt::exe_swap::ExeSwap;
use tempfile::TempDir;

pub const THIS: &str = "this version";

pub struct Computer {
    programs: TempDir,
    app_data: TempDir,
}

impl Computer {
    pub fn with(files: &[(&str, &str)]) -> Self {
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

    pub fn path_of(&self, name: &str) -> PathBuf {
        self.programs.path().join(name)
    }

    pub fn record(&self) -> PathBuf {
        self.app_data.path().join("waiting-exe.toml")
    }

    pub fn put(&self, name: &str, content: &str) {
        fs::write(self.path_of(name), content).unwrap();
    }

    pub fn swap(&self, version: &str) -> ExeSwap {
        ExeSwap::new(
            self.path_of("flowptt.exe"),
            version.parse().unwrap(),
            self.record(),
        )
    }

    pub fn assert_files(&self, expected: &[(&str, &str)]) {
        let files: BTreeMap<_, _> = fs::read_dir(self.programs.path())
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                (
                    entry.file_name().into_string().unwrap(),
                    fs::read_to_string(entry.path()).unwrap(),
                )
            })
            .collect();
        let expected = expected
            .iter()
            .map(|(name, content)| (name.to_string(), content.to_string()));
        assert_eq!(files, expected.collect());
    }
}
