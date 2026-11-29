# Fast gate CLI

`walsy-cli` lives in `rust/cli/` (`Cargo.toml`, `src/main.rs`). Std-only, no added dependencies. Build and run:

```
cargo build --offline --release --manifest-path rust/cli/Cargo.toml
rust/cli/target/release/walsy-cli --walsy-gates
```

Bare invocation prints the reference: every long flag uses the `--walsy-` prefix. Global tests run before `check` / `verify`.

| Mode | Effect |
| --- | --- |
| `--walsy-flags` | Lists supported `--walsy-*` flags |
| `--walsy-gates` | Runs the 16 global test targets before the gates |
| `--walsy-verify` | Runs the measured verify path |
| `--walsy-pipeline <preset> --walsy-autorun <dir>` | Runs the preset in `<dir>`; report at `<dir>/autopipeline-report.md` |

`--walsy-autorun <dir>` is required with `--walsy-pipeline`; split and inline argument forms both work.

The 16 global targets: global_t01_payload_contract, global_t02_slice_contract, global_t03_dog_parity, global_t04_turntable, global_t05_zoom_anchor, global_t06_slide_scan, global_t07_projection, global_t08_html_links, global_t10_gate_chain, global_t_apple_sheet, global_t_grape, global_t_pear, global_f01_slide_scan_regression, global_f02_zoom_anchor_regression, global_f03_projection_regression, global_f04_html_links_regression.

Environment overrides: `WALSY_ROOT` (repo root, else parents of `CARGO_MANIFEST_DIR`), `WALSY_CLI`, `WALSY_LINT`, `CARGO_TARGET_DIR`.

Measured on this tree: verify 34329 ms → 300 ms; autopipeline Δ~13 s. Same machine, same inputs; gains are CPU-time deltas, not wall-clock verdicts for other hosts.

Links: my linkedin → https://www.linkedin.com/in/kerem-urhan-225870436/ · github star me → https://github.com/walsykerem/walsy-3d
