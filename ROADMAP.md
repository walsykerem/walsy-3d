# Roadmap

Open work only, no dates. Everything else is already in `README.md`.

## Correctness

- `--walsy-verdict` per-slice detail stops at ink counts and thin-run ranges; it does not report each slice's overlap or empty-run indices.
- Shape grammar errors carry a line number except the wrong-block-count case, which names the missing views only.

## Renderer

- Single-view render (`front|back|left|right|top|iso`) with an explicit output size; `--walsy-frames` always renders the full turn.
- `check.png` picks one diagnostic angle; a caller cannot ask for a different one.

## Tooling

- Bench rows for the gate chain (cold and warm `--walsy-gates`) beside the carve rows.
