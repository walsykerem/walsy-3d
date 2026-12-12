#!/bin/sh
# One-shot timed benchmark for the 13 walsy-3d steps.
# Usage: sh bench/oneshot.sh [preset]   (default: apple)
#        KEEP=1 sh bench/oneshot.sh apple   (keep artifacts)
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
preset=${1:-apple}

bin_dir=${WALSY_BIN_DIR:-}
if [ -z "$bin_dir" ]; then
  for candidate in \
    "$root/bin" \
    "$root/rust/app/target/release" \
    "$root/env/walsy-cli-target/release" \
    "${WALSY_HOME_BIN:-}"
  do
    if [ -x "$candidate/views_to_slices" ] && [ -x "$candidate/walsy-cli" ] \
      && [ -x "$candidate/lint-skill" ] && [ -x "$candidate/walsy-mcp" ]; then
      bin_dir=$candidate
      break
    fi
  done
fi
[ -n "$bin_dir" ] || { echo "oneshot: no complete walsy bin dir" >&2; exit 1; }

V=$bin_dir/views_to_slices
C=$bin_dir/walsy-cli
L=$bin_dir/lint-skill
M=$bin_dir/walsy-mcp
D=$(mktemp -d "${TMPDIR:-/tmp}/walsy-oneshot.XXXXXX")
export root D preset V C L M
if [ "${KEEP:-0}" != 1 ]; then
  trap 'rm -rf "$D"' EXIT HUP INT TERM
fi

mkdir -p "$D/src/outputs"
start_all=$(date +%s.%N)
rows=0

clock() { date +%s.%N; }

emit() {
  name=$1
  shift
  s=$(clock)
  set +e
  "$@" >"$D/$name.out" 2>"$D/$name.err"
  rc=$?
  set -e
  e=$(clock)
  sec=$(echo "$e - $s" | bc)
  bytes=$(wc -c <"$D/$name.out" | tr -d ' ')
  printf '| %s | `%s` | %s | %s | %s |\n' "$name" "$*" "$sec" "$bytes" "$rc"
  rows=$((rows + 1))
}

printf '| adım | komut | sn | byte | rc |\n|---|---|---:|---:|---:|\n'

emit başlangıç sh -c 'printf "%s\n" "$D" > "$D/BRIEF.start"'
emit brief sh -c 'printf "Walsy-3d one-shot %s preset: carve, spec, preview, viewer, verdict.\n" "$preset" > "$D/BRIEF.md"'
emit probe_help sh -c '"$C" --version && "$C" --walsy-flags'
emit mcp_help sh -c '"$M" --help'
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}' >"$D/mcp-input.txt"
emit mcp_tools_list sh -c '"$M" < "$D/mcp-input.txt"'
emit lint_check sh -c 'cd "$root" && "$L" check'
emit carve sh -c '"$V" --walsy-compose "$preset" "$D/src/outputs/$preset-slices.png" --walsy-preview "$D/src/outputs/check.png" --walsy-html "$D/src/outputs/viewer.html" --walsy-spec "$D/specs.json" --walsy-verdict > "$D/verdict.json"'
emit plan sh -c 'printf "%s\n" "1. carve $preset" "2. verify contract" > "$D/PLAN.md"'
emit inspect sh -c '"$C" --walsy-inspect "$D/src/outputs/$preset-slices.png"'
emit check_meta sh -c 'sips -g pixelWidth -g pixelHeight "$D/src/outputs/check.png" "$D/src/outputs/$preset-slices.png"'
emit verify_contract sh -c 'cat "$D/specs.json" "$D/verdict.json"'
emit flags_probe sh -c '"$C" --walsy-flags'
emit final_listing sh -c 'find "$D" -type f -exec stat -f "%z %N" {} + | sort -k2'

end_all=$(date +%s.%N)
total=$(echo "$end_all - $start_all" | bc)

printf '\nToplam duvar: %s sn\n' "$total"
printf 'Artifactlar: %s\n' "$D"
printf 'rows=%s\n' "$rows"
[ "$rows" -eq 13 ] || { echo "oneshot: self-check rows=$rows, want 13" >&2; exit 1; }
