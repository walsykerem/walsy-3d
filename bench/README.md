# bench

Wall-clock cost of carving, one line per preset, appended to `results.jsonl`.
The settler is `views_to_slices --walsy-compose <preset> <tmp> --walsy-verdict`, so
each row also records what the carve produced: slice count and size, strip bytes
and the four-view agreement score. A row without agreement is not comparable to
another row: two strips of the same preset should agree to 3 decimals.

Both benches time CLI work from an already chosen preset. They do not time
prompt-to-preset interpretation, `--list-presets` discovery or model turns.
`walsy-cli --list-presets` is the source of truth for preset names; the prompt
object to preset table is in `README.md` and `SKILL.md`. Choose the preset before
starting the clock. The canonical delivery command is
`walsy-cli --walsy-pipeline <preset> --walsy-autorun <dir>`; `--walsy-coldstart`
is its alias.

```sh
sh bench/run.sh                          # hard-coded preset list, must match walsy-cli --list-presets, 3 runs each
sh bench/run.sh grape sword              # named presets
OUT=/tmp/x.jsonl RUNS=5 sh bench/run.sh  # elsewhere, more repetitions
```

`run.sh` is POSIX sh with `set -eu`, needs `git` optionally, and takes the first
executable it finds from `$WALSY_VIEWS_TO_SLICES`, `$CARGO_TARGET_DIR`,
`env/walsy-cli-target`, `rust/app/target` or `bin/`. It builds the release
binary when none exists. Timestamps come from `perl -MTime::HiRes` with a
whole-second `date` fallback. Reported `min_ms` is the minimum of `RUNS`
carves, including process spawn.

## Row schema (`results.jsonl`, one object per line)

| Field | Type | Meaning |
| --- | --- | --- |
| `ts` | string | UTC ISO-8601 time the preset finished |
| `commit` | string | `git rev-parse --short HEAD` of the checkout, or `-` |
| `host` | string | `uname -s`-`uname -m` |
| `tool` | string | `views_to_slices` |
| `preset` | string | one name from `walsy-cli --list-presets` (`compose.rs::PRESETS`) |
| `runs` | int | carves timed for this row |
| `min_ms` | int | fastest of those carves |
| `slices` | int | slices in the strip |
| `slice_w`, `slice_h` | int | measured slice size |
| `strip_bytes` | int | strip PNG size |
| `agreement` | float | four-view agreement, 0..1 |

## Reading the numbers

- Compare rows from the same machine, one session, same `commit`. Anything else
  is a different experiment.
- `min_ms` covers process start, sheet assembly, carve and PNG encode. It is not
  a renderer cost and not a gate cost; gate timings live in
  `walsy-cli --walsy-gates` output and in `autopipeline-report.md`.
- `agreement` below 0.6 makes `--walsy-strict` refuse with exit 3. `sword` sits
  near 0.67 and `banana` near 0.63 by design: long thin shapes disagree more
  between the four baked views.
- Slice size follows the requested count: `--walsy-slices 20` on `apple` yields
  19x20 slices, the auto count yields 37x39. So `min_ms` and `strip_bytes` are
  only comparable between rows with the same `slices`.

## End-to-end delivery bench

`sh bench/e2e.sh [preset...]` measures the prompt -> delivered-objects contract.
Its default preset list is hard-coded in `bench/e2e.sh` and must match
`walsy-cli --list-presets`; pass presets explicitly for a controlled run. It appends one JSON line per preset to
`bench/e2e-results.jsonl` (`E2E_RESULTS` overrides the path). Each run uses a
fresh directory under `bench/e2e-out` (`E2E_OUT` overrides it; TMPDIR is used
when that directory cannot be created) and invokes
`walsy-cli --walsy-pipeline <preset> --walsy-autorun <dir>` unchanged. The clock
stops as soon as all required artifacts exist, not when the wrapper exits; the
wrapper's exit status still counts toward quality.

Prewarm once after any source/build change with a throwaway `walsy-cli --walsy-pipeline apple --walsy-autorun <tmp>`; the gate cache is keyed to source mtimes and commit. `e2e.sh` never warms inside the timed window, so a cold cache legitimately reports `delivered:0`.

Resolution happens before the clock starts, with no implicit build:
`$WALSY_CLI`, then `$CARGO_TARGET_DIR/release/walsy-cli`,
`env/walsy-cli-target/release/walsy-cli`, `rust/cli/target/release/walsy-cli`,
`bin/walsy-cli` and finally `PATH`. A missing binary fails with a clear message
before any timing starts. Slice metrics come from
`views_to_slices --walsy-compose <preset> <tmp> --walsy-verdict` when the app
binary is resolvable, otherwise from `specs.json` / the report; those extra
reads are untimed.

Required artifacts: `slices.png`, `check.png`, `viewer.html`,
`<preset>-angle-20.png`, `<preset>-angle-115.png`, `negative-control.txt`,
`tests.log`, `autopipeline-report.md`. Each must be non-empty; PNG
dimensions are read from the IHDR with `od` and must be positive. `specs.json`
is optional fallback metrics, not a delivery requirement. Quality also
requires CLI exit 0, no `FAIL` row in the report, `ok:true` from the verdict,
more than one slice, positive slice size and agreement >= 0.6.

`bench/e2e.sh` runs one warm pipeline on the first preset before the clock, in
`<out>/prewarm.log`. That run builds and executes the gate suite once and stores
a verdict covering both browser arms, so the timed presets are not charged for a
cold suite. A failing warm run stops the bench.

