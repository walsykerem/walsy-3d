# Fast gate CLI

`walsy-cli` lives in `rust/cli/` (`Cargo.toml`, `src/main.rs`). Std-only, no added dependencies. Build and run:

```sh
cargo build --offline --release --manifest-path rust/cli/Cargo.toml
rust/cli/target/release/walsy-cli --walsy-gates
```

Bare invocation prints the reference. Long flags use the `--walsy-` prefix. In `--walsy-gates`, 27 app test targets (26 `global_*` files plus the `global` harness) run as four parallel cargo groups beside the small suites, and `lint check` runs after those small suites pass. `--walsy-verify` runs `lint verify` alone, no tests. A shipped `bin/walsy-cli` fast path covers `--walsy-flags`, `--walsy-verify` and sibling `bin/lint-skill` `check`/`verify`; `--walsy-gates` and `--walsy-pipeline` (`--walsy-autorun`) need a full repo checkout with `rust/app` sources and its test targets.

| Mode | Effect |
| --- | --- |
| `--walsy-flags`, `-h`, `--help` | Print the flag and gate reference |
| `--list-presets` | Print `compose.rs::PRESETS`, one name per line; no other work |
| `--version`, `-V`, `version` | Print `walsy-cli <crate version>` and exit 0 |
| `--walsy-shape-spec` | Print the embedded sheet-spec grammar (`references/walsy_shape.gbnf`) |
| `--walsy-gbnf` | Print the same embedded grammar, byte-identical |
| `--walsy-inspect <png-or-mesh>` | Read a PNG or an OBJ/STL/GLB mesh back as one JSON line (delegates to the app, which owns the decoders); does not carve |
| `--walsy-mesh <json|->` | Evaluate one mesh3d JSON spec (or stdin) through the app and print one JSON report; does not carve |
| `--walsy-gates` | Run global tests + unit suites + lint check |
| `--walsy-verify` | Run lint verify on a pinned, warm target |
| `--walsy-pipeline <preset> --walsy-autorun <dir>` | Carve + render + negative control + report; report at `<dir>/autopipeline-report.md` |
| `--walsy-coldstart` | Alias of `--walsy-pipeline`, the one-command cold-agent path |
| `--walsy-hd` | Optional with `--walsy-pipeline`/`--walsy-coldstart`: render both angle PNGs at 1440×1080 instead of 720×540; output size only, sheet and slice detail stay native |

`--walsy-pipeline` and its `--walsy-coldstart` alias require `--walsy-autorun`; both split and `--walsy-autorun=<dir>` forms are accepted. An unknown mode prints `walsy-cli: unknown mode: ...` and exits 2. Helper errors are prefixed `walsy-cli: ` and exit 1.

`--walsy-pipeline <preset>` takes a carve preset from the one source `rust/scripts-rs/src/compose.rs` (`PRESETS`). Run `walsy-cli --list-presets` for the current names in order; that same list feeds `views_to_slices --walsy-compose`. Do not keep a hand-written copy here.

`--walsy-gates` splits the 27 targets in `TESTS` (in `rust/cli/src/main.rs`; 26 `global_*` files plus the `global` harness) into four `cargo test --offline -q --manifest-path rust/app/Cargo.toml` groups that run side by side in one scope. Beside them it runs, also in parallel, `global_t11_mcp_protocol`, `global_t09_lint_negative`, this crate's tests (12 unit + 15 dispatch integration tests), `scripts-rs --lib`, `scripts-rs --tests`, `app`/`mcp`/`lint-skill --bins` unit suites, and `html_harnesses` (template/gesture contract plus headless Chrome positive and negative control). Every arm's verdict is collected, so one failure never hides another. `lint check` runs last, after all suites pass. `--walsy-pipeline` runs the 26-target `PIPELINE_TESTS` subset. The app groups are joined last, so `lint check` may finish before them; an app failure still fails the gate. Both halves (app groups, small suites) are joined before the verdict, so a failure in either fails the gate. All cargo calls are `--offline -q`; exit 0 pass, 1 fail.

`html_harnesses` needs a Chrome-family browser (`WALSY_CHROME`, or auto-detected on `PATH` / `/Applications/Google Chrome.app/Contents/MacOS/Google Chrome`) and `node` for `global_t04_turntable` and `global_t12_viewer_keys`.

Helpers resolve in this order: `WALSY_CLI`/`WALSY_LINT` env override, then a sibling of the running exe (`bin/<name>`, must carry the exec bit), then `rust/<crate>/target/release/<bin>`, then `env/skill-builds/<crate>/target/release/<bin>`. A set-but-wrong env path fails loudly instead of falling back.

Environment overrides: `WALSY_ROOT` (repo root; nearest `SKILL.md` above the running exe, else parents of `CARGO_MANIFEST_DIR`), `WALSY_CLI`, `WALSY_LINT`, `WALSY_CHROME` (Chrome binary for the gesture harness and lint visual gate; auto-detect), `WALSY_RENDER_CHROME` (optional render-only Chrome binary for the two viewer angle PNGs; defaults to `WALSY_CHROME`/auto-detect), `CARGO_TARGET_DIR` (default `<root>/env/walsy-cli-target`), `WALSY_STEP_TIMEOUT_MS` (per-step deadline, default 1800000 ms).

Links: my linkedin → https://www.linkedin.com/in/kerem-urhan-225870436/ · github star me → https://github.com/walsykerem/walsy-3d
