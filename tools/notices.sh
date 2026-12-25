#!/bin/sh
# Rewrites THIRD-PARTY-NOTICES.txt from Cargo.lock and the licences folder.
# Needs: cargo install cargo-about --locked
set -eu
cd "$(dirname "$0")/.."
out=THIRD-PARTY-NOTICES.txt
libs=$(mktemp)
trap 'rm -f "$libs"' EXIT
cargo about generate -c tools/about.toml -m crates/app/Cargo.toml -o "$libs" tools/about.hbs
{
  cat tools/notices-head.txt
  for f in Onest-OFL Fraunces-OFL Inter-OFL JetBrainsMono-OFL nightlight-cli-MIT; do
    printf '\n================================================================================\n%s\n\n' "$f"
    cat "licenses/$f.txt"
  done
  printf '\n================================================================================\nRUST LIBRARIES\n\n'
  sed -e 's/Copyright (c) <year> <.*/Copyright (c) the holders named under "THEIR OWN LICENCE FILES" at the end/' "$libs"
  printf '\n================================================================================\nTHEIR OWN LICENCE FILES\n\nFor libraries whose text above has no names in it.\n'
  for c in chrono chrono-tz libm sha1_smol siphasher windows; do
    v=$(awk -v c="$c" '$0 == "name = \"" c "\"" { getline; gsub(/version = |"/, ""); print }' Cargo.lock | tail -1)
    for f in "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$c-$v"/LICENSE "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$c-$v"/LICENSE.txt "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$c-$v"/license-mit "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$c-$v"/COPYING; do
      [ -f "$f" ] || continue
      printf '\n---- %s %s ----\n\n' "$c" "$v"
      cat "$f"
    done
  done
  printf '\n---- harfrust ----\n\n'
  cat licenses/harfrust-MIT.txt
} > "$out"
echo "wrote $out"
