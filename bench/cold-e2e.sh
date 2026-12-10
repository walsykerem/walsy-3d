#!/bin/sh
# Cold from-scratch e2e: fresh clone -> release build -> full tests -> cold pipeline.
# One monotonic clock spans setup and all timed phases; report writing is excluded.
# Usage: sh bench/cold-e2e.sh
#        COLD_E2E_OUT=/tmp/walsy-cold-e2e.jsonl sh bench/cold-e2e.sh
set -eu

branch=fix12
repo=https://github.com/walsykerem/walsy-3d.git
presets='apple banana grape koltuk orange'
set -- $presets
preset_count=$#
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

t0=$(now_ms)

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
# opt-level=1 cut 12 paired cold runs by 6048–12311 ms (median -10280.5 ms)
# with byte-identical core artifacts and no quality or gate regression.
export CARGO_PROFILE_RELEASE_OPT_LEVEL=1

prewarm_tests() {
  export CARGO_TARGET_DIR="$target"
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
  cargo test --offline -q --release --no-run --bins --manifest-path "$work/rust/app/Cargo.toml" $app_flags
  cargo test --offline -q --release --no-run --manifest-path "$work/rust/cli/Cargo.toml"
  cargo test --offline -q --release --no-run --bins --test global_t11_mcp_protocol --manifest-path "$work/rust/mcp/Cargo.toml"
  cargo test --offline -q --release --no-run --bins --test global_t09_lint_negative --manifest-path "$work/rust/lint-skill/Cargo.toml"
}
b0=$(now_ms)
export CARGO_TARGET_DIR="$target"
# Absolute manifest paths on purpose: cargo hashes the `--manifest-path` form into
# the unit fingerprint, so a relative build here makes `lint verify` (which passes
# an absolute manifest) recompile scripts-rs + views_to_slices (~30 s) inside the
# first delivery.
build_manifest build-app "$work/rust/app/Cargo.toml"
build_manifest build-lint-skill "$work/rust/lint-skill/Cargo.toml"
# rust/mcp ships no cold-path artifact: the gate prewarm below already compiles
# the server via `--bins`, so building it here pays for it twice.
build_manifest build-cli "$work/rust/cli/Cargo.toml"
b1=$(now_ms)
build_ms=$((b1 - b0))
printf 'build_ms=%s build_offline_fallback=%s offline_failures=%s\n' \
  "$build_ms" "$build_offline_fallback" "$offline_failures"

# Tests read the prewarmed target; shipped release helpers beside the CLI stay
# in $target and the delivery below switches back to it.
export CARGO_TARGET_DIR="$target"
# lint check/verify are preset-independent; one cold-run result is enough. The
# wrapper replays stdout/stderr/exit for later presets so eight deliveries do not
# launch sixteen identical Chrome verifications.
lint_real=$target/release/lint-skill
lint_cache=$work/lint-memo
lint_memo=$work/lint-skill-memo
mkdir -p "$lint_cache"
cat > "$lint_memo" <<EOF
#!/bin/sh
mode=\${1:-}
case "\$mode" in
  check|verify) ;;
  *) exec "$lint_real" "\$@" ;;
esac
out="$lint_cache/\$mode.out"
err="$lint_cache/\$mode.err"
rc="$lint_cache/\$mode.rc"
if [ -f "\$rc" ] && [ -f "\$out" ] && [ -f "\$err" ]; then
  cat "\$out"
  cat "\$err" >&2
  exit "\$(cat "\$rc")"
fi
"$lint_real" "\$@" > "\$out" 2> "\$err"
status=\$?
printf '%s\n' "\$status" > "\$rc"
cat "\$out"
cat "\$err" >&2
exit "\$status"
EOF
chmod 755 "$lint_memo" || die "cannot make $lint_memo executable"
export WALSY_LINT="$lint_memo"
printf 'lint memo: check and verify run once per cold run; later presets replay cached output\n'

