#!/bin/sh
# Ordered gate chain. JSON on stdout; progress on stderr.
# Usage: sh bench/gates.sh [--gates-only] [--help]
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
export GATES_ROOT="$root"

exec python3 - "$@" <<'PY'
import json
import os
import select
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = os.environ["GATES_ROOT"]
READER = os.path.join(ROOT, "bench/json_read.sh")

TOKEN = os.environ.get("EVREN_API_KEY", "")
if not TOKEN:
    sys.stderr.write("EVREN_API_KEY is required\n")
    sys.exit(1)
BASE = "https://evren-llmapi.ssyz.org.tr/v1"


def resolve_bin(env_name, name, host_path):
    for candidate in (os.environ.get(env_name, ""), shutil.which(name), host_path):
        if candidate and os.access(candidate, os.X_OK):
            return candidate
    return ""


LSP_BIN = resolve_bin("AGENT_LSP_BIN", "agent-lsp", "/Users/keremurhan/go/bin/agent-lsp")
GREPIKA_BIN = resolve_bin("GREPIKA_BIN", "grepika", "/Users/keremurhan/.local/bin/grepika")
BASH_LSP = resolve_bin("BASH_LANGUAGE_SERVER_BIN", "bash-language-server", "/Users/keremurhan/.npm-global/bin/bash-language-server")
LSP_LANGS = ["sh:%s,start" % BASH_LSP] if BASH_LSP else []
LSP_FILE = os.path.join(ROOT, "env/timing_warm.sh")

args = sys.argv[1:]
if "--help" in args or "-h" in args:
    print("usage: sh bench/gates.sh [--gates-only]", file=sys.stderr)
    sys.exit(0)
gates_only = "--gates-only" in args
if [a for a in args if a not in ("--gates-only",)]:
    print("gates: unknown option", file=sys.stderr)
    sys.exit(2)

failures = []
results = {}


def now():
    return time.monotonic()


def short(text, limit=300):
    text = " ".join(str(text).split())
    return text if len(text) <= limit else text[:limit] + "..."


def gate(name, fn):
    started = now()
    try:
        ok, detail = fn()
    except Exception as exc:
        ok, detail = False, {"error": short(exc)}
    detail = dict(detail or {})
    detail["ok"] = bool(ok)
    detail["ms"] = int((now() - started) * 1000)
    results[name] = detail
    if not ok:
        failures.append(name)
    print("gates: %s %s %sms" % (name, "PASS" if ok else "FAIL", detail["ms"]), file=sys.stderr)
    return ok


class MCP:
    def __init__(self, command, env_extra=None, timeout=60):
        env = dict(os.environ)
        if env_extra:
            env.update(env_extra)
        self.p = subprocess.Popen(
            command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL, env=env,
        )
        self.n = 0
        self.timeout = timeout

    def send(self, obj):
        self.p.stdin.write((json.dumps(obj) + "\n").encode())
        self.p.stdin.flush()

    def recv(self, want):
        deadline = now() + self.timeout
        while True:
            left = deadline - now()
            if left <= 0:
                raise TimeoutError("mcp response timeout")
            if not select.select([self.p.stdout], [], [], left)[0]:
                raise TimeoutError("mcp response timeout")
            line = self.p.stdout.readline()
            if not line:
                raise RuntimeError("mcp server closed stdout")
            try:
                obj = json.loads(line)
            except ValueError:
                continue
            if obj.get("id") == want:
                return obj

    def call(self, method, params):
        self.n += 1
        want = self.n
        self.send({"jsonrpc": "2.0", "id": want, "method": method, "params": params})
        reply = self.recv(want)
        if "error" in reply:
            raise RuntimeError(short(reply["error"]))
        return reply.get("result", {})

    def start(self):
        self.call("initialize", {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": {"name": "bench-gates", "version": "1"},
        })
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def tool(self, name, arguments):
        result = self.call("tools/call", {"name": name, "arguments": arguments})
        if result.get("isError"):
            raise RuntimeError("tool %s failed" % name)
        parts = [c.get("text", "") for c in result.get("content", []) if c.get("type") == "text"]
        for part in parts:
            try:
                parsed = json.loads(part)
                if isinstance(parsed, (dict, list)):
                    return parsed
            except ValueError:
                pass
        return {"text": parts[0] if parts else ""}

    def close(self):
        try:
            self.p.kill()
            self.p.wait(timeout=2)
        except Exception:
            pass


