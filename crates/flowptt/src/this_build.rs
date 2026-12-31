pub const NAME: &str = "flowptt";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const fn is_published() -> bool {
    cfg!(feature = "published-build")
}
