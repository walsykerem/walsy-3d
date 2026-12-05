use serde_json::{Value, json};
use std::io::{Read, Write};
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_walsy-mcp");

fn run_with_env(lines: &[String], env: &[(&str, &str)]) -> Vec<Value> {
    run_args(lines, env, &[])
}

fn run_args(lines: &[String], env: &[(&str, &str)], args: &[&str]) -> Vec<Value> {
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
    let text = String::from_utf8(output.stdout).expect("server stdout");
    text.lines()
        .map(|line| {
            serde_json::from_str(line)
                .unwrap_or_else(|e| panic!("bad server reply {line}: {e}"))
        })
        .collect()
}

fn run(lines: &[String]) -> Vec<Value> {
    run_with_env(lines, &[])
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

fn text(reply: &Value) -> &str {
    reply["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("no tool text in {reply}"))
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
    let dir = std::env::temp_dir().join(format!("walsy-mcp-t11-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

#[test]
fn global_t11_binary_protocol_errors_and_notifications() {
    let lines = vec![
        json!({"jsonrpc":"1.0","id":1,"method":"tools/list"}).to_string(),
        json!({"jsonrpc":"2.0","id":2,"method":"nope"}).to_string(),
        json!({"jsonrpc":"2.0","method":"tools/list"}).to_string(),
        "{".to_owned(),
        json!({"jsonrpc":"2.0","id":4,"method":"initialize"}).to_string(),
    ];
    let replies = run(&lines);
    assert_eq!(replies.len(), 4, "id'siz istek yanıt üretmemeli");
    assert_eq!(replies[0]["error"]["code"], -32600);
    assert_eq!(replies[1]["error"]["code"], -32601);
    assert_eq!(replies[2]["error"]["code"], -32700);
    assert_eq!(replies[2]["id"], Value::Null);
    assert_eq!(replies[3]["id"], json!(4));
    assert_eq!(replies[3]["result"]["protocolVersion"], "2024-11-05");
}

#[test]
fn global_t11_binary_rejects_invalid_params_with_protocol_errors() {
    let lines = vec![
        call(1, "walsy_carve", json!({"sheet":"in.png","unexpected":true})),
        call(2, "walsy_carve", json!({"sheet":5})),
        call(3, "walsy_lint", json!({})),
        call(4, "walsy_lint", json!({"mode":"bogus"})),
        call(5, "nope", json!({})),
        call(6, "walsy_carve", json!({"sheet":"in.png","out":"out.png","side_nose":"middle"})),
        call(7, "walsy_carve", json!({"sheet":"in.png","out":"out.png","slices":129})),
        call(8, "walsy_carve", json!({"sheet":"in.png","out":"out.png","top_nose":7})),
        json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"walsy_carve"}})
            .to_string(),
        json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"walsy_carve","arguments":[]}})
            .to_string(),
    ];
    // WALSY_CLI/WALSY_LINT point at a missing binary: a correct server rejects the
    // arguments itself and never shells out, so every reply is a protocol error.
    let replies = run_with_env(&lines, &[("WALSY_CLI", "/nonexistent/walsy"), ("WALSY_LINT", "/nonexistent/walsy")]);
    assert_eq!(replies.len(), 10);
    for reply in &replies {
        assert_eq!(reply["error"]["code"], -32602, "reply {reply}");
        assert!(reply.get("result").is_none(), "reply {reply}");
    }
}

#[test]
fn global_t11_binary_survives_non_utf8_input() {
    let mut child = Command::new(BIN)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn mcp server");
    {
        let mut stdin = child.stdin.take().expect("stdin pipe");
        stdin.write_all(b"\xff\xfe\n").expect("write junk");
        let ok = json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string();
        writeln!(stdin, "{ok}").expect("write request");
    }
    let output = child.wait_with_output().expect("wait for server");
    assert!(output.status.success(), "server exit {}", output.status);
    let text = String::from_utf8(output.stdout).expect("server stdout");
    let replies: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).expect("bad server reply"))
        .collect();
    assert_eq!(replies.len(), 2, "junk input then a request both answered");
    assert_eq!(replies[0]["error"]["code"], -32700);
    assert!(replies[1]["result"]["tools"].is_array());
}

