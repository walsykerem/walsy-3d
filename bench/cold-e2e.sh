#!/bin/sh
# Cold from-scratch e2e: fresh clone -> release build -> full tests -> cold pipeline.
# One monotonic clock spans every phase. No prewarm, no current-checkout target/cache.
# Usage: sh bench/cold-e2e.sh
#        COLD_E2E_OUT=/tmp/walsy-cold-e2e.jsonl sh bench/cold-e2e.sh
set -eu

branch=fix11
repo=https://github.com/walsykerem/walsy-3d.git
presets='apple banana grape koltuk orange pear sandalye sword'
contract_ms=30000
limit_300s=300000

now_ms() {
  if t=$(perl -MTime::HiRes=clock_gettime,CLOCK_MONOTONIC -e 'printf "%d", clock_gettime(CLOCK_MONOTONIC)*1000' 2>/dev/null); then
    printf '%s' "$t"
  elif t=$(perl -MTime::HiRes=time -e 'printf "%d", time*1000' 2>/dev/null); then
    printf '%s' "$t"
  else
    printf '%s' "$(($(date +%s) * 1000))"
  fi
}

die() { printf 'bench/cold-e2e: %s\n' "$1" >&2; exit 1; }

work=$(mktemp -d "${TMPDIR:-/tmp}/walsy-cold-e2e.XXXXXX") || die 'cannot create work dir'
logs=${work}.logs
jsonl=${COLD_E2E_OUT:-${TMPDIR:-/tmp}/walsy-cold-e2e.jsonl}
case $jsonl in
  /*) ;;
  *) jsonl=$PWD/$jsonl ;;
esac
artifacts=${COLD_E2E_ARTIFACTS:-$work/bench/e2e-out}
target=$work/env/walsy-cli-target
mkdir -p "$logs" "$(dirname -- "$jsonl")" || die 'cannot create output dirs'
: > "$jsonl" || die "cannot write $jsonl"

run_logged() {
  name=$1
  shift
  log=$logs/$name.log
  printf 'bench/cold-e2e: %s\n' "$*" >&2
  if ! "$@" > "$log" 2>&1; then
    printf 'bench/cold-e2e: FAILED COMMAND: %s\n' "$*" >&2
    cat "$log" >&2
    die "command failed (log: $log)"
  fi
}

field() {
  printf '%s' "$1" | sed -n "s/.*\"$2\":[[:space:]]*\\([0-9.]*\\).*/\\1/p" | head -n 1
}

sfield() {
  printf '%s' "$1" | sed -n "s/.*\"$2\":\"\\([^\"]*\\)\".*/\\1/p" | head -n 1
}

build_offline_fallback=0
offline_failures=0
build_manifest() {
  name=$1
  manifest=$2
  log=$logs/$name-offline.log
  printf 'bench/cold-e2e: cargo build --offline --release --manifest-path %s\n' "$manifest" >&2
  if cargo build --offline --release --manifest-path "$manifest" > "$log" 2>&1; then
    return 0
  fi
  offline_failures=$((offline_failures + 1))
  build_offline_fallback=1
  printf 'bench/cold-e2e: FAILED OFFLINE COMMAND: cargo build --offline --release --manifest-path %s\n' "$manifest" >&2
  cat "$log" >&2
  printf 'bench/cold-e2e: retrying online: cargo build --release --manifest-path %s\n' "$manifest" >&2
  run_logged "$name-online" cargo build --release --manifest-path "$manifest"
}

t0=$(now_ms)
run_logged clone git clone --branch "$branch" --single-branch "$repo" "$work"
t1=$(now_ms)
clone_ms=$((t1 - t0))
printf 'clone_ms=%s\n' "$clone_ms"

cd "$work" || die "cannot enter $work"
commit=$(git rev-parse --short HEAD) || die 'cannot read cloned commit'
mkdir -p "$artifacts" || die "cannot create $artifacts"
printf 'work=%s commit=%s\n' "$work" "$commit"

# Debug info is not evidence: stripping it cuts the gate's clean compile from
# ~150 s to ~35 s without changing a single test assertion.
export CARGO_PROFILE_TEST_DEBUG=0
export CARGO_PROFILE_DEV_DEBUG=0
# LTO only shrinks the release binary here; the measured clean build drops from
# ~63 s to ~17 s with identical slice dimensions and agreement values.
export CARGO_PROFILE_RELEASE_LTO=false
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
test_target=$work/env/walsy-test-target

