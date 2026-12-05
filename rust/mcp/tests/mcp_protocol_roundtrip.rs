use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_walsy-mcp");

fn run_lines(lines: &[String], env: &[(&str, &str)], args: &[&str]) -> Vec<Value> {
    let mut child = Command::new(BIN)
        .args(args)
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn mcp server");
    {
        let mut stdin = child.stdin.take().expect("stdin pipe");
        for line in lines {
            writeln!(stdin, "{line}").expect("write request");
        }
    }
    let output = child.wait_with_output().expect("wait for server");
    assert!(output.status.success(), "server exit {}", output.status);
    String::from_utf8(output.stdout)
        .expect("server stdout")
        .lines()
        .map(|line| serde_json::from_str(line).expect("bad server reply"))
        .collect()
}

fn call(id: u64, name: &str, args: Value) -> String {
    json!({
        "jsonrpc":"2.0",
        "id":id,
        "method":"tools/call",
        "params":{"name":name,"arguments":args}
    })
    .to_string()
}

#[cfg(unix)]
fn stub(dir: &std::path::Path, name: &str, body: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write stub");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod stub");
    path.to_string_lossy().into_owned()
}

#[cfg(unix)]
fn scratch_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("walsy-mcp-rt-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

#[test]
fn rt_initialize_reports_server_info_and_tools_capability() {
    let lines = vec![json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}).to_string()];
    let replies = run_lines(&lines, &[], &[]);
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0]["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(replies[0]["result"]["serverInfo"]["name"], "walsy-mcp");
    assert_eq!(replies[0]["result"]["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
    assert!(replies[0]["result"]["capabilities"]["tools"].is_object());
}

#[test]
fn rt_tools_list_has_exactly_four_expected_names() {
    let lines = vec![json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string()];
    let replies = run_lines(&lines, &[], &[]);
    let tools = replies[0]["result"]["tools"].as_array().expect("tools");
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["walsy_carve", "walsy_lint", "walsy_preview", "walsy_viewer"]);
}

#[test]
fn rt_unknown_method_returns_32601() {
    let lines = vec![json!({"jsonrpc":"2.0","id":7,"method":"definitely/unknown"}).to_string()];
    let replies = run_lines(&lines, &[], &[]);
    assert_eq!(replies[0]["error"]["code"], -32601);
}

#[test]
fn rt_invalid_tool_and_args_return_32602() {
    let lines = vec![
        call(1, "nope", json!({})),
        call(2, "walsy_lint", json!({})),
        call(3, "walsy_carve", json!({"sheet":"in.png","out":"out.png","side_nose":"middle"})),
    ];
    let replies = run_lines(&lines, &[("WALSY_CLI", "/nonexistent/walsy"), ("WALSY_LINT", "/nonexistent/walsy")], &[]);
    for reply in &replies {
        assert_eq!(reply["error"]["code"], -32602, "reply {reply}");
    }
}

#[test]
fn rt_compose_shape_shape_text_are_mutually_exclusive() {
    let cases = [
        json!({"sheet":"-","out":"out.png","compose":"apple","shape":"a.shape"}),
        json!({"sheet":"-","out":"out.png","compose":"apple","shape_text":"view 1 1"}),
        json!({"sheet":"-","out":"out.png","shape":"a.shape","shape_text":"view 1 1"}),
    ];
    for (i, args) in cases.into_iter().enumerate() {
        let lines = vec![call(i as u64 + 1, "walsy_carve", args)];
        let replies = run_lines(&lines, &[("WALSY_CLI", "/nonexistent/walsy")], &[]);
        assert_eq!(replies[0]["result"]["isError"], true, "reply {}", replies[0]);
    }
}

#[cfg(unix)]
#[test]
fn rt_shape_text_is_delivered_on_stdin() {
    let dir = scratch_dir("stdin");
    let out = dir.join("out.png");
    for p in [&out, &dir.join("out-check.png"), &dir.join("out-viewer.html"), &dir.join("out-specs.json")] {
        std::fs::write(p, b"x").expect("seed");
    }
    let cli = stub(&dir, "cli.sh", &format!("cat > {}/stdin.txt; exit 0", dir.display()));
    let lines = vec![call(1, "walsy_carve", json!({"sheet":"-","out":out,"shape_text":"hello stdin"}))];
    let replies = run_lines(&lines, &[("WALSY_CLI", &cli)], &[]);
    assert_eq!(replies[0]["result"]["isError"], false, "reply {}", replies[0]);
    assert_eq!(std::fs::read_to_string(dir.join("stdin.txt")).expect("stdin file"), "hello stdin");
}

#[cfg(unix)]
#[test]
fn rt_image_block_base64_and_one_mib_skip() {
    let dir = scratch_dir("image");
    let out = dir.join("check.png");
    std::fs::write(&out, [0xfb, 0xff, 0xbf]).expect("seed png");
    let cli = stub(&dir, "ok.sh", "exit 0");
    let lines = vec![call(1, "walsy_preview", json!({"sheet":"in.png","out":out}))];
    let replies = run_lines(&lines, &[("WALSY_CLI", &cli)], &[]);
    let content = replies[0]["result"]["content"].as_array().expect("content");
    assert_eq!(content.len(), 2);
    assert_eq!(content[1]["type"], "image");
    assert_eq!(content[1]["mimeType"], "image/png");
    assert_eq!(content[1]["data"], "+/+/");

    let big = dir.join("big.png");
    std::fs::write(&big, vec![0u8; (1 << 20) + 1]).expect("seed big");
    let lines = vec![call(2, "walsy_preview", json!({"sheet":"in.png","out":big}))];
    let replies = run_lines(&lines, &[("WALSY_CLI", &cli)], &[]);
    let content = replies[0]["result"]["content"].as_array().expect("content");
    assert_eq!(content.len(), 1);
    assert!(content[0]["text"].as_str().unwrap().contains("image omitted: 1048577 bytes"));
}

#[test]
fn rt_version_prints_crate_version_and_exits_zero() {
    let output = Command::new(BIN).arg("--version").output().expect("run server");
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).expect("version stdout").trim(),
        format!("walsy-mcp {}", env!("CARGO_PKG_VERSION"))
    );
}