#[test]
fn global_t11_binary_carve_schema_matches_the_helper_contract() {
    let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string();
    let replies = run(&[request]);
    assert_eq!(replies.len(), 1);
    let tools = replies[0]["result"]["tools"].as_array().expect("tools array");
    assert_eq!(
        tools.iter().map(|t| t["name"].as_str().unwrap()).collect::<Vec<_>>(),
        ["walsy_carve", "walsy_lint", "walsy_preview", "walsy_viewer"]
    );
    let schema = tools
        .iter()
        .find(|tool| tool["name"] == "walsy_carve")
        .expect("carve tool")["inputSchema"]
        .clone();
    assert_eq!(schema["required"], json!([]));
    assert_eq!(schema["properties"]["side_nose"]["enum"], json!(["left", "right"]));
    assert_eq!(schema["properties"]["slices"]["minimum"], 0);
    assert_eq!(schema["properties"]["slices"]["maximum"], 128);
    assert_eq!(
        schema["properties"]["compose"]["enum"],
        json!(["apple", "banana", "grape", "koltuk", "orange", "pear", "sandalye", "sword"])
    );
    assert_eq!(schema["properties"]["mm_per_px"]["type"], "number");
    for (name, min, max) in [("size", 64, 2048), ("posterize", 2, 255), ("quantize", 1, 256)] {
        assert_eq!(schema["properties"][name]["minimum"], min);
        assert_eq!(schema["properties"][name]["maximum"], max);
    }
}

