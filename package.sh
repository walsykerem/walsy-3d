#!/bin/sh
# Build an installable OpenCode skill tree in <dest>: Rust+HTML only, no target/,
# no .py, no symlinks. Run from the repo root after `cargo build --release` of
# rust/app, rust/lint-skill, rust/mcp and rust/cli.
set -eu

force=
while [ $# -gt 0 ]; do
  case "$1" in
    --force) force=1; shift ;;
    -*) echo "unknown flag: $1" >&2; exit 1 ;;
    *) break ;;
  esac
done
dest=${1:?usage: ./package.sh [--force] <dest-dir>}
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

# Refuse to replace a directory that is not empty and not an earlier walsy package:
# a bare `rm -rf` here would destroy whatever the caller pointed at.
if [ -d "$dest_abs" ] && [ -n "$(ls -A "$dest_abs")" ] && [ -z "$force" ]; then
  if [ ! -f "$dest_abs/SKILL.md" ] && [ ! -f "$dest_abs/bin/lint-skill" ]; then
    echo "refusing to replace non-empty $dest_abs: it is not a walsy package (pass --force)" >&2
    exit 1
  fi
fi

# Stage next to the destination, then swap in only after every check passes.
stage=$(mktemp -d "$(dirname "$dest_abs")/.walsy-pkg.XXXXXX")
warm=$(mktemp -d "$(dirname "$dest_abs")/.walsy-warm.XXXXXX")
target=$(mktemp -d "$(dirname "$dest_abs")/.walsy-target.XXXXXX")
trap 'rm -rf "$stage" "$warm" "$target"' EXIT INT TERM

mkdir -p "$stage/bin" "$stage/mcp" "$stage/rust"

cp "$root/SKILL.md" "$stage/"
cp -R "$root/examples" "$root/references" "$root/tests" "$stage/"
rm -f "$stage"/tests/global/.*-control-*.html
cp "$root/mcp/opencode.json.example" "$stage/mcp/"

# Sources only: the shipped binaries are built by the reader, never committed targets.
for crate in app lint-skill mcp scripts-rs cli; do
  mkdir -p "$stage/rust/$crate"
  cp "$root/rust/$crate/Cargo.toml" "$stage/rust/$crate/"
  if [ -f "$root/rust/$crate/Cargo.lock" ]; then
    cp "$root/rust/$crate/Cargo.lock" "$stage/rust/$crate/"
  fi
  cp -R "$root/rust/$crate/src" "$stage/rust/$crate/"
  if [ -d "$root/rust/$crate/tests" ]; then cp -R "$root/rust/$crate/tests" "$stage/rust/$crate/"; fi
done

cp "$root/rust/app/target/release/views_to_slices" \
   "$root/rust/lint-skill/target/release/lint-skill" \
   "$root/rust/mcp/target/release/walsy-mcp" \
   "$root/rust/cli/target/release/walsy-cli" "$stage/bin/"

# Warm the one-process gate cache inside the staged tree. CARGO_TARGET_DIR stays
# outside the package so no target/ is shipped; the cache rides in stage/env.
mkdir -p "$stage/env" "$warm/out"
env -u WALSY_ROOT -u WALSY_LINT CARGO_TARGET_DIR="$target" \
  "$stage/bin/walsy-cli" --walsy-coldstart apple --walsy-autorun "$warm/out" >/dev/null

# Self-check: the tree must lint clean and carry no *.py, targets or links.
# A `target` dir here can only come from a stray build inside a copied source;
# drop it from the stage (never the source tree) and say so loudly.
stray=$(find "$stage" -type d -name target -print)
if [ -n "$stray" ]; then
  echo "removing stray target dirs from staged copy:" >&2
  echo "$stray" >&2
  find "$stage" -type d -name target -prune -exec rm -rf {} +
fi
junk=$(find "$stage" \( -name '*.py' -o -name target -o -type l -o -name __pycache__ \) -print)
[ -z "$junk" ] || { echo "unexpected files in package:" >&2; echo "$junk" >&2; exit 1; }

WALSY_SKILL_DIR="$stage" "$stage/bin/lint-skill" check

# Replace the old package only now that the staged tree is verified. Move the
# old tree aside first so a failed swap leaves the previous package in place.
old=
if [ -d "$dest_abs" ]; then
  old="$dest_abs.old.$$"
  mv "$dest_abs" "$old"
fi
if mv "$stage" "$dest_abs"; then
  [ -z "$old" ] || rm -rf "$old"
else
  if [ -n "$old" ]; then
    if [ -e "$dest_abs" ]; then
      echo "swap failed; previous package kept at $old" >&2
    else
      mv "$old" "$dest_abs"
    fi
  fi
  exit 1
fi
trap - EXIT INT TERM
echo "packaged $dest_abs ($(du -sh "$dest_abs" | cut -f1))"
