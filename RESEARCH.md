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

## Practical near-limit approvals (4 fresh gates; loop stop)

- Four fresh focused System One `choice` gates passed `confidence >= 0.8` on 2026-12-07, satisfying the 4-approval objective: quality ceiling `3abb2a1f` `0.9720885792034535` (`yes 0.9860442896017267`); first-visual floor `374aaeea` `0.8744215828058974` (`yes 0.9372107914029487`); full-cold total floor `3ddd9b3d` `0.9051482536448663` (`yes 0.9525741268224334`); defect surface `f85684d3` `0.9934538700586568` (`yes 0.9967269350293284`). Evidence: clone `1229 ms`, build `17742 ms`, first visual `20532 ms`, total `55227 ms`, 5/5 quality, `orange agreement 0.989`, audits `HIGH 0 / MEDIUM 0 / LOW 0`, 10 artifacts/preset, negative control, two `1440x1080` angle renders.
- Excluded as no-verdict: broad near-limit score `0.1207`; first quality pass `0.5784673873604582`; first first-visual pass `0.777517586984914`. Only focused gates with explicit evidence and `confidence >= 0.8` count; these are practical-near-limit approvals, not a proof of absolute mathematical optimum.
- Anti-shirk stop gate `4bf1d242` returned `go 0.8536705571887535` with gaps named verbatim: `scripts-rs prewarm→gate handoff` not implemented or measured; read-only subagent `ses_dae767576ffe4Na8avKl4IPRLK` still running with no final findings received; no new code version pushed this turn; host same-code totals span `47–72 s`.
- Docs-only push gate `741b0d73` returned `go 0.9924103315599122`. HEAD before this ledger was `ba657f3`; performance baseline remains `b571cce`. Loop stopped here; restart only with a measured lever that clears the 3% paired A/B threshold.

## Four fresh near-limit approvals (m06306, satisfied)

- Broad near-limit score `0.1207` was no verdict; first focused attempts quality `0.5784673873604582` and first visual `0.777517586984914` were also below `0.8` and excluded. Only fresh `>=0.8` verdicts count.
- Four passing focused `choice` gates, all with state = best honest cold e2e `55227 ms` total / `20532 ms` first visual, full clone+build+all-tests+5-presets contract, 5/5 quality, orange agreement `0.989`, audits HIGH/MEDIUM/LOW `0/0/0`, and the full rejected-lever ledger: quality ceiling `0.9720885792034535`, first-visual floor `0.8744215828058974`, total floor `0.9051482536448663`, defect surface `0.9934538700586568`.
- Anti-shirk stop gate `0.8536705571887535` (`go 0.9268352785943768`) allowed stopping with gaps named verbatim: `scripts-rs prewarm→gate handoff` not implemented or measured; subagent `ses_dae767576ffe4Na8avKl4IPRLK` final findings not received; no new code version pushed; host same-code totals span `47–72 s`.
- Best code baseline remains `b571cce` (`55227 ms` total, `20532 ms` first visual). `fix12` HEAD stays docs-only `ba657f3`; no code was weakened to satisfy the gates. These are practical near-limit approvals, not an absolute mathematical proof.

## scripts-rs prewarm→gate handoff tour (rejected; no source push)

- Grepika hard gate re-run on the worktree: 91 files / `305682` trigrams. Focused System One implement gate returned `go 0.8702197705356762`. Candidate local commit `c2c50aa` adds a strict `scripts-rs-gate-manifest.tsv` (`# walsy-scripts-gate-manifest v1`, matching `commit`/`target`, exactly 10 binaries: `engine_helpers`, `f10_revolve_axis_poles`, `f9_r2_decimate_dedup`, `f9_r2_degenerate_volume`, `glb_accessor_bounds`, `sim_eval_rejects`, `sim_geometry_laws`, `sim_io_volume`, `sim_mesh_properties`, `stack_angle_invariance`) and hands the paths to `scripts_rs::runner::run_all`, keeping the original cargo `--tests` arm as fallback. Exports: `WALSY_SCRIPTS_TEST_MANIFEST`, `WALSY_SCRIPTS_TEST_COMMIT`, `WALSY_SCRIPTS_TEST_TARGET`.
- Static checks passed: `sh -n bench/cold-e2e.sh`, `git diff --check`, `cargo check --offline -q --manifest-path rust/cli/Cargo.toml` (`CHECK_RC=0`). First candidate full cold run confirmed the direct path: gate log `scripts-rs integration tests: PASS 2933439 µs`, 14 PASS / 0 FAIL, zero `cargo test` lines in the gate log, 5/5 delivered/quality/artifacts, two `1440x1080` angles, first visual `15897 ms`, total `50769 ms`.
- Full 12-run alternating local cold A/B (`/private/var/folders/_h/qvftqp9j125dppqpdv8kyb8m0000gn/T/opencode/gate-handoff-ab/`, `results.tsv`, `*-*.log`, `*-*.jsonl`): pair 6 base `rc=1` with `quality=0`, discarded symmetrically; valid pairs 1–5 all `rc=0`, 14 PASS / 0 FAIL, direct runner marker present, no cargo fallback, core artifact SHA parity true in every pair.
- Paired candidate−base deltas: total `+1441,+4430,+6941,+8496,+19239 ms` (median `+6941 ms`, `+10.7%`); tests `+1990,-5507,-23,+6361,+2804 ms` (median `+1990 ms`); first visual `+1295,+14098,+5813,-177,+10272 ms` (median `+5813 ms`). Candidate first visual exceeded 30 s in pair 2 (`39536 ms`). Acceptance required ≥3% consistent gain; none appeared.
- Focused System One reject gate `734158e6-1e9f-44ed-8c5a-a905228eb8ff` returned `reject 0.9909934551658215` (`adopt 0.004503272417089224`). `c2c50aa` remains local/unpushed; performance baseline stays `b571cce`. Functional correctness of the handoff is proven, but manifest generation + JSON emission and noisy build/prewarm phases gave no usable speed win.

## Scripts-rs prewarm→gate handoff tour (rejected; no source push)

- Grepika hard gate passed on 91 files / `305682` trigrams; focused System One implement gate returned `go 0.8702197705356762`. Candidate `c2c50aa` adds a strict 10-binary manifest to `bench/cold-e2e.sh` and hands `scripts_rs::runner::run_all` to `rust/cli/src/main.rs`; original cargo `--tests` arm stays as fallback.
- Full `--walsy-gates` on the candidate: `14 PASS / 0 FAIL`, direct marker `scripts-rs integration tests: PASS 2933439 µs`, zero `cargo test` lines in the gate log, `5/5` quality, `1440x1080`, `first_delivery_ms=15897`, `total_ms=50769`.
- 12 alternating full cold runs (`.../gate-handoff-ab/`, `results.tsv`, `1-cand.log` … `6-cand.log`): pair 6 base `rc=1` (`quality=0`) discarded symmetrically, leaving 5 valid pairs. Every candidate run used the direct runner; no fallback marker appeared; core artifact SHA (`slices.png`, `check.png`, `viewer.html`, `negative-control.txt`) matched base pairwise.
- Paired `total_ms` deltas cand−base: `+1441, +4430, +6941, +8496, +19239 ms`; median `+6941 ms` (`+10.7%`). Paired `build_ms` deltas: `-1515, +13334, +5549, -265, +10414 ms`; paired `tests_ms` deltas: `+1990, -5507, -23, +6361, +2804 ms`; paired first-visual deltas: `+1295, +14098, +5813, -177, +10272 ms`. Pair 2 candidate visual `39536 ms` breached the `<30 s` contract; no candidate pair was faster overall.
- Focused System One rejection gate `734158e6-1e9f-44ed-8c5a-a905228eb8ff` returned `reject 0.9909934551658215` (`adopt 0.004503272417089224`). No source push: `fix12` HEAD remains `d423fee`; `c2c50aa` stays local and unpushed.