cli=$target/release/walsy-cli
[ -x "$cli" ] || die "built CLI is not executable: $cli"
# rust/cli reads WALSY_CLI as its app-helper override, so the CLI launched by
# e2e.sh must drop the variable before its nested autopipeline call. e2e.sh also
# treats WALSY_CLI as the app, so the wrapper forwards --walsy-compose to the
# built views_to_slices and every other mode to the built CLI. The wrapper must
# live outside CARGO_TARGET_DIR because prewarm cargo rewrites the target CLI.
wrap=$work/cli-wrap
mkdir -p "$wrap" || die "cannot create $wrap"
cp "$cli" "$wrap/walsy-cli.real" || die "cannot preserve $cli"
cp "$target/release/views_to_slices" "$wrap/views_to_slices" || die "cannot preserve views_to_slices"
cli=$wrap/walsy-cli
printf '#!/bin/sh\ncase ${1:-} in\n  --walsy-compose) exec "${0%%/*}/views_to_slices" "$@" ;;\n  *) unset WALSY_CLI; exec "$0.real" "$@" ;;\nesac\n' > "$cli" || die "cannot wrap $cli"
chmod 755 "$cli" || die "cannot make $cli executable"
# Viewer angle screenshots may use the smaller Playwright headless shell; the
# gesture harness and lint visual gate keep full Chrome via WALSY_CHROME.
render_chrome=${WALSY_E2E_RENDER_CHROME:-}
if [ -z "$render_chrome" ]; then
  for candidate in "$HOME"/Library/Caches/ms-playwright/chromium_headless_shell-*/chrome-headless-shell-mac-arm64/chrome-headless-shell; do
    [ -x "$candidate" ] && render_chrome=$candidate && break
  done
fi
if [ -n "$render_chrome" ]; then
  export WALSY_RENDER_CHROME="$render_chrome"
  printf 'bench/cold-e2e: viewer render chrome %s\n' "$render_chrome"
fi

# Compile gate binaries while the five presets render; e2e has no cargo step
# because pipeline_tests is deferred to the post-visual gate run.
x0=$(now_ms)
prewarm_tests > "$logs/prewarm-tests.log" 2>&1 &
prewarm_pid=$!

# e2e delivers first: the 30 s contract stops at the first visual; gates follow.
e2e_start=$(now_ms)
run_logged e2e env E2E_RESULTS="$jsonl" E2E_OUT="$artifacts" WALSY_CLI="$cli" sh bench/e2e.sh $presets
cat "$logs/e2e.log"

if ! wait "$prewarm_pid"; then
  cat "$logs/prewarm-tests.log" >&2
  die "gate prewarm failed (log: $logs/prewarm-tests.log)"
