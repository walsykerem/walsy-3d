#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
mode=${BUILD_MODE:-build}
work=$(mktemp -d "${TMPDIR:-/tmp}/walsy-build-timing.XXXXXX")
if [ "${KEEP:-0}" = 1 ]; then
  printf 'work=%s\n' "$work"
else
  trap 'rm -rf "$work"' EXIT HUP INT TERM
fi

git clone -q "$root" "$work/repo"
python3 - "$mode" "$work/repo" "$work/target" <<'PY'
import pathlib
import subprocess
import sys
import time

mode, repo, target = sys.argv[1], pathlib.Path(sys.argv[2]), pathlib.Path(sys.argv[3])
test_names = {
    "app": [
        "global_a1_cli_contract", "global_a1_pipeline_index", "global_a1_global_html",
        "global_a1_skill_gate", "global_a1_autopipeline_gates", "global_a2_front_back_mirror",
        "global_a2_side_nose", "global_a2_slices_max", "global_a2_slices_one",
        "global_a2_slices_zero", "global_t01_payload_contract", "global_t02_slice_contract",
        "global_t03_dog_parity", "global_t04_turntable", "global_t05_zoom_anchor",
        "global_t06_slide_scan", "global_t07_projection", "global_t08_html_links",
        "global_t10_gate_chain", "global_t12_viewer_keys", "global_t12_viewer_script_drift",
        "global_t_presets",
    ],
    "mcp": ["global_t11_mcp_protocol"],
    "lint-skill": ["global_t09_lint_negative"],
}
packages = ("scripts-rs", "app", "cli", "lint-skill", "mcp") if mode == "build" else tuple(test_names)
total_ns = 0
for package in packages:
    command = [
        "cargo", "build" if mode == "build" else "test",
        "--offline", "-q", "--release" if mode == "build" else "--no-run",
        "--timings",
        "--manifest-path", str(repo / "rust" / package / "Cargo.toml"),
        "--target-dir", str(target),
    ]
    if mode == "test":
        for name in test_names[package]:
            command.extend(("--test", name))
    start = time.perf_counter_ns()
    proc = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    elapsed = time.perf_counter_ns() - start
    total_ns += elapsed
    verb = "build" if mode == "build" else "test-binaries"
    print(f"{verb} {package:<10} {elapsed / 1e6:.3f} ms rc={proc.returncode}", flush=True)
    if proc.returncode:
        sys.stderr.write(proc.stderr)
        raise SystemExit(proc.returncode)
    report = proc.stderr.strip().splitlines()[-1] if proc.stderr.strip() else ""
    if report:
        print(f"  {report}", flush=True)
if mode == "build":
    for name in ("views_to_slices", "walsy-cli", "lint-skill", "walsy-mcp"):
        if not (target / "release" / name).is_file():
            raise SystemExit(f"missing binary: {name}")
print(f"{mode} total {total_ns / 1e6:.3f} ms", flush=True)
print(f"cargo reports: {target}", flush=True)
PY
