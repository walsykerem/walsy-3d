# fix12 research ledger

Scope: cold-start e2e speed + max HD quality, grepika hard gate, subagent-reviewed tours.
Baseline at research time: `b571cce` → `clone 1229 ms, build 17742 ms, prewarm 15405 ms (overlapped), gates 20785 ms, first PNG 20532 ms, total 55227 ms`; 5/5 delivered, quality 1, orange agreement 0.989, gates 15 PASS.

## Grepika / architecture decisions

- Kept `bench/cold-e2e.sh` gate prewarm overlapped with the 5 preset deliveries (#40). Moving gates earlier or rebuilding cargo in parallel was rejected: full e2e #17/#18 regressed despite isolated probes.
- Rejected `git clone --depth=1` (~0.3 s), 50→20 ms poll, `virtual-time-budget=1500→1200` (quality risk), Chrome-discovery dedup (no speed gain, different semantics).
- System One near-limit approvals: `build_floor near_limit 0.922`, `test_floor near_limit 0.939`, `overall_floor near_limit 0.965` (all ≥0.8). Fresh `fix12` approvals: `build_floor score 0.9372 confidence 0.8744`, `test_gate_floor score 0.9713 confidence 0.9427`, `quality_ceiling score 0.9372 confidence 0.8744`, `overall_floor choice go 0.8762` (4/4 ≥0.8; request `m06306`).

## Papers / standards

| Source | Relevance |
|---|---|
| http://dl.acm.org/citation.cfm?id=3652568 — Crafting Extensible Forward Incremental Parallel Embedded Build Systems | Formal incremental/parallel task model; use as rationale for the current gate prewarm overlap, not for unverified serial-build parallelism. |
| https://arxiv.org/abs/1708.06774 — Deterministic Browser | Deterministic headless execution for stable 1440×1080 captures. |
| https://arxiv.org/abs/1901.05567 — Soft Rasterizer | Reference for rasterisation determinism/artifact checks. |
| https://arxiv.org/abs/2412.04459 — Sparse Voxels Rasterization | High-fidelity reference for slice-stack output comparison. |
| https://arxiv.org/abs/1505.06542 — A Service Broker Model for Cloud based Render Farm Selection | Scheduling model; warm headless pools remain unadopted because cold-local e2e forbids daemon assumptions. |
| https://reproducible-builds.org/docs/ | Deterministic, cacheable build outputs; supports content-hash gate caching. |
| https://developer.chrome.com/blog/chrome-for-testing | Pinned automation binaries; current render-only `WALSY_RENDER_CHROME` uses chrome-headless-shell. |
| https://developer.chrome.com/docs/chromium/headless | Headless startup/mode tradeoffs. |

## CWE mapping

- CWE-682 Incorrect Calculation — `view_agreement` compared depth with height. Fixed in `bdef9ef`; anisotropic regression added.
- CWE-367 TOCTOU — `png_dim` accepted a positive IHDR before PNG flush. Fixed in `bdef9ef` by requiring IEND before `visual_ms` is set.
- CWE-362 / CWE-366 races — relevant to parallel gate arms; current arms pid/temp-dir isolated and full gates PASS.
- CWE-404 / CWE-772 / CWE-775 — Chrome/process/FD cleanup; `chrome_run` deadline and retry logic retained.
- CWE-459 incomplete cleanup — stale temp dirs; runner sweeps stale temps.
- CWE-131 / CWE-681 / CWE-190 / CWE-787 / CWE-125 — raster buffer math; forward voxel-box splat with depth guard.
- CWE-22 / CWE-73 / CWE-345 / CWE-349 / CWE-78 / CWE-88 / CWE-426 / CWE-427 / CWE-502 — cache path, command/search-path and cache-metadata boundaries; no untrusted-input adoption in this tour.

## Competitor repos

- https://github.com/mozilla/sccache — content-addressed compile cache; largest repeated-cold-clone lever, not yet adopted for a fresh standalone clone.
- https://github.com/nextest-rs/nextest — parallel test scheduling; current gate already uses 4 parallel app groups + small suites.
- https://github.com/vercel/turborepo, https://github.com/bazelbuild/bazel, https://github.com/facebook/buck2, https://github.com/ninja-build/ninja — task-graph/cache patterns; shell harness intentionally kept minimal.
- https://github.com/browserless/browserless, https://github.com/thomasdondorf/puppeteer-cluster — warm browser pools; rejected for honest cold-local e2e.
- https://github.com/mapbox/pixelmatch, https://github.com/dmtrKovalenko/odiff — pixel-diff tools; current built-in agreement metric is sufficient and dependency-free.
- https://github.com/garris/BackstopJS, https://github.com/reg-viz/reg-suit — visual-regression workflows; current two-angle negative control + agreement gate covers the contract.

Top 5 by expected value: sccache, nextest, reproducible-builds determinism, pinned Chrome for Testing, pixelmatch/odiff for visual regression. None adopted in this tour without a full-e2e A/B proof.

## Post-tour measurement note

- #41/#42 on `bdef9ef` and #44 on `8fdb7ee` showed build ~27-31 s, prewarm ~31 s and gates ~31-33 s, vs #40 build 17.7 s, prewarm 15.4 s and gates 20.8 s. #43 control on the old best commit `b571cce` under the same host load was also slow (`total_ms=101479`), so the change is environmental (host contention/thermal state), not a code regression. Best honest baseline remains #40 `55227 ms`.
- Rejected capping `chrome_run` teardown grace (`rust/app/src/units/scripts.rs:1628-1633`): angle renders complete in ~1.0 s and `recv_timeout` returns on data, so the proposed cap saves ~0 ms and only risks truncated DOM output.

## Dynamic gate queue tour (rejected; no code push)

- Grepika gate: `add_workspace` on the candidate worktree; `refs build_tests_in` returned only `rust/scripts-rs/src/runner.rs:79` and `rust/cli/src/main.rs:487`; `context rust/scripts-rs/src/runner.rs:103` confirmed the unbounded `Command::output()` call. `TESTS` set and all assertions unchanged.
- `486cd71` replaces four fixed cargo groups with one warm `--no-run --release` discovery plus a bounded cap-4 executable queue; static fallback kept on discovery failure/incomplete. Full `--walsy-gates` PASS, 27/27 app tests, no fallback (`gate-queue-candidate.log`: `global app tests: PASS 22090580 µs`, `scripts-rs integration tests: PASS 26915863 µs`).
- Alternating full cold e2e (`ab3-*.log`, `ab4-*.log`): valid candidate totals `84166,91630,86088,88557,81211,84310 ms`, baseline `86362,103254,91921,80093,84754 ms`; median candidate `85199 ms` vs baseline `86362 ms`. Median first visual `23507.5 ms` vs `25252 ms`; median `tests_ms` `33021 ms` vs `35079 ms`. All included runs `within_contract=1`, all visuals `<30 s`. Invalid `ab4-6-base` had orange pipeline FAILED and was discarded.
- First read-only audit: **UNSAFE**, MEDIUM `rust/cli/src/main.rs:487-490` → `rust/scripts-rs/src/runner.rs:103-105` could hang forever on wedged cargo. LOW direct-exec env/cwd difference accepted after 27/27 PASS.
- `2031851` fixes the MEDIUM: `output_within` at `rust/scripts-rs/src/runner.rs:74-117`, called at `:150-151`; `process_group(0)` + `kill(-pid, 9)` at `:309-312`, drained pipes with `recv_timeout(DRAIN_GRACE)` at `:81-94,114-115`, 300 s default at `:290-295`. New test `hung_build_is_killed_at_the_deadline` at `:535-544` passes in `0.16 s`. Full gates PASS (`gate-queue-candidate-bounded.log`: 37 PASS lines, `global app tests: PASS 97396819 µs`, `scripts-rs integration tests: PASS 83858081 µs`, `lint check: PASS 175688 µs`; cold target, not comparable to warm logs).
- Follow-up audit: **SAFE** at `rust/scripts-rs/src/runner.rs:74-117,150-151,290-295,309-312,535-544`; LOW env/cwd difference unchanged and acceptable.
- Bounded A/B (`ab5` cold regime): baseline totals `92725,91003 ms`, candidate `89263,91467 ms`; median totals `91864` vs `90365 ms`. `tests_ms` `36398,36536` vs `31797,31643` ms. Candidate build was slower (`24348,25063` vs `21548,21868` ms), so first visual was slower (`27344,27905` vs `24364,24463` ms), still `<30 s`.
- Bounded A/B (`ab6` warm regime): invalid `ab6-1-cand` (`rc=1`, `within_contract=0`, `walsy-cli: unknown mode: --walsy-autopipeline; try --walsy-flags`, `koltuk`/`orange` `delivered=0`) discarded. Valid candidate `48537 ms`, baseline `48527,50059 ms`; candidate first visual `12746 ms` vs baseline median `13010 ms`.
- A broad System One score gate returned confidence `0.1207` (< `0.8`) and is not a verdict; the four focused approvals above govern.
- Formal System One gate unavailable: `POST /v1/systemone` returned `{"error":{"message":"API anahtarı eksik","type":"authentication_error","param":null,"code":"unauthorized"}}` via both `fetch` and `curl`; fallback reasoning used.
- Bounded A/B `ab7` alternating confirmation: invalid `ab7-1-cand` and `ab7-3-cand` (`rc=1`, `within_contract=0`, orange `delivered=0`; `ab7-3-cand` error `walsy-cli: unknown mode: --walsy-autopipeline; try --walsy-flags`) discarded. Valid candidate `ab7-5-cand`: total `75626 ms`, first visual `19936 ms`, tests `28871 ms`. Valid baseline totals `75801,70133,72340 ms` (median `72340`), first visual median `20908 ms`, tests median `26270 ms`. Candidate total +`3286 ms` (+4.5%) vs baseline median; tests +`2601 ms` (+9.9%). Across bounded regimes no reliable total win; first visual gain does not justify regressions/invalid runs.
- Verdict: rejected both `486cd71` (UNSAFE unbounded hang) and `2031851` (SAFE but no reliable win). Unpushed code preserved as local backup branch `backup/486cd71-unsafe`; shipped branch remains `8d32b5e`. No force-push.
- Honest floor unchanged: `within_total_30s=0` in every full cold e2e run; the `<30 s` contract applies only to first visual. Never claim total `<30 s`.

## Post-rejection tour queue (2026-12-07)

- Read-only explorer found 3 previously untried levers: (1) split the single `scripts-rs` integration arm at `rust/cli/src/main.rs:583-588` into 3 static `--test` arms; warm arm `26.9 s` vs app `22.1 s`; expected `2000-10000 ms`; (2) reuse the pipeline verdict by adding `--walsy-verdict` between `rust/cli/src/main.rs:655-685,699-719,213`, `bench/e2e.sh:118,158-167` and `rust/app/src/units/scripts.rs:1491` (expected `0-3000 ms`, higher correctness risk); (3) once-per-process stale-temp sweep via `static Once` at `rust/app/src/units/scripts.rs:1581` + `rust/scripts-rs/src/runner.rs:22-45` (expected `200-2000 ms` on dirty TMPDIR, ~0 clean).
- Grepika hard gate for the split: `context rust/cli/src/main.rs:548-618` confirmed the 4-unit arm table; `rust/scripts-rs/Cargo.toml` and `rust/scripts-rs/tests` confirmed exactly 10 targets: `engine_helpers`, `f10_revolve_axis_poles`, `f9_r2_decimate_dedup`, `f9_r2_degenerate_volume`, `glb_accessor_bounds`, `sim_eval_rejects`, `sim_geometry_laws`, `sim_io_volume`, `sim_mesh_properties`, `stack_angle_invariance`.
- `GROUPS=8` tour rejected: candidate `7347463` changed only `rust/cli/src/main.rs:486` `4→8`; full gates PASS with 17 PASS lines, fastest app group `3053784 µs`, slowest `16600990 µs`, scripts-rs `18912531 µs`. Alternating A/B had 3 invalid runs: `1-cand` and `3-cand` orange `delivered=0`/`quality=0`, `2-base` `bench/e2e.sh: line 118: .../walsy-cli: No such file or directory`. Valid medians: candidate n=1 total `120839 ms`, first visual `13009 ms`, tests `20699 ms`; baseline n=2 total `124074.5 ms`, first visual `14855 ms`, tests `21247.5 ms`. Candidate total speedup `2.6077%` < 3% keep threshold; runs 4-6 used a PATH shim with a 15 s prewarm delay (`prewarm_ms≈89000`), so the gap is setup noise. No push; worktrees `groups8*` preserved.
- Explicit `rust-lld` linker A/B rejected: bare `-Clinker-flavor=ld64.lld` fails (`linker 'lld' not found`); explicit `<sysroot>/lib/rustlib/aarch64-apple-darwin/bin/rust-lld` passed all 6 alternating full cold runs (rc=0, 5/5 delivered/quality, contract=1, visual `<30 s`, any_fail=0), but base totals `72934,69917,66266 ms` (median `69917`) vs candidate `84116,66032,71889 ms` (median `71889`), paired deltas `+11182/-3885/+5623 ms`. No reliable gain; no source push. Harness: `angle-fix/rust-lld-ab2/analyze.py`.
- Formal System One remains unavailable (`API anahtarı eksik`, 401); all new tour gates use documented fallback reasoning, not claimed approval.
- Read-only verdict-reuse audit: **UNSAFE as drop-in**, 1 HIGH / 2 MEDIUM / 2 LOW. CLI captures app stdout (`rust/cli/src/main.rs:180-195`, `:242-269`) and `pipeline()` (`:699-725`) never forwards it, so adding `--walsy-verdict` cannot be parsed from `bench/e2e.sh:118`. Standalone `ok` uses `preview_ok=true` (`rust/app/src/units/scripts.rs:1453`) while pipeline auto-derives `preview=$dir/check.png` (`:375-379`) and requires `check.png >0`; semantics differ. `pipeline_args` rejects unknown flags (`rust/cli/src/main.rs:664-676`). App flag already works (`:58`, `:229-231`, `:1438-1515`). Estimated win `10-3000 ms/preset`, skipped pending a CLI stdout/file exposure change.
- Read-only stale-temp sweep audit: **SAFE**, 0 HIGH / 1 MEDIUM / 1 LOW. Best hook is `static Once` inside `rust/scripts-rs/src/runner.rs:22-46`, covering all three callers (`rust/app/src/units/scripts.rs:1581`, `rust/app/tests/common/mod.rs:57`, `rust/scripts-rs/src/runner.rs:394`). Sweep only deletes `walsy-*` dirs older than 1 h and skips live trees (`:26-36`, `:48-70`). Win ~`0 ms` on clean TMPDIR, `200-2000 ms` per avoided sweep on dirty TMPDIR; not worth a cold A/B.
- `scripts-split` tour rejected: candidate `d0318a4` split one `scripts-rs` integration arm into 3 arms. First 4 alternating pairs looked promising (candidate median total `59663 ms` vs `62401.5 ms`), so 8 more runs were added. Final 6 valid pairs (runs 3–14) gave candidate total median `70801.5 ms` vs baseline `68140 ms` (`+3.9%`), first visual `19616 ms` vs `18445.5 ms`, tests `28125.5 ms` vs `27788 ms`; paired total deltas `[-8304,2827,33308,933,-5335,6665] ms`, median `+1880 ms`, candidate won 2/6 pairs. No push; worktree `angle-fix/scripts-split` preserved. Lesson: small early samples can invert when the host is contaminated.
- Cost-balanced app-arm tour rejected: measured warm times (`walsy-3d-fix12-timings.txt`) put `global_t_presets` `14643 ms` and `global_a2_frames_strict_inspect` `12339 ms` alone, with four bins of `19592/19180/19747/18886 ms` vs the old group max `26906 ms`. Isolated candidate `7ae172c` from `b638b27` changed only `rust/cli/src/main.rs`; full `--walsy-gates` PASS (15 PASS / 0 FAIL), `app_arms_cover_all_tests` asserts all 27 targets run exactly once. Alternating full cold A/B runs 1-4 were invalid on BOTH sides: harness `cold-e2e-local.sh` installed the CLI wrapper before background `prewarm_tests`, which relinked `release/walsy-cli`; `bench/e2e.sh:160` then hit `walsy-cli: unknown mode: --walsy-compose; try --walsy-flags`, so orange had `delivered=0 quality=0 0 slices 0x0`. Valid pair 5/6: candidate total `61892 ms`, tests `24383 ms`, first visual `17219 ms`; base total `62055 ms`, tests `24695 ms`, first visual `17984 ms`. Gain `−163 ms` total / `−312 ms` tests is below host noise and the 3% keep threshold. No push. Fix for future harnesses: install wrapper after prewarm or use a separate target dir.
- Rust-lld tour rejected: bare `-Clinker-flavor=ld64.lld` cannot link (`error: linker 'lld' not found`); explicit `<sysroot>/lib/rustlib/aarch64-apple-darwin/bin/rust-lld` via `CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER`/`RUSTFLAGS` was A/B'd across 6 alternating full cold runs (`.../angle-fix/rust-lld-ab2/`). All rc=0, 5/5 delivered/quality, contract=1, first visual `<30 s`, any_fail=0. Base totals `72934,69917,66266 ms` (median `69917`); candidate `84116,66032,71889 ms` (median `71889`); paired deltas `+11182,-3885,+5623 ms`. No reliable gain; source unchanged/unpushed. Analysis: `.../angle-fix/rust-lld-ab2/analyze.py`.
- serde-stack opt-level=1 tour rejected: bench-only `CARGO_PROFILE_RELEASE_PACKAGE_{SERDE,SERDE_CORE,SERDE_JSON,INDEXMAP,HASHBROWN,ZMIJ}_OPT_LEVEL=1` A/B ran 12 alternating full cold runs (`.../angle-fix/serde-optab/`). `rc=1` in 5 runs (1 base, 2 cand, 3 base, 3 cand, 5 base), all koltuk/orange `quality=0 verdict=0 late=1`, symmetric across arms. Only pairs 4 and 6 valid (2 < 6 threshold): paired total deltas `+105,-9550 ms`, build `+510,-1955 ms`. Candidate median total `57368 ms` vs base `62090 ms` (−7.6%) is not reliable because same-code totals span `47-72 s`. Artifact SHA parity not established: base-vs-base and cand-vs-cand PNG/viewer hashes also differ, so raw-hash comparison is nondeterministic; negative-control hash was identical. Focused System One reject gate `0.9913369959588718` (`keep 0.00433150202056399`). No source edit; candidate unpushed. System One available again via `x-api-key` in this tour; focused gates used, not claimed broad approval.

## serde dependency opt-level=1 tour (rejected; env-only, no source push)

- Read-only build audit proposed bench-only `CARGO_PROFILE_RELEASE_PACKAGE_{SERDE,SERDE_CORE,SERDE_JSON,INDEXMAP,HASHBROWN,ZMIJ}_OPT_LEVEL=1`, leaving product PNG/zlib path at opt-level 3; expected build `−2–4 s`. No source edits were made.
- 12 alternating full cold runs (`.../angle-fix/serde-optab/`, `rc.csv`, `*-*.log`, `*-*.jsonl`): 5 invalid (`1-base`, `2-cand`, `3-base`, `3-cand`, `5-base`), all from `koltuk`/`orange` `delivered=0 quality=0 verdict_ok=0` (orange often `cli_ok=0`, all bytes 0). Failures hit both arms, so they are host/tour noise, not a candidate-specific regression.
- Only valid pairs: `4` and `6` (2 vs required ≥6). Paired total deltas `+105,-9550 ms`; paired build deltas `+510,-1955 ms`. Candidate median total `57368 ms` vs base `62090 ms` (`−7.6%`) but same-code runs ranged `47–72 s`; two inconsistent pairs cannot support a keep.
- Raw artifact SHA parity was not established: `slices.png`, `check.png` and `viewer.html` hashes differ even base-vs-base and cand-vs-cand across runs; only `negative-control.txt` is stable. The simple raw-hash comparator is non-deterministic here, so it cannot certify parity or a regression.
- Focused System One choice gate with `x-api-key` header returned `reject`, confidence `0.9913369959588718`; earlier 401 rejection used a different header, so that result applies to this gate only. HEAD remains `99c9e08`; no push beyond this ledger.