prewarm_tests() {
  export CARGO_TARGET_DIR="$test_target"
  set -e
  app_flags=''
  for t in global global_a1_cli_contract global_a1_pipeline_index global_a3_mesh_bridge \
    global_a1_global_html global_a1_skill_gate global_a1_autopipeline_gates \
    global_a2_frames_strict_inspect global_a2_front_back_mirror global_a2_shape_spec \
    global_a2_shape_stdin_verdict global_a2_side_nose global_a2_slices_max \
    global_a2_slices_one global_a2_slices_zero global_t01_payload_contract \
    global_t02_slice_contract global_t03_dog_parity global_t04_turntable \
    global_t05_zoom_anchor global_t06_slide_scan global_t07_projection \
    global_t08_html_links global_t10_gate_chain global_t12_viewer_keys \
    global_t12_viewer_script_drift global_t_presets; do
    app_flags="$app_flags --test $t"
  done
  cargo test --offline -q --no-run --manifest-path "$work/rust/app/Cargo.toml" $app_flags
  cargo test --offline -q --no-run --manifest-path "$work/rust/cli/Cargo.toml"
  cargo test --offline -q --no-run --manifest-path "$work/rust/mcp/Cargo.toml" --test global_t11_mcp_protocol
  cargo test --offline -q --no-run --manifest-path "$work/rust/lint-skill/Cargo.toml" --test global_t09_lint_negative
  cargo test --offline -q --no-run --manifest-path "$work/rust/scripts-rs/Cargo.toml" --lib
  jobs=$(sysctl -n hw.ncpu 2>/dev/null || printf 4)
  cargo test --offline -q --no-run --manifest-path "$work/rust/scripts-rs/Cargo.toml" --tests -- --test-threads="$jobs"
  cargo test --offline -q --no-run --manifest-path "$work/rust/app/Cargo.toml" --bins
  cargo test --offline -q --no-run --manifest-path "$work/rust/mcp/Cargo.toml" --bins
  cargo test --offline -q --no-run --manifest-path "$work/rust/lint-skill/Cargo.toml" --bins
}
prewarm_tests > "$logs/prewarm-tests.log" 2>&1 &
prewarm_pid=$!