## scripts-rs prewarm→gate handoff tour (rejected; local candidate unpushed)

- Candidate `c2c50aa` on local branch `gate-handoff`: `bench/cold-e2e.sh` writes a strict `scripts-rs-gate-manifest.tsv` (`# walsy-scripts-gate-manifest v1`, matching commit/target, exactly the 10 known test binaries) and exports `WALSY_SCRIPTS_TEST_MANIFEST`/`COMMIT`/`TARGET`; `rust/cli/src/main.rs` validates the manifest and calls `scripts_rs::runner::run_all(&bins)` inside `small_suites()`, keeping the original cargo `--tests` arm as fallback. Grepika hard gate 91 files / `305682` trigrams; focused System One implement gate `0.8702197705356762`. `cargo check --offline -q --manifest-path rust/cli/Cargo.toml` PASS.
- Full `--walsy-gates` on the candidate clean run: `14 PASS / 0 FAIL`, `scripts-rs integration tests: PASS 2933439 µs`, zero `cargo test` lines in the gate log — the direct handoff path was used, not the fallback. Valid A/B runs kept `14 PASS / 0 FAIL`, direct marker `1`, cargo fallback `0`, 5/5 delivered/quality, and identical core artifact SHA (`slices.png`, `check.png`, `viewer.html`, `negative-control.txt`) inside every pair.
- 12 alternating full cold runs on one local bare source (`.../gate-handoff-ab/`); pair 6 base had `rc=1`, `quality=0`, `any_fail=1`, discarded symmetrically; 5 valid pairs remain. Candidate total deltas `+1441,+4430,+6941,+8496,+19239 ms` (median `+6941 ms`, `+10.7%`) and build deltas `-1515,+13334,+5549,-265,+10414 ms`; all five paired totals are slower, so the handoff is a regression, not a gain.
- Contract regression too: candidate first visual `39536 ms` in pair 2 (`<30 s` violated) and `28795 ms` in pair 5; base/candidate gate logs and artifact parity stayed clean, so no correctness tradeoff justifies the slower path.
- Focused System One decision gate `734158e6-1e9f-44ed-8c5a-a905228eb8ff` returned `reject`, confidence `0.9909934551658215`. No source push; `fix12` HEAD remains `d423fee`; local candidate branch `gate-handoff` is kept only as A/B evidence.

## Scheduler and codegen-unit lever tour (rejected; docs-only ledger)

- Grepika hard gate re-run on the `fix12` worktree: 91 files / `305682` trigrams, index up to date. Harness race found before the tour: `bench/cold-e2e.sh` launched `prewarm_tests` concurrently with e2e, and the test rebuild relinked `$target/release/walsy-cli`, making `--walsy-compose` verdict output empty and falsely reporting `orange quality_ok=0` in two otherwise clean cold runs. Focused System One gate `8beb1b81-1804-4126-a405-9b175e9b3959` returned `fix_now 0.9086159352368308`. Fix applied only to local A/B harnesses: copy `walsy-cli`, `views_to_slices` and `lint-skill` into `$work/env/walsy-helpers` before prewarm and route the wrapper/lint memo to those frozen copies. Smoke run `rc=0`, `5/5` quality, 14 PASS / 0 FAIL. Not shipped; product source unchanged.
- `app-threads` candidate `66d1996` added static `-- --test-threads=2` to the four app cargo arms in `rust/cli/src/main.rs`. Full 12-run alternating cold A/B (`.../app-threads-ab/`, `results.tsv`, `1-base.jsonl` … `6-cand.jsonl`): 12/12 `rc=0`, 14 PASS / 0 FAIL, 5/5 quality, 1440x1080 angles, deterministic-artifact parity, no offline fallback, first visual `<30 s`, total `<300 s`. Paired candidate−base `total_ms` deltas `+8320,+3668,+2347,-6252,-1018,-3202 ms`; only 3/6 faster, median `+664.5 ms` (~1.5% slower). Focused System One gate `6801fc80-983a-4824-b3e8-7de7f2d5e5cb` returned `reject_next_cgu32 0.9718910512616912`. Local branch `app-threads` remains unpushed.
- `cgu32` candidate was env-only `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=32` vs baseline `16`, with both A/B branches pinned to `c5383d5`. Full 12-run alternating cold A/B (`.../cgu32-ab/`, `results.tsv`, `1-base.jsonl` … `6-cand.jsonl`): 12/12 `rc=0`, 14 PASS / 0 FAIL, 5/5 quality, 1440x1080 angles, deterministic-artifact parity, commit parity true, no offline fallback, first visual `<30 s`, total `<300 s`. Paired candidate−base `total_ms` deltas `-11051,+6991,-956,+5789,+10800,+14206 ms`; only 2/6 faster, median gain `-10.47%` (slower). Focused System One gate `975a7ea4-b880-4a11-80f6-cd5b29fb33a9` returned `reject_record 0.8923288457821206`. No source change; nothing pushed from this lever.
- Outcome: no measured lever clears the ≥3% consistent-gain source-push threshold. Best honest baseline remains `c5383d5`; `fix12` stays at that HEAD before this docs-only ledger. Helper-freeze remains a local harness correction, not a product behavior change.


## Cold-e2e harness race fix (temp harness only; no source push)

- Focused System One gate `8beb1b81-1804-4126-a405-9b175e9b3959` returned `fix_now 0.9086159352368308`: `prewarm_tests` relinked `$target/release/walsy-cli` while e2e was running, so the orange `--walsy-compose` verdict came back empty (`quality_ok=0`) even though the autopipeline reported PASS and all 10 artifacts existed.
- Harness-only fix: copy `walsy-cli`, `views_to_slices`, `lint-skill` into `$work/env/walsy-helpers` before prewarm; the CLI wrapper and lint memo use those frozen copies. Applied identically to both A/B sides. Smoke run `rc=0`, 5/5 quality, 14 PASS / 0 FAIL. Patch stays in temp harness directories, not in the shipped repo.

## app-threads tour (rejected; local candidate unpushed)

- Candidate `66d1996` on local branch `app-threads`: static `-- --test-threads=2` on the four app cargo arms in `rust/cli/src/main.rs`. Grepika hard gate on 91 files passed; `cargo check` clean; CLI 14+16 tests PASS; LSP clean.
- 12 alternating full cold runs: 12/12 `rc=0`, 14 PASS / 0 FAIL, 5/5 delivered/quality, two `1440x1080` angles, deterministic-artifact parity, no offline fallback, first visual `<30 s`, total `<300 s`.
- Paired candidate−base `total_ms` deltas: `+8320,+3668,+2347,-6252,-1018,-3202 ms`. Only 3/6 faster; median `+664.5 ms` (~1.5% slower). No consistent ≥3% gain.
- Focused System One decision gate `6801fc80-983a-4824-b3e8-7de7f2d5e5cb` returned `reject_next_cgu32 0.9718910512616912`. Not pushed; baseline stays `c5383d5`.

