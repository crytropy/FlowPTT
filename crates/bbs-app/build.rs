const STACK_FOR_NESTED_ELEMENTS: usize = 8 * 1024 * 1024;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=assets/icon/bbs-app.ico");
    embed_resource::compile("assets/icon/bbs-app.rc", embed_resource::NONE)
        .manifest_required()
        .expect("the icon is embedded");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo::rustc-link-arg=/STACK:{STACK_FOR_NESTED_ELEMENTS}");
    }
}
