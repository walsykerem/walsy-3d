# Fast gate CLI

`walsy-cli` lives in `rust/cli/` (`Cargo.toml`, `src/main.rs`). Std-only, no added dependencies. Build and run:

```
cargo build --offline --release --manifest-path rust/cli/Cargo.toml
rust/cli/target/release/walsy-cli --walsy-gates
```

Bare invocation prints the reference: every long flag uses the `--walsy-` prefix. Global tests run before `check`; `--walsy-verify` runs `lint verify` alone.

| Mode | Effect |
| --- | --- |
| `--walsy-flags` | Lists supported `--walsy-*` flags |
| `--walsy-gates` | Runs 22 app + 2 helper global test targets, then this crate's own 7 unit tests, the template/gesture harness check plus the headless Chrome gesture positive + negative control (link and payload contracts are covered by `global_t08_html_links` and `global_t01_payload_contract`), then `lint check` |
| `--walsy-verify` | Runs `lint verify` on the pinned `CARGO_TARGET_DIR` |
| `--walsy-pipeline <preset> --walsy-autorun <dir>` | Runs the preset in `<dir>`; report at `<dir>/autopipeline-report.md` |

`--walsy-autorun <dir>` is required with `--walsy-pipeline`; split and inline argument forms both work. `--walsy-pipeline <preset>` takes a carve preset from `rust/scripts-rs/src/compose.rs` (`PRESETS`), matching the `views_to_slices --walsy-compose` list in order: `apple`, `banana`, `grape`, `koltuk`, `orange`, `pear`, `sandalye`, `sword`.

