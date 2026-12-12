#!/bin/sh
# Carve bench: one JSON line per preset, appended to bench/results.jsonl.
# Usage: sh bench/run.sh [preset...]        (default: all eleven compose presets)
#        OUT=/tmp/x.jsonl sh bench/run.sh   (write elsewhere)
#        RUNS=5 sh bench/run.sh             (repetitions per preset, min is reported)
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
out=${OUT:-$root/bench/results.jsonl}
runs=${RUNS:-3}
presets=${*:-apple banana canta fener grape koltuk kule orange pear sandalye sword}

bin=${WALSY_VIEWS_TO_SLICES:-}
if [ -z "$bin" ]; then
  for candidate in \
    "${CARGO_TARGET_DIR:-/nonexistent}/release/views_to_slices" \
    "$root/env/walsy-cli-target/release/views_to_slices" \
    "$root/rust/app/target/release/views_to_slices" \
    "$root/bin/views_to_slices"
  do
    if [ -x "$candidate" ]; then bin=$candidate; break; fi
  done
fi
if [ -z "$bin" ]; then
  cargo build --offline --release --manifest-path "$root/rust/app/Cargo.toml"
  bin=$root/rust/app/target/release/views_to_slices
fi

# POSIX sh has no sub-second clock; perl carries Time::HiRes on every host this
# bench targets and the fallback still yields seconds.
now_ms() {
  if t=$(perl -MTime::HiRes=time -e 'printf "%d", time*1000' 2>/dev/null); then
    printf '%s' "$t"
  else
    printf '%s' "$(($(date +%s) * 1000))"
  fi
}

field() {
  printf '%s' "$1" | sed -n "s/.*\"$2\":\\([0-9.]*\\).*/\\1/p"
}

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT HUP INT TERM

commit=$(git -C "$root" rev-parse --short HEAD 2>/dev/null || true)
[ -n "$commit" ] || commit=-
host=$(uname -s)-$(uname -m)
stamp=$(date -u +%Y-%m-%dT%H:%M:%SZ)
mkdir -p "$(dirname -- "$out")"

for preset in $presets; do
  best=
  verdict=
  n=0
  while [ "$n" -lt "$runs" ]; do
    start=$(now_ms)
    verdict=$("$bin" --walsy-compose "$preset" "$tmp/$preset.png" --walsy-verdict)
    elapsed=$(( $(now_ms) - start ))
    if [ -z "$best" ] || [ "$elapsed" -lt "$best" ]; then best=$elapsed; fi
    n=$((n + 1))
  done
  slices=$(field "$verdict" slices)
  width=$(field "$verdict" sliceW)
  height=$(field "$verdict" sliceH)
  bytes=$(field "$verdict" strip_bytes)
  agreement=$(field "$verdict" agreement)
  printf '{"ts":"%s","commit":"%s","host":"%s","tool":"views_to_slices","preset":"%s","runs":%s,"min_ms":%s,"slices":%s,"slice_w":%s,"slice_h":%s,"strip_bytes":%s,"agreement":%s}\n' \
    "$stamp" "$commit" "$host" "$preset" "$runs" "$best" "$slices" "$width" "$height" "$bytes" "$agreement" >> "$out"
  printf '%-8s %6s ms  min of %s  %s slices %sx%s  %s B  agreement %s\n' \
    "$preset" "$best" "$runs" "$slices" "$width" "$height" "$bytes" "$agreement"
done

printf 'bench: %s lines in %s\n' "$(grep -c '' "$out")" "$out"
