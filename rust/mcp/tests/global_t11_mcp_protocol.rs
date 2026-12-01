use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_walsy-mcp");

fn run(lines: &[String]) -> Vec<Value> {
    let mut child = Command::new(BIN)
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

fn carve_schema() -> Value {
    let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string();
    let replies = run(&[request]);
    assert_eq!(replies.len(), 1);
    let tools = replies[0]["result"]["tools"]
        .as_array()
        .expect("tools array");
    tools
        .iter()
        .find(|tool| tool["name"] == "walsy_carve")
        .expect("carve tool")["inputSchema"]
        .clone()
}

fn validate(schema: &Value, args: &Value) -> Result<(), String> {
    for key in schema["required"].as_array().expect("required list") {
        let name = key.as_str().expect("required name");
        if args.get(name).is_none_or(Value::is_null) {
            return Err(format!("missing argument: {name}"));
        }
    }
    for (name, spec) in schema["properties"].as_object().expect("properties") {
        let Some(value) = args.get(name) else {
            continue;
        };
        if spec["type"].as_str() == Some("string") && !value.is_string() {
            return Err(format!("not a string: {name}"));
        }
        if let Some(allowed) = spec["enum"].as_array()
            && !allowed.contains(value)
        {
            return Err(format!("invalid {name}: {value}"));
        }
        if let Some(min) = spec["minimum"].as_i64()
            && value.as_i64().is_none_or(|n| n < min)
        {
            return Err(format!("out of range {name}: {value}"));
        }
        if let Some(max) = spec["maximum"].as_i64()
            && value.as_i64().is_none_or(|n| n > max)
        {
            return Err(format!("out of range {name}: {value}"));
        }
    }
    Ok(())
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
fn global_t11_binary_reports_bad_call_arguments() {
    let lines = vec![
        call(1, "walsy_carve", json!({})),
        call(2, "walsy_carve", json!({"sheet":"in.png"})),
        call(3, "walsy_lint", json!({})),
        call(4, "walsy_lint", json!({"mode":"bogus"})),
        call(5, "nope", json!({})),
        json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"walsy_carve"}})
            .to_string(),
    ];
    let replies = run(&lines);
    assert_eq!(replies.len(), 6);
    for reply in &replies {
        assert_eq!(reply["result"]["isError"], true);
    }
    let texts: Vec<&str> = replies
        .iter()
        .map(|reply| reply["result"]["content"][0]["text"].as_str().unwrap())
        .collect();
    assert_eq!(
        texts,
        [
            "missing string argument: sheet",
            "missing string argument: out",
            "missing string argument: mode",
            "invalid mode: bogus",
            "unknown tool: nope",
            "missing tool name or arguments"
        ]
    );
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
fn global_t11_binary_schema_accepts_valid_carve_arguments() {
    let schema = carve_schema();
    assert_eq!(schema["required"], json!(["sheet", "out"]));
    assert_eq!(schema["properties"]["side_nose"]["enum"], json!(["left", "right"]));
    assert_eq!(schema["properties"]["slices"]["minimum"], 0);
    assert_eq!(schema["properties"]["slices"]["maximum"], 128);
    let args = json!({
        "sheet":"in.png",
        "out":"out.png",
        "compose":"apple",
        "order":"reading",
        "top_nose":"down",
        "side_nose":"right",
        "slices":128
    });
    validate(&schema, &args).expect("geçerli argümanlar kabul edilmeli");
}

#[test]
fn global_t11_negative_control_bad_enum_and_range_fail() {
    let schema = carve_schema();
    let bad_enum = json!({"sheet":"in.png","out":"out.png","side_nose":"middle"});
    assert_eq!(
        validate(&schema, &bad_enum).unwrap_err(),
        "invalid side_nose: \"middle\""
    );
    let over = json!({"sheet":"in.png","out":"out.png","slices":129});
    assert_eq!(validate(&schema, &over).unwrap_err(), "out of range slices: 129");
    let under = json!({"sheet":"in.png","out":"out.png","slices":-1});
    assert_eq!(validate(&schema, &under).unwrap_err(), "out of range slices: -1");
    let missing = json!({"sheet":"in.png"});
    assert_eq!(validate(&schema, &missing).unwrap_err(), "missing argument: out");
}
