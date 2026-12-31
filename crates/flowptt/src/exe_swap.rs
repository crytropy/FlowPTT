use std::fs::{self, File, read_dir, remove_file, rename};
use std::io::{self, Read, Write};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{app_data, this_build};

const RECORD_FILE: &str = "waiting-exe.toml";

const LONGEST_WAIT_FOR_A_FILE_IN_USE: Duration = Duration::from_secs(5);
const PAUSE_BETWEEN_TRIES: Duration = Duration::from_millis(50);

pub struct ExeSwap {
    exe: PathBuf,
    version: Version,
    record: PathBuf,
    did_not_start: Option<Version>,
}

#[derive(Serialize, Deserialize)]
struct Record {
    version: String,
    sha256: String,
}

impl ExeSwap {
    pub fn of_this_program() -> Option<Self> {
        if !(cfg!(windows) && this_build::is_published()) {
            return None;
        }
        match std::env::current_exe() {
            Ok(exe) => Some(Self::new(
                exe,
                this_build::VERSION.parse().ok()?,
                app_data::file(RECORD_FILE)?,
            )),
            Err(error) => {
                tracing::error!("could not tell where this program is: {error}");
                None
            }
        }
    }

    pub fn new(exe: PathBuf, version: Version, record: PathBuf) -> Self {
        Self {
            exe,
            version,
            record,
            did_not_start: None,
        }
    }

    pub fn keep_waiting(&self, version: &Version, exe: impl Read) -> io::Result<()> {
        let waiting = self.waiting(version);
        let unfinished = waiting.with_added_extension("part");
        let kept = write_and_hash(exe, &unfinished)
            .and_then(|sha256| self.write_record(version, sha256))
            .and_then(|()| rename(&unfinished, &waiting));
        if kept.is_err()
            && let Err(error) = delete(&unfinished)
        {
            tracing::warn!("could not delete the unfinished {version}: {error}");
        }
        kept
    }

    pub fn before_a_window_opens(&mut self) -> ControlFlow<()> {
        let old_is_in_use = delete(&self.old()).is_err();
        let waiting = self.waiting_versions();
        for version in waiting.iter().filter(|waiting| **waiting <= self.version) {
            if let Err(error) = delete(&self.waiting(version)) {
                tracing::warn!("could not delete the waiting {version}: {error}");
            }
        }
        if waiting.iter().any(|waiting| *waiting <= self.version) {
            self.forget_a_record_no_longer_needed();
        }
        if waiting.iter().any(|waiting| *waiting > self.version) && self.swap_and_start_again() {
            return ControlFlow::Break(());
        }
        if old_is_in_use {
            self.delete_the_old_one_once_it_ends();
        }
        ControlFlow::Continue(())
    }

    pub fn when_the_program_ends(&self) {
        if self.swap().is_some() {
            self.forget_the_record();
        }
    }

    pub fn swap_and_start_again(&mut self) -> bool {
        let Some(version) = self.swap() else {
            return false;
        };
        let Err(error) = start(&self.exe) else {
            self.forget_the_record();
            return true;
        };
        tracing::error!("could not start {version}, so this version stays: {error}");
        if let Err(error) = rename(&self.exe, self.waiting(&version)).and_then(|()| self.put_back())
        {
            tracing::error!("could not put this version back: {error}");
        }
        self.did_not_start = Some(version);
        false
    }

    fn swap(&self) -> Option<Version> {
        let newer: Vec<_> = self
            .waiting_versions()
            .into_iter()
            .filter(|waiting| *waiting > self.version)
            .filter(|waiting| Some(waiting) != self.did_not_start.as_ref())
            .collect();
        if newer.is_empty() {
            return None;
        }
        let recorded = self
            .matching_the_record(newer)
            .inspect_err(|error| {
                tracing::warn!("a newer version waits but this version stays: {error}")
            })
            .ok()?;
        if let Err(error) = rename(&self.exe, self.old()) {
            tracing::error!("could not make room for {recorded}, so this version stays: {error}");
            return None;
        }
        if let Err(error) = rename(self.waiting(&recorded), &self.exe) {
            tracing::error!("could not put {recorded} in place, so this version stays: {error}");
            if let Err(error) = self.put_back() {
                tracing::error!("could not put this version back: {error}");
            }
            return None;
        }
        tracing::info!("replaced {} by {recorded}", self.version);
        Some(recorded)
    }

    fn matching_the_record(&self, newer: Vec<Version>) -> io::Result<Version> {
        let record = self.read_record()?;
        let recorded = newer
            .into_iter()
            .find(|version| version.to_string() == record.version)
            .ok_or_else(|| io::Error::other("the record is for another version"))?;
        if sha256_of(&self.waiting(&recorded))? == record.sha256 {
            Ok(recorded)
        } else {
            Err(io::Error::other("it differs from its record"))
        }
    }

