# E2E quality and measurement findings

## Scope

Research only for `bench/e2e.sh` and this file. `bench/oneshot.sh`, source and `SKILL.md` untouched. No installs, no `.py`, no symlinks, no push/merge/PR.

## Codebase evidence (grepika)

Workspace `/Users/keremurhan/walsy-work/base`, indexed 89 files.

- `bench/oneshot.sh:60-73` defines the 13 named steps. `bench/oneshot.sh:41-54` times only process execution and prints a markdown table; it has no agent-turn or total field.
- `SKILL.md:22-33` makes per-step gates mandatory; `SKILL.md:238-249` requires cost visibility, cheap probes first, no re-running passing gates, and final hard gates.
- `references/cli.md:10-24` shows the fast CLI paths: `--walsy-flags`, `--walsy-verify`, `--walsy-inspect`, `--walsy-gates`, `--walsy-pipeline`. `--walsy-gates` overlaps the app test thread, so wall time is not a sum of suites.
- `SKILL.md:168-179` defines `--walsy-compose`, `--walsy-shape`, `--walsy-spec`, `--walsy-verdict` and `--walsy-gbnf`; these are the static inputs that remove discovery.

## External research

- ProMCP: Profiling Token Flows and Latency Costs in Model Context Protocol–Based LLM Agents (ACL 2026 Findings): across MCP topologies, planning/schema injection consumes 56-72% of tokens and 60-67% of latency; actual tool execution is a negligible fraction. Measure planning/schema time, not just tool time. https://doi.org/10.18653/v1/2026.findings-acl.1967
- Temporal semantic caching / plan-execute study: caching the tool catalog cuts discovery from 2.096s to 0.007s (296x; unverified against the primary arXiv source) and total phase time from 56.902s to 34.164s (1.67x); paired runs on the same simulated clock are required for attributable gains. https://arxiv.org/abs/2605.20630
- LeanProxy harness: native `list_tools` adds 3-4 extra LLM turns per session; `list_tools(server)` averages 907 tokens vs 152 for `search_tools`; the router is 318 tokens vs 10,049 for five native `tools/list` payloads. Static tool lists and narrow lookup beat repeated discovery. https://mmornati.github.io/leanproxy-mcp/benchmark-results/
- CLI-Hub catalog: `cli-hub list|search|info|launch` with `--json` output and documented exit codes is the agent-native CLI discovery shape. The requested catalog URL `https://reeceyang.sgp1.cdn.digitaloceanspaces.com/SKILL.md` is dead (DNS failure); CLI-Hub moved to canonical https://clianything.cc (repo https://github.com/HKUDS/CLI-Anything), with mirrors at https://clianything.cc/index.md and https://clianything.cc/docs.html (both live). No install attempted.
- ungh.cc has no code-search endpoint. It exposes repo metadata, branches and `/repos/{owner}/{repo}/files/{branch}`. Used that file tree plus raw files to check the push target: `https://github.com/walsykerem/walsy-3d/tree/fix11` currently points at `63c7f6c` and has `bench/run.sh` only, no `bench/e2e.sh` or `docs/research/`. https://ungh.cc/

## Tactics applied

1. **Precomputed shape grammar**: first `probe_help` caches `walsy-cli --walsy-gbnf` with the flags reference, keyed by binary size and mtime. Later runs read the cache; no model has to rediscover the grammar.
2. **Static tool list**: `mcp_tools_list` caches the `tools/list` JSON, keyed by `walsy-mcp` size and mtime. `flags_probe` reuses the cached flags output from `probe_help`.
3. **Cached probes**: `mcp_help` caches both stderr and its expected rc (`2`). Cache hits are measured as real file reads and tagged `"cache":"hit"`; misses are tagged `"cache":"miss"`. `lint_check`, `carve`, `inspect`, `check_meta`, `verify_contract` and `final_listing` are never cached: they are the quality gates.
4. **Honest dual clock**: `tool_ms` is the wall time of the step command. `agent_turn_ms` is the wall time from the previous tool result to the next tool call; it includes any `TURN_CMD`, setup, cache lookup and gate parsing. `total_ms` is independently measured from script start to JSON emission. No `sleep`, no estimated or replayed numbers; `tool_ms_sum` and `agent_turn_ms_sum` are audits of `total_ms`.
5. **Real agent turns**: set `TURN_CMD` to a real turn command to include LLM discovery and decision latency. Without it, `turn_source` is `inline` and `agent_turn_ms` is only harness-side work; it must not be read as LLM latency. With it, `turn_source` is `turn_cmd`.

## Contract

```sh
sh bench/e2e.sh                 # JSON only, inline turn accounting
sh bench/e2e.sh --verbose apple # step table, then JSON
TURN_CMD='real-turn-command' sh bench/e2e.sh apple
WALSY_BIN_DIR=/path/to/release E2E_CACHE_DIR=/path/to/cache sh bench/e2e.sh apple
```

JSON fields: top level `preset`, `commit`, `total_ms`, `tool_ms_sum`, `agent_turn_ms_sum`, `quality_pass`, `turn_source`, `rows`, `steps`. Each step has `step`, `tool_ms`, `agent_turn_ms`, `quality_pass`, `object`, `rc`, `cache`. `quality_pass` is `true` only when `rc` matches the step contract and the observed object passes: `mcp_help` expects rc 2 plus `unknown argument`; `carve` expects `ok:true` and `agreement >= 0.6`; `inspect` expects `ok:true`; `verify_contract` reads `specs.json` and `verdict.json`; `check_meta` requires both `pixelWidth` and `pixelHeight`. `rows=13` is checked before emission. Exit 1 on any failed quality gate.

## 20-30 second target and smoke baseline

Cold-cache smoke with a repo-local release directory (`WALSY_BIN_DIR=/path/to/release`):

- `total_ms=961`, `tool_ms_sum=591`, `agent_turn_ms_sum=350`, `quality_pass=true`, `rows=13`.
- `bench/oneshot.sh` tool floor on the same binaries: `0.843439000 sn` across the same 13 steps.

The 20-30s target is an **all-inclusive budget with real agent turns**, not a target for the tool floor. Tool work is ~0.6-0.8s; the remaining 19-29s must come from measured `TURN_CMD` turns (planning, schema injection, discovery). Do not pad to reach the range. Cached probes are expected to push a warm run below the range; report that as the win, with `cache` fields as evidence.

## Risks

- Inline mode does not include LLM inference. Use `TURN_CMD` and report `turn_source` before calling a number all-inclusive.
- Cache keys use binary size + mtime only; a same-size, same-mtime replacement can serve stale probe output. Delete `E2E_CACHE_DIR` when in doubt.
- `quality_pass` uses string checks on tool output, not a JSON parser, so the shipped tools must keep their current one-line JSON keys (`ok`, `agreement`, `sliceWidth`) and `CHECK PASS` lint text.
- `check_meta` and `final_listing` use macOS `sips`/`stat -f`; this harness is Darwin-only, matching the repo.
- `TURN_CMD` stdout/stderr goes to a log inside the temporary artifact dir; failing `TURN_CMD` aborts without JSON rather than emitting a partial timing.
