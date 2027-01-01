use std::collections::BTreeMap;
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
const WAITING: &str = ".waiting.exe";
const UNFINISHED: &str = ".waiting.exe.part";
const OLD: &str = "old";
const EXE: &str = ".exe";
const MOST_OLD_ONES: u32 = 99;

const LONGEST_WAIT_FOR_A_FILE_IN_USE: Duration = Duration::from_secs(5);
const PAUSE_BETWEEN_TRIES: Duration = Duration::from_millis(50);

pub struct ExeSwap {
    exe: PathBuf,
    version: Version,
    record: PathBuf,
    was_renamed_since_its_start: bool,
    not_swapped: Option<NotSwapped>,
    out_of_place: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhyNotSwapped {
    NotRenamed,
    DidNotStart,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotSwapped {
    pub version: Version,
    pub why: WhyNotSwapped,
}

pub type Licences = BTreeMap<String, String>;

#[derive(Serialize, Deserialize)]
struct Record {
    version: String,
    sha256: String,
    #[serde(default)]
    licences: Licences,
}

struct Waiting {
    version: Version,
    licences: Licences,
}

struct Swapped {
    version: Version,
    licences: Licences,
    old: PathBuf,
}

impl ExeSwap {
    pub fn of_this_program() -> Option<Self> {
        if !(cfg!(windows) && this_build::is_published()) {
            return None;
        }
        match std::env::current_exe() {
            Ok(exe) => {
                let record = app_data::file(RECORD_FILE)?;
                Some(
                    Self::new(exe, this_build::version(), record)
                        .of_a_program_renamed_since_its_start(
                            this_program_has_the_name_of_an_old_one(),
                        ),
                )
            }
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
            was_renamed_since_its_start: false,
            not_swapped: None,
            out_of_place: None,
        }
    }

    pub fn of_a_program_renamed_since_its_start(mut self, was_renamed: bool) -> Self {
        self.was_renamed_since_its_start = was_renamed;
        self
    }

    pub fn not_swapped(&self) -> Option<&NotSwapped> {
        self.not_swapped.as_ref()
    }

    pub fn is_waiting(&self, version: &Version) -> bool {
        self.matching_the_record(vec![version.clone()]).is_ok()
    }

    pub fn is_in_place(&self, version: &Version) -> bool {
        self.read_record().is_ok_and(|record| {
            record.version == version.to_string()
                && sha256_of(&self.exe).is_ok_and(|sha256| sha256 == record.sha256)
        })
    }

    pub fn make_room_for(&self, version: &Version) -> io::Result<()> {
        for left_by_a_crash in self.versions_named(UNFINISHED) {
            delete(&self.unfinished(&left_by_a_crash))?;
        }
        let trial = self.unfinished(version);
        File::create(&trial)?;
        delete(&trial)
    }

    pub fn keep_waiting(
        &self,
        version: &Version,
        licences: Licences,
        exe: impl Read,
    ) -> io::Result<()> {
        let unfinished = self.unfinished(version);
        let taken = write_and_hash(exe, &unfinished).and_then(|sha256| {
            keep_trying(|| rename(&unfinished, self.waiting(version)))?;
            Ok(sha256)
        });
        let sha256 = taken.inspect_err(|_| {
            if let Err(error) = delete(&unfinished) {
                tracing::warn!("could not delete the unfinished {version}: {error}");
            }
        })?;
        let before = self.recorded_version();
        self.write_record(&Record {
            version: version.to_string(),
            sha256,
            licences,
        })
        .inspect_err(|_| {
            if let Err(error) = delete(&self.waiting(version)) {
                tracing::warn!("could not delete the unrecorded {version}: {error}");
            }
        })?;
        self.delete_those_replaced_by(version, before);
        Ok(())
    }

    fn delete_those_replaced_by(&self, version: &Version, before: Option<Version>) {
        for replaced in self.waiting_versions() {
            let was_waiting = replaced < *version || Some(&replaced) == before.as_ref();
            if replaced != *version
                && was_waiting
                && let Err(error) = delete(&self.waiting(&replaced))
            {
                tracing::warn!("could not delete the waiting {replaced}: {error}");
            }
        }
    }

    pub fn before_a_window_opens(&mut self, let_go: impl FnOnce()) -> ControlFlow<()> {
        let waiting = self.waiting_versions();
        for version in waiting.iter().filter(|waiting| **waiting <= self.version) {
            if let Err(error) = delete(&self.waiting(version)) {
                tracing::warn!("could not delete the waiting {version}: {error}");
            }
        }
        let recorded = self.recorded_version();
        if recorded.is_none_or(|recorded| recorded <= self.version) {
            self.forget_the_record();
        }
        if waiting.iter().any(|waiting| *waiting > self.version)
            && self.swap_and_start_again(let_go)
        {
            return ControlFlow::Break(());
        }
        if !self.was_renamed_since_its_start {
            delete_all_or_wait_until_they_end(self.old_ones());
        }
        ControlFlow::Continue(())
    }

    pub fn when_the_program_ends(&mut self) {
        self.put_back_if_out_of_place();
        if let Some(swapped) = self.swap() {
            self.finish(&swapped);
        }
    }

    pub fn swap_and_start_again(&mut self, let_go: impl FnOnce()) -> bool {
        let Some(swapped) = self.swap() else {
            return false;
        };
        let_go();
        let Err(error) = start(&self.exe) else {
            self.finish(&swapped);
            return true;
        };
        let version = swapped.version;
        tracing::error!("could not start {version}, so this version stays: {error}");
        if let Err(error) = rename(&self.exe, self.waiting(&version)) {
            tracing::warn!("could not keep {version} waiting: {error}");
        }
        self.put_back(swapped.old);
        self.this_version_stays(version, WhyNotSwapped::DidNotStart);
        false
    }

    pub fn start_this_version_again(&mut self) -> io::Result<()> {
        self.put_back_if_out_of_place();
        start(&self.exe)
    }

    fn finish(&self, swapped: &Swapped) {
        for (name, text) in &swapped.licences {
            if let Err(error) = replace_file(&self.exe.with_file_name(name), text) {
                tracing::warn!("could not replace {name}: {error}");
            }
        }
    }

    fn swap(&mut self) -> Option<Swapped> {
        let newer: Vec<_> = self
            .waiting_versions()
            .into_iter()
            .filter(|waiting| *waiting > self.version)
            .filter(|waiting| !self.did_not_start(waiting))
            .collect();
        if newer.is_empty() || self.out_of_place.is_some() {
            return None;
        }
        let Waiting { version, licences } = self
            .matching_the_record(newer)
            .inspect_err(|error| {
                tracing::warn!("a newer version waits but this version stays: {error}")
            })
            .ok()?;
        let Some(old) = self.free_name_for_the_old_one() else {
            tracing::error!("every name for the old version is taken, so this version stays");
            self.this_version_stays(version, WhyNotSwapped::NotRenamed);
            return None;
        };
        if let Err(error) = rename(&self.exe, &old) {
            tracing::error!("could not make room for {version}, so this version stays: {error}");
            self.this_version_stays(version, WhyNotSwapped::NotRenamed);
            return None;
        }
        if let Err(error) = rename(self.waiting(&version), &self.exe) {
            tracing::error!("could not put {version} in place, so this version stays: {error}");
            self.put_back(old);
            self.this_version_stays(version, WhyNotSwapped::NotRenamed);
            return None;
        }
        tracing::info!("replaced {} by {version}", self.version);
        Some(Swapped {
            version,
            licences,
            old,
        })
    }

    fn did_not_start(&self, version: &Version) -> bool {
        self.not_swapped.as_ref().is_some_and(|not_swapped| {
            not_swapped.version == *version && not_swapped.why == WhyNotSwapped::DidNotStart
        })
    }

    fn this_version_stays(&mut self, version: Version, why: WhyNotSwapped) {
        self.not_swapped = Some(NotSwapped { version, why });
    }

    fn matching_the_record(&self, waiting: Vec<Version>) -> io::Result<Waiting> {
        let record = self.read_record()?;
        let version = waiting
            .into_iter()
            .find(|version| version.to_string() == record.version)
            .ok_or_else(|| io::Error::other("the record is for another version"))?;
        if sha256_of(&self.waiting(&version))? == record.sha256 {
            Ok(Waiting {
                version,
                licences: record.licences,
            })
        } else {
            Err(io::Error::other("it differs from its record"))
        }
    }

    fn read_record(&self) -> io::Result<Record> {
        let text = fs::read_to_string(&self.record)
            .map_err(|error| io::Error::new(error.kind(), format!("no record: {error}")))?;
        toml::from_str(&text).map_err(|_| io::Error::other("the record cannot be read"))
    }

    fn write_record(&self, record: &Record) -> io::Result<()> {
        if let Some(folder) = self.record.parent() {
            fs::create_dir_all(folder)?;
        }
        let text = toml::to_string(record).map_err(io::Error::other)?;
        replace_file(&self.record, &text)
    }

    fn recorded_version(&self) -> Option<Version> {
        self.read_record().ok()?.version.parse().ok()
    }

    fn forget_the_record(&self) {
        if let Err(error) = delete(&self.record) {
            tracing::warn!("could not delete the record of the waiting version: {error}");
        }
    }

    fn put_back_if_out_of_place(&mut self) {
        if let Some(old) = self.out_of_place.take() {
            self.put_back(old);
        }
    }

    fn put_back(&mut self, old: PathBuf) {
        if let Err(error) = keep_trying(|| rename(&old, &self.exe)) {
            tracing::error!("could not put this version back: {error}");
            self.out_of_place = Some(old);
        }
    }

    fn waiting_versions(&self) -> Vec<Version> {
        self.versions_named(WAITING)
    }

    fn versions_named(&self, ending: &str) -> Vec<Version> {
        self.names_beside()
            .inspect_err(|error| tracing::error!("could not look for a newer version: {error}"))
            .unwrap_or_default()
            .iter()
            .filter_map(|name| {
                name.to_ascii_lowercase()
                    .strip_prefix(&self.exe.file_stem()?.to_str()?.to_ascii_lowercase())?
                    .strip_prefix('.')?
                    .strip_suffix(ending)?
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
        self.beside(&format!("{version}{WAITING}"))
    }

    fn unfinished(&self, version: &Version) -> PathBuf {
        self.beside(&format!("{version}{UNFINISHED}"))
    }

    fn free_name_for_the_old_one(&self) -> Option<PathBuf> {
        let mut names = (1..=MOST_OLD_ONES).map(|turn| match turn {
            1 => self.beside(&format!("{OLD}{EXE}")),
            turn => self.beside(&format!("{OLD}.{turn}{EXE}")),
        });
        names.find(|name| delete(name).is_ok())
    }

    fn old_ones(&self) -> Vec<PathBuf> {
        let name = self.exe.file_name().unwrap_or_default();
        let name = name.to_string_lossy().to_ascii_lowercase();
        let beside = self.names_beside().unwrap_or_default().into_iter();
        beside
            .filter(|other| {
                let other = other.to_ascii_lowercase();
                other != name && name_before_a_swap(&other) == name
            })
            .map(|old| self.exe.with_file_name(old))
            .collect()
    }

    fn beside(&self, kind: &str) -> PathBuf {
        self.exe.with_extension(kind)
    }
}

pub fn name_before_a_swap(exe: &str) -> String {
    name_of_an_old_one(exe).map_or_else(|| exe.to_owned(), |name| format!("{name}{EXE}"))
}

fn name_of_an_old_one(exe: &str) -> Option<&str> {
    let name = exe.strip_suffix(EXE)?;
    let without_the_turn = name
        .rsplit_once('.')
        .filter(|(_, turn)| turn.parse::<u32>().is_ok())
        .map_or(name, |(name, _)| name);
    without_the_turn.strip_suffix(OLD)?.strip_suffix('.')
}

fn delete_all_or_wait_until_they_end(mut old_ones: Vec<PathBuf>) {
    old_ones.retain(|old| delete(old).is_err());
    if old_ones.is_empty() {
        return;
    }
    let waiting = std::thread::Builder::new()
        .name("old exe".to_owned())
        .spawn(move || {
            let all = || {
                old_ones
                    .iter()
                    .map(|old| delete(old))
                    .fold(Ok(()), Result::and)
            };
            if let Err(error) = keep_trying(all) {
                tracing::warn!("could not delete the old version: {error}");
            }
        });
    if let Err(error) = waiting {
        tracing::warn!("could not wait to delete the old version: {error}");
    }
}

fn replace_file(file: &Path, text: &str) -> io::Result<()> {
    let unfinished = file.with_added_extension("part");
    let replaced = fs::write(&unfinished, text).and_then(|()| rename(&unfinished, file));
    if replaced.is_err() {
        let _ = delete(&unfinished);
    }
    replaced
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

#[cfg(windows)]
fn this_program_has_the_name_of_an_old_one() -> bool {
    crate::single_instance::path_of_this_program()
        .is_ok_and(|path| name_of_an_old_one(&path).is_some())
}

#[cfg(not(windows))]
fn this_program_has_the_name_of_an_old_one() -> bool {
    false
}