`delivered:1` means `elapsed_ms` below the per-preset contract (`contract_ms`),
`artifacts_ok:1` and `quality_ok:1`; otherwise `delivered:0` and `fail`/`late`
are 1. `elapsed_ms` uses `perl -MTime::HiRes` monotonic with a whole-second
`date` fallback and includes verdict/validation: that is total time. `visual_ms`
is the first image, the first valid angle PNG inside the wait loop, before
verdict and report completion. First image time and total time are separate
clocks; report both from `<dir>/autopipeline-report.md` and these fields for the
run you performed, with no fixed total-time number asserted here. `strip_bytes` is the measured size of
`slices.png`; `verdict_strip_bytes` is the untimed verdict's own count. The
`*_bytes` and `*_w`/`*_h` fields are per-artifact sizes and PNG pixels;
`verdict_ok`, `cli_ok`, `report_ok` expose the quality inputs.

Self-check: `sh -n bench/e2e.sh`, then after a run
`perl -MJSON::PP -e 'decode_json($_) while <>' bench/e2e-results.jsonl`.
An empty result file is valid; a malformed line exits non-zero.

## Cold from-scratch e2e bench

`sh bench/cold-e2e.sh` measures whole delivery cost, not warm
`e2e.sh` number. One monotonic clock starts before setup and stops after the
gate suite: fresh clone of `fix12`, release build of app, lint-skill, mcp and
cli, five preset pipelines, then the full `walsy-cli --walsy-gates` suite.
Presets: `apple banana grape koltuk orange`. Cold-start-to-visual ends at the
first preset's ready signal; `tests_ms` measures the gate suite alone.
It never uses the current checkout's cargo target or gate cache, and appends
one summary row after five per-preset rows from `bench/e2e.sh`.

```sh
sh bench/cold-e2e.sh
COLD_E2E_OUT=/tmp/walsy-cold-e2e.jsonl sh bench/cold-e2e.sh
COLD_E2E_ARTIFACTS=/tmp/walsy-cold-e2e-out sh bench/cold-e2e.sh
```

`COLD_E2E_OUT` is the JSONL path (default `$TMPDIR/walsy-cold-e2e.jsonl`).
`COLD_E2E_ARTIFACTS` is the artifact directory (default inside the fresh work
dir). The work dir and logs are kept and printed. `WALSY_CLI` is set for
`bench/e2e.sh` as requested, but the built CLI is wrapped: `--walsy-compose`
is forwarded to the built `views_to_slices` (the same path is also used as the
app by `e2e.sh`), and every other mode unsets `WALSY_CLI` before exec because
`rust/cli` reuses that env var as its app-helper override. A nonzero
per-preset row stops the script and prints the exact pipeline command and its
`pipeline.log`; `bench/e2e.sh` exits nonzero on any failed row.
Builds use an offline-first cargo command with an online retry per manifest;
`build_offline_fallback` and `offline_failures` record that path. Tests are offline-only: one
`walsy-cli --walsy-gates` run covers the app integration tests, lint-skill, scripts-rs, cli and mcp
suites in parallel.

### Cold summary row schema (last JSONL line)

| Field | Type | Meaning |
| --- | --- | --- |
| `ts` | string | UTC ISO-8601 time the run finished |
| `commit`, `host`, `branch` | string | cloned commit, `uname` host, `fix12` |
| `tool` | string | `walsy-cold-e2e` |
| `work`, `jsonl`, `artifacts_dir` | string | fresh work dir, JSONL path, artifact dir |
| `presets` | int | number of e2e rows; always 5 |
| `clone_ms`, `build_ms`, `prewarm_ms`, `tests_ms` | int | phase wall time; prewarm overlaps e2e, tests are the post-visual gate run |
| `first_delivery_ms` | int | run start to first preset's `visual_ms`; the cold-start first-image gate |
| `remaining_delivery_ms` | int | `total_ms - first_delivery_ms`; remaining presets + gate suite |
| `total_ms` | int | whole run, one monotonic clock |
| `within_total_30s`, `within_300s` | int | 1 when `total_ms` is below the short-total / long-total thresholds (`contract_ms` / 300 s) |
| `within_contract` | int | 1 when all 5 e2e rows report `delivered:1` (per-preset 30-second gate) |
| `all_artifacts_ok`, `all_quality_ok` | int | 1 only when all 5 e2e rows agree |
| `all_delivered` | int | 1 only when all 5 e2e rows report `delivered:1`, which includes `e2e.sh`'s 30-second pipeline gate |
| `any_fail` | int | 1 on delivered/artifact/quality failure, first visual over the 30-second threshold, or total over 300 s |
| `late` | int | 1 when `total_ms` > 30000; informational here, not a delivery failure |
| `build_offline_fallback`, `offline_failures` | int | online retry used / number of offline build failures |
| `contract_ms` | int | per-preset first-image/contract threshold in ms, kept for comparison with `e2e.sh` |

Five rows before the summary keep the `bench/e2e.sh` schema above; their
`elapsed_ms` includes verdict and validation. `within_total_30s` therefore answers a different
question from `e2e.sh` `delivered`, which is 30-second per-preset. A cold run can
have `within_total_30s:0`, `within_contract:1`, `all_delivered:1` and `any_fail:0` when every preset still
passes artifact and quality checks, first visual is within the 30-second threshold, and the whole run
is within 300 s. The script exits 1 for delivered/artifact/quality failure,
`visual_within_30s:0`, or `within_300s:0`. `within_total_30s:0` alone does not
fail the run.

