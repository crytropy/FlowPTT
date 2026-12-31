use std::io::{self, Cursor, Read};

use semver::Version;
use zip::{ZipArchive, read::ZipFile, result::ZipError};

use crate::{exe_swap::Licences, program_update::DownloadFailed};

const EXE: &str = "flowptt.exe";
const LICENCES: [&str; 3] = ["LICENSE-MIT", "LICENSE-APACHE", "THIRD-PARTY-LICENSES.txt"];
const MOST_BYTES_IN_THE_EXE: u64 = 256 * 1024 * 1024;
const MOST_BYTES_IN_A_LICENCE: u64 = 16 * 1024 * 1024;

type Files = ZipArchive<Cursor<Vec<u8>>>;

pub struct ReleaseZip {
    files: Files,
    folder: String,
}

pub fn name_of(version: &Version) -> String {
    format!("{}.zip", folder_in(version))
}

fn folder_in(version: &Version) -> String {
    format!("FlowPTT-v{version}-windows-x64")
}

impl ReleaseZip {
    pub fn open(zip: Vec<u8>, version: &Version) -> Result<Self, DownloadFailed> {
        Ok(Self {
            files: ZipArchive::new(Cursor::new(zip)).map_err(|error| damaged(&error))?,
            folder: folder_in(version),
        })
    }

    pub fn licences(&mut self) -> Result<Licences, DownloadFailed> {
        let mut licences = Licences::new();
        for name in LICENCES {
            let Some(mut licence) = self.file(name, MOST_BYTES_IN_A_LICENCE)? else {
                tracing::warn!("the new version comes without {name}, so the one here stays");
                continue;
            };
            let mut text = Vec::new();
            licence
                .read_to_end(&mut text)
                .map_err(|error| damaged(&error))?;
            licences.insert(name.to_owned(), String::from_utf8_lossy(&text).into_owned());
        }
        Ok(licences)
    }

    pub fn exe(&mut self) -> Result<impl Read, DownloadFailed> {
        self.file(EXE, MOST_BYTES_IN_THE_EXE)?
            .map(FailsOnlyWhenDamaged)
            .ok_or(DownloadFailed::NoExe)
    }

    fn file(
        &mut self,
        name: &str,
        most_bytes: u64,
    ) -> Result<Option<ZipFile<'_, Cursor<Vec<u8>>>>, DownloadFailed> {
        match self.files.by_name(&format!("{}/{name}", self.folder)) {
            Ok(file) if file.size() > most_bytes => Err(DownloadFailed::TooLarge),
            Ok(file) => Ok(Some(file)),
            Err(ZipError::FileNotFound) => Ok(None),
            Err(error) => Err(damaged(&error)),
        }
    }
}

struct FailsOnlyWhenDamaged<R>(R);

impl<R: Read> Read for FailsOnlyWhenDamaged<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0
            .read(buffer)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }
}

fn damaged(error: &dyn std::error::Error) -> DownloadFailed {
    tracing::warn!("the zip of the new version cannot be read: {error}");
    DownloadFailed::Damaged
}
