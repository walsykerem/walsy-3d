# walsy-3d

Four flat views in, a rotatable pixel-art object out. walsy-3d carves a four-view
sheet into a horizontal slice strip, then turns that strip into a crisp turntable
for Canvas, Godot, Unity or Phaser — no per-angle art passes.

PNG in, PNG out. The toolchain is Rust (carve engine, gate CLI, MCP server, lint)
plus one HTML viewer template and one shell packaging script. Nothing else ships.

```
four-view sheet (PNG or shape spec)
        │  views_to_slices
        ├─ strip PNG          horizontal slices, ground slice left
        ├─ frames sheet PNG   N yaw steps on one shared baseline
        ├─ check.png          four views + four angles + exploded view
        ├─ viewer.html        drag / wheel / arrow-key turntable
        └─ specs.json         real slice size + artifact paths
```

## Quick start

Build the four binaries (shared target dir keeps it fast):

```sh
export CARGO_TARGET_DIR="$PWD/env/walsy-cli-target"
for c in app lint-skill mcp cli; do
  cargo build --offline --release --manifest-path "rust/$c/Cargo.toml"
done

# 1. carve engine
"$CARGO_TARGET_DIR/release/views_to_slices" examples/grape-sheet.png out/grape-slices.png \
  --walsy-frames 16 --walsy-preview out/grape-check.png --walsy-html out/grape-viewer.html

# 2. gate CLI (--walsy-gates builds and runs everything)
"$CARGO_TARGET_DIR/release/walsy-cli" --walsy-flags

# 3. lint only
"$CARGO_TARGET_DIR/release/lint-skill" check

# 4. MCP server on stdio
"$CARGO_TARGET_DIR/release/walsy-mcp"
```

No sheet yet? Carve a built-in preset instead of a PNG:

```sh
views_to_slices --walsy-compose apple out/apple-slices.png --walsy-verdict
```

Presets: run `walsy-cli --list-presets` for the current names. That command
prints the one source list from `rust/scripts-rs/src/compose.rs`.
A plain-text shape spec works too (`examples/sword.shape`, grammar in
`references/walsy_shape.gbnf`):

```sh
views_to_slices --walsy-shape examples/sword.shape out/sword-slices.png
```

## Delivery contract

Input: object name + style intent → one existing preset from `walsy-cli --list-presets`. `--list-presets` is the source of truth for preset names. Map the prompt object before starting the CLI clock; the CLI times carving and delivery from an already chosen preset, not discovery or prompt interpretation.

| Prompt object | Preset |
| --- | --- |
| apple / elma | `apple` |
| banana / muz | `banana` |
| grape / üzüm | `grape` |
| pear / armut | `pear` |
| orange / portakal | `orange` |
| chair / sandalye | `sandalye` |
| armchair / koltuk | `koltuk` |
| sword / kılıç | `sword` |

Bag (`çanta`), lantern (`fener`) and tower (`kule`) have no sheet of their own. They were aliases of `koltuk`, `pear` and `sword`; they are not presets. Ask for one of the eight objects above or use `--walsy-shape` for a new object.

Canonical delivery command (`--walsy-coldstart` is an alias). Run from the skill root:

```sh
env/walsy-cli-target/release/walsy-cli --walsy-pipeline <preset> --walsy-autorun <dir>
```

Deliver from `<dir>/`: `slices.png`, `check.png`, `viewer.html`, `<preset>-angle-20.png`, `<preset>-angle-115.png`, `negative-control.txt`, `tests.log`, `lint-check.log`, `lint-verify.log`, `autopipeline-report.md`.

Quality: view agreement ≥0.6 (`--walsy-strict` refusal is `ERR: strict: ...`, exit 3), two Chrome angle screenshots, negative control, tests, lint check/verify. Timing evidence: `<dir>/autopipeline-report.md`. It separates first image time from total run time; report both from that report for the run you performed. Do not assert a fixed total-time budget or a fixed baseline number here. A claim that a budget was met needs warm release binaries under `env/walsy-cli-target/release/`, a warm gate cache and a timed run you performed: after any source/build change, run one throwaway `walsy-cli --walsy-pipeline apple --walsy-autorun <tmp>` before timing. A cold gate cache costs minutes and is setup, not delivery; no cold build or install inside the timed run.

## CLI reference

`views_to_slices [flags] sheet out` — a four-view sheet PNG plus the output strip
path. With `--walsy-compose`, `--walsy-shape` or `--walsy-autorun` the positionals
become optional. `-h`/`--help` print the usage block and exit 0; bare invocation
prints it with `error: the following arguments are required: sheet, out` and exits 2.
Long flags accept any unique prefix (`--walsy-sli 40`); unknown flags exit 2.
`--version` / `-V` print `views_to_slices 0.1.0` — the app binary's own version line, not `walsy-cli`'s.

