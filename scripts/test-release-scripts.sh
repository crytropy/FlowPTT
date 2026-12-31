#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

repo=$PWD/target/release-scripts-test
output=$PWD/target/release-scripts-test.log

fail() {
  echo "::error::$1"
  cat "$output"
  exit 1
}

commit() {
  git -C "$repo" -c user.name=test -c user.email=test@example.invalid -c commit.gpgsign=false \
    commit --quiet --allow-empty --no-verify -m "$1"
}

passes() {
  bash "$repo/scripts/check-release-tag.sh" "$1" > "$output" 2>&1 || fail "$2"
}

is_refused_because() {
  if bash "$repo/scripts/check-release-tag.sh" "$1" > "$output" 2>&1; then
    fail "$3"
  fi
  grep -qF "$2" "$output" || fail "$3, but for another reason"
}

rm -rf "$repo"
mkdir -p "$repo/scripts" "$repo/crates/flowptt/src"
cp scripts/check-release-tag.sh "$repo/scripts/"
printf '[workspace]\nmembers = ["crates/*"]\nresolver = "3"\n[workspace.package]\nversion = "1.2.3"\n' > "$repo/Cargo.toml"
printf '[package]\nname = "flowptt"\nversion.workspace = true\nedition = "2024"\n' > "$repo/crates/flowptt/Cargo.toml"
touch "$repo/crates/flowptt/src/lib.rs"
cargo generate-lockfile --quiet --offline --manifest-path "$repo/Cargo.toml"
git init --quiet "$repo"
commit 'On main'
git -C "$repo" update-ref refs/remotes/origin/main HEAD

passes v1.2.3 'the tag of the version on main should pass'
is_refused_because v1.2.4 'v1.2.3' 'a tag that is not the version should be refused'
is_refused_because 1.2.3 'v1.2.3' 'a tag without the v should be refused'

commit 'Not on main'
is_refused_because v1.2.3 'origin/main' 'a commit that is not on main should be refused'
git -C "$repo" update-ref refs/remotes/origin/main HEAD
commit 'Later on main'
git -C "$repo" update-ref refs/remotes/origin/main HEAD
git -C "$repo" checkout --quiet --detach HEAD~1
passes v1.2.3 'a commit that main has moved past should pass'

mkdir -p "$repo/target/release"
echo program > "$repo/target/release/flowptt.exe"
echo third-party > "$repo/target/THIRD-PARTY-LICENSES.txt"
echo mit > "$repo/LICENSE-MIT"
echo apache > "$repo/LICENSE-APACHE"
cp scripts/package-release.ps1 "$repo/scripts/"
mkdir -p "$repo/target/release-package/left-from-an-earlier-version"
pwsh -NoProfile -File "$repo/scripts/package-release.ps1" > "$output" 2>&1 || fail 'packaging should work'
[[ $(ls "$repo/target/release-package") == FlowPTT-v1.2.3-windows-x64.zip ]] ||
  fail 'only the zip of this version should be in release-package'

ZIP=target/release-scripts-test/target/release-package/FlowPTT-v1.2.3-windows-x64.zip pwsh -NoProfile -Command '
  $zip = [IO.Compression.ZipFile]::OpenRead((Join-Path $PWD $env:ZIP))
  $zip.Entries | Where-Object Name | ForEach-Object {
    "$($_.FullName) $([IO.StreamReader]::new($_.Open()).ReadToEnd().Trim())"
  }
' 2>&1 | tr -d '\r' | LC_ALL=C sort > "$output"
[[ $(< "$output") == 'FlowPTT-v1.2.3-windows-x64/LICENSE-APACHE apache
FlowPTT-v1.2.3-windows-x64/LICENSE-MIT mit
FlowPTT-v1.2.3-windows-x64/THIRD-PARTY-LICENSES.txt third-party
FlowPTT-v1.2.3-windows-x64/flowptt.exe program' ]] ||
  fail 'the zip should hold the four files in a folder of the same name'

rm "$repo/target/THIRD-PARTY-LICENSES.txt"
if pwsh -NoProfile -File "$repo/scripts/package-release.ps1" > "$output" 2>&1; then
  fail 'packaging without the third-party licences should fail'
fi
[[ ! -e $repo/target/release-package/FlowPTT-v1.2.3-windows-x64.zip ]] ||
  fail 'a failed packaging should leave no zip'