def grepika_gate():
    m = MCP([GREPIKA_BIN, "--mcp"])
    try:
        m.start()
        add = m.tool("add_workspace", {"path": ROOT})
        idx = m.tool("index", {})
        found = m.tool("search", {"query": "walsy gates e2e", "limit": 3, "mode": "combined"})
        rows = found.get("r", []) if isinstance(found, dict) else []
        has_root = ROOT in str(add)
        ok = has_root and bool(rows) and not idx.get("isError", False)
        return ok, {"workspace": has_root, "indexed": idx.get("indexed"), "hits": len(rows)}
    finally:
        m.close()


def lsp_gate():
    env = {"AGENT_LSP_OUTPUT_FORMAT": "json", "WALSY_SO_MODE": "advisory"}
    m = MCP([LSP_BIN] + LSP_LANGS, env_extra=env, timeout=45)
    try:
        m.start()
        m.tool("start_lsp", {
            "root_dir": ROOT,
            "language_id": "sh",
            "ready_timeout_seconds": 0,
        })
        blast = m.tool("blast_radius", {"changed_files": [LSP_FILE]})
        diag = m.tool("get_diagnostics", {"file_path": LSP_FILE})
        affected = (blast.get("affected_symbols") or []) if isinstance(blast, dict) else []
        symbols = len(affected)
        errors = 0
        if isinstance(diag, dict):
            for value in diag.values():
                if isinstance(value, list):
                    errors += sum(1 for d in value if isinstance(d, dict) and d.get("severity", 1) == 1)
        ok = isinstance(blast, dict) and isinstance(diag, dict) and errors == 0
        return ok, {"symbols": symbols, "errors": errors}
    finally:
        m.close()


def curl_json(path, payload, timeout=30):
    proc = subprocess.run(
        ["curl", "-fsS", "--max-time", str(timeout), BASE + path,
         "-H", "Authorization: Bearer " + TOKEN,
         "-H", "Content-Type: application/json", "-d", json.dumps(payload)],
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
    )
    if proc.returncode:
        raise RuntimeError("curl " + path + ": " + short(proc.stderr or proc.returncode))
    return json.loads(proc.stdout)


def state_line(name):
    d = results.get(name, {})
    return "%s = %s" % (name, "PASS" if d.get("ok") else "FAIL")


def systemone_gate():
    state = "\n".join([
        "FACTS",
        state_line("grepika"),
        state_line("lsp"),
        "RULE: if every line is PASS answer go; if any line is FAIL answer no.",
    ])
    payload = {
        "model": "evren/laya-tr-v5",
        "state": state,
        "questions": {"gate": {
            "type": "choice",
            "instructions": "Apply the RULE to FACTS.",
            "criteria": {"go": "all lines PASS", "no": "any line FAIL"},
        }},
    }
    body = curl_json("/systemone", payload, timeout=20)
    answer = body.get("answers", {}).get("gate", {})
    choice = answer.get("choice")
    confidence = answer.get("answer_confidence", 0)
    ok = choice == ("go" if all(results.get(n, {}).get("ok") for n in ("grepika", "lsp")) else "no")
    ok = ok and isinstance(confidence, (int, float)) and confidence >= 0.8
    return ok, {"choice": choice, "confidence": round(float(confidence), 4) if isinstance(confidence, (int, float)) else None}


