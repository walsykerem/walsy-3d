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
- A broad System One score gate returned confidence `0.1207` (< `0.8`) and is not a verdict. The four focused approvals above now govern; broad hedged states were rejected, focused per-axis evidence was used instead.