| Flag | Default | Effect |
| --- | --- | --- |
| `--walsy-slices N` | auto | slice count, max 128; `0` keeps the sheet's native count |
| `--walsy-top-nose auto\|up\|down` | auto | which end of the sheet is the top view's nose |
| `--walsy-side-nose left\|right` | left | which side the side view faces |
| `--walsy-order auto\|reading` | auto | view order in the sheet |
| `--walsy-colours N` | 24 | palette size limit, 0–256 |
| `--walsy-compose PRESET` | — | draw a named sheet and carve it; replaces the sheet positional |
| `--walsy-shape PATH` | — | plain-text shape spec; `-` reads stdin; conflicts with `--walsy-compose` |
| `--walsy-autorun DIR` | — | derive `<dir>/slices.png`, `check.png`, `viewer.html` |
| `--walsy-autopipeline PRESET` | — | one-shot sheet, carve, preview, viewer, two render angles, negative control, tests, lint check/verify, timing report; needs `--walsy-autorun` |
| `--walsy-shade N` | 0.2 | side-shade strength, 0.0–1.0 |
| `--walsy-round` | off | round the slice ends |
| `--walsy-dark-thresh N` | 70 | outline darkness threshold, 0–255 |
| `--walsy-bg-tol N` | 28 | background tolerance against the sheet's corner colour, 0–255 |
| `--walsy-preview PATH` | — | write the check sheet |
| `--walsy-html PATH` | — | write the HTML turntable viewer |
| `--walsy-normals PATH` | — | write a normal-map PNG of the carve |
| `--walsy-emissive PATH` | — | write an emissive-mask PNG of the carve |
| `--walsy-spec PATH` | — | write `specs.json` and, beside the strip, the drawn `<stem>-sheet.png` |
| `--walsy-frames N` | — | write `<out>-frames.png` with N yaw steps, 1–32 |
| `--walsy-inspect PATH` | — | read a PNG or an OBJ/STL/GLB mesh back as one JSON line; conflicts with every other flag |
| `--walsy-mesh <json|->` | — | evaluate one mesh3d JSON spec (or stdin) and print one JSON line; conflicts with every other flag |
| `--walsy-strict` | off | refuse a degenerate carve with exit 3 |
| `--walsy-verdict` | off | print one line of JSON instead of human progress lines |
| `--walsy-mm-per-px MM` | 1.0 | real-world size of one generated pixel in millimetres; scales `mmPerPx`, `sliceWidthMm`, `sliceHeightMm` in `specs.json`, which always carries them (default 1.0) |
| `--walsy-view` | off | write `check.png` as a 2×2 four-up page (top, side, front, back) instead of the isometric preview; needs `--walsy-preview` |
| `--walsy-size N` | 512 | four-up cell edge in pixels, 64–2048 |
| `--walsy-svg PATH` | — | write the four carved views as one SVG |
| `--walsy-export PATH` | — | write a mesh: `.obj`/`.stl`/`.glb`/`.3mf`/`.step` |
| `--walsy-turntable PATH` | — | write a seven-frame turntable PNG |
| `--walsy-posterize N` | — | snap RGB to N levels per channel, 2–255 |
| `--walsy-quantize N` | — | share one N-colour palette, 1–256 |

`walsy-cli` — one entry point for the gate chain. Every long flag uses the
`--walsy-` prefix and is matched in full (no abbreviations).

| Mode | Effect |
| --- | --- |
| *(bare)*, `-h`, `--help` | print the flag and gate reference |
| `--list-presets` | print `compose.rs::PRESETS`, one name per line; no other work |
| `--walsy-flags` | flag and gate reference |
| `--walsy-shape-spec` (alias `--walsy-gbnf`) | sheet-spec grammar (`references/walsy_shape.gbnf`) |
| `--walsy-gates` | 27 app integration targets (26 `global_*` files plus the `global` harness) + mcp/lint/cli suites + HTML gesture harness + `lint check` |
| `--walsy-verify` | `lint verify` on a pinned, warm target |
| `--walsy-inspect <png-or-mesh>` | read a PNG or an OBJ/STL/GLB mesh back as one JSON line |
| `--walsy-mesh <json|->` | evaluate a mesh3d spec through the app and print one JSON report |
| `--walsy-pipeline <preset> --walsy-autorun <dir>` | carve, render, negative control, report |
| `--version`, `-V`, `version` | print `walsy-cli 0.1.0` and exit 0 |

