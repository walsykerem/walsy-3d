# bench

Wall-clock cost of carving, one line per preset, appended to `results.jsonl`.
The settler is `views_to_slices --walsy-compose <preset> <tmp> --walsy-verdict`, so
each row also records what the carve produced: slice count and size, strip bytes
and the four-view agreement score. A row without agreement is not comparable to
another row: two strips of the same preset should agree to 3 decimals.

```sh
sh bench/run.sh                          # all eight presets, 3 runs each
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
| `preset` | string | one of the eight compose names |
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

`sh bench/e2e.sh [preset...]` (default `apple grape pear sword`) measures the
prompt -> delivered-objects contract. It appends one JSON line per preset to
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

`delivered:1` means elapsed <= 30000 ms, `artifacts_ok:1` and `quality_ok:1`;
otherwise `delivered:0` and `fail`/`late` are 1. `elapsed_ms` uses `perl -MTime::HiRes`
with a whole-second `date` fallback. `strip_bytes` is the measured size of
`slices.png`; `verdict_strip_bytes` is the untimed verdict's own count. The
`*_bytes` and `*_w`/`*_h` fields are per-artifact sizes and PNG pixels.

Self-check: `sh -n bench/e2e.sh`, then after a run
`perl -MJSON::PP -e 'decode_json($_) while <>' bench/e2e-results.jsonl`.
An empty result file is valid; a malformed line exits non-zero.