#[cfg(unix)]
#[test]
fn global_t11_valid_arguments_reach_the_helper_behind_a_positional_guard() {
    let dir = scratch_dir("argv");
    let log = dir.join("argv.txt");
    let cli = stub(&dir, "cli.sh", &format!("printf '%s\\n' \"$@\" > {}", log.display()));
    let out = dir.join("out.png");
    std::fs::write(&out, b"png").expect("seed artifact");
    // carve derives the check sheet and viewer beside `out`, so seed all three.
    std::fs::write(dir.join("out-check.png"), b"png").expect("seed check");
    std::fs::write(dir.join("out-viewer.html"), b"html").expect("seed viewer");
    std::fs::write(dir.join("out-specs.json"), b"{}").expect("seed spec");
    std::fs::write(dir.join("out-frames.png"), b"png").expect("seed frames");
    std::fs::write(dir.join("out-normals.png"), b"png").expect("seed normals");
    std::fs::write(dir.join("out-emissive.png"), b"png").expect("seed emissive");
    // A sheet that looks like a flag must stay a positional, so the flag order is
    // flags first, then `--`, then the positionals.
    let sheet = "--walsy-slices";
    let lines = vec![call(
        1,
        "walsy_carve",
        json!({
            "sheet":sheet,
            "out":out,
            "order":"reading",
            "top_nose":"down",
            "side_nose":"right",
            "slices":8,
            "shade":0.15,
            "round":true,
            "colours":32,
            "dark_thresh":70,
            "bg_tol":28,
            "size":512,
            "mm_per_px":2.5,
            "view":true,
            "svg":dir.join("out.svg"),
            "frames":4,
            "strict":true,
            "normals":dir.join("out-normals.png"),
            "emissive":dir.join("out-emissive.png"),
            "export":dir.join("out.obj"),
            "turntable":dir.join("out-turn.png"),
            "posterize":8,
            "quantize":12,
        }),
    )];
    let replies = run_with_env(&lines, &[("WALSY_CLI", &cli)]);
    assert_eq!(replies[0]["result"]["isError"], false, "reply {}", replies[0]);
    let recorded = std::fs::read_to_string(&log).expect("helper argv log");
    let argv: Vec<&str> = recorded.lines().collect();
    assert_eq!(
        argv,
        [
            "--walsy-order",
            "reading",
            "--walsy-top-nose",
            "down",
            "--walsy-side-nose",
            "right",
            "--walsy-slices",
            "8",
            "--walsy-shade",
            "0.15",
            "--walsy-round",
            "--walsy-colours",
            "32",
            "--walsy-dark-thresh",
            "70",
            "--walsy-bg-tol",
            "28",
            "--walsy-size",
            "512",
            "--walsy-mm-per-px",
            "2.5",
            "--walsy-view",
            "--walsy-svg",
            dir.join("out.svg").to_str().expect("utf8 svg"),
            "--walsy-preview",
            dir.join("out-check.png").to_str().expect("utf8 check"),
            "--walsy-html",
            dir.join("out-viewer.html").to_str().expect("utf8 viewer"),
            "--walsy-spec",
            dir.join("out-specs.json").to_str().expect("utf8 spec"),
            "--walsy-normals",
            dir.join("out-normals.png").to_str().expect("utf8 normals"),
            "--walsy-emissive",
            dir.join("out-emissive.png").to_str().expect("utf8 emissive"),
            "--walsy-export",
            dir.join("out.obj").to_str().expect("utf8 export"),
            "--walsy-turntable",
            dir.join("out-turn.png").to_str().expect("utf8 turntable"),
            "--walsy-posterize",
            "8",
            "--walsy-quantize",
            "12",
            "--walsy-frames",
            "4",
            "--walsy-strict",
            "--walsy-verdict",
            "--",
            sheet,
            out.to_str().expect("utf8 out"),
        ]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn global_t11_helper_stderr_and_timeout_are_surfaced_as_tool_errors() {
    let dir = scratch_dir("errors");
    let out = dir.join("out.png");
    std::fs::write(&out, b"png").expect("seed artifact");
    // carve derives the check sheet and viewer beside `out`, so seed all three.
    std::fs::write(dir.join("out-check.png"), b"png").expect("seed check");
    std::fs::write(dir.join("out-viewer.html"), b"html").expect("seed viewer");
    let args = json!({"sheet":"in.png","out":out});

    let noisy = stub(&dir, "noisy.sh", "echo 'boom: bad usage' >&2; exit 3");
    let reply = run_with_env(&[call(1, "walsy_carve", args.clone())], &[("WALSY_CLI", &noisy)]);
    assert_eq!(reply[0]["result"]["isError"], true);
    assert!(
        text(&reply[0]).contains("boom: bad usage"),
        "stderr surfaced: {}",
        text(&reply[0])
    );

    let slow = stub(&dir, "slow.sh", "sleep 30");
    let started = std::time::Instant::now();
    let reply = run_with_env(
        &[call(2, "walsy_carve", args)],
        &[("WALSY_CLI", &slow), ("WALSY_MCP_TIMEOUT_MS", "500")],
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(20), "no hang");
    assert_eq!(reply[0]["result"]["isError"], true);
    assert!(text(&reply[0]).contains("timed out"), "{}", text(&reply[0]));
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn global_t11_oversized_line_only_costs_itself() {
    // A 1 MiB+ write used to throw away the requests that followed the newline.
    let mut child = Command::new(BIN)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn mcp server");
    {
        let mut stdin = child.stdin.take().expect("stdin pipe");
        let mut payload = vec![b'a'; (1 << 20) + 5];
        payload.push(b'\n');
        for id in 1..=3 {
            payload.extend_from_slice(
                format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"tools/list\"}}\n").as_bytes(),
            );
        }
        stdin.write_all(&payload).expect("write payload");
    }
    let mut stdout = child.stdout.take().expect("stdout pipe");
    let mut text = String::new();
    stdout.read_to_string(&mut text).expect("read replies");
    drop(stdout);
    assert!(child.wait().expect("wait").success());
    let replies: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).expect("bad server reply"))
        .collect();
    let ids: Vec<&Value> = replies.iter().map(|reply| &reply["id"]).collect();
    assert_eq!(ids, [&Value::Null, &json!(1), &json!(2), &json!(3)], "{replies:?}");
    assert_eq!(replies[0]["error"]["code"], -32700);
}

#[test]
fn global_t11_answers_batches_elementwise() {
    let line = json!([
        {"jsonrpc":"2.0","id":1,"method":"initialize"},
        {"jsonrpc":"2.0","method":"notifications/cancelled"},
        {"jsonrpc":"2.0","id":2,"method":"tools/list"},
    ])
    .to_string();
    let replies = run(&[line]);
    assert_eq!(replies.len(), 1, "one batch reply: {replies:?}");
    let batch = replies[0].as_array().expect("batch array");
    assert_eq!(batch.len(), 2, "notifications get no element: {batch:?}");
    assert_eq!(batch[0]["id"], json!(1));
    assert_eq!(batch[1]["id"], json!(2));
}

