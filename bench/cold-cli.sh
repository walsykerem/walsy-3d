#!/bin/sh
# Fresh clone, one release build pass, then one CLI pipeline run for every preset.
# COLD_E2E_OUT=/tmp/cold-e2e.jsonl sh bench/cold-cli.sh [preset...]
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
out=${COLD_E2E_OUT:-$root/bench/cold-e2e.jsonl}
phases_out=${COLD_E2E_PHASES:-$(dirname "$out")/phases.json}
presets=${*:-apple banana canta fener grape koltuk kule orange pear sandalye sword}
clock() { python3 -c 'import time; print(time.perf_counter())'; }
work=$(mktemp -d "${TMPDIR:-/private/var/folders/_h/qvftqp9j125dppqpdv8kyb8m0000gn/T}/walsy-cold-e2e.XXXXXX")
cleanup() { [ -n "${COLD_E2E_KEEP:-}" ] || rm -rf "$work"; }
trap cleanup EXIT HUP INT TERM
echo "cold-cli work: $work" >&2

mkdir -p "$(dirname "$out")"
: >"$out"

t0=$(clock)
git clone --shared -q "$root" "$work/repo"
t1=$(clock)
clone=$work/repo
core=$work/target/core
aux=$work/target/aux
bin=$work/bin
mkdir -p "$bin"

(
  set -e
  for pkg in scripts-rs app; do
    cargo build --offline -q --release \
      --manifest-path "$clone/rust/$pkg/Cargo.toml" \
      --target-dir "$core"
  done
) &
build_core=$!
(
  set -e
  for pkg in cli mcp; do
    cargo build --offline -q --release \
      --manifest-path "$clone/rust/$pkg/Cargo.toml" \
      --target-dir "$aux"
  done
  cargo build --offline -q --release \
    --manifest-path "$clone/rust/lint-skill/Cargo.toml" \
    --target-dir "$aux"
) &
build_aux=$!
rc_core=0
rc_aux=0
wait "$build_core" || rc_core=$?
wait "$build_aux" || rc_aux=$?
[ "$rc_core" -eq 0 ] || exit "$rc_core"
[ "$rc_aux" -eq 0 ] || exit "$rc_aux"

cp "$core/release/views_to_slices" "$bin/views_to_slices"
for name in walsy-cli walsy-mcp lint-skill; do
  cp "$aux/release/$name" "$bin/$name"
done
t2=$(clock)
python3 -c "print(f'cold-cli phases: clone {($t1-$t0):.3f}s build {($t2-$t1):.3f}s')" >&2

status=0
for preset in $presets; do
  dir=$work/$preset
  mkdir -p "$dir"
  pstart=$(clock)
  set +e
  WALSY_ROOT="$clone" \
  WALSY_CLI="$bin/views_to_slices" \
  WALSY_LINT="$bin/lint-skill" \
  CARGO_TARGET_DIR="$core" \
  TMPDIR="$dir" \
    "$bin/walsy-cli" --walsy-pipeline "$preset" --walsy-autorun "$dir" \
    >"$dir/stdout.txt" 2>"$dir/stderr.txt"
  rc=$?
  pend=$(clock)
  set -e
  [ "$rc" -eq 0 ] || status=1
  python3 - "$preset" "$rc" "$dir" "$out" "$pstart" "$pend" <<'PY'
import json, re, sys
preset, rc, directory, out, start, end = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4], float(sys.argv[5]), float(sys.argv[6])
try:
    timing = json.load(open(f"{directory}/walsy-timing.json", encoding="utf-8"))
    first = int(timing["first_delivery_ms"])
except (OSError, ValueError, KeyError, TypeError):
    first = -1
report = f"{directory}/autopipeline-report.md"
try:
    rows = re.findall(r"^\| [^|]+ \|.*\| (PASS|FAIL|SKIPPED) \|", open(report, encoding="utf-8").read(), re.M)
except OSError:
    rows = []
quality = rc == 0 and first >= 0 and bool(rows) and all(row == "PASS" for row in rows)
row = {
    "preset": preset,
    "status": "pass" if quality else "fail",
    "quality_ok": 1 if quality else 0,
    "first_delivery_ms": first,
    "wall_ms": round((end - start) * 1000, 3),
}
with open(out, "a", encoding="utf-8") as f:
    f.write(json.dumps(row, separators=(",", ":")) + "\n")
print(f"{preset:<10} status={row['status']:<4} quality_ok={row['quality_ok']} first_delivery_ms={first} wall_ms={row['wall_ms']:.0f}")
PY
done
t3=$(clock)
python3 - "$phases_out" "$out" "$t0" "$t1" "$t2" "$t3" <<'PY'
import json, sys
path, rows_path, t0, t1, t2, t3 = sys.argv[1], sys.argv[2], *map(float, sys.argv[3:])
rows = [json.loads(line) for line in open(rows_path, encoding="utf-8") if line.strip()]
data = {
    "clone_ms": round((t1 - t0) * 1000, 3),
    "build_ms": round((t2 - t1) * 1000, 3),
    "presets_ms": round((t3 - t2) * 1000, 3),
    "total_ms": round((t3 - t0) * 1000, 3),
    "per_preset_ms": {row["preset"]: row.get("wall_ms", -1) for row in rows},
}
with open(path, "w", encoding="utf-8") as f:
    json.dump(data, f, separators=(",", ":"))
PY
exit "$status"
