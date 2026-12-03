# Roadmap

Open work only, no dates. Everything else is already in `README.md`.

## Correctness

- Per-slice measurement in `--walsy-verdict`: empty runs, overlap, thin-run index list. Today the verdict carries strip-wide `agreement` only.
- Shape grammar errors point at the offending line number instead of the whole spec.

## Renderer

- Single-view render (`front|back|left|right|top|iso`) with an explicit output size; `--walsy-frames` always renders the full turn.
- `check.png` picks one diagnostic angle; a caller cannot ask for a different one.

## MCP surface

- Inline image content block in the `walsy_carve` response, so an agent can look at the strip without a second file read.
- Optional JSONL session log for reproducibility.

## Tooling

- Bench rows for the gate chain (cold and warm `--walsy-gates`) beside the carve rows.
- Install path: packaged skill still ships build targets next to `rust/` when `lint-skill verify` runs in the installed tree.
