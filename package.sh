#!/bin/sh
# Build an installable OpenCode skill tree in <dest>: Rust+HTML only, no target/,
# no .py, no symlinks. Run from the repo root after `cargo build --release` of
# rust/app, rust/lint-skill and rust/mcp.
set -eu

dest=${1:?usage: ./package.sh <dest-dir>}
root=$(cd "$(dirname "$0")" && pwd)
[ "$dest" = "$root" ] && { echo "refusing to package into the source tree" >&2; exit 1; }

rm -rf "$dest"
mkdir -p "$dest/bin" "$dest/mcp" "$dest/rust"

cp "$root/SKILL.md" "$dest/"
cp -R "$root/examples" "$root/references" "$root/tests" "$dest/"
rm -f "$dest"/tests/global/.*-control-*.html
cp "$root/mcp/opencode.json.example" "$dest/mcp/"

# Sources only: the shipped binaries are built by the reader, never committed targets.
for crate in app lint-skill mcp scripts-rs; do
  mkdir -p "$dest/rust/$crate"
  cp "$root/rust/$crate/Cargo.toml" "$dest/rust/$crate/"
  [ -f "$root/rust/$crate/Cargo.lock" ] && cp "$root/rust/$crate/Cargo.lock" "$dest/rust/$crate/"
  cp -R "$root/rust/$crate/src" "$dest/rust/$crate/"
done

cp "$root/rust/app/target/release/views_to_slices" \
   "$root/rust/lint-skill/target/release/lint-skill" \
   "$root/rust/mcp/target/release/walsy-mcp" "$dest/bin/"

# Self-check: the tree must lint clean and carry no Python, targets or links.
junk=$(find "$dest" \( -name '*.py' -o -name target -o -type l -o -name __pycache__ \) -print)
[ -z "$junk" ] || { echo "unexpected files in package:" >&2; echo "$junk" >&2; exit 1; }
WALSY_SKILL_DIR="$dest" "$dest/bin/lint-skill" check
echo "packaged $dest ($(du -sh "$dest" | cut -f1))"