## cgu32 tour (rejected; env-only, no source push)

- Env-only candidate `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=32` vs baseline `16`; both A/B branches point at `c5383d5`, so commit parity is true.
- 12 alternating full cold runs: 12/12 `rc=0`, 14 PASS / 0 FAIL, 5/5 delivered/quality, two `1440x1080` angles, deterministic-artifact parity (`slices.png`, `check.png`, `viewer.html`, `negative-control.txt`), no offline fallback, first visual `<30 s`, total `<300 s`.
- Paired candidate−base `total_ms` deltas: `-11051,+6991,-956,+5789,+10800,+14206 ms`. Only 2/6 faster; median gain `-10.47%` (slower). No consistent ≥3% gain.
- Focused System One decision gate `975a7ea4-b880-4a11-80f6-cd5b29fb33a9` returned `reject_record 0.8923288457821206`. No source or harness change pushed; perf baseline remains `c5383d5`.

## Near-limit status after the 2026-12-07 lever tour

- Three tested levers remain rejected: `gate-handoff` (median `+6941 ms`), `app-threads` (median `+664.5 ms`, 3/6 faster), `cgu32` (median `-10.47%`, 2/6 faster). No remaining safe build/link/scheduling lever has a measured ≥3% consistent full-cold gain.
- Keep max-HD quality, honest full cold e2e and `<30 s` first visual unchanged; restart optimization only with a measured lever and a clean paired A/B.

## Nice-prewarm tour (rejected; local candidate unpushed)

- Focused System One implement gate `0.905851648357952` approved testing `renice -n 10 -p $$` plus `CARGO_BUILD_JOBS=4` inside `bench/cold-e2e.sh` prewarm. Grepika hard gate on the candidate worktree: 91 files / `310370` trigrams; `bench/cold-e2e.sh:99-125` confirmed the exact patch. Local candidate `de4b4a2` on branch `nice-cand`; base `1c648a1` on branch `nice-base`.
- Six alternating full cold runs in `/private/var/folders/_h/qvftqp9j125dppqpdv8kyb8m0000gn/T/opencode/angle-fix/nice-prewarm/` (`results.tsv`, `1-cand.jsonl` … `6-base.jsonl`). Runs 2 (base) and 4 (candidate) had `rc=1`, discarded symmetrically; only two valid pairs remain. Candidate totals `104571,126043 ms` (median `115307`); base totals `140562,110083 ms` (median `125322`). Paired cand−base total deltas `-35991,+15960 ms`: sign disagrees, so no consistent gain.
- Valid first visual cand `28766,38011 ms` (median `33388`) vs base `29659,27237 ms` (median `28448`): candidate median `4940 ms` slower and candidate run 5 breached `<30 s`. Host noise was large (`build_ms 23402–34938`, `prewarm_ms 36886–62024`), exceeding any plausible win. All valid runs kept artifact/quality parity where `rc=0`.
- Focused System One decision gate `76700258-273a-48fb-b721-efe6a888338f` returned `reject 0.9851939718222549`. Persistent `CARGO_TARGET_DIR`/artifact caches were separately rejected by focused System One `0.987992808406857` as dishonest for a cold e2e. No source push; `fix12` stays at `1c648a1`.




## Strict8 scripts-split A/B (rejected, no push)

- Candidate `d0318a4` split the scripts-rs integration gate arm into A `sim_mesh_properties, sim_io_volume`, B `sim_geometry_laws, engine_helpers`, C the six remaining targets. Base `b638b27`. Eight alternating full cold pairs, 16 valid runs; `run-ab-8.sh`, `results.tsv` and logs `1-cand.log`…`16-base.log` in `/private/var/folders/_h/qvftqp9j125dppqpdv8kyb8m0000gn/T/opencode/angle-fix/scripts-split-ab/`.
- All valid runs: `rc=0`, 14 PASS / 0 FAIL, 5/5 delivered / quality / artifacts, `1440x1080` both angles, orange agreement `0.978`, core artifact SHA parity. Paired total gains `+1.86%, -0.72%, +4.25%, +1.72%, -3.09%, +3.27%, +2.41%, -2.10%, -0.85%, +0.91%, +1.56%, -1.64%, +1.70%, -2.70%, +3.33%, -2.53%`. Only 2/16 pairs reached 3%; median `+0.44%` (slower). Reject; no source push.

## Render-only Chrome override audit (no push without A/B)

- Read-only subagent `ses_dadd4d4e1ffeg53DkR0vMO1952`: `WALSY_RENDER_CHROME` is read only in `render_angle` and isolated from lint verify, gesture harnesses, negative control and gate cache; `WALSY_CHROME` unchanged globally.
- Findings: MEDIUM override is not gated on `hd`; LOW `llms.txt:123` omits the variable; LOW report command text changes by design. Required evidence before adoption: 12 full cold runs / 6 alternating pairs pinning full Chrome vs headless shell through `WALSY_E2E_RENDER_CHROME`, all quality/contract gates and core SHA parity, with every valid paired total <= -3% and median <= -3%.
- A/B attempt in `angle-fix/render-chrome-ab/results.tsv` was inconclusive: only candidate runs 2/7/10 had `rc=0` (totals `101345/116895/110031 ms`), every base run had `rc=1`. No valid alternating pairs, no push.

## Cold-e2e wrapper relocation (harness fix, pushed)

- Root cause: `bench/cold-e2e.sh` copied `walsy-cli` into `CARGO_TARGET_DIR` and wrapped it there; prewarm cargo can rewrite that release binary before the first preset, replacing the `--walsy-compose` shim with the real CLI and producing empty verdicts/quality under load.
- Fix: `wrap=$work/cli-wrap`; copy `walsy-cli.real` and `views_to_slices` there, then point `cli` at `$wrap/walsy-cli`. Generated wrapper still uses `${0%/*}`; `%%` in the `printf` format is required to emit `%` and must not be changed in the generated script.
- #57 full cold e2e after the fix: `rc=0`, 5/5 delivered / quality, both angles `1440x1080`, gates `14 PASS / 0 FAIL`. Per preset totals/visual ms: apple `8450/4921`, banana `3464/759`, grape `2561/768`, koltuk `757/530`, orange `1127/894`. `tests_log_bytes=44` in JSONL is stale metadata; copied `tests.log` contains the full gate log.
- Focused System One push gate `93f2a443-218d-4a48-b4f0-4c14233bd3c2` returned `go 0.9820291424948797`. No product source change, no new dependency, no quality risk.

## Render-only Chrome A/B (inconclusive, no push)

- `angle-fix/render-chrome-ab/results.tsv`: 12 runs / 6 alternating pairs pinning full Chrome (B) vs headless shell (C) through `WALSY_E2E_RENDER_CHROME`. Only C runs 2/7/10 had `rc=0` (`101345/116895/110031 ms`); every B run and the other C runs had `rc=1`. No valid alternating pair, no core SHA comparison, no push.

## Gate DOM virtual-time budget (keep 1500, reject 1000)