Gates (`rust/cli/src/main.rs`): `TESTS: [&str; 22]` = global_a1_cli_contract, global_a1_pipeline_index, global_a1_global_html, global_a1_skill_gate, global_a1_autopipeline_gates, global_a2_front_back_mirror, global_a2_side_nose, global_a2_slices_max, global_a2_slices_one, global_a2_slices_zero, global_t01_payload_contract, global_t02_slice_contract, global_t03_dog_parity, global_t04_turntable, global_t05_zoom_anchor, global_t06_slide_scan, global_t07_projection, global_t08_html_links, global_t10_gate_chain, global_t12_viewer_keys, global_t12_viewer_script_drift, global_t_presets; plus `rust/mcp/Cargo.toml::global_t11_mcp_protocol`, `rust/lint-skill/Cargo.toml::global_t09_lint_negative`; then `cargo test --offline -q --manifest-path rust/cli/Cargo.toml` (this crate's 7 unit tests); then `html_harnesses` (template/gesture contract check, headless Chrome gesture positive and negative control, drift ≤ 1 px; the link and payload contracts run as the `global_t08_html_links` and `global_t01_payload_contract` test targets); then `lint check`. All cargo calls are `--offline -q`; exit 0 = pass, 1 = fail. `html_harnesses` needs a Chrome-family browser (the `global_t04_turntable` and `global_t12_viewer_keys` targets need `node`): `WALSY_CHROME`, else found on `PATH` or in `/Applications` (`/Applications/Google Chrome.app/Contents/MacOS/Google Chrome`).

Environment overrides: `WALSY_ROOT` (repo root, else parents of `CARGO_MANIFEST_DIR`), `WALSY_CLI`, `WALSY_LINT`, `WALSY_CHROME` (Chrome binary for the gesture harness; else auto-detect), `CARGO_TARGET_DIR` (default `<root>/env/walsy-cli-target`). Helpers resolve env override → source `rust/<crate>/target/release/<bin>` → shipped `env/skill-builds/<crate>/target/release/<bin>`.

Measured on this tree (same machine, same inputs; μs from the autopipeline report, not wall-clock verdicts for other hosts):

- `[profile.dev] opt-level = 3` in `rust/app/Cargo.toml`: integration tests spawn the product binary through `CARGO_BIN_EXE_views_to_slices`, i.e. the **dev** profile, so the unoptimised carve dominated the gate. 128 apple slices: 15.4 s → 1.9 s, output byte-identical.
- `render_angle` ran Chrome twice per angle (screenshot, then `--dump-dom`). One launch with both flags: 2.93 s → 1.69 s per angle.
- Warm `--walsy-pipeline grape` gate: 38.2 s → **20.3 s**. Steps (μs): sheet+carve+preview+viewer 102,191 · render angle 20 1,327,418 · render angle 115 1,225,718 · negative control 455 · tests 12,973,703 · lint check 1,417,962 · lint verify 3,142,332.
- Remaining `tests` time is 30 real product invocations plus ~17 headless Chrome launches. Chrome starts race on macOS (`code_sign_clone` / `Google Chrome Framework`), which `runner::run_one` retries; raising `run_all`'s worker count past the 4 performance cores inflates both total CPU and flake rate, so the default `available_parallelism()` cap stayed.
- The carve itself is `serde_json::Value` bound: ~46% of release CPU is dropping the nested pixel tree and ~10% re-walking it in `engine::dimensions`. Moving pixels to flat planes is the next real lever, and it changes engine internals rather than the gate.

## cli-hub discovery (offline/local only)

`cli-hub` 0.4.1 installed. No live catalog fetch, no `pip install`, no new dependency. User-supplied measurements, recorded verbatim (cold / warm, wall ms):

- `cli-hub matrix list --json` → exit 0, 1287 ms cold / 692 ms warm
- `cli-hub matrix preflight 3d-cad --offline --json` → exit 3 (partial/gaps), 1080 ms / 917 ms
- `cli-hub matrix preflight 3d-cad --json` → exit 3 (partial/gaps), 989 ms / 837 ms
- `cli-hub matrix search 3d --json` → exit 0, 873 ms / 745 ms
- `cli-hub matrix install 3d-cad --dry-run --json` → exit 0, 819 ms / 836 ms

Minimal discovery sequence: `cli-hub matrix search 3d --json` (873 / 745 ms) → `cli-hub matrix preflight 3d-cad --offline --json` (1080 / 917 ms, exit 3) → `cli-hub matrix install 3d-cad --dry-run --json` (819 / 836 ms). `matrix list --json` (1287 / 692 ms) only to enumerate matrices.

Exit codes: 0 ok · 3 gaps · 1 matrix not found · 2 usage error (`matrix install` 3 = partial, 1 = total/not found). Sequence ≈ 2.8–3.0 s cold / 2.5 s warm; full set ≈ 4.5 s cold / 3.8 s warm; single commands ≤ 1.3 s. Matrices: video-creation, knowledge-research, 3d-cad, game-development, image-design.

Findings: no matrix has a gate/test/verify/lint/pipeline capability. `3d-cad` preflight = 1/12 capabilities covered (Pillow only), 11 gaps, 47 providers, 1 available; dry-run plans 6 pip CLIs (blender, freecad, cloudcompare, cloudanalyzer, godot, renderdoc) plus unmanaged script/native/API providers — all CAD/rendering, unrelated to walsy. Real gaps vs already covered: walsy gate chain, lint verify, preset pipeline and flag reference already covered by `walsy-cli`; cli-hub adds no gate capability. Preflight exit 3 means the 3d-cad matrix has gaps, not a walsy gap. No install is justified — discovery cost is well below the 10–15 s new-CLI threshold; std-only `rust/cli` stays the entry point. No new CLI code written.

Contract for gate wiring in `rust/cli/src/main.rs` (enforced by its unit tests): keep mode dispatch on first arg (default `--walsy-flags`); `gates()` = one `cargo test --offline -q --manifest-path rust/app/Cargo.toml` with 22 `--test` flags, then `global_t11_mcp_protocol`, then `global_t09_lint_negative`, then the crate's own unit tests (`cargo test --offline -q --manifest-path rust/cli/Cargo.toml`, 7 tests), then `html_harnesses`, then `lint check`; `verify()` = `lint verify` with `CARGO_TARGET_DIR`; helper order `env override → rust/<crate>/target/release/<bin> → env/skill-builds/<crate>/target/release/<bin>` (source shadows shipped; shipped is only the fallback); errors prefixed `walsy-cli: `, exit 0/1; `--walsy-pipeline <preset> --walsy-autorun <dir>` accepts split and `--walsy-autorun=<dir>` forms. Tests `reference_lists_every_mode` and `global_test_list_is_unique_sixteen` (name stale, asserts 22) must stay green.

Links: my linkedin → https://www.linkedin.com/in/kerem-urhan-225870436/ · github star me → https://github.com/walsykerem/walsy-3d
