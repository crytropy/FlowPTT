use std::io;

use super::Claim;

pub struct Doorbell;

pub fn claim(_name: &str) -> io::Result<Claim> {
    Ok(Claim::First(Doorbell))
}

pub(super) struct Knocker;

impl Knocker {
    pub(super) fn knock(&self) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

impl Doorbell {
    pub(super) fn knocker(&self) -> Knocker {
        Knocker
    }

    pub fn wait_for_ring(&self, _come_forward: impl FnOnce() -> bool) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}
