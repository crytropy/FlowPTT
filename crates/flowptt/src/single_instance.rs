mod door;
#[cfg(not(windows))]
mod elsewhere;
#[cfg(windows)]
mod named_pipe;

#[cfg(not(windows))]
pub use elsewhere::{Doorbell, claim};
#[cfg(windows)]
pub use named_pipe::{Doorbell, Names, claim, names_of};

pub use door::{Door, Ring};
#[cfg(not(windows))]
use elsewhere::Knocker;
#[cfg(windows)]
use named_pipe::Knocker;

pub enum Claim {
    First(Doorbell),
    AlreadyRunning,
}