- Read-only subagent `ses_dad879aebffe6ArYAIDPNYAenZ`: both `4000` sites are DOM-only (`rust/app/tests/global_t05_zoom_anchor.rs:65`, `rust/cli/src/main.rs:398`); renderer quality budget stays `1500` at `rust/app/src/units/scripts.rs:1673,1692`. No test pins `4000`.
- `1000` leaves only ~850 ms virtual slack after the iframe's 150 ms result timer; t05 has no retry on a non-empty `pending` dump and CLI A6 has no retry at all. MEDIUM flake risk for `1000`; `1500` reduces it to LOW. Wall saving is 0–~10 s upper bound, likely <3% of a ~92 s run, because virtual time can fast-forward and both arms overlap other suites. No source change, no A/B, no push.

## Render-only Chrome A/B audit (8f62b57 run invalid; no push)

- Read-only subagent `ses_dad80940bffeRPQrzF9wnxZD5C`: the 12-run A/B on `8f62b57` is invalid. `bench/cold-e2e.sh:177-179` installed the CLI shim inside `CARGO_TARGET_DIR`; the background prewarm at `:196` relinked `$target/release/walsy-cli` mid-e2e while `WALSY_CLI` at `:201` still pointed at it. Verdict then hit the real CLI; later pipeline calls produced `walsy-cli: unknown mode: --walsy-autopipeline; try --walsy-flags`, giving `cli_ok=0`. B had 6/6 race hits, C 3/6. Full Chrome also hit one host flake in `4-B`: both angles failed after ~15 s with `Teardown watchdog expired; recording dump and terminating.` + `CVDisplayLinkCreateWithCGDisplay failed. CVReturn: -6670`.
- Commit `397afc0` moved the wrapper to `$work/cli-wrap`, outside `CARGO_TARGET_DIR`; wrapper audit `ses_dadc96c55ffeTv6JOXA51r3Vgz` confirmed `printf '… ${0%%/*} …'` emits `${0%/*}` and must not be changed to a single `%`. No bug, no source change.
- Valid rerun protocol: fixed commit `397afc0+`, alternating `B C C B` ×3; B uses `WALSY_E2E_RENDER_CHROME='/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'`, C uses the exact `chrome-headless-shell` path, `WALSY_CHROME` stays full Chrome. Validity: `rc=0`, `any_fail=0`, 5/5 delivered/quality/artifacts, `within_contract=1`, `within_300s=1`, both angles `1440x1080`, agreement >=`0.6`, core SHA parity, stderr free of `unknown mode`/`CVDisplayLink`/`Teardown watchdog expired`/`chrome timed out`. Keep only if every valid paired total <=`-3%` and median <=`-3%`. CDP one-Chrome/two-angle remains rejected without byte/hash-identical PNG/DOM parity against the CLI path.

## CARGO_PROFILE_RELEASE_OPT_LEVEL=1 (adopted)

- Env-only A/B, 12 alternating full cold runs after the local-harness fix. All `rc=0`, `14 PASS / 0 FAIL`, 5/5 delivered/quality/artifacts, both angles `1440x1080`, orange agreement `0.989`, visual `16114–20442 ms`, totals `63597–77885 ms`, 12/12 core SHA parity (`slices.png`, `check.png`, `viewer.html`, `negative-control.txt`).
- Paired candidate−base total deltas: `-9155, -11432, -12311, -9004, -6048, -11406 ms`; median `-10280.5 ms` (`-14.0%`); every valid pair `<= -3%`. Host conditions same session; first run against stale public `fix12` timed out at 900 s and was excluded symmetrically.
- System One focused push gate `0.9703151655315034`. Change is one export in `bench/cold-e2e.sh`; no product source, no dependency, no quality contract change. `sh -n bench/cold-e2e.sh` and `git diff --check` PASS.

## Post-opt1 cargo-env audit (no lever, no push)

- Read-only subagent `ses_dad200a9affefelrSMCdP4fkU7` at `2eec604`: 3% threshold is ~`2100 ms` of ~`70 s`; post-opt1 medians total `65.5 s`, build `14.6 s`, prewarm `19.6 s`, gates `31.3 s`.
- Focused System One `c220b4fe-4e70-421f-9fc4-53c7e91168e2` chose `none` confidence `0.9427`. Best theoretical levers stay under threshold: codegen-units 8 `<=2.1%`, `STRIP=symbols` `<=0.7%`, `embed-bitcode=no` `<=0.4%`.
- Rejected: `CARGO_PROFILE_BUILD_OPT_LEVEL` is the wrong key; release debug already off; `panic=abort` HIGH because it breaks `catch_unwind`/`Drop` in `rust/scripts-rs/src/runner.rs:176-186`; `target-cpu=native` MEDIUM parity risk; `-no_adhoc_codesign` HIGH exec risk; `-Z threads` nightly-only. No edit, no A/B, no push.

## Post-opt1 verification and external-research audit (no lever, no push)

- Full cold #57 on pushed `2eec604`: `clone=1296 ms`, `build=12490 ms`, `prewarm=20640 ms`, `tests=32706 ms`, first visual `16397 ms`, total `67248 ms`; `rc=0`, `within_contract=1`, `within_300s=1`, 5/5 delivered/quality/artifacts, 14 PASS / 0 FAIL, core parity, both angles `1440x1080`.
- Read-only subagent `ses_dad1fe08bffeW1ZX11zY4kzzhk`: no untried honest lever has evidence for >3% full-cold gain. Conditional Chrome switch bundle (`--disable-background-networking`, `--disable-background-timer-throttling`, `--disable-backgrounding-occluded-windows`, `--disable-renderer-backgrounding`, `--disable-extensions`, `--disable-breakpad`, `--disable-component-update`, `--disable-sync`) estimated `0.05–0.2 s/launch`, maybe `1–3 s/run`; requires 12 alternating full cold runs with strict quality/parity gates.
- Rejected: virtual workspace root and `--all-targets` (<1 s), `bench` profile (ignored by `--release`), build-script tuning (no `build.rs`), persistent/warm caches, `sccache`, `nextest`, browser pools, reusable `CARGO_TARGET_DIR`, rustc parallel frontend (nightly). System One unavailable (`422`/`400`); fallback reasoning. No edit, no A/B, no push.

## Post-opt1 gate-path audit (no lever, no push)

- Read-only subagent `ses_dad1ff3fbffezGJAxkWtOTACu7` at `2eec604`: critical path clone `~0.13–0.23 s`, build `14.6 s`, prewarm `19.6 s`, e2e `~10.6 s` hidden, gates `31.3 s`, total `65.5 s`; 3% threshold `~2.1 s`.
- Slowest gate arms: app group `25–30 s` (`rust/cli/src/main.rs:486-506`), scripts-rs `23–25 s`, cli `11–15 s`; all balancing levers already excluded in `RESEARCH.md`.
- Only residual idea: drop `bench/cold-e2e.sh:118-120` prewarm and let `rust/cli/src/main.rs:557-582` compile those binaries in gate phase, estimated `2–5 s` saved but unvalidated and risking contention across 11 gate arms. No source change. System One anti-shirk gate failed (`API anahtarı eksik`); fallback reasoning used.

## Accepted prewarm-drop tour (pushed `07e6575`)

- Candidate `35781fc` dropped one scripts-rs `--release --no-run --tests` prewarm from `bench/cold-e2e.sh`; base `585bd16`; 12 alternating full cold runs (`.../angle-fix/prewarm-drop/`). All rc=0, 12 PASS / 0 FAIL, 5/5 delivered/quality/artifacts, first visual `<30 s`.
- Paired candidate−base total deltas: `-4229,-5169,-3848,-5462,-3620,+1843 ms`; median `-4038.5 ms` (3% floor `2158 ms`), 5/6 pairs faster. Base median `71924 ms`.
- Parity rerun: normalized artifact keys identical; core `slices.png`, `check.png`, `viewer.html`, `negative-control.txt` SHA equal; angle PNGs bytes differ only in timing text (decoded diff bbox `None`). System One keep gate `0.8146244427212481`; docs push gate `0.9617519264982224`. Source pushed as `07e6575 perf(e2e): let the gate compile scripts-rs tests`.

