# E2E quality and measurement findings

## Scope

Research only for `bench/e2e.sh` and this file. `bench/oneshot.sh`, source and `SKILL.md` untouched. No installs, no `.py`, no symlinks, no push/merge/PR.

## Codebase evidence (grepika)

Workspace `/Users/keremurhan/walsy-work/base`, indexed 89 files.

- `bench/oneshot.sh:60-73` defines the 13 named steps. `bench/oneshot.sh:41-54` times only process execution and prints a markdown table; it has no agent-turn or total field.
- `SKILL.md` "Goal and Gate" makes per-step gates mandatory; "Cost and gates" requires cost visibility, cheap probes first, no re-running passing gates, and final hard gates.
- `references/cli.md:10-24` shows the fast CLI paths: `--walsy-flags`, `--walsy-verify`, `--walsy-inspect`, `--walsy-gates`, `--walsy-pipeline`. `--walsy-gates` overlaps the app test thread, so wall time is not a sum of suites. Canonical delivery is `--walsy-pipeline <preset> --walsy-autorun <dir>`; `--walsy-coldstart` is its alias. `--list-presets` is the source of truth for preset names; the prompt object to preset table is in `README.md` and `SKILL.md`.
- `SKILL.md` "Step 2. Carve and inspect" defines `--walsy-compose`, `--walsy-shape`, `--walsy-spec`, `--walsy-verdict` and `--walsy-gbnf`; these are the static inputs that remove discovery.

## External research

- ProMCP: Profiling Token Flows and Latency Costs in Model Context Protocol–Based LLM Agents (ACL 2026 Findings): across MCP topologies, planning/schema injection consumes 56-72% of tokens and 60-67% of latency; actual tool execution is a negligible fraction. Measure planning/schema time, not just tool time. https://doi.org/10.18653/v1/2026.findings-acl.1967
- Temporal semantic caching / plan-execute study: caching the tool catalog cuts discovery from 2.096s to 0.007s (296x; unverified against the primary arXiv source) and total phase time from 56.902s to 34.164s (1.67x); paired runs on the same simulated clock are required for attributable gains. https://arxiv.org/abs/2605.20630
- LeanProxy harness: native `list_tools` adds 3-4 extra LLM turns per session; `list_tools(server)` averages 907 tokens vs 152 for `search_tools`; the router is 318 tokens vs 10,049 for five native `tools/list` payloads. Static tool lists and narrow lookup beat repeated discovery. https://mmornati.github.io/leanproxy-mcp/benchmark-results/
- CLI-Hub catalog: `cli-hub list|search|info|launch` with `--json` output and documented exit codes is the agent-native CLI discovery shape. The requested catalog URL `https://reeceyang.sgp1.cdn.digitaloceanspaces.com/SKILL.md` is dead (DNS failure); CLI-Hub moved to canonical https://clianything.cc (repo https://github.com/HKUDS/CLI-Anything), with mirrors at https://clianything.cc/index.md and https://clianything.cc/docs.html (both live). No install attempted.
- ungh.cc has no code-search endpoint. It exposes repo metadata, branches and `/repos/{owner}/{repo}/files/{branch}`. Used that file tree plus raw files to check the push target: `https://github.com/walsykerem/walsy-3d/tree/fix11` currently points at `63c7f6c` and has `bench/run.sh` only, no `bench/e2e.sh` or `docs/research/`. https://ungh.cc/

## Current measurement contract

`bench/e2e.sh` appends one JSONL object per preset to `bench/e2e-results.jsonl`.
Set `E2E_RESULTS` to write elsewhere. It prints human progress lines, not JSON,
so readers open the JSONL file; `bench/gates.sh` does the same. Each row carries
`ts`, `commit`, `host`, `tool`, `preset`, `elapsed_ms`, `visual_ms`,
`contract_ms`, `delivered`, `fail`, `late`, the `*_ok` inputs (`artifacts_ok`,
`quality_ok`, `verdict_ok`, `cli_ok`, `report_ok`), artifact byte sizes and PNG
dimensions read from disk, slice metrics from the verdict, and `agreement`.
`bench/gates.sh`, `bench/e2e-compare.sh` and `bench/verify_final.sh` read those
fields through `bench/json_read.sh`, which uses only the standard library and
parses JSON instead of matching text patterns.

`visual_ms` is the first complete angle PNG inside the wait loop. `elapsed_ms`
is the full pipeline to artifact readiness including verdict and report checks.
They are different clocks: neither is a model turn or an agent-turn measure.
First image time and total run time come from `<dir>/autopipeline-report.md`
and the timing fields in these rows. Report both as measured; do not quote a
fixed total-time number. Preset choice happens before the clock starts. The rows
measure CLI carving and delivery from that preset; they do not measure discovery,
prompt-to-preset interpretation or model turns.

## Risks

- A row without `quality_ok:1` is not comparable; the verdict may have failed.
- `agreement` below 0.6 fails `--walsy-strict` with exit 3.
- Artifact sizes and PNG dimensions are read from disk with `od`; a positive
  IHDR alone is not a complete PNG, so `png_dim` also requires IEND.
- Cache and gate timings live in `walsy-cli --walsy-gates` output and in
  `autopipeline-report.md`, not in these rows.
- A `delivered:0` row still carries the artifact checks that failed; use them
  instead of re-running the whole pipeline.
