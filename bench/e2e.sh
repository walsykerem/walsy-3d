#!/bin/sh
# End-to-end bench: prompt (preset) -> delivered objects, one JSON line per preset.
# Usage: sh bench/e2e.sh [preset...]        (default: apple banana grape koltuk orange pear sandalye sword)
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
results=${E2E_RESULTS:-$root/bench/e2e-results.jsonl}
presets=${*:-apple banana grape koltuk orange pear sandalye sword}
contract_ms=30000

die() { printf 'bench/e2e: %s\n' "$1" >&2; exit 1; }

# Resolve before the clock starts: no cargo build may hide inside the timed window.
cli=
if [ -n "${WALSY_CLI:-}" ]; then
  [ -x "$WALSY_CLI" ] || die "WALSY_CLI is set but is not executable: $WALSY_CLI"
  cli=$WALSY_CLI
  case ${WALSY_CLI##*/} in
    views_to_slices*)
      [ -x "${WALSY_CLI%/*}/walsy-cli" ] && cli=${WALSY_CLI%/*}/walsy-cli
      ;;
  esac
else
  for candidate in \
    "${WALSY_BIN_DIR:-/nonexistent}/walsy-cli" \
    "${CARGO_TARGET_DIR:-/nonexistent}/release/walsy-cli" \
    "$root/env/walsy-cli-target/release/walsy-cli" \
    "$root/rust/cli/target/release/walsy-cli" \
    "$root/bin/walsy-cli"
  do
    if [ -x "$candidate" ]; then cli=$candidate; break; fi
  done
  if [ -z "$cli" ] && command -v walsy-cli >/dev/null 2>&1; then
    cli=$(command -v walsy-cli)
  fi
fi
[ -n "$cli" ] || die "walsy-cli not found; set WALSY_CLI or build rust/cli before timing"

app=
for candidate in \
  "${WALSY_BIN_DIR:-/nonexistent}/views_to_slices" \
  "${cli%/*}/views_to_slices" \
  "${CARGO_TARGET_DIR:-/nonexistent}/release/views_to_slices" \
  "$root/env/walsy-cli-target/release/views_to_slices" \
  "$root/rust/app/target/release/views_to_slices" \
  "$root/bin/views_to_slices"
do
  if [ -x "$candidate" ]; then app=$candidate; break; fi
done

# rust/cli reads WALSY_CLI as its app-helper override, so hand it the resolved app:
# a WALSY_CLI that names walsy-cli would otherwise make the CLI exec itself.
if [ -n "$app" ]; then
  WALSY_CLI=$app
  export WALSY_CLI
fi

# The lint rows shell out to rust/lint-skill, which rebuilds itself when stale.
# Warm it outside the clock: a stale binary cost 20 s and blew a 30 s contract.
if [ -f "$root/rust/lint-skill/Cargo.toml" ]; then
  cargo build --offline -q --release --manifest-path "$root/rust/lint-skill/Cargo.toml" ||
    die "lint-skill build failed; warm it before timing"
fi

now_ms() {
  if t=$(perl -MTime::HiRes=clock_gettime,CLOCK_MONOTONIC -e 'printf "%d", clock_gettime(CLOCK_MONOTONIC)*1000' 2>/dev/null); then
    printf '%s' "$t"
  else
    printf '%s' "$(($(date +%s) * 1000))"
  fi
}

size_of() {
  [ -f "$1" ] || { printf '0'; return; }
  wc -c < "$1" | tr -d '[:space:]'
}

field() {
  printf '%s' "$1" | sed -n "s/.*\"$2\":[[:space:]]*\\([0-9.]*\\).*/\\1/p" | head -1
}