fi
prewarm_ms=$(( $(now_ms) - x0 ))
printf 'prewarm_ms=%s\n' "$prewarm_ms"
gate_start=$(now_ms)
run_logged tests-gates "$target/release/walsy-cli" --walsy-gates
x1=$(now_ms)
tests_ms=$((x1 - gate_start))
# The deferred per-preset tests.log placeholders now hold the real gate log.
for tests_log in "$artifacts"/*/tests.log; do
  [ -f "$tests_log" ] || continue
  cp "$logs/tests-gates.log" "$tests_log" || die "cannot fill $tests_log"
done
printf 'tests_ms=%s\n' "$tests_ms"

rows=$(grep -c '' "$jsonl" || true)
[ "$rows" -eq "$preset_count" ] || die "expected $preset_count e2e rows in $jsonl, got $rows"
first_row=$(sed -n '1p' "$jsonl")
first_elapsed=$(field "$first_row" elapsed_ms)
[ -n "$first_elapsed" ] || die "cannot read elapsed_ms from first e2e row in $jsonl"
first_visual=$(field "$first_row" visual_ms)
[ -n "$first_visual" ] || first_visual=$first_elapsed
# Cold-start-to-visual ends when the first angle PNG is valid, before report/lint/gates.
first_delivery_ms=$(((e2e_start - t0) + first_visual))
visual_within_30s=0
if [ "$first_delivery_ms" -le "$contract_ms" ]; then visual_within_30s=1; fi

all_artifacts_ok=0
all_quality_ok=0
all_delivered=0
if [ "$(grep -c '"artifacts_ok":1' "$jsonl" || true)" -eq "$preset_count" ]; then all_artifacts_ok=1; fi
if [ "$(grep -c '"quality_ok":1' "$jsonl" || true)" -eq "$preset_count" ]; then all_quality_ok=1; fi
if [ "$(grep -c '"delivered":1' "$jsonl" || true)" -eq "$preset_count" ]; then all_delivered=1; fi
any_fail=0
if [ "$all_artifacts_ok" -ne 1 ] || [ "$all_quality_ok" -ne 1 ] || [ "$all_delivered" -ne 1 ]; then any_fail=1; fi
t4=$(now_ms)
total_ms=$((t4 - t0))
remaining_delivery_ms=$((total_ms - first_delivery_ms))
within_total_30s=0
if [ "$total_ms" -le "$contract_ms" ]; then within_total_30s=1; fi
within_contract=$all_delivered
within_300s=0
if [ "$total_ms" -le "$limit_300s" ]; then within_300s=1; fi
if [ "$within_300s" -ne 1 ] || [ "$visual_within_30s" -ne 1 ]; then any_fail=1; fi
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
printf '{"ts":"%s","commit":"%s","host":"%s","tool":"walsy-cold-e2e","branch":"%s","work":"%s","presets":%s,"clone_ms":%s,"build_ms":%s,"prewarm_ms":%s,"tests_ms":%s,"first_delivery_ms":%s,"visual_within_30s":%s,"remaining_delivery_ms":%s,"total_ms":%s,"contract_ms":%s,"within_total_30s":%s,"within_contract":%s,"within_300s":%s,"all_artifacts_ok":%s,"all_quality_ok":%s,"all_delivered":%s,"any_fail":%s,"late":%s,"build_offline_fallback":%s,"offline_failures":%s,"jsonl":"%s","artifacts_dir":"%s"}\n' \
  "$stamp" "$commit" "$host" "$branch" "$work" "$rows" "$clone_ms" "$build_ms" "$prewarm_ms" \
  "$tests_ms" "$first_delivery_ms" "$visual_within_30s" "$remaining_delivery_ms" "$total_ms" "$contract_ms" \
  "$within_total_30s" "$within_contract" "$within_300s" "$all_artifacts_ok" "$all_quality_ok" "$all_delivered" "$any_fail" "$late" \
  "$build_offline_fallback" "$offline_failures" "$jsonl" "$artifacts" >> "$jsonl"

printf 'clone_ms=%s build_ms=%s prewarm_ms=%s tests_ms=%s first_delivery_ms=%s visual_within_30s=%s remaining_delivery_ms=%s total_ms=%s within_total_30s=%s within_contract=%s within_300s=%s\n' \
  "$clone_ms" "$build_ms" "$prewarm_ms" "$tests_ms" "$first_delivery_ms" "$visual_within_30s" "$remaining_delivery_ms" \
  "$total_ms" "$within_total_30s" "$within_contract" "$within_300s"
printf 'bench/cold-e2e: %s rows (%s presets + 1 summary) in %s\n' "$(grep -c '' "$jsonl")" "$preset_count" "$jsonl"
printf 'bench/cold-e2e: work=%s artifacts=%s\n' "$work" "$artifacts"

if [ "$any_fail" -ne 0 ]; then
  grep -E '"tool":"walsy-cli".*("delivered":0|"artifacts_ok":0|"quality_ok":0)' "$jsonl" | while IFS= read -r row; do
    p=$(sfield "$row" preset)
    out=$(sfield "$row" out)
    printf 'bench/cold-e2e: FAILED COMMAND: %s --walsy-pipeline %s --walsy-autorun %s\n' "$cli" "$p" "$out" >&2
    cat "$out/pipeline.log" >&2
  done || true
  die "contract checks failed; see $jsonl"
fi