## MCP server

`walsy-mcp` speaks JSON-RPC 2.0 over stdio (protocol `2024-11-05`) and exposes
exactly four tools:

| Tool | Arguments | Effect |
| --- | --- | --- |
| `walsy_carve` | `sheet`, `out`, `compose`, `shape`, `shape_text`, `order`, `top_nose`, `side_nose`, `slices`, `shade`, `round`, `colours`, `dark_thresh`, `bg_tol`, `mm_per_px`, `view`, `size`, `svg`, `preview`, `html`, `spec`, `frames`, `strict`, `normals`, `emissive`, `export`, `turntable`, `posterize`, `quantize` | strip + `specs.json`, optional check sheet/SVG/viewer/frames/normals/emissive/export/turntable/posterize/quantize |
| `walsy_preview` | `sheet`, `out` | four-view check sheet |
| `walsy_viewer` | `sheet`, `out` | HTML turntable viewer |
| `walsy_lint` | `mode: "check" \| "verify"` | the skill checks |

`walsy-mcp --version` prints the server version; `--log PATH` appends one JSON line per call (`ts`, `tool`, `ok`, `ms`). `walsy_carve` returns the strip image inline and `walsy_preview` returns the check-sheet image inline (up to 1 MiB), so an agent reads either without a second file read.

Wire it up with `mcp/opencode.json.example` (`WALSY_SKILL_DIR`, `WALSY_CLI`,
`WALSY_LINT`).

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | success |
| 1 | runtime error: unreadable input, unshaped views, gate failure |
| 2 | usage error: missing positional, unknown flag or `walsy-cli` mode, unknown preset, out-of-range value |
| 3 | `--walsy-strict` refusal, stderr `ERR: strict: ...` (under 2 slices, a 1px-thin run, view agreement below 0.6) |

## Artifacts

| Path | Written by |
| --- | --- |
| `<out>` | always — the slice strip |
| `<out>` minus extension + `-frames.png` | `--walsy-frames N` |
| preview path | `--walsy-preview` |
| viewer path | `--walsy-html` |
| normals / emissive path | `--walsy-normals`, `--walsy-emissive` |
| `specs.json` | `--walsy-spec` (MCP defaults to `<strip stem>-specs.json`) |
| `<stem>-sheet.png` | drawn sheet for `--walsy-compose` / `--walsy-shape` when `--walsy-spec` is set |
| `<dir>/slices.png`, `check.png`, `viewer.html` | `--walsy-autorun DIR` |
| svg path | `--walsy-svg` |
| export path | `--walsy-export` |
| turntable path | `--walsy-turntable` |
| `<dir>/autopipeline-report.md`, `<preset>-angle-20.png`, `<preset>-angle-115.png`, `negative-control.txt`, `tests.log` | `--walsy-autopipeline` |

`specs.json` keys: `title`, `slices`, `sliceWidth`, `sliceHeight`, `sheet`, `top`,
`side`, `front`, `back`, `strip`, `check`, `viewer`, plus `mmPerPx`,
`sliceWidthMm`, `sliceHeightMm`, always written and scaled by `--walsy-mm-per-px`. Slice size is
read back from the strip on disk, so it is the truth the renderer needs.

## Gate

```sh
cargo build --offline --release --manifest-path rust/cli/Cargo.toml
rust/cli/target/release/walsy-cli --walsy-gates
```

Exit 0 pass, 1 fail. The gate runs the app's 27 integration targets (26
`global_*` files plus the `global` harness) in a scoped thread beside the mcp and
lint global tests, the cli unit tests, the helper unit
suites, the HTML gesture harness (needs a Chrome-family browser; two targets also
need `node`), then `lint check`. `--walsy-pipeline` timing is recorded in its report (see "Delivery contract");
`--walsy-verify` runs the lint half alone. Helpers resolve from `WALSY_CLI` /
`WALSY_LINT`, then the source `rust/<crate>/target/release/` tree, then a shipped
`bin/`. `CARGO_TARGET_DIR` defaults to `<root>/env/walsy-cli-target`.

## Bench

`sh bench/run.sh` carves the presets from `walsy-cli --list-presets` by default
(pass names to change the set) and appends one JSON line per preset to
`bench/results.jsonl`. See `bench/README.md` for the schema and what the numbers
do and do not prove.

## Links

- my linkedin → https://www.linkedin.com/in/kerem-urhan-225870436/
- github star me → https://github.com/walsykerem/walsy-3d