# IHDR width/height are big-endian uint32 at byte offsets 16 and 20.
png_dim() {
  png=$1
  sig=$(od -An -tu1 -N8 "$png" 2>/dev/null) || return 1
  set -- $sig
  [ $# -eq 8 ] || return 1
  [ "$1" = 137 ] && [ "$2" = 80 ] && [ "$3" = 78 ] && [ "$4" = 71 ] &&
    [ "$5" = 13 ] && [ "$6" = 10 ] && [ "$7" = 26 ] && [ "$8" = 10 ] || return 1
  hdr=$(od -An -tu1 -j12 -N12 "$png" 2>/dev/null) || return 1
  set -- $hdr
  [ $# -eq 12 ] || return 1
  [ "$1" = 73 ] && [ "$2" = 72 ] && [ "$3" = 68 ] && [ "$4" = 82 ] || return 1
  w=$(( ($5 * 16777216) + ($6 * 65536) + ($7 * 256) + $8 ))
  h=$(( ($9 * 16777216) + (${10} * 65536) + (${11} * 256) + ${12} ))
  # Positive IHDR can appear before Chrome finishes the file (CWE-367).
  # Require IEND so visual_ms marks a complete PNG, not a partial write.
  end=$(tail -c 8 "$png" 2>/dev/null | od -An -tu1 -N4) || return 1
  set -- $end
  [ $# -eq 4 ] && [ "$1" = 73 ] && [ "$2" = 69 ] && [ "$3" = 78 ] && [ "$4" = 68 ] || return 1
  [ "$w" -gt 0 ] && [ "$h" -gt 0 ] || return 1
  printf '%s %s' "$w" "$h"
}

dims_of() {
  d=$(png_dim "$1" 2>/dev/null) || d='0 0'
  printf '%s' "$d"
}

base=${E2E_OUT:-${E2E_CACHE_DIR:+$E2E_CACHE_DIR/e2e-out}}
base=${base:-$root/bench/e2e-out}
if ! mkdir -p "$base" 2>/dev/null; then
  base=$(mktemp -d "${TMPDIR:-/tmp}/walsy-e2e.XXXXXX") || die 'cannot create out dir'
fi
mkdir -p "$(dirname -- "$results")" || die "cannot create $(dirname -- "$results")"
commit=$(git -C "$root" rev-parse --short HEAD 2>/dev/null || true)
[ -n "$commit" ] || commit=-
host=$(uname -s)-$(uname -m)
overall=0

listed=$("$cli" --list-presets)
for preset in $presets; do
  found=0
  for name in $listed; do
    [ "$preset" = "$name" ] && found=1
  done
  [ "$found" -eq 1 ] || die "preset $preset missing from CLI --list-presets"
done
if [ "$#" -eq 0 ]; then
  expected=$(printf '%s\n' $presets)
  [ "$listed" = "$expected" ] || die "preset list disagrees with CLI"
fi

# One warm run before the clock: a cold tree would otherwise build and run the
# whole gate suite inside the first timed preset. This is the measured command,
# so it also warms the render path and stores a verdict covering both browser arms.
warm=$(mktemp -d "$base/prewarm.XXXXXX") || die 'cannot create prewarm dir'
first=
for preset in $presets; do first=$preset; break; done
pw0=$(now_ms)
"$cli" --walsy-pipeline "$first" --walsy-hd --walsy-autorun "$warm" > "$base/prewarm.log" 2>&1 || {
  cat "$base/prewarm.log" >&2
  exit 1
}
# This is the only run that pays the gate suite on a cold tree; report what it cost
# so a caller (bench/cold-e2e.sh) does not have to run the gate a second time.
prow_us=$(awk -F'|' '/^\| tests /{gsub(/[^0-9]/,"",$4); print $4; exit}' "$warm/autopipeline-report.md" 2>/dev/null || true)
printf 'bench/e2e: prewarm_ms=%s tests_ms=%s\n' $(( $(now_ms) - pw0 )) $(( ${prow_us:-0} / 1000 ))
rm -rf "$warm"

for preset in $presets; do
  dir=$(mktemp -d "$base/${preset}.XXXXXX") || die "cannot create out dir for $preset"
  verdict_dir=$(mktemp -d "${TMPDIR:-/tmp}/walsy-e2e-verdict.XXXXXX") || die 'cannot create verdict dir'
  files='slices.png check.png viewer.html normals.png emissive.png model.glb model.stl model.obj model.3mf model.step turntable.png inspect-result.json negative-control.txt tests.log autopipeline-report.md'
  angle20_name=$preset-angle-20.png
  angle115_name=$preset-angle-115.png

  ready() {
    for f in $files "$angle20_name" "$angle115_name"; do [ -s "$dir/$f" ] || return 1; done
    return 0
  }

  start=$(now_ms)
  deadline=$(( start + contract_ms + 5000 ))
  visual_ms=0
  last_dim=0
  expired=0
  "$cli" --walsy-pipeline "$preset" --walsy-hd --walsy-autorun "$dir" > "$dir/pipeline.log" 2>&1 &
  pid=$!
  while :; do
    if [ "$visual_ms" -eq 0 ] && [ -s "$dir/$angle20_name" ]; then
      # png_dim forks od+tail+od (~10 ms); a partial PNG only needs rechecking
      # five times a second, not every 50 ms poll.
      t=$(now_ms)
      if [ $((t - last_dim)) -ge 200 ]; then
        last_dim=$t
        vd=$(dims_of "$dir/$angle20_name")
        if [ "${vd% *}" -gt 0 ]; then visual_ms=$(( t - start )); fi
      fi
    fi
    if ready; then break; fi
    if ! kill -0 "$pid" 2>/dev/null; then break; fi
    if [ "$(now_ms)" -ge "$deadline" ]; then expired=1; break; fi
    sleep 0.05
  done
  if [ "$expired" -eq 1 ] && kill -0 "$pid" 2>/dev/null; then
    kill "$pid" 2>/dev/null || true
  fi
  if wait "$pid"; then cli_ok=1; else cli_ok=0; fi

  artifacts_ok=1
  for f in $files "$preset-angle-20.png" "$preset-angle-115.png"; do
    [ -s "$dir/$f" ] || artifacts_ok=0
  done

  slices_bytes=$(size_of "$dir/slices.png")
  check_bytes=$(size_of "$dir/check.png")
  viewer_bytes=$(size_of "$dir/viewer.html")
  angle20_bytes=$(size_of "$dir/$preset-angle-20.png")
  angle115_bytes=$(size_of "$dir/$preset-angle-115.png")
  negative_bytes=$(size_of "$dir/negative-control.txt")
  tests_bytes=$(size_of "$dir/tests.log")
  report_bytes=$(size_of "$dir/autopipeline-report.md")
  specs_bytes=$(size_of "$dir/specs.json")

  slices_dim=$(dims_of "$dir/slices.png")
  slices_w=${slices_dim% *}; slices_h=${slices_dim#* }
  check_dim=$(dims_of "$dir/check.png")
  check_w=${check_dim% *}; check_h=${check_dim#* }
  angle20_dim=$(dims_of "$dir/$preset-angle-20.png")
  angle20_w=${angle20_dim% *}; angle20_h=${angle20_dim#* }
  angle115_dim=$(dims_of "$dir/$preset-angle-115.png")
  angle115_w=${angle115_dim% *}; angle115_h=${angle115_dim#* }
  for dim in "$slices_w" "$slices_h" "$check_w" "$check_h" "$angle20_w" "$angle20_h" "$angle115_w" "$angle115_h"; do
    [ "$dim" -gt 0 ] || artifacts_ok=0
  done

  verdict=
  if [ -n "$app" ]; then
    verdict=$("$app" --walsy-compose "$preset" "$verdict_dir/$preset.png" --walsy-verdict 2>/dev/null || true)
  fi
  agreement=$(field "$verdict" agreement)
  slices=$(field "$verdict" slices)
  slice_w=$(field "$verdict" sliceW)
  slice_h=$(field "$verdict" sliceH)
  strip_verdict=$(field "$verdict" strip_bytes)
  case "$verdict" in *'"ok":true'*) verdict_ok=1 ;; *) verdict_ok=0 ;; esac

  spec=$dir/specs.json
  [ -n "$slices" ] || slices=$(field "$(cat "$spec" 2>/dev/null || true)" slices)
  [ -n "$slice_w" ] || slice_w=$(field "$(cat "$spec" 2>/dev/null || true)" sliceWidth)
  [ -n "$slice_h" ] || slice_h=$(field "$(cat "$spec" 2>/dev/null || true)" sliceHeight)
  [ -n "$agreement" ] || agreement=$(field "$(cat "$dir/autopipeline-report.md" 2>/dev/null || true)" agreement)
  [ -n "$slices" ] || slices=0
  [ -n "$slice_w" ] || slice_w=0
  [ -n "$slice_h" ] || slice_h=0
  [ -n "$agreement" ] || agreement=0
  [ -n "$strip_verdict" ] || strip_verdict=0

  report_ok=1
  grep -q '| FAIL |' "$dir/autopipeline-report.md" 2>/dev/null && report_ok=0
  grep -q '| DEFERRED |' "$dir/autopipeline-report.md" 2>/dev/null && report_ok=0
  grep -Eq '"ok"[[:space:]]*:[[:space:]]*true' "$dir/inspect-result.json" 2>/dev/null || report_ok=0
  quality_ok=0
  if [ "$verdict_ok" -eq 1 ] && [ "$cli_ok" -eq 1 ] && [ "$report_ok" -eq 1 ] &&
     [ "$slices" -gt 1 ] && [ "$slice_w" -gt 0 ] && [ "$slice_h" -gt 0 ] &&
     [ "$slices_bytes" -gt 0 ] &&
     awk -v a="$agreement" 'BEGIN { exit !(a >= 0.6) }'; then
    quality_ok=1
  fi
  elapsed=$(( $(now_ms) - start ))
  if [ "$visual_ms" -eq 0 ]; then visual_ms=$elapsed; fi

  late=1
  delivered=0
  if [ "$elapsed" -le "$contract_ms" ] && [ "$artifacts_ok" -eq 1 ] && [ "$quality_ok" -eq 1 ] &&
     [ "$angle20_w" -eq 1440 ] && [ "$angle20_h" -eq 1080 ] &&
     [ "$angle115_w" -eq 1440 ] && [ "$angle115_h" -eq 1080 ]; then
    late=0
    delivered=1
  fi
  fail=$late
  [ "$fail" -eq 0 ] || overall=1

  stamp=$(date -u +%Y-%m-%dT%H:%M:%SZ)
  printf '{"ts":"%s","commit":"%s","host":"%s","tool":"walsy-cli","preset":"%s","elapsed_ms":%s,"visual_ms":%s,"contract_ms":%s,"delivered":%s,"fail":%s,"late":%s,"artifacts_ok":%s,"quality_ok":%s,"verdict_ok":%s,"cli_ok":%s,"report_ok":%s,"slices_bytes":%s,"check_bytes":%s,"viewer_bytes":%s,"angle20_bytes":%s,"angle115_bytes":%s,"negative_control_bytes":%s,"tests_log_bytes":%s,"report_bytes":%s,"specs_bytes":%s,"slices_png_w":%s,"slices_png_h":%s,"check_w":%s,"check_h":%s,"angle20_w":%s,"angle20_h":%s,"angle115_w":%s,"angle115_h":%s,"slices":%s,"slice_w":%s,"slice_h":%s,"strip_bytes":%s,"verdict_strip_bytes":%s,"agreement":%s,"out":"%s"}\n' \
    "$stamp" "$commit" "$host" "$preset" "$elapsed" "$visual_ms" "$contract_ms" "$delivered" "$fail" "$late" \
    "$artifacts_ok" "$quality_ok" "$verdict_ok" "$cli_ok" "$report_ok" "$slices_bytes" "$check_bytes" "$viewer_bytes" \
    "$angle20_bytes" "$angle115_bytes" "$negative_bytes" "$tests_bytes" "$report_bytes" \
    "$specs_bytes" "$slices_w" "$slices_h" "$check_w" "$check_h" "$angle20_w" \
    "$angle20_h" "$angle115_w" "$angle115_h" "$slices" "$slice_w" "$slice_h" \
    "$slices_bytes" "$strip_verdict" "$agreement" "$dir" >> "$results"

  printf '%-8s %6s ms  delivered=%s  artifacts=%s quality=%s  %s slices %sx%s  agreement %s\n' \
    "$preset" "$elapsed" "$delivered" "$artifacts_ok" "$quality_ok" \
    "$slices" "$slice_w" "$slice_h" "$agreement"
  rm -rf "$verdict_dir"
done

printf 'bench/e2e: %s lines in %s\n' "$(grep -c '' "$results")" "$results"
[ "$overall" -eq 0 ] || exit 1
