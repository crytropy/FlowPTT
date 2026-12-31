#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

fail() {
  echo "::error::$1" >&2
  exit 1
}

[[ $# -eq 1 ]] || fail 'usage: scripts/check-release-tag.sh TAG'
tag=$1

package=$(cargo pkgid --locked -p flowptt)
version=${package##*[#@]}
[[ $tag == "v$version" ]] || fail "The tag is $tag, but Cargo.toml says the version is v$version"
git merge-base --is-ancestor HEAD origin/main ||
  fail "$(git rev-parse --short HEAD) is not on origin/main"

echo "$tag is the version in Cargo.toml, and its commit is on main"
