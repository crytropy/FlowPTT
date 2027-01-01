#![cfg(windows)]

use std::process::Command;

fn version_info_of_the_exe(property: &str) -> String {
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!(
            "[string](Get-Item $env:EXE).VersionInfo.{property}"
        ))
        .env("EXE", env!("CARGO_BIN_EXE_flowptt"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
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
fn the_numbers_explorer_shows_are_the_same_version() {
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
