const STACK_FOR_NESTED_ELEMENTS: usize = 8 * 1024 * 1024;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=assets/icon/flowptt.ico");
    println!("cargo::rerun-if-changed=assets/icon/flowptt.rc");
    embed_resource::compile("assets/icon/flowptt.rc", version_for_the_resource_file())
        .manifest_required()
        .expect("the icon and the version are embedded");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo::rustc-link-arg=/STACK:{STACK_FOR_NESTED_ELEMENTS}");
    }
}

fn version_for_the_resource_file() -> [String; 2] {
    let numbers = [
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH"),
        "0",
    ]
    .join(",");
    [
        format!("VERSION_NUMBERS={numbers}"),
        format!("VERSION_TEXT=\"{}\"", env!("CARGO_PKG_VERSION")),
    ]
}
