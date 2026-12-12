#!/bin/sh
# Paired comparison of three objects. One line per object; all fields come from that object's run.
# Usage: COMPARE_CMD='command' sh bench/e2e-compare.sh obj1 obj2 obj3
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)

[ "$#" -eq 3 ] || { printf 'compare: expected three object names\n' >&2; exit 2; }
[ -n "${COMPARE_CMD:-}" ] || { printf 'compare: COMPARE_CMD is required\n' >&2; exit 2; }

clock() { python3 -c 'import time; print(time.perf_counter())'; }
loadavg() {
  if [ -r /proc/loadavg ]; then
    cut -d' ' -f1-3 /proc/loadavg
  else
    sysctl -n vm.loadavg 2>/dev/null || printf -- '-\n'
  fi
}

for object do
  out=$(mktemp "${TMPDIR:-/tmp}/walsy-compare.XXXXXX")
  err=$(mktemp "${TMPDIR:-/tmp}/walsy-compare.XXXXXX")
  timing=$(mktemp "${TMPDIR:-/tmp}/walsy-compare.XXXXXX")
  load_before=$(loadavg)
  start=$(clock)
  set +e
  { time COMPARE_OBJECT=$object sh -c "$COMPARE_CMD" >"$out" 2>"$err"; } 2>"$timing"
  rc=$?
  set -e
  end=$(clock)
  load_after=$(loadavg)
  wall_ms=$(python3 -c "print(round(($end - $start) * 1000, 3))")
  cpu=$(tr '\n\t\r' '   ' <"$timing")
  quality=0
  if [ "$rc" -eq 0 ] && [ "$(sh "$root/bench/json_read.sh" quality "$out" "$err")" = 1 ]; then
    quality=1
  fi
  printf '{"object":"%s","wall_ms":%s,"cpu":"%s","load_before":"%s","load_after":"%s","rc":%s,"quality":%s}\n' \
    "$object" "$wall_ms" "$cpu" "$load_before" "$load_after" "$rc" "$quality"
  rm -f "$out" "$err" "$timing"
done
