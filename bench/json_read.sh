#!/bin/sh
set -eu

python3 - "$@" <<'PY'
import json
import sys

args = sys.argv[1:]
if not args:
    sys.stderr.write("usage: json_read.sh <mode> [args]\n")
    raise SystemExit(2)
mode, rest = args[0], args[1:]


def parse(text):
    rows = []
    for line in text.splitlines():
        if not line.strip():
            continue
        try:
            obj = json.loads(line)
        except ValueError:
            continue
        if isinstance(obj, dict):
            rows.append(obj)
    if not rows:
        try:
            obj = json.loads(text)
        except ValueError:
            obj = None
        if isinstance(obj, dict):
            rows.append(obj)
    return rows


def read(paths):
    rows = []
    for path in paths:
        try:
            with open(path, encoding="utf-8", errors="replace") as fh:
                rows.extend(parse(fh.read()))
        except OSError:
            pass
    return rows


def field(obj, name, default=None):
    return obj.get(name, default) if isinstance(obj, dict) else default


def is_ok(value):
    return value == 1 or value is True


def quality(obj):
    return (is_ok(field(obj, "quality_ok"))
            or field(obj, "quality_pass") is True
            or field(obj, "status") == "pass")


def emit(value):
    if isinstance(value, bool):
        print("true" if value else "false")
    elif isinstance(value, (str, int, float)):
        print(value)
    else:
        print(json.dumps(value, separators=(",", ":")))


if mode == "rows":
    for row in read(rest):
        print(json.dumps(row, separators=(",", ":")))
elif mode == "quality":
    print(1 if any(quality(row) for row in read(rest)) else 0)
elif mode == "field":
    name = rest[0]
    for row in read(rest[1:]):
        value = field(row, name)
        if value is not None:
            emit(value)
            break
elif mode == "preset-field":
    preset, name, path = rest[0], rest[1], rest[2]
    default = rest[3] if len(rest) > 3 else None
    for row in read([path]):
        if field(row, "preset") == preset:
            emit(field(row, name, default))
            break
    else:
        emit(default)
elif mode == "presets":
    seen = []
    for row in read(rest):
        preset = field(row, "preset")
        if isinstance(preset, str) and preset not in seen:
            seen.append(preset)
    for preset in seen:
        print(preset)
elif mode == "has-preset":
    preset, path = rest[0], rest[1]
    found = any(field(row, "preset") == preset for row in read([path]))
    print(1 if found else 0)
elif mode == "gates-ok":
    rows = read(rest)
    ok = bool(rows) and rows[0].get("ok") is True
    gates = rows[0].get("gates", {}) if rows else {}
    extras = [rows[0].get(name) if rows else None for name in ("cargo", "e2e")]
    all_gates = list(gates.values()) + extras
    ok = ok and bool(gates) and all(isinstance(g, dict) for g in all_gates) and all(
        g.get("skipped") is True or g.get("ok") is True for g in all_gates
    )
    print(1 if ok else 0)
elif mode == "valid-jsonl":
    path = rest[0]
    try:
        with open(path, encoding="utf-8", errors="replace") as fh:
            lines = [line for line in fh.read().splitlines() if line.strip()]
        ok = all(isinstance(json.loads(line), dict) for line in lines)
    except (OSError, ValueError):
        ok = False
    print(1 if ok else 0)
elif mode == "valid-json":
    path = rest[0]
    try:
        with open(path, encoding="utf-8", errors="replace") as fh:
            ok = isinstance(json.loads(fh.read()), dict)
    except (OSError, ValueError):
        ok = False
    print(1 if ok else 0)
else:
    sys.stderr.write("json_read.sh: unknown mode: " + mode + "\n")
    raise SystemExit(2)
PY