def retrieval_gate():
    query = "Soğuk e2e doğrulaması ve kapı testleri"
    docs = [
        "bench/README.md: gate ve e2e ölçüm kılavuzu",
        "Fatura iadesi nasıl yapılır?",
        "rust/app: walsy-cli kaynak kodu",
    ]
    emb = curl_json("/embeddings", {
        "model": "qwen/qwen3-embedding-8b", "input": query, "dimensions": 256,
    })
    dims = len(emb.get("data", [{}])[0].get("embedding", []))
    ranked = curl_json("/rerank", {
        "model": "qwen/qwen3-vl-reranker-8b", "query": query, "documents": docs,
    })
    rows = ranked.get("results", [])
    top = rows[0].get("relevance_score", 0) if rows else 0
    ok = dims == 256 and bool(rows) and rows[0].get("index") == 0 and top >= 0.1
    return ok, {"dims": dims, "results": len(rows), "top": round(float(top), 4)}


def cargo_gate():
    crates = ["rust/app/Cargo.toml", "rust/cli/Cargo.toml"]
    out = []
    for crate in crates:
        args = ["cargo", "test", "--manifest-path", os.path.join(ROOT, crate), "--quiet"]
        if crate.endswith("app/Cargo.toml"):
            args.append("--bins")
        proc = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        if proc.returncode:
            raise RuntimeError(crate + ": " + short(proc.stdout))
        out.append(crate)
    return True, {"crates": out}


def e2e_gate():
    candidates = [os.environ.get("WALSY_BIN_DIR", ""),
                  os.path.join(ROOT, "bin"),
                  os.path.join(ROOT, "rust/app/target/release"),
                  os.path.join(ROOT, "env/walsy-cli-target/release"),
                  "/Users/keremurhan/.config/opencode/skills/walsy-3d/bin"]
    bin_dir = next((c for c in candidates if c and all(
        os.access(os.path.join(c, b), os.X_OK)
        for b in ("views_to_slices", "walsy-cli", "lint-skill", "walsy-mcp")
    )), "")
    if not bin_dir:
        raise RuntimeError("no complete walsy bin dir")
    cache = tempfile.mkdtemp(prefix="walsy-gates-e2e-")
    try:
        jsonl = os.path.join(cache, "e2e-results.jsonl")
        env = dict(os.environ, WALSY_BIN_DIR=bin_dir, E2E_CACHE_DIR=cache,
                   E2E_RESULTS=jsonl, E2E_OUT=os.path.join(cache, "e2e-out"))
        proc = subprocess.run(["sh", os.path.join(ROOT, "bench/e2e.sh")],
                              cwd=ROOT, env=env, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE, text=True)
        rows = []
        if os.path.exists(jsonl):
            out = subprocess.run(["sh", READER, "rows", jsonl],
                                 stdout=subprocess.PIPE, text=True)
            rows = [json.loads(line) for line in out.stdout.splitlines() if line]
        def truthy(value):
            return value == 1 or value is True

        failed = [r.get("preset") for r in rows if not (
            truthy(r.get("delivered")) and truthy(r.get("artifacts_ok"))
            and truthy(r.get("quality_ok")) and truthy(r.get("cli_ok"))
            and truthy(r.get("report_ok")) and not truthy(r.get("fail"))
        )]
        ok = proc.returncode == 0 and bool(rows) and not failed
        detail = {
            "quality_pass": not failed,
            "rows": len(rows),
            "failed_presets": failed,
        }
        if not ok and proc.stderr:
            detail["error"] = short(proc.stderr)
        return ok, detail
    finally:
        shutil.rmtree(cache, ignore_errors=True)


started = now()
gate("grepika", grepika_gate)
gate("lsp", lsp_gate)
gate("systemone", systemone_gate)
gate("retrieval", retrieval_gate)
if gates_only:
    results["cargo"] = {"ok": None, "skipped": True, "ms": 0}
    results["e2e"] = {"ok": None, "skipped": True, "ms": 0}
else:
    gate("cargo", cargo_gate)
    gate("e2e", e2e_gate)

summary = {
    "ok": not failures,
    "mode": "gates-only" if gates_only else "full",
    "total_ms": int((now() - started) * 1000),
    "gates": {k: results[k] for k in ("grepika", "lsp", "systemone", "retrieval")},
    "cargo": results["cargo"],
    "e2e": results["e2e"],
    "failures": failures,
}
print(json.dumps(summary, separators=(",", ":")))
sys.exit(1 if failures else 0)
PY