#[test]
fn global_t11_ping_and_notification_only_batches() {
    // A notification-only batch used to earn a fabricated Invalid Request, and
    // ping used to be answered as an unknown method; both desync a strict client.
    let replies = run(&[
        json!({"jsonrpc":"2.0","id":1,"method":"ping"}).to_string(),
        json!([{"jsonrpc":"2.0","method":"notifications/initialized"}]).to_string(),
        "[]".to_owned(),
    ]);
    assert_eq!(replies.len(), 2, "two replies: {replies:?}");
    assert_eq!(replies[0]["id"], json!(1));
    assert_eq!(replies[0]["result"], json!({}), "ping result: {}", replies[0]);
    assert_eq!(replies[1]["error"]["code"], -32600);
    assert_eq!(replies[1]["id"], Value::Null);
}

#[test]
fn global_t11_echoes_ids_beyond_f64_precision() {
    let id = "123456789012345678901";
    let line = format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"tools/list\"}}");
    let replies = run(&[line]);
    let echoed = serde_json::to_string(&replies[0]["id"]).expect("id");
    assert_eq!(echoed, id, "id must come back byte-exact: {replies:?}");
}

#[test]
fn global_t11_rejects_unknown_arguments_and_preset_with_sheet() {
    let lines = vec![
        call(1, "walsy_lint", json!({"mode":"check","mod":"check"})),
        call(2, "walsy_carve", json!({"sheet":"in.png","out":"out.png","compose":"apple"})),
    ];
    let replies = run_with_env(&lines, &[("WALSY_CLI", "/nonexistent/walsy"), ("WALSY_LINT", "/nonexistent/walsy")]);
    assert_eq!(replies[0]["error"]["code"], -32602, "{}", replies[0]);
    assert!(replies[0]["error"]["message"].as_str().unwrap().contains("unknown argument: mod"));
    assert_eq!(replies[1]["result"]["isError"], true, "{}", replies[1]);
    assert!(text(&replies[1]).contains("must be \"-\" with compose"));
}

#[test]
fn global_t11_version_prints_the_crate_version_and_exits_zero() {
    let output = Command::new(BIN).arg("--version").output().expect("run server");
    assert!(output.status.success(), "exit {}", output.status);
    assert_eq!(
        String::from_utf8(output.stdout).expect("version stdout").trim(),
        format!("walsy-mcp {}", env!("CARGO_PKG_VERSION"))
    );
}