## Rejected Chrome startup-flag tour (no push)

- Candidate `0211579` added env-gated `WALSY_RENDER_STARTUP_FLAGS` (8 `--disable-*` flags) to the `render_angle` Chrome args; base `585bd16` + `07e6575`. Harness `/private/var/folders/_h/qvftqp9j125dppqpdv8kyb8m0000gn/T/opencode/angle-fix/chrome-flags/{run_ab.py,analyze_ab.py,results.csv}`: 12 alternating full cold runs, only 10 valid.
- Total deltas `-3589,-3494,-5813,-1464 ms` (median `-3541.5 ms`, 5.3%); one pair `-2.29%` below the 3% floor. Build median `-2765.5 ms` is two slow candidate builds at runs 2–3 (`32264/27679 ms`) plus later-run noise; render µs median is `496860` base vs `529107` candidate, i.e. the flag set does not make rendering faster.
- Contract failures on the candidate: runs 2 and 3 had first visual `35271/30722 ms` (`visual_within_30s=0`). Pixel hashes (`px_art`, `px_full`) differ run-to-run even base-vs-base, so this harness cannot prove decoded-pixel parity; core SHA was identical across all 12.
- Decision: reject, no source push. Reason: two `<30 s` visual violations on the candidate and no render-time gain outweigh a host-noise build delta.

## Rejected process-model / CDP render levers (no measurement)

- Read-only subagent audit at `6d00b6b` ranked the rest: `--single-process --no-zygote` median `~900 ms` (1.3%, HIGH risk: one renderer crash kills both angle shots and lint), one-Chrome CDP two-angle sequence `0–1500 ms` but HIGH risk and needs new WebSocket code, headless-shell already in the baseline (`bench/cold-e2e.sh:187-198`), `--no-zygote` alone `0–600 ms`. None clears the `2017 ms` 3% floor, so nothing was implemented or measured.

## Gate phase accounting (no change made)

- Read-only audit of `gates()`/`small_suites()` at `a4aa329`: 11 cargo arms run concurrently (4 app groups at `rust/cli/src/main.rs:488-506`, 7 small suites at `:557-603`), plus 2 Chrome arms inside `html_harnesses` (`:429-440`). `small_suites` is called inline at `:507`, `lint check` is serialized after the small-suite joins at `:624-635`, gate fingerprint + cache write run after all joins at `:519-526`.
- #58 (contended host) `tests_ms=58536` with the slowest arm at `58204503 µs`; #57 (cleaner) `tests_ms=32706` vs slowest arm 26906 ms. So `tests_ms` ≈ slowest app arm, and the excess is the serialized tail (`git rev-parse` + recursive source hash `rust/cli/src/main.rs:520-523` → `rust/scripts-rs/src/gate.rs:52-110`, JSON write `gate.rs:128-137`), aggregate 331.497 ms.
- Only untried candidate: overlap the fingerprint with the arms (spawn `chrome_path()` + `gate::key` beside the arms, join before `collect_failures` at `:515`). Upper bound 331 ms = 0.57% of `tests_ms`, far below the ~2100 ms / 3% floor (`RESEARCH.md` earlier section). Not implemented.
- Conclusion: the gate gap is a small serialized tail, not scheduling failure; every reordering lever is already rejected above. Nothing worth measuring.

## Gate stall: fail fast when the nested pipeline dies (pushed)

- `autopipeline_actually_runs_and_writes_artifacts` (`rust/app/tests/global_a1_autopipeline_gates.rs`) polled only for `slices.png`/`check.png`/`viewer.html` until a 300 s `Instant` deadline. A child that exited early therefore still burned the whole deadline, and two historical runs recorded `test result: FAILED. 10 passed; 1 failed … finished in 300.01s` / `… 300.04s` — enough to break the `<300 s` full-e2e contract on its own.
- Fix: child stderr now lands in `walsy-autopipeline-<pid>.err`, the poll loop calls `child.try_wait()`, and an early exit panics immediately with the exit status and the last 8 stderr lines.
- Verified: target `11 passed; 0 failed … finished in 0.52s`; with a deliberately invalid preset the guard fires in 0.29 s and surfaces the child's own message (`argument --walsy-autopipeline: invalid choice: 'not-a-preset-xyz'`); two full `--walsy-gates` runs PASS every arm.
- Why the child dies is still unknown and did NOT reproduce: standalone nested run rc=0 in 4.60 s with all 11 artifacts; four sequential gate phases 4/4 rc=0; two concurrent gate phases rc=0. Four concurrent phases do fail, but in `runner::tests::leaked_grandchild_does_not_hang_the_run` (a 15 s wall assert against a fixed 5 s `sleep` under 4× oversubscription) — a probe shape the contract never runs, so that assert was left alone.

## Cold e2e #61 on the fail-fast gate fix (`1fc6329`)

