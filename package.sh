#!/bin/sh
# Build an installable OpenCode skill tree in <dest>: Rust+HTML only, no target/,
# no .py, no symlinks. Run from the repo root after `cargo build --release` of
# rust/app, rust/lint-skill and rust/mcp.
set -eu

dest=${1:?usage: ./package.sh <dest-dir>}
root=$(cd "$(dirname "$0")" && pwd -P)

# Resolve the destination to a physical absolute path before any deletion.
if [ -d "$dest" ]; then
  dest_abs=$(cd "$dest" && pwd -P)
else
  dest_abs=$(cd "$(dirname "$dest")" && pwd -P)/$(basename "$dest")
fi

# Refuse any destination that equals, contains, or lies inside the source checkout.
case "$dest_abs/" in
  "$root/"*) echo "refusing to package into the source tree" >&2; exit 1 ;;
esac
case "$root/" in
  "$dest_abs/"*) echo "refusing to package over an ancestor of the source tree" >&2; exit 1 ;;
esac

# Stage next to the destination, then swap in only after every check passes.
stage=$(mktemp -d "$(dirname "$dest_abs")/.walsy-pkg.XXXXXX")
trap 'rm -rf "$stage"' EXIT INT TERM

mkdir -p "$stage/bin" "$stage/mcp" "$stage/rust"

cp "$root/SKILL.md" "$stage/"
cp -R "$root/examples" "$root/references" "$root/tests" "$stage/"
rm -f "$stage"/tests/global/.*-control-*.html
cp "$root/mcp/opencode.json.example" "$stage/mcp/"

# Sources only: the shipped binaries are built by the reader, never committed targets.
for crate in app lint-skill mcp scripts-rs; do
  mkdir -p "$stage/rust/$crate"
  cp "$root/rust/$crate/Cargo.toml" "$stage/rust/$crate/"
  [ -f "$root/rust/$crate/Cargo.lock" ] && cp "$root/rust/$crate/Cargo.lock" "$stage/rust/$crate/"
  cp -R "$root/rust/$crate/src" "$stage/rust/$crate/"
done

cp "$root/rust/app/target/release/views_to_slices" \
   "$root/rust/lint-skill/target/release/lint-skill" \
   "$root/rust/mcp/target/release/walsy-mcp" "$stage/bin/"

# Self-check: the tree must lint clean and carry no Python, targets or links.
junk=$(find "$stage" \( -name '*.py' -o -name target -o -type l -o -name __pycache__ \) -print)
[ -z "$junk" ] || { echo "unexpected files in package:" >&2; echo "$junk" >&2; exit 1; }
WALSY_SKILL_DIR="$stage" "$stage/bin/lint-skill" check

# Replace the old package only now that the staged tree is verified.
rm -rf "$dest_abs"
mv "$stage" "$dest_abs"
trap - EXIT INT TERM
echo "packaged $dest_abs ($(du -sh "$dest_abs" | cut -f1))"
