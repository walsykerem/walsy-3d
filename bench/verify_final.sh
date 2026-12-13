#!/bin/sh
set -eu

root=${1:-.}
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
reader="$here/json_read.sh"
errors=0
cli_presets="apple banana grape koltuk orange pear sandalye sword"

err() {
  printf '%s\n' "$1" >&2
  errors=$((errors + 1))
}

num_ge() {
  awk -v a="$1" -v b="$2" 'BEGIN { exit !(a + 0 >= b + 0) }'
}

check_ok_field() {
  value=$(sh "$reader" preset-field "$1" "$2" "$3" "")
  case "$value" in
    1|true) ;;
    *) err "$1: $2 not 1" ;;
  esac
}

cold="$root/cold-results.jsonl"
cli="$root/cold-cli-results.jsonl"
gates="$root/gates-summary.json"
tests="$root/tests.log"

if [ ! -f "$cold" ]; then
  err "cold-results.jsonl missing"
elif [ "$(sh "$reader" valid-jsonl "$cold")" != 1 ]; then
  err "invalid cold-results.jsonl line"
elif [ "$(sh "$reader" has-preset "$cold" apple)" != 1 ]; then
  err "apple: missing"
else
  for field in artifacts_ok quality_ok cli_ok verdict_ok report_ok quality_pass; do
    check_ok_field apple "$field" "$cold"
  done
  fail=$(sh "$reader" preset-field apple fail "$cold" 0)
  [ "$fail" = 0 ] || err "apple: fail=$fail"
  late=$(sh "$reader" preset-field apple late "$cold" 0)
  [ "$late" = 0 ] || err "apple: late=$late"
  first=$(sh "$reader" preset-field apple first_delivery_ms "$cold" 999999)
  num_ge "$first" 30000 && err "apple: first_delivery_ms=$first"
  total=$(sh "$reader" preset-field apple total_ms "$cold" 999999)
  num_ge "$total" 80000 && err "apple: total_ms=$total"
fi

if [ ! -f "$cli" ]; then
  err "cold-cli-results.jsonl missing"
elif [ "$(sh "$reader" valid-jsonl "$cli")" != 1 ]; then
  err "invalid cold-cli-results.jsonl line"
else
  for preset in $cli_presets; do
    if [ "$(sh "$reader" has-preset "$cli" "$preset")" != 1 ]; then
      err "cli $preset: missing"
      continue
    fi
    status=$(sh "$reader" preset-field "$preset" status "$cli" "")
    [ "$status" = pass ] || err "cli $preset: status=$status"
    check_ok_field "$preset" quality_ok "$cli"
    first=$(sh "$reader" preset-field "$preset" first_delivery_ms "$cli" 999999)
    num_ge "$first" 30000 && err "cli $preset: first_delivery_ms=$first"
  done
fi

if [ ! -f "$gates" ]; then
  err "gates-summary.json missing"
elif [ "$(sh "$reader" valid-json "$gates")" != 1 ]; then
  err "invalid gates-summary.json"
elif [ "$(sh "$reader" gates-ok "$gates")" != 1 ]; then
  err "gates ok is not true"
fi

if [ ! -f "$tests" ]; then
  err "tests.log missing"
else
  suites=$(grep -c 'test result: ok\.' "$tests" || true)
  if grep -q 'FAILED' "$tests" || [ "$suites" -lt 2 ]; then
    err "tests.log has failures or too few suites"
  fi
  if grep -q 'DEFERRED' "$tests"; then
    err "tests.log has deferred rows"
  fi
fi

if grep -R -q --include=autopipeline-report.md '| DEFERRED |' "$root" 2>/dev/null; then
  err "autopipeline report has DEFERRED rows"
fi

secret_errors=$(python3 - "$root" <<'PY'
import pathlib
import re
import sys

root = pathlib.Path(sys.argv[1])
pattern = re.compile("evren" + "_llm_" + "[A-Za-z0-9]+")
count = 0
for path in root.rglob("*"):
    if not path.is_file() or any(part in {"target", ".git"} for part in path.parts):
        continue
    try:
        text = path.read_text()
    except (UnicodeDecodeError, OSError):
        continue
    if pattern.search(text):
        print("secret in " + str(path.relative_to(root)), file=sys.stderr)
        count += 1
print(count)
PY
)
errors=$((errors + secret_errors))

if [ "$errors" -ne 0 ]; then
  exit 1
fi
printf 'final verification ok\n'