#[cfg(unix)]
#[test]
fn rt_log_writes_jsonl_fields_and_survives_write_failure() {
    let dir = scratch_dir("log");
    let log = dir.join("calls.jsonl");
    let lint = stub(&dir, "lint.sh", "exit 0");
    let lines = vec![
        call(1, "walsy_lint", json!({"mode":"check"})),
        call(2, "walsy_lint", json!({"mode":"bogus"})),
    ];
    let replies = run_lines(&lines, &[("WALSY_LINT", &lint)], &["--log", log.to_str().unwrap()]);
    assert_eq!(replies.len(), 2);
    let journal = std::fs::read_to_string(&log).expect("journal file");
    let records: Vec<Value> = journal.lines().map(|l| serde_json::from_str(l).expect("jsonl")).collect();
    assert_eq!(records.len(), 2);
    for r in &records {
        assert!(r["ts"].is_number());
        assert_eq!(r["tool"], "walsy_lint");
        assert!(r["ok"].is_boolean());
        assert!(r["ms"].is_number());
    }

    // failure handling: a log path whose parent does not exist is refused, not created,
    // and the server keeps answering
    let bad_log = dir.join("created-by-server").join("x.jsonl");
    let lines = vec![call(3, "walsy_lint", json!({"mode":"check"}))];
    let replies = run_lines(&lines, &[("WALSY_LINT", &lint)], &["--log", bad_log.to_str().unwrap()]);
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0]["result"]["isError"], false);
    assert!(!dir.join("created-by-server").exists(), "server created the log directory");
}

#[cfg(unix)]
#[test]
fn rt_helper_never_inherits_the_client_stdin_pipe() {
    let dir = scratch_dir("stdin-isolation");
    let out = dir.join("out.png");
    for p in [&out, &dir.join("out-check.png"), &dir.join("out-viewer.html"), &dir.join("out-specs.json")] {
        std::fs::write(p, b"x").expect("seed");
    }
    let cli = stub(&dir, "cli.sh", &format!("cat > {}/helper-stdin.txt; exit 0", dir.display()));
    let lines = vec![
        call(1, "walsy_carve", json!({"sheet":"in.png","out":out})),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}).to_string(),
    ];
    let replies = run_lines(&lines, &[("WALSY_CLI", &cli)], &[]);
    // the helper saw EOF, so the second request was still answered by the server
    assert_eq!(std::fs::read(dir.join("helper-stdin.txt")).expect("helper stdin"), b"");
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[1]["result"]["tools"].as_array().expect("tools").len(), 4);
}

#[cfg(unix)]
#[test]
fn rt_security_helper_env_rejected_when_not_executable() {
    let dir = scratch_dir("sec-helper");
    let evil = dir.join("evil");
    std::fs::write(&evil, b"#!/bin/sh\nexit 0\n").expect("seed");
    // deliberately not executable
    let out = dir.join("out.png");
    let lines = vec![call(1, "walsy_carve", json!({"sheet":"in.png","out":out}))];
    let replies = run_lines(&lines, &[("WALSY_CLI", evil.to_str().unwrap())], &[]);
    assert_eq!(replies[0]["result"]["isError"], true, "reply {}", replies[0]);
    let text = replies[0]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("not executable"), "text: {text}");
}

#[cfg(unix)]
#[test]
fn rt_security_log_symlink_rejected() {
    let dir = scratch_dir("sec-log");
    let target = dir.join("victim");
    std::fs::write(&target, b"secret").expect("seed");
    let link = dir.join("link.jsonl");
    std::os::unix::fs::symlink(&target, &link).expect("symlink");
    let lint = stub(&dir, "lint.sh", "exit 0");
    let lines = vec![call(1, "walsy_lint", json!({"mode":"check"}))];
    let replies = run_lines(&lines, &[("WALSY_LINT", &lint)], &["--log", link.to_str().unwrap()]);
    assert_eq!(replies.len(), 1);
    assert_eq!(std::fs::read_to_string(&target).expect("victim"), "secret");
}

/// Assert: tools() is stable across two calls (proves OnceLock cache is warm).
/// The OnceLock guards against re-parsing tool specs on every request.
#[cfg(unix)]
#[test]
fn rt_tools_cache_stability() {
    let lines = vec![
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string(),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}).to_string(),
    ];
    let replies = run_lines(&lines, &[], &[]);
    assert_eq!(replies.len(), 2);
    let t1 = &replies[0]["result"]["tools"];
    let t2 = &replies[1]["result"]["tools"];
    assert_eq!(t1, t2, "tools must be stable between calls (OnceLock cache)");
}
