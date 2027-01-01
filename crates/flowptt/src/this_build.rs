use semver::Version;

pub const NAME: &str = "flowptt";
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const fn is_published() -> bool {
    cfg!(feature = "published-build")
}

pub fn version() -> Version {
    Version::parse(VERSION).expect("cargo only builds a package with a readable version")
}
