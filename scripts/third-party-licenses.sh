#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

cargo_about_version=0.9.3
windows_target=x86_64-pc-windows-msvc
tools=target/cargo-about
out=target/THIRD-PARTY-LICENSES.txt
rule=$(printf '=%.0s' {1..78})

fail() {
  echo "::error::$1" >&2
  exit 1
}

dependencies() {
  cargo tree --locked --target "$windows_target" -p flowptt --prefix none -e "$1"
}

names_and_versions() {
  awk '$3 !~ /^\(([A-Za-z]:|\/)/ { print $1, substr($2, 2) }' | LC_ALL=C sort -u
}

only_shipped_crates() {
  awk -v rule="$rule" '
    NR == FNR { shipped[$0]; next }
    /^@section / { heading = rule "\n" substr($0, 10) "\n"; dropped = 1; next }
    /^@crate / {
      if (!(($2 " " $3) in shipped)) next
      printf "%s%s\n", heading, substr($0, 8)
      heading = ""
      dropped = 0
      next
    }
    !dropped
  ' "$tools/shipped.txt" "$tools/crates.txt"
}

section() {
  printf '%s\n%s\n\n' "$rule" "$1"
  cat "$2"
  printf '\n\n'
}

rm -f "$out"
if [[ $("$tools/bin/cargo-about" --version 2> /dev/null) != "cargo-about $cargo_about_version" ]]; then
  cargo install --quiet --locked --root "$tools" --features cli "cargo-about@$cargo_about_version"
fi

generated=true
"$tools/bin/cargo-about" generate --locked --fail \
  --manifest-path crates/flowptt/Cargo.toml --output-file "$tools/crates.txt" about.hbs \
  2> "$tools/messages.txt" || generated=false
cat "$tools/messages.txt" >&2
[[ $generated == true ]] || fail 'cargo-about found a licence that about.toml does not accept, or could not run'
if grep -q 'failed to validate' "$tools/messages.txt"; then
  fail 'A licence file named in about.toml changed; read the new file, then update its checksum'
fi

linked=$(dependencies normal,no-proc-macro)
macros=$(dependencies normal | grep -F '(proc-macro)')
names_and_versions <<< "$linked"$'\n'"$macros" > "$tools/shipped.txt"
missing=$(sed -n 's/^@crate \([^ ]* [^ ]*\).*/\1/p' "$tools/crates.txt" | LC_ALL=C sort -u |
  LC_ALL=C comm -23 "$tools/shipped.txt" -)
[[ -z $missing ]] || fail "cargo-about left out crates that are in flowptt.exe: ${missing//$'\n'/, }"

{
  only_shipped_crates
  section 'Sarasa Mono TC font: SIL Open Font License 1.1' crates/flowptt/assets/fonts/sarasa-mono-tc/LICENSE
  section 'pyUAO Big5-UAO tables: MIT License' crates/bbs-codec/data/pyuao/LICENSE
} | tr -d '\r' > "$out"
echo "Saved $out"