    fn read_record(&self) -> io::Result<Record> {
        let text = fs::read_to_string(&self.record)
            .map_err(|error| io::Error::new(error.kind(), format!("no record: {error}")))?;
        toml::from_str(&text).map_err(|_| io::Error::other("the record cannot be read"))
    }

    fn write_record(&self, version: &Version, sha256: String) -> io::Result<()> {
        let record = Record {
            version: version.to_string(),
            sha256,
        };
        if let Some(folder) = self.record.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(
            &self.record,
            toml::to_string(&record).map_err(io::Error::other)?,
        )
    }

    fn forget_a_record_no_longer_needed(&self) {
        let recorded = self.read_record().ok().map(|record| record.version.parse());
        if let Some(Ok(recorded)) = recorded
            && self.version >= recorded
        {
            self.forget_the_record();
        }
    }

    fn forget_the_record(&self) {
        if let Err(error) = delete(&self.record) {
            tracing::warn!("could not delete the record of the waiting version: {error}");
        }
    }

    fn put_back(&self) -> io::Result<()> {
        keep_trying(|| rename(self.old(), &self.exe))
    }

    fn delete_the_old_one_once_it_ends(&self) {
        let old = self.old();
        let waiting = std::thread::Builder::new()
            .name("old exe".to_owned())
            .spawn(move || {
                if let Err(error) = keep_trying(|| delete(&old)) {
                    tracing::warn!("could not delete the old version: {error}");
                }
            });
        if let Err(error) = waiting {
            tracing::warn!("could not wait to delete the old version: {error}");
        }
    }

    fn waiting_versions(&self) -> Vec<Version> {
        self.names_beside()
            .inspect_err(|error| tracing::error!("could not look for a newer version: {error}"))
            .unwrap_or_default()
            .iter()
            .filter_map(|name| {
                name.to_ascii_lowercase()
                    .strip_prefix(&self.exe.file_stem()?.to_str()?.to_ascii_lowercase())?
                    .strip_prefix('.')?
                    .strip_suffix(".waiting.exe")?
                    .parse()
                    .ok()
            })
            .collect()
    }

    fn names_beside(&self) -> io::Result<Vec<String>> {
        let folder = self.exe.parent().ok_or(io::ErrorKind::NotFound)?;
        read_dir(folder)?
            .filter_map(|entry| match entry {
                Ok(entry) => entry.file_name().into_string().ok().map(Ok),
                Err(error) => Some(Err(error)),
            })
            .collect()
    }

    fn waiting(&self, version: &Version) -> PathBuf {
        self.beside(&format!("{version}.waiting"))
    }

    fn old(&self) -> PathBuf {
        self.beside("old")
    }

    fn beside(&self, kind: &str) -> PathBuf {
        self.exe.with_extension(format!("{kind}.exe"))
    }
}

pub fn name_before_a_swap(exe: &str) -> String {
    match exe.strip_suffix(".old.exe") {
        Some(name) => format!("{name}.exe"),
        None => exe.to_owned(),
    }
}

fn write_and_hash(from: impl Read, to: &Path) -> io::Result<String> {
    copy_and_hash(from, File::create(to)?)
}

fn sha256_of(file: &Path) -> io::Result<String> {
    copy_and_hash(File::open(file)?, io::sink())
}

fn copy_and_hash(mut from: impl Read, to: impl Write) -> io::Result<String> {
    let mut hashing = Hashing {
        hash: Sha256::new(),
        to,
    };
    io::copy(&mut from, &mut hashing)?;
    let hash = hashing.hash.finalize();
    Ok(hash.iter().map(|byte| format!("{byte:02x}")).collect())
}

struct Hashing<W> {
    hash: Sha256,
    to: W,
}

impl<W: Write> Write for Hashing<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.to.write(bytes)?;
        self.hash.update(&bytes[..written]);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.to.flush()
    }
}

fn delete(file: &Path) -> io::Result<()> {
    match remove_file(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn keep_trying(attempt: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let deadline = Instant::now() + LONGEST_WAIT_FOR_A_FILE_IN_USE;
    loop {
        match attempt() {
            Err(_) if Instant::now() < deadline => sleep(PAUSE_BETWEEN_TRIES),
            result => return result,
        }
    }
}

fn start(exe: &Path) -> io::Result<()> {
    let started = Command::new(exe)
        .args(std::env::args_os().skip(1))
        .spawn()?;
    let_its_window_come_to_the_front(started.id());
    Ok(())
}

#[cfg(windows)]
fn let_its_window_come_to_the_front(process: u32) {
    use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

    let _ = unsafe { AllowSetForegroundWindow(process) };
}

#[cfg(not(windows))]
fn let_its_window_come_to_the_front(_process: u32) {}