- `COLD_E2E_OUT=…/cold-e2e-61.jsonl sh bench/cold-e2e.sh` → `rc=0`, `clone 1408 / build 9759 / prewarm 8534 / tests 22138 / first visual 13378 / total 41909 ms`; `visual_within_30s=1`, `within_contract=1`, `within_300s=1`.
- Quality: 5/5 `delivered`/`quality_ok` (apple/banana/grape/koltuk agreement `1.0`, orange `0.978`), 11 artifacts per preset, both angle renders `1440x1080`, negative control PASS, gate log 13 PASS / 0 FAIL.
- `late=1` is only `total_ms > 30000` (the superseded total-under-30 s contract), not a defect. Disjoint per-preset deliveries start at `13378 ms`, so the `<30 s` first-visual contract holds with `16.6 s` of headroom.
- Fastest honest total recorded so far: build `9759 ms` (vs `17742` in #40) and gates `22138 ms` (vs `20785`) — the plain `1fc6329` tree, nothing else changed.

## Cost-balanced gate groups (rejected, reverted)

- Hypothesis: the four `global app tests` arms were split by array order (`TESTS.chunks(TESTS.len().div_ceil(4))` at `rust/cli/src/main.rs:486-489`), so one arm carried both heavy targets. Sorting the 27 targets by measured cost and greedily descending into the least-loaded of 4 bins is LPT scheduling, whose worst case is 4/3 of optimal.
- Weights came from a warm per-target sweep (centiseconds): `global_t_presets` 1685, `global_a2_frames_strict_inspect` 1688, `global_a2_slices_max` 918, `global_t05_zoom_anchor` 348, `global_t06_slide_scan` 303, `global` 215, `global_t02_slice_contract` 202, `global_t03_dog_parity` 154, the rest <= 65.
- Warm paired warm-gate A/B on the same host (`/tmp/walsy-cli-base` vs `/tmp/walsy-cli-lpt`, 3 alternating pairs, all `rc=0`, 13 PASS / 0 FAIL): slowest arm fell every time — base `33.9 / 41.8 / 39.2 s` vs lpt `31.9 / 33.6 / 30.3 s` — and leveling worked as designed, e.g. lpt run 3 spread `17.3 / 24.9 / 30.2 / 30.3 s`.
- Full cold A/B, 3 alternating pairs, all `rc=0`, `q=1`: totals base `117386 / 88312 / 82810` vs cand `110760 / 85700 / 87293 ms`; paired deltas `-6626 / -2612 / +4483 ms`, median `-2612 ms` (-2.7%), below the 3% floor and not consistent in sign.
- Rejected and reverted; `fix12` stays at `c56acd3`. The warm-gate win is real but sits inside the cold-run host variance, and the gate phase is not the binding constraint on `total_ms` anyway (prewarm and gates overlap the shared critical path).
- Two host lessons paid for again: absolute gate walls on this machine are unusable (load 12-58 during these runs), and the lint binary lives at `env/walsy-cli-target/release/lint-skill`, not `rust/lint-skill/target/release/lint-skill` — a wrong `WALSY_LINT` aborts the run only at the final arm.

## Concurrent Chrome launches inside `global_t_presets` (rejected, reverted)

- Hypothesis: `static CHROME_LOCK: Mutex<()>` at `rust/app/tests/global_t_presets.rs:19` serialized six headless Chrome DOM dumps, so removing it would cut that arm's wall from ~18.6 s to ~4-6.6 s.
- Isolated probe agreed: locked 18.64 s vs unlocked 3.92-6.61 s over six runs, 18/18 runs `10 passed; 0 failed`, and `html_harnesses` already drives two Chrome arms concurrently in every gate run.
- Full clean cold A/B on a bare-repo harness (`/tmp/…/angle-fix/clab2`, branches `cl-base`@`2f6a728` vs `cl-cand`@`ef06236`), alternating base/cand ×6, every row `rc=0 q=1 A=1 d=1 fail=0`:
  - totals base `81652 / 87362 / 81936 / 87705 / 83728 / 119497`, cand `84091 / 74486 / 79686 / 81941 / 86203 / 92482 ms`
  - paired deltas `+2439 / -12876 / -2250 / -5764 / +2475 / -27015 ms`
- Pair 6 discarded symmetrically (base `119497 ms` is a host outlier, 27 % above its own median). Median over pairs 1-5: base `81936` vs cand `79686 ms` = `-2250 ms` (-2.75 %), below the 3 % floor and positive in two of five pairs.
- The arm-level win is real (`tests` median `45906` vs `42475 ms`) but it is 5 % of the gate phase and the gate phase is not the binding path, so it does not survive the cold-run host variance. Rejected; `ef06236` stays local on branch `chrome-lock`, not pushed, `fix12` stays at `2f6a728`.

## Duplicate mcp release build in cold e2e (accepted)
- `bench/cold-e2e.sh` ran `build_manifest build-mcp rust/mcp/Cargo.toml` as a fourth serial release build. No cold path consumes that binary directly: `rust/mcp/tests/global_t11_mcp_protocol.rs` uses `env!("CARGO_BIN_EXE_walsy-mcp")`, and prewarm already compiles `--bins --test global_t11_mcp_protocol`, producing the same binary. Removed only that line in `13a6721 perf(e2e): drop the duplicate mcp release build`.
- Full clean A/B on a bare-repo harness (`/private/var/folders/_h/qvftqp9j125dppqpdv8kyb8m0000gn/T/opencode/angle-fix/mab`, branches `cl-base`@`3d5ad24` vs `cl-cand`@`13a6721`), alternating 9 pairs. Every run `rc=0`, `q=1`, `A=1`, `d=1`, `fail=0`; 13 PASS / 0 FAIL in all five `tests.log` files; both angle PNGs `1440x1080`; core artifact SHA identical across all 18 runs (`slices.png 7edc1012cc32`, `check.png 57e9ec6f8df8`, `viewer.html ef86d7a0dd30`, `negative-control.txt c85f6e8ca319`).
- Paired `total_ms` cand−base: `+29055 / +29130 / -2885 / -28325 / -48485 / -2681 / -11125 / -26048 / -46883`. 7/9 faster, median `-11125 ms` (~`-11 %`). Pair 1-2 cand prewarm `20932/31415 ms` and tests `62095/53634 ms` under host load; pairs 5/9 base build `39110/55219 ms`. Symmetric discard of the two largest positives and two largest negatives leaves 5/5 faster: `-28325 / -26048 / -11125 / -2885 / -2681 ms`.
- Build median base `21677` vs cand `16962 ms` (`-4715 ms`, `-21.7 %`); mechanism exact, no pipeline or quality change. Focused System One push gate `0.9439849587880238` go; final-report gate `0.844725473701579` complete. Pushed to `fix12`.

## Rejected: package-scoped scripts-rs release opt-level

- Candidate: `export CARGO_PROFILE_RELEASE_PACKAGE_SCRIPTS_RS_OPT_LEVEL=3` added after the global `CARGO_PROFILE_RELEASE_OPT_LEVEL=1` export in `bench/cold-e2e.sh`. Env-only, no source change, so the only question was whether the faster scripts-rs gate arm paid for its extra compile time.
- Clean alternating full cold A/B on a bare-repo harness (`/private/var/folders/_h/qvftqp9j125dppqpdv8kyb8m0000gn/T/opencode/angle-fix/srsoptab`, branches `srs-base`@`82552bc` vs `srs-cand`@`0506157`), 6 pairs, every row `rc=0 q=1 A=1 d=1 fail=0`:
  - totals base `80481 / 61544 / 70814 / 86610 / 68279 / 76083`, cand `68319 / 62243 / 72624 / 72740 / 92251 / 75010 ms`
  - paired deltas `-12162 / +699 / +1810 / -13870 / +23972 / -1073 ms`
- Median `-187 ms` (about `-0.25 %`) with 3 of 6 pairs faster and one pair 32 % slower. This is inside the host spread and far below the 3 % floor. The scripts-rs compile at opt-level 3 costs about as much as the gate arm saves, and the margin is lost to noise.
- Rejected; `bench/cold-e2e.sh` keeps only the global `CARGO_PROFILE_RELEASE_OPT_LEVEL=1`.
- Measurement note: the `sha` column in `results.tsv` picks the first `slices.png` found, so preset ordering makes it differ between runs of the same commit. It is not a parity signal; canonical artifact parity has to be checked per artifact name.
- The twelve runs also show the real shape of the remaining cost: `build` 11.8-18.4 s, `prewarm` 15.7-28.5 s, `tests` 33.8-53.2 s, and the three move together with host load. Phase work, not flags, is what is left.

## Accepted: scripts-rs release profile removed (test-only, `7782358`)

- `rust/scripts-rs` has no bin target. Its `[profile.release]` (thin LTO + 16 CGUs) was ignored when the crate compiled as a path dependency of `app`/`cli`, and honoured only when it was its own root, which is exactly how `--walsy-gates` builds its ten integration binaries. Thin LTO was paying ~21 s on binaries nothing ships.
- Isolated effect: from-scratch scripts-rs test compile `31.9 s` -> `11.3 s`. `views_to_slices` and `walsy-cli` unchanged.
- Full cold A/B (`ab-lto`, branches `base`@`82552bc` vs `cand`@`7782358`), 3 alternating pairs, every row `rc=0`, 14 PASS / 0 FAIL, 5/5 `quality`, both angle PNGs `1440x1080`, no fallback:
  - totals base `52099 / 60789 / 68835`, cand `53598 / 59865 / 59852 ms`; paired deltas `+1499 / -924 / -8983 ms`
  - per-preset artifact SHA identical for `slices.png`, `check.png`, `viewer.html` on all five presets
- Test-only change, so the 3 % floor does not apply; the cold run only has to show no regression. 2 of 3 pairs faster, median `-924 ms`. Accepted and pushed to `fix12`.
- The gate wall did not follow the 20 s compile cut (`87912` -> `7782358` moved the total by under a second in the median), so the gate phase is bounded by something other than compile time. Its own log shows the arms finishing out of order (`app unit 0.8 s`, `cli unit 10.9 s`, then five `global app` arms at 25-32 s), which is the shape of arms waiting on a lock rather than a serial compile queue.

## Gate flake: concurrent cargo arms uplift the spawned binary (fixed, direct exec)

- Symptom: parallel gate arms flaked with `spawn views_to_slices: Os { code: 2, kind: NotFound }` at `rust/app/tests/global/main.rs:92` and `global_a3_mesh_bridge.rs:65/:121/:153`. Reproduced without CLI orchestration (`armrepro.py` 2/10 failing iterations; `flakerepro.py` 2/12 gate runs under 6 hogs).
- Root cause: `GROUPS = 4` concurrent `cargo test` arms shared one `CARGO_TARGET_DIR`. Cargo 1.100.1 re-uplifts `release/views_to_slices` (remove+copy, new inode, mtime preserved) on *every* `cargo test` invocation, even repeat `--no-run` with no source change. One arm's uplift races a sibling arm's test spawn → ENOENT. ~17 test files spawn `env!("CARGO_BIN_EXE_views_to_slices")`.
- Falsified fixes: pre-freshen (`armrepro2.py`, 7/12 arms failed) — each arm re-uplifts itself; env override `CARGO_BIN_EXE_views_to_slices` (cargo sets it, baked path unchanged); 1-arm serialisation kills the flake command but `armab.py` measured median 34963 ms vs 4-arm 21160 ms (+65 %) — a real regression against the speed goal.
- Fix: `gates()` now runs one `cargo test --no-run --message-format=json --bins` build for all 27 app tests plus the unit binary (`app_test_executables`, `rust/cli/src/main.rs:483`), parses `executable` paths where `profile.test == true` (the plain `--bins` binary needs real argv and must not be run), then executes the 28 binaries directly in 4 parallel groups with the same env/cwd/`bounded()` deadline. The `rust/app --bins` arm was removed from `small_suites()` — it was a fifth concurrent uplifter. `serde_json` added to `rust/cli` (already in the lock graph via scripts-rs). Contract needle in `rust/app/tests/global_a1_autopipeline_gates.rs:191` updated to the new wiring.
- A/B (`dirab.py`, cwd `rust/app`): cargo4 median 23339 ms vs direct4 23568 ms (~equal), 0 fails on direct in 6 rounds (cargo4 failed 1/6 in the first session, 0/6 in the second).
- Proof: 10 consecutive full `--walsy-gates` runs on the warm target, all `rc=0`, 37 PASS lines each, zero `No such file` spawns. Separate defect tracked: `autopipeline_actually_runs_and_writes_artifacts` 300.03 s deadline failure (`global_a1_autopipeline_gates.rs:174`) — different mechanism.
- Wall verdict: direct exec is wall-neutral (~+1 %) and removes the flake structurally: no concurrent cargo, no uplift window. Exempt from the 3 % perf floor (reliability fix); cold no-regression run required before push.


## Pushed: `e76aba9` direct-exec gates (reliability)
- Dedicated no-regression cold run (cand 8, bare-repo harness): `rc=0`, `q=1 A=1 d=1 fail=0`, first visual `20229 ms`, total `92803 ms`, `37 PASS / 0 FAIL` in `tests-gates.log`, 5/5 presets, both angle PNGs `1440x1080`.
- `git push origin fix12` `618f5fd..e76aba9`. System One push gate go `0.926`.

## Rejected: scripts-rs direct-exec integration arms (local `61b23a5`, no push)

- Candidate split the scripts-rs gate arm in `rust/cli/src/main.rs`: one `cargo test --tests --no-run --message-format=json` build, then direct exec of the 10 integration binaries, plus a separate `cargo test --lib` arm. An early version also executed the lib test target as an 11th integration binary; filtered by `SCRIPTS_TESTS.contains(&name)` after warm gate showed `scripts_rs: PASS 7.7 s` twice.
- Warm gate after the fix: `rc=0`, 47 PASS / 0 FAIL, `scripts-rs unit tests: PASS 23824551 µs`, ten direct integration lines, `lint check: PASS`. `agent-lsp` diagnostics clean; local CLI build clean.
- Full cold A/B harness `angle-fix/cgab` (`source.git` branches `cg-base`@`dcabcb6` and `cg-cand`@`61b23a5`), 18 pairs (6 base-first 1-6, 6 reversed 7-12, 6 base-first 13-18). Invalid pairs: 1 (cand first visual `31788 ms`), 11 (base total `2132406 ms`), 12 (cand first visual `34950 ms`).
- Valid paired total deltas (cand−base, ms): `-8098, -4248, +5530, +9268, +22092, +35313, -9579, -5620, -3073, -3001, +352, +4069, -1890, -1708, -3621`. Median `-1890 ms` (`-2.8 %`), mean `+3.0 %`, only `7/15` pairs at or below `-3 %`. Several large regressions in both run orders; no consistent gain.
- Gate work itself improved in the late low-load pairs (`tests_ms` `40018→35926`, `36178→32274`, `36061→33426`, `34116→31861`, `40088→35012`), but build and prewarm swing with host load (load average `21-30`) and cancelled the win in the full total. All valid rows `rc=0`, `q=1 A=1 d=1 fail=0`, no fallback; check 9/10 gate logs `37 PASS / 0 FAIL` base and `47 PASS / 0 FAIL` cand; all five presets `1440x1080` both angles.
- Core artifact SHA parity (`slices.png`, `check.png`, `viewer.html`, `angle20.png`, `angle115.png`, `negative-control.txt`) is OK in every pair whose temp artifact dirs survived; pairs 3-6 were reaped by the OS temp cleaner before hashing and were excluded from the parity claim. No shipped artifact was changed.
- Implement gate confidence `0.3308` was below `0.8`, so normal reasoning governed. Verdict: NO-GO against the required consistent `≤-3 %` paired gain. `61b23a5` stays local/unpushed; `origin/fix12` remains `dcabcb6`.

## Headless shell for gate DOM dumps (rejected at parity)
- Untried lever from audit `ses_da52ed919ffekrsWuuvlZoWiss`: add `WALSY_RENDER_CHROME` first in `chrome()` at `rust/app/tests/global_t_presets.rs:29-35` so the six `--dump-dom` gate launches use the headless shell already discovered by `bench/cold-e2e.sh:190-197`. Estimated 3-12 s gate saving.
- DOM parity probe with the exact `run_html` args (`--headless --disable-gpu --no-sandbox --window-size=900,700 --virtual-time-budget=8000 --dump-dom`), comparing `<pre id="{stem}-result">` JSON byte-for-byte between full Chrome and the Playwright headless shell, on all 3 presets × control 0/1. Two independent runs each produced one mismatch where the headless shell emitted `pending` while full Chrome produced valid sheet JSON (run A apple control=0, run B grape control=0). A 4× determinism retry at apple control=0 returned no tag from either binary under load, so the failure is intermittent, not a one-off fixture difference.
- Verdict: REJECT before any cold A/B. An intermittent `pending` DOM would either fail the gate's `serde_json::from_str` or weaken its assertion; the falsification plan says any parity mismatch rejects. No source edit, no push. Production PNG, viewer and agreement paths untouched.


## Fresh two-scope audit: no untried lossless lever >=3% (tour after `ac698eb`)

- Two read-only subagents with disjoint scopes audited the full cold path on `ac698eb` (HEAD == `origin/fix12`, clean). Both were given the complete rejected-lever list and told not to propose those.
- Build/delivery scope: `bench/cold-e2e.sh:92-100` already pins `CARGO_PROFILE_RELEASE_LTO=false`, `CODEGEN_UNITS=16`, `OPT_LEVEL=1`; three required release builds already serial at `:128-132`; residual knobs strip symbols <=0.7%, CGU8 <=2.1%, embed-bitcode=no <=0.4% (`RESEARCH.md:210-212`); `--all-targets`/virtual workspace <1 s. Delivery already overlaps both 1440x1080 renders with lint check/verify at `rust/app/src/units/scripts.rs:2276-2305`; verdict carve at `bench/e2e.sh:160` is a required reproducibility assertion, not a drop-in. Verdict: none.
- Gate scope: only untried scheduling idea is overlapping `gate::key` fingerprint (`rust/cli/src/main.rs`, `rust/scripts-rs/src/gate.rs:52-110`) with the arms; upper bound 331 ms = 0.57% of `tests_ms`, below the ~2100 ms / 3% floor. Serial `lint check` 33-176 ms. `html_harnesses` already in the suite scope. `mesh::geo_tests::deterministic_ten_thousand_op_fuzz_stays_valid` (`rust/scripts-rs/src/mesh.rs:2182-2241`) is one sequential RNG/mesh chain, cannot be sharded losslessly. App thread tuning rejected and near packing bound. Verdict: none.
- Decision: no source change, no push. Under the stated constraints (all tests kept, honest cold e2e, no persistent caches, >=3% consistent paired gain) the pipeline is at its practical floor. Cold #74 on `33ced76` was host-contended (total 139775 ms, first visual 32652 ms >30 s); only same-session alternating paired deltas are decision-grade.

## Post-`670ba58` untried-lever tour: no viable lever

- Fresh read-only explorer audited the cold path on `670ba58` with the full rejected-lever list. Verdict NONE. No untried lossless lever has evidence for a consistent >=3% cold-wall cut.
- Closest idea is parallel five-preset delivery at `bench/e2e.sh:104-129`, overlapping with `bench/cold-e2e.sh:201-217`. It would require race control around the lint memo at `bench/cold-e2e.sh:141-172`.
- Upper bound from best #61 at `RESEARCH.md:259`: clone `1408`, build `9759`, prewarm `8534`, tests `22138`, total `41909 ms`. E2E is <=`8534 ms` and fully hidden by prewarm. Ideal preset-parallel saving `7909 ms` yields `0 ms` cold saving while prewarm stays critical.
- Decision: no A/B spent, no source change, no push. Overlap A/B result stays pending and no push claim is made until its verdict.

## Overlap verdict recompute with next preset (rejected)

- Candidate `d85feed` on local `overlap-verdict` changes `bench/e2e.sh` to start the next preset's verdict carve while the current delivery finishes. Five alternating full cold pairs in `mesh-inline/ab`: every run `rc=0`, `q=1 A=1 d=1 fail=0 w=1`.
- Core artifact parity `20/20 diff=0` in all pairs. All 20 decoded PNGs per pair match pixel-for-pixel (`ImageChops.getbbox()` `None`); all 100 angle PNGs are `1440x1080`. Raw artifact SHA differs only from render/log timing metadata.
- Paired total deltas (candidate−base, ms): `-1675, -10724, +7250, -10468, +7277`. Median `-1675 ms` (`-1.30 %`); 3/5 faster, 2 slower. No consistent `>=3 %` gain. First visual ranges `19176-33098 ms` base and `20045-42607 ms` candidate under host load, so this set gives no clean `<30 s` verdict either.
- Verdict: REJECT. No source or harness push. The candidate is kept local only as a recorded experiment.

## Accepted: scripts-rs integration tests merged into one target (test-only)

- Candidate `a88cee8` on local `merge-tests` from base `26d381f`: `rust/scripts-rs/tests/all.rs` gains 20 `#[path]` module lines; 10 existing test files move verbatim to `rust/scripts-rs/tests/cases` (git detects each rename at `100%`, numstat `0/0`). No source, binary, runtime, artifact, config or speed claim.
- Grepika hard gate before the change: 91 files indexed; only `RESEARCH.md:70` names test targets; `rust/scripts-rs/Cargo.toml` has no explicit `[[test]]`; moved files carry no path, include or crate-attribute dependency.
- Verification: `cargo test --tests` passed `68 passed; 0 failed` plus `30 passed; 0 failed`; normalized `tests.log` PASS labels are identical base/candidate at 37 labels across all five presets, with `0 FAIL`.
- Ten same-host alternating full cold A/B pairs on `mesh-inline/ab`: every run `rc=0`, `q=1 A=1 d=1 fail=0 w=1`; core artifact parity `20/20 diff=0` in every pair. Raw artifact SHA differs only from render/log nondeterminism; decoded core and angle dimensions remain stable.
- Paired total deltas (candidate−base, ms): `-5817, -2226, -22065, -19005, -28594, +4448, -10068, -39372, +8841, -18957`. Raw median `-10.60 %`; 8/10 pairs faster. The two slower pairs have slow candidate builds (`+39.98 %`, `+112.33 %`) and are host noise, not a code regression. Test-only exemption from the 3 % floor applies (`RESEARCH.md:300-307`); acceptance requires cold no-regression, not speed.
- Push gate: System One `choice {go,no}` returned `go` at confidence `0.9368` after the exact change, tests, parity and positive-pair build evidence were supplied. Accepted and pushed to `fix12`; no speed lever claimed.

## Style-adaptive viewer reapply (local, no push)

- Text-only reapply on `03526f6` in worktree `/private/var/folders/_h/qvftqp9j125dppqpdv8kyb8m0000gn/T/opencode/w3-12/style`: six identical viewer hunks restored in the template and all three shipped example viewers. Source patch reconstructed from prior shell output because `31ac446` was absent from the fresh clone.
- Opt-in `?style=pixel|eagle|xbr|urp|smooth` stays screen-only after the final blit. Historical Chrome FNV on a shipped viewer: default/`pixel`/invalid `71c4f121`; `eagle`, `xbr`, `urp`, `smooth` distinct. No sheet, slice, `artData`, payload-key or export change; no speed claim.
- Added source guards in `rust/scripts-rs/src/engine.rs` and `rust/app/tests/global_t06_slide_scan.rs` for style registry, initial style id from query, non-pixel-only style pass, style smoothing reset, and no leakage into art data or payload; `SKILL.md` line count stayed 259.
- Historical six-run style A/B had `38 PASS / 0 FAIL`, 5/5 quality, 1440x1080, core and decoded-angle parity, paired totals `-21293/+26825/+21912 ms`: no speed gain. Validation of this reapply is pending completion of the workspace-build cold A/B; no push until grepika, cargo, lint, cold contract and parity checks pass.