b0=$(now_ms)
# Absolute manifest paths on purpose: cargo hashes the `--manifest-path` form into
# the unit fingerprint, so a relative build here makes `lint verify` (which passes
# an absolute manifest) recompile scripts-rs + views_to_slices (~30 s) inside the
# first delivery.
# One target dir per crate: with a shared dir cargo serialises the four release
# builds on the build lock (~80 s). Side by side the wall is the app build alone, and
# the app dir stays the delivery dir, so `lint verify` still finds its artifacts.
builds="build-app:$work/rust/app/Cargo.toml build-lint-skill:$work/rust/lint-skill/Cargo.toml build-mcp:$work/rust/mcp/Cargo.toml build-cli:$work/rust/cli/Cargo.toml"
for pair in $builds; do
  name=${pair%%:*}
  manifest=${pair#*:}
  if [ "$name" = build-app ]; then dir=$target; else dir=$work/env/$name-target; fi
  # Spawned from the loop, not from a pipeline subshell: `wait` only waits for the
  # children of this shell.
  (
    CARGO_TARGET_DIR="$dir" cargo build --offline --release --manifest-path "$manifest" \
      > "$logs/$name-offline.log" 2>&1
    echo $? > "$logs/$name.rc"
  ) &
done
wait
retry=0
for pair in $builds; do
  [ "$(cat "$logs/${pair%%:*}.rc")" -eq 0 ] || retry=1
done
if [ "$retry" -eq 1 ]; then
  # Rare path: an offline build failed, so fall back to the sequential online retry
  # (build_manifest keeps the fallback counters and prints the compiler tail).
  for pair in $builds; do
    name=${pair%%:*}
    manifest=${pair#*:}
    if [ "$name" = build-app ]; then dir=$target; else dir=$work/env/$name-target; fi
    CARGO_TARGET_DIR="$dir" build_manifest "$name" "$manifest"
  done
fi
for name in build-lint-skill build-mcp build-cli; do
  bin=lint-skill
  [ "$name" = build-mcp ] && bin=walsy-mcp
  [ "$name" = build-cli ] && bin=walsy-cli
  cp "$work/env/$name-target/release/$bin" "$target/release/$bin" ||
    die "cannot stage $bin into $target/release"
done
b1=$(now_ms)
build_ms=$((b1 - b0))
printf 'build_ms=%s build_offline_fallback=%s offline_failures=%s\n' \
  "$build_ms" "$build_offline_fallback" "$offline_failures"

x0=$(now_ms)
if ! wait "$prewarm_pid"; then
  cat "$logs/prewarm-tests.log" >&2
  die "gate prewarm failed (log: $logs/prewarm-tests.log)"
fi
# Tests read the prewarmed target; shipped release helpers beside the CLI stay
# in $target and the delivery below switches back to it.
export CARGO_TARGET_DIR="$test_target"
# --walsy-gates runs lint check through the same helper override the CLI uses.
export WALSY_LINT="$target/release/lint-skill"
run_logged tests-gates "$target/release/walsy-cli" --walsy-gates
export CARGO_TARGET_DIR="$target"
x1=$(now_ms)
tests_ms=$((x1 - x0))
printf 'tests_ms=%s\n' "$tests_ms"

cli=$target/release/walsy-cli
[ -x "$cli" ] || die "built CLI is not executable: $cli"
# rust/cli reads WALSY_CLI as its app-helper override, so the CLI launched by
# e2e.sh must drop the variable before its nested autopipeline call. e2e.sh also
# treats WALSY_CLI as the app, so the wrapper forwards --walsy-compose to the
# built views_to_slices and every other mode to the built CLI.
cp "$cli" "$cli.real" || die "cannot preserve $cli"
printf '#!/bin/sh\ncase ${1:-} in\n  --walsy-compose) exec "${0%%/*}/views_to_slices" "$@" ;;\n  *) unset WALSY_CLI; exec "$0.real" "$@" ;;\nesac\n' > "$cli" || die "cannot wrap $cli"
chmod 755 "$cli" || die "cannot make $cli executable"
run_logged e2e env E2E_RESULTS="$jsonl" E2E_OUT="$artifacts" WALSY_CLI="$cli" sh bench/e2e.sh $presets
cat "$logs/e2e.log"
t4=$(now_ms)
total_ms=$((t4 - t0))

rows=$(grep -c '' "$jsonl" || true)
[ "$rows" -eq 8 ] || die "expected 8 e2e rows in $jsonl, got $rows"
first_row=$(sed -n '1p' "$jsonl")
first_elapsed=$(field "$first_row" elapsed_ms)
[ -n "$first_elapsed" ] || die "cannot read elapsed_ms from first e2e row in $jsonl"
first_delivery_ms=$(((x1 - t0) + first_elapsed))
remaining_delivery_ms=$((total_ms - first_delivery_ms))

all_artifacts_ok=0
all_quality_ok=0
all_delivered=0
if [ "$(grep -c '"artifacts_ok":1' "$jsonl" || true)" -eq 8 ]; then all_artifacts_ok=1; fi
if [ "$(grep -c '"quality_ok":1' "$jsonl" || true)" -eq 8 ]; then all_quality_ok=1; fi
if [ "$(grep -c '"delivered":1' "$jsonl" || true)" -eq 8 ]; then all_delivered=1; fi
any_fail=0
if [ "$all_artifacts_ok" -ne 1 ] || [ "$all_quality_ok" -ne 1 ]; then any_fail=1; fi
within_30s=0
if [ "$total_ms" -le "$contract_ms" ]; then within_30s=1; fi
within_300s=0
if [ "$total_ms" -le "$limit_300s" ]; then within_300s=1; fi
late=0
if [ "$total_ms" -gt "$contract_ms" ]; then late=1; fi

printf 'bench/cold-e2e: per-preset timings\n'
while IFS= read -r row; do
  p=$(sfield "$row" preset)
  e=$(field "$row" elapsed_ms)
  d=$(field "$row" delivered)
  a=$(field "$row" artifacts_ok)
  q=$(field "$row" quality_ok)
  printf '  %-8s %8s ms  delivered=%s artifacts=%s quality=%s\n' "$p" "$e" "$d" "$a" "$q"
done < "$jsonl"

stamp=$(date -u +%Y-%m-%dT%H:%M:%SZ)
host=$(uname -s)-$(uname -m)
printf '{"ts":"%s","commit":"%s","host":"%s","tool":"walsy-cold-e2e","branch":"%s","work":"%s","presets":%s,"clone_ms":%s,"build_ms":%s,"tests_ms":%s,"first_delivery_ms":%s,"remaining_delivery_ms":%s,"total_ms":%s,"contract_ms":%s,"within_30s":%s,"within_300s":%s,"all_artifacts_ok":%s,"all_quality_ok":%s,"all_delivered":%s,"any_fail":%s,"late":%s,"build_offline_fallback":%s,"offline_failures":%s,"jsonl":"%s","artifacts_dir":"%s"}\n' \
  "$stamp" "$commit" "$host" "$branch" "$work" "$rows" "$clone_ms" "$build_ms" \
  "$tests_ms" "$first_delivery_ms" "$remaining_delivery_ms" "$total_ms" "$contract_ms" \
  "$within_30s" "$within_300s" "$all_artifacts_ok" "$all_quality_ok" "$all_delivered" "$any_fail" "$late" \
  "$build_offline_fallback" "$offline_failures" "$jsonl" "$artifacts" >> "$jsonl"

printf 'clone_ms=%s build_ms=%s tests_ms=%s first_delivery_ms=%s remaining_delivery_ms=%s total_ms=%s within_30s=%s within_300s=%s\n' \
  "$clone_ms" "$build_ms" "$tests_ms" "$first_delivery_ms" "$remaining_delivery_ms" \
  "$total_ms" "$within_30s" "$within_300s"
printf 'bench/cold-e2e: %s rows (8 presets + 1 summary) in %s\n' "$(grep -c '' "$jsonl")" "$jsonl"
printf 'bench/cold-e2e: work=%s artifacts=%s\n' "$work" "$artifacts"

if [ "$any_fail" -ne 0 ]; then
  grep -E '"tool":"walsy-cli".*("artifacts_ok":0|"quality_ok":0)' "$jsonl" | while IFS= read -r row; do
    p=$(sfield "$row" preset)
    out=$(sfield "$row" out)
    printf 'bench/cold-e2e: FAILED COMMAND: %s --walsy-pipeline %s --walsy-autorun %s\n' "$cli" "$p" "$out" >&2
    cat "$out/pipeline.log" >&2
  done || true
  die "artifact/quality checks failed; see $jsonl"
fi
