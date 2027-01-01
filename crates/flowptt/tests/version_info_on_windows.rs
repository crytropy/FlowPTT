#![cfg(windows)]

mod powershell;

fn version_info_of_the_exe(property: &str) -> String {
    let exe = env!("CARGO_BIN_EXE_flowptt");
    powershell::answer_to(&format!(
        "[string](Get-Item -LiteralPath '{exe}').VersionInfo.{property}"
    ))
}

#[test]
fn the_exe_says_which_version_it_is() {
    assert_eq!(
        version_info_of_the_exe("FileVersion"),
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(
        version_info_of_the_exe("ProductVersion"),
        env!("CARGO_PKG_VERSION")
    );
}

#[test]
fn the_version_numbers_say_the_same() {
    let numbers = concat!(
        env!("CARGO_PKG_VERSION_MAJOR"),
        ".",
        env!("CARGO_PKG_VERSION_MINOR"),
        ".",
        env!("CARGO_PKG_VERSION_PATCH"),
        ".0"
    );
    assert_eq!(version_info_of_the_exe("FileVersionRaw"), numbers);
    assert_eq!(version_info_of_the_exe("ProductVersionRaw"), numbers);
}
