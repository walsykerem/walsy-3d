#!/bin/sh
set -eu
root=${1:-.}
python3 - "$root" <<'PY'
import json, pathlib, re, sys
root = pathlib.Path(sys.argv[1])
cold = root / "cold-results.jsonl"
gates = root / "gates-summary.json"
tests = root / "tests.log"
errors = []
if not cold.exists():
    errors.append("cold-results.jsonl missing")
else:
    rows = {}
    for line in cold.read_text().splitlines():
        try:
            row = json.loads(line)
        except json.JSONDecodeError:
            errors.append("invalid cold JSONL line")
            continue
        if "preset" in row:
            rows[row["preset"]] = row
    for preset in ("apple",):
        row = rows.get(preset)
        if row is None:
            errors.append(f"{preset}: missing")
            continue
        for field in ("artifacts_ok", "quality_ok", "cli_ok", "verdict_ok", "report_ok", "quality_pass"):
            if row.get(field) != 1 and row.get(field) is not True:
                errors.append(f"{preset}: {field} not 1")
        if row.get("fail") != 0:
            errors.append(f"{preset}: fail={row.get('fail')}")
        if row.get("late") != 0:
            errors.append(f"{preset}: late={row.get('late')}")
        if int(row.get("first_delivery_ms", 999999)) >= 30000:
            errors.append(f"{preset}: first_delivery_ms={row.get('first_delivery_ms')}")
        if int(row.get("total_ms", 999999)) >= 80000:
            errors.append(f"{preset}: total_ms={row.get('total_ms')}")
cli = root / "cold-cli-results.jsonl"
if not cli.exists():
    errors.append("cold-cli-results.jsonl missing")
else:
    cli_rows = {}
    for line in cli.read_text().splitlines():
        try:
            row = json.loads(line)
        except json.JSONDecodeError:
            errors.append("invalid cold-cli JSONL line")
            continue
        cli_rows[row.get("preset")] = row
    for preset in ("apple", "banana", "canta", "fener", "grape", "koltuk", "kule", "orange", "pear", "sandalye", "sword"):
        row = cli_rows.get(preset)
        if row is None:
            errors.append(f"cli {preset}: missing")
            continue
        if row.get("status") != "pass" or row.get("quality_ok") != 1:
            errors.append(f"cli {preset}: status={row.get('status')} quality_ok={row.get('quality_ok')}")
        if int(row.get("first_delivery_ms", 999999)) >= 30000:
            errors.append(f"cli {preset}: first_delivery_ms={row.get('first_delivery_ms')}")

if not gates.exists():
    errors.append("gates-summary.json missing")
else:
    try:
        summary = json.loads(gates.read_text())
        if summary.get("ok") is not True:
            errors.append("gates ok is not true")
        for name, gate in summary.get("gates", {}).items():
            if not gate.get("ok"):
                errors.append(f"gate {name} failed")
    except json.JSONDecodeError:
        errors.append("invalid gates-summary.json")
if not tests.exists():
    errors.append("tests.log missing")
else:
    text = tests.read_text()
    if "FAILED" in text or text.count("test result: ok.") < 2:
        errors.append("tests.log has failures or too few suites")
secret = re.compile("evren" + "_llm_" + "[A-Za-z0-9]+")
for path in root.rglob("*"):
    if not path.is_file() or any(part in {"target", ".git"} for part in path.parts):
        continue
    try:
        text = path.read_text()
    except (UnicodeDecodeError, OSError):
        continue
    if secret.search(text):
        errors.append(f"secret in {path.relative_to(root)}")
if errors:
    for error in errors:
        print(error, file=sys.stderr)
    sys.exit(1)
print("final verification ok")
PY