#[cfg(unix)]
#[test]
fn global_t11_successful_preview_keeps_text_and_appends_a_png_block() {
    let dir = scratch_dir("image-preview");
    let out = dir.join("check.png");
    std::fs::write(&out, [0xfb, 0xff, 0xbf]).expect("seed png");
    let cli = stub(&dir, "ok.sh", "exit 0");
    let replies = run_with_env(
        &[call(1, "walsy_preview", json!({"sheet":"in.png","out":out}))],
        &[("WALSY_CLI", &cli)],
    );
    let content = replies[0]["result"]["content"].as_array().expect("content");
    assert_eq!(content.len(), 2, "text plus image: {}", replies[0]);
    assert_eq!(content[0]["type"], "text");
    assert!(content[0]["text"].as_str().unwrap().contains("preview"));
    assert_eq!(content[1]["type"], "image");
    assert_eq!(content[1]["mimeType"], "image/png");
    assert_eq!(content[1]["data"], "+/+/", "known base64 vector");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn global_t11_successful_carve_keeps_text_and_appends_the_strip() {
    let dir = scratch_dir("image-carve");
    let out = dir.join("out.png");
    for (path, body) in [
        (&out, &b"\xfb\xff\xbf"[..]),
        (&dir.join("out-check.png"), b"png"),
        (&dir.join("out-viewer.html"), b"html"),
        (&dir.join("out-specs.json"), b"{}"),
    ] {
        std::fs::write(path, body).expect("seed artifact");
    }
    let cli = stub(&dir, "ok.sh", "exit 0");
    let replies = run_with_env(
        &[call(1, "walsy_carve", json!({"sheet":"in.png","out":out}))],
        &[("WALSY_CLI", &cli)],
    );
    let content = replies[0]["result"]["content"].as_array().expect("content");
    assert_eq!(content.len(), 2, "text plus image: {}", replies[0]);
    assert_eq!(content[1]["type"], "image");
    assert_eq!(content[1]["data"], "+/+/");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn global_t11_oversized_image_is_omitted_from_the_text_block() {
    let dir = scratch_dir("image-big");
    let out = dir.join("check.png");
    let big = (1 << 20) + 1;
    std::fs::write(&out, vec![0u8; big]).expect("seed big png");
    let cli = stub(&dir, "ok.sh", "exit 0");
    let replies = run_with_env(
        &[call(1, "walsy_preview", json!({"sheet":"in.png","out":out}))],
        &[("WALSY_CLI", &cli)],
    );
    let content = replies[0]["result"]["content"].as_array().expect("content");
    assert_eq!(content.len(), 1, "no image block: {}", replies[0]);
    assert!(
        content[0]["text"].as_str().unwrap().contains("image omitted: 1048577 bytes"),
        "{}",
        content[0]["text"]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn global_t11_walsy_viewer_writes_html_text_without_an_image_block() {
    let dir = scratch_dir("viewer");
    let out = dir.join("viewer.html");
    std::fs::write(&out, b"<html></html>").expect("seed viewer");
    let log = dir.join("argv.txt");
    let cli = stub(&dir, "cli.sh", &format!("printf '%s\\n' \"$@\" > {}", log.display()));
    let replies = run_with_env(
        &[call(1, "walsy_viewer", json!({"sheet":"in.png","out":out}))],
        &[("WALSY_CLI", &cli)],
    );
    assert_eq!(replies[0]["result"]["isError"], false, "{}", replies[0]);
    let content = replies[0]["result"]["content"].as_array().expect("content");
    assert_eq!(content.len(), 1, "html is text only: {}", replies[0]);
    assert_eq!(content[0]["type"], "text");
    assert_eq!(
        content[0]["text"],
        json!(format!("viewer {} (13 bytes)", out.display()))
    );
    // The viewer is not a PNG, so the helper gets `--walsy-html <out> -- <sheet> <scratch>`.
    let recorded = std::fs::read_to_string(&log).expect("argv log");
    let argv: Vec<&str> = recorded.lines().collect();
    assert_eq!(argv.len(), 5, "{argv:?}");
    assert_eq!(argv[0], "--walsy-html");
    assert_eq!(argv[1], out.to_str().expect("utf8 out"));
    assert_eq!(argv[2], "--");
    assert_eq!(argv[3], "in.png");
    assert!(argv[4].ends_with("-viewer.png"), "{argv:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn global_t11_viewer_missing_artifact_is_a_tool_error() {
    let dir = scratch_dir("viewer-missing");
    let cli = stub(&dir, "ok.sh", "exit 0");
    let reply = run_with_env(
        &[call(1, "walsy_viewer", json!({"sheet":"in.png","out":dir.join("gone.html")}))],
        &[("WALSY_CLI", &cli)],
    );
    assert_eq!(reply[0]["result"]["isError"], true, "{}", reply[0]);
    assert!(text(&reply[0]).contains("missing artifact"), "{}", text(&reply[0]));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn global_t11_viewer_and_preview_require_sheet_and_out() {
    let replies = run_with_env(
        &[
            call(1, "walsy_viewer", json!({"sheet":"in.png"})),
            call(2, "walsy_preview", json!({"out":"check.png"})),
        ],
        &[("WALSY_CLI", "/nonexistent/walsy")],
    );
    assert_eq!(replies[0]["error"]["code"], -32602, "{}", replies[0]);
    assert!(replies[0]["error"]["message"].as_str().unwrap().contains("missing argument: out"));
    assert_eq!(replies[1]["error"]["code"], -32602, "{}", replies[1]);
    assert!(replies[1]["error"]["message"].as_str().unwrap().contains("missing argument: sheet"));
}

#[cfg(unix)]
#[test]
fn global_t11_lint_check_and_verify_reach_the_helper() {
    let dir = scratch_dir("lint-modes");
    let log = dir.join("modes.txt");
    let lint = stub(&dir, "lint.sh", &format!("printf '%s' \"$1\" >> {}", log.display()));
    let replies = run_with_env(
        &[call(1, "walsy_lint", json!({"mode":"check"})), call(2, "walsy_lint", json!({"mode":"verify"}))],
        &[("WALSY_LINT", &lint)],
    );
    assert_eq!(replies[0]["result"]["isError"], false, "{}", replies[0]);
    assert_eq!(text(&replies[0]), "lint check helper completed");
    assert_eq!(replies[1]["result"]["isError"], false, "{}", replies[1]);
    assert_eq!(text(&replies[1]), "lint verify helper completed");
    assert_eq!(std::fs::read_to_string(&log).expect("mode log"), "checkverify");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn global_t11_lint_helper_failure_is_a_tool_error() {
    let dir = scratch_dir("lint-fail");
    let lint = stub(&dir, "lint.sh", "echo 'missing sheet' >&2; exit 1");
    let reply = run_with_env(
        &[call(1, "walsy_lint", json!({"mode":"verify"}))],
        &[("WALSY_LINT", &lint)],
    );
    assert_eq!(reply[0]["result"]["isError"], true, "{}", reply[0]);
    assert!(
        text(&reply[0]).contains("lint verify helper failed: missing sheet"),
        "{}",
        text(&reply[0])
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn global_t11_empty_artifact_and_silent_lint_failure_are_errors() {
    let dir = scratch_dir("empty");
    let out = dir.join("empty.html");
    std::fs::write(&out, b"").expect("seed empty artifact");
    let cli = stub(&dir, "ok.sh", "exit 0");
    let lint = stub(&dir, "quiet.sh", "exit 1");
    let replies = run_with_env(
        &[
            call(1, "walsy_viewer", json!({"sheet":"in.png","out":out})),
            call(2, "walsy_lint", json!({"mode":"verify"})),
        ],
        &[("WALSY_CLI", &cli), ("WALSY_LINT", &lint)],
    );
    assert_eq!(replies[0]["result"]["isError"], true, "{}", replies[0]);
    assert!(text(&replies[0]).contains("empty artifact"), "{}", text(&replies[0]));
    assert_eq!(replies[1]["result"]["isError"], true, "{}", replies[1]);
    assert_eq!(text(&replies[1]), "lint verify helper failed");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn global_t11_carve_surfaces_verdict_and_slice_count_lines() {
    let dir = scratch_dir("carve-summary");
    let out = dir.join("strip.png");
    for path in [
        &out,
        &dir.join("strip-check.png"),
        &dir.join("strip-viewer.html"),
        &dir.join("strip-specs.json"),
    ] {
        std::fs::write(path, b"x").expect("seed artifact");
    }
    let verdict = stub(&dir, "verdict.sh", "echo '{\"ok\":true,\"slices\":4}'");
    let reply = run_with_env(
        &[call(1, "walsy_carve", json!({"sheet":"in.png","out":out}))],
        &[("WALSY_CLI", &verdict)],
    );
    assert_eq!(reply[0]["result"]["isError"], false, "{}", reply[0]);
    assert!(
        text(&reply[0]).starts_with("{\"ok\":true,\"slices\":4}; strip "),
        "{}",
        text(&reply[0])
    );

    let counts = stub(&dir, "counts.sh", "echo '4 slices of 64 x 32 px'");
    let reply = run_with_env(
        &[call(2, "walsy_carve", json!({"sheet":"in.png","out":out}))],
        &[("WALSY_CLI", &counts)],
    );
    assert_eq!(reply[0]["result"]["isError"], false, "{}", reply[0]);
    assert!(
        text(&reply[0]).starts_with("4 slices of 64 x 32 px; strip "),
        "{}",
        text(&reply[0])
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn global_t11_tool_errors_carry_the_validation_reason() {
    let dir = scratch_dir("tool-errors");
    let out = dir.join("out.png");
    std::fs::write(&out, b"x").expect("seed out");
    let failing = stub(&dir, "fail.sh", "echo 'no sheet' >&2; exit 1");
    let replies = run_with_env(
        &[
            call(1, "walsy_carve", json!({"compose":"apple","shape":"a.shape","out":"x"})),
            call(2, "walsy_carve", json!({"out":"x"})),
            call(3, "walsy_lint", json!({"mode":"frobnicate"})),
            call(4, "walsy_preview", json!({"sheet":"in.png","out":out})),
        ],
        &[("WALSY_CLI", &failing), ("WALSY_LINT", "/nonexistent/lint")],
    );
    assert_eq!(replies[0]["result"]["isError"], true, "{}", replies[0]);
    assert!(
        text(&replies[0]).contains("compose and shape both draw the sheet; pick one"),
        "{}",
        text(&replies[0])
    );
    assert_eq!(replies[1]["result"]["isError"], true, "{}", replies[1]);
    assert!(
        text(&replies[1]).contains("missing argument: sheet (or shape/shape_text)"),
        "{}",
        text(&replies[1])
    );
    // The schema's enum stops an unknown mode before the helper runs.
    assert_eq!(replies[2]["error"]["code"], -32602, "{}", replies[2]);
    assert!(
        replies[2]["error"]["message"].as_str().unwrap().contains("invalid mode: \"frobnicate\""),
        "{}",
        replies[2]
    );
    assert_eq!(replies[3]["result"]["isError"], true, "{}", replies[3]);
    assert!(text(&replies[3]).contains("preview helper failed: no sheet"), "{}", text(&replies[3]));
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn global_t11_carve_compose_and_shape_text_reach_the_helper() {
    let dir = scratch_dir("carve-draw");
    let flag_log = dir.join("argv.txt");
    let stdin_log = dir.join("stdin.txt");
    let cli = stub(
        &dir,
        "cli.sh",
        &format!(
            "printf '%s\\n' \"$@\" > {}; cat > {}",
            flag_log.display(),
            stdin_log.display()
        ),
    );
    let out = dir.join("out.png");
    let check = dir.join("out-check.png");
    let viewer = dir.join("out-viewer.html");
    let spec = dir.join("out-specs.json");
    for path in [&out, &check, &viewer, &spec] {
        std::fs::write(path, b"x").expect("seed artifact");
    }
    let replies = run_with_env(
        &[call(1, "walsy_carve", json!({"sheet":"-","out":out,"compose":"apple"}))],
        &[("WALSY_CLI", &cli)],
    );
    assert_eq!(replies[0]["result"]["isError"], false, "{}", replies[0]);
    let argv: Vec<String> = std::fs::read_to_string(&flag_log)
        .expect("argv log")
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(
        argv,
        [
            "--walsy-compose",
            "apple",
            "--walsy-preview",
            check.to_str().expect("utf8 check"),
            "--walsy-html",
            viewer.to_str().expect("utf8 viewer"),
            "--walsy-spec",
            spec.to_str().expect("utf8 spec"),
            "--walsy-verdict",
            "--",
            out.to_str().expect("utf8 out"),
        ]
    );
    assert_eq!(std::fs::read_to_string(&stdin_log).expect("stdin log"), "");

    // shape_text goes over the helper's stdin as `--walsy-shape -`.
    let shape_out = dir.join("shape.png");
    for path in [
        &shape_out,
        &dir.join("shape-check.png"),
        &dir.join("shape-viewer.html"),
        &dir.join("shape-specs.json"),
    ] {
        std::fs::write(path, b"x").expect("seed shape artifact");
    }
    let shape = "view 8 8\n";
    let replies = run_with_env(
        &[call(2, "walsy_carve", json!({"shape_text":shape,"out":shape_out}))],
        &[("WALSY_CLI", &cli)],
    );
    assert_eq!(replies[0]["result"]["isError"], false, "{}", replies[0]);
    let argv: Vec<String> = std::fs::read_to_string(&flag_log)
        .expect("argv log")
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(argv[0], "--walsy-shape");
    assert_eq!(argv[1], "-");
    assert_eq!(argv[argv.len() - 2], "--");
    assert_eq!(argv[argv.len() - 1], shape_out.to_str().expect("utf8 shape out"));
    assert_eq!(std::fs::read_to_string(&stdin_log).expect("stdin log"), shape);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn global_t11_log_appends_one_jsonl_record_per_call() {
    let dir = scratch_dir("log");
    let log = dir.join("calls.jsonl");
    let lint = stub(&dir, "lint.sh", "exit 0");
    let lines = vec![
        call(1, "walsy_lint", json!({"mode":"check"})),
        call(2, "walsy_lint", json!({"mode":"bogus"})),
        call(3, "walsy_lint", json!({"mode":"check","mod":"check"})),
    ];
    let replies = run_args(
        &lines,
        &[("WALSY_LINT", &lint)],
        &["--log", log.to_str().expect("utf8 log")],
    );
    assert_eq!(replies.len(), 3, "replies: {replies:?}");
    let journal = std::fs::read_to_string(&log).expect("journal file");
    let records: Vec<Value> = journal
        .lines()
        .map(|line| serde_json::from_str(line).expect("jsonl record"))
        .collect();
    assert_eq!(records.len(), 3, "one record per call: {journal}");
    let oks: Vec<&Value> = records.iter().map(|r| &r["ok"]).collect();
    assert_eq!(oks, [&json!(true), &json!(false), &json!(false)]);
    for record in &records {
        assert_eq!(record["tool"], "walsy_lint");
        assert!(record["ts"].as_u64().unwrap() > 1_600_000_000, "{record}");
        assert!(record["ms"].is_number(), "{record}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
