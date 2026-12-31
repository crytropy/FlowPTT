use std::fs::{read_dir, remove_file, rename};
use std::io;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use semver::Version;

use crate::this_build;

const LONGEST_WAIT_FOR_A_FILE_IN_USE: Duration = Duration::from_secs(5);
const PAUSE_BETWEEN_TRIES: Duration = Duration::from_millis(50);

pub struct ExeSwap {
    exe: PathBuf,
    version: Version,
    did_not_start: Option<Version>,
}

impl ExeSwap {
    pub fn of_this_program() -> Option<Self> {
        if !(cfg!(windows) && this_build::is_published()) {
            return None;
        }
        match std::env::current_exe() {
            Ok(exe) => Some(Self::new(exe, this_build::VERSION.parse().ok()?)),
            Err(error) => {
                tracing::error!("could not tell where this program is: {error}");
                None
            }
        }
    }

    pub fn new(exe: PathBuf, version: Version) -> Self {
        Self {
            exe,
            version,
            did_not_start: None,
        }
    }

    pub fn waiting(&self, version: &Version) -> PathBuf {
        self.beside(&format!("{version}.waiting"))
    }

    pub fn before_a_window_opens(&mut self) -> ControlFlow<()> {
        let old_is_in_use = delete(&self.old()).is_err();
        let waiting = self.waiting_versions();
        for version in waiting.iter().filter(|waiting| **waiting <= self.version) {
            if let Err(error) = delete(&self.waiting(version)) {
                tracing::warn!("could not delete the waiting {version}: {error}");
            }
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
        self.swap();
    }

    pub fn swap_and_start_again(&mut self) -> bool {
        let Some(version) = self.swap() else {
            return false;
        };
        let Err(error) = start(&self.exe) else {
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
        let newest = self
            .waiting_versions()
            .into_iter()
            .filter(|waiting| *waiting > self.version)
            .filter(|waiting| Some(waiting) != self.did_not_start.as_ref())
            .max()?;
        if let Err(error) = rename(&self.exe, self.old()) {
            tracing::error!("could not make room for {newest}, so this version stays: {error}");
            return None;
        }
        if let Err(error) = rename(self.waiting(&newest), &self.exe) {
            tracing::error!("could not put {newest} in place, so this version stays: {error}");
            if let Err(error) = self.put_back() {
                tracing::error!("could not put this version back: {error}");
            }
            return None;
        }
        tracing::info!("replaced {} by {newest}", self.version);
        Some(newest)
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
