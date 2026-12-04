# bench

Wall-clock cost of carving, one line per preset, appended to `results.jsonl`.
The settler is `views_to_slices --walsy-compose <preset> <tmp> --walsy-verdict`, so
each row also records what the carve produced: slice count and size, strip bytes
and the four-view agreement score. A row without agreement is not comparable to
another row: two strips of the same preset should agree to 3 decimals.

```sh
sh bench/run.sh                          # apple banana grape pear sword, 3 runs each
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

