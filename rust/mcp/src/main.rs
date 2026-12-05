use serde_json::{Value, json};
use std::{
    env,
    io::{self, Read, Write},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const PROTOCOL: &str = "2024-11-05";
const MAX_LINE: usize = 1 << 20;
/// Inline image cap: a larger PNG would blow the client's context for no gain.
const MAX_IMAGE: u64 = 1 << 20;

/// Set from `--log`; `None` means no journal file.
static LOG_PATH: OnceLock<Option<PathBuf>> = OnceLock::new();

enum Message {
    Eof,
    TooLong,
    Bytes(Vec<u8>),
}

fn main() {
    let mut log = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("walsy-mcp {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--log" => match args.next() {
                Some(path) => log = Some(PathBuf::from(path)),
                None => {
                    eprintln!("walsy-mcp: --log needs a path");
                    std::process::exit(2);
                }
            },
            other => {
                eprintln!("walsy-mcp: unknown argument: {other}");
                std::process::exit(2);
            }
        }
    }
    let _ = LOG_PATH.set(log);

    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    let mut input = stdin.lock();
    // A pipelined client can put several requests in one write, so bytes read
    // past a line boundary are the start of the next message, not garbage.
    let mut pending = Vec::new();
    loop {
        // Non-UTF-8 input must not kill the server: report it and keep reading.
        // A hard I/O error is fatal for the stdin pipe, so stop instead of spinning.
        let reply = match read_message(&mut input, &mut pending) {
            Message::Eof => break,
            Message::TooLong => Some(error(Value::Null, -32700, "Parse error")),
            Message::Bytes(bytes) => match std::str::from_utf8(&bytes) {
                Err(_) => Some(error(Value::Null, -32700, "Parse error")),
                Ok(line) if line.trim().is_empty() => continue,
                // A batch is answered element-wise, as JSON-RPC 2.0 requires; a
                // single object answering a batch would desync a pipelining client.
                Ok(line) => match serde_json::from_str::<Value>(line) {
                    // An empty batch is invalid, but a batch of only notifications
                    // must stay silent: inventing an error reply desyncs clients
                    // that pipeline notifications.
                    Ok(Value::Array(batch)) if batch.is_empty() => {
                        Some(error(Value::Null, -32600, "Invalid Request"))
                    }
                    Ok(Value::Array(batch)) => {
                        let replies: Vec<Value> =
                            batch.into_iter().filter_map(handle).collect();
                        if replies.is_empty() {
                            None
                        } else {
                            Some(Value::Array(replies))
                        }
                    }
                    Ok(request) => handle(request),
                    Err(_) => Some(error(Value::Null, -32700, "Parse error")),
                },
            },
        };
        if let Some(reply) = reply {
            let mut encoded = serde_json::to_string(&reply).unwrap();
            encoded.push('\n');
            let _ = stdout.write_all(encoded.as_bytes());
            let _ = stdout.flush();
        }
    }
}

/// One newline-delimited message, never more than `MAX_LINE` bytes in memory.
/// `pending` keeps the bytes of the next message that arrived in the same read.
fn read_message(input: &mut impl Read, pending: &mut Vec<u8>) -> Message {
    let mut oversized = false;
    loop {
        if let Some(pos) = pending.iter().position(|&b| b == b'\n') {
            let rest = pending.split_off(pos + 1);
            let mut line = std::mem::replace(pending, rest);
            line.truncate(pos);
            return if oversized || pos > MAX_LINE {
                Message::TooLong
            } else {
                Message::Bytes(line)
            };
        }
        // Drop the oversized prefix but keep reading until its newline, so the
        // messages after it stay aligned.
        if pending.len() > MAX_LINE {
            oversized = true;
            pending.clear();
        }
        let mut chunk = [0u8; 4096];
        match (&mut *input).read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => pending.extend_from_slice(&chunk[..n]),
        }
    }
    if oversized || pending.len() > MAX_LINE {
        return Message::TooLong;
    }
    if pending.is_empty() {
        return Message::Eof;
    }
    Message::Bytes(std::mem::take(pending))
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn handle(request: Value) -> Option<Value> {
    // A notification has no id and must never get a reply — not even a validation
    // error, or a pipelining client sees a stray response and desyncs.
    if request.get("id").is_none() && request.get("method").is_some() {
        return None;
    }
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    if !matches!(id, Value::Null | Value::String(_) | Value::Number(_)) {
        return Some(error(Value::Null, -32600, "Invalid Request"));
    }
    if request.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Some(error(id, -32600, "Invalid Request"));
    }
    if !request.get("method").is_some_and(Value::is_string) {
        return Some(error(id, -32600, "Invalid Request"));
    }
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    if request.get("id").is_none() {
        return None;
    }
    let result = match method {
        // The protocol-level health check expects an empty result, not -32601.
        "ping" => json!({}),
        "initialize" => json!({
            "protocolVersion": PROTOCOL,
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "walsy-mcp", "version": env!("CARGO_PKG_VERSION")}
        }),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let started = Instant::now();
            let params = request.get("params");
            let name = params
                .and_then(|p| p.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let reply = match tools_call(params) {
                Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
                Err((code, message)) => error(id, code, &message),
            };
            // A tool-level isError is still a completed call; ok tracks it.
            let ok = reply
                .get("result")
                .is_some_and(|result| result["isError"] != json!(true));
            journal(name, ok, started.elapsed());
            return Some(reply);
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

fn tools_call(params: Option<&Value>) -> Result<Value, (i64, String)> {
    let name = params.and_then(|p| p.get("name")).and_then(Value::as_str);
    let args = params.and_then(|p| p.get("arguments"));
    let Some(name) = name else {
        return Err((-32602, "Invalid params: missing tool name".to_owned()));
    };
    let Some(tool) = tools().into_iter().find(|tool| tool["name"] == name) else {
        return Err((-32602, "Invalid params: unknown tool".to_owned()));
    };
    let Some(args) = args.filter(|value| value.is_object()) else {
        return Err((
            -32602,
            "Invalid params: arguments must be an object".to_owned(),
        ));
    };
    if let Err(detail) = validate(&tool["inputSchema"], args) {
        return Err((-32602, format!("Invalid params: {detail}")));
    }
    Ok(call(name, args))
}

// Invalid tool names and arguments are protocol errors (-32602), so a strict
// MCP client sees the fault instead of a tool-level isError result.
fn validate(schema: &Value, args: &Value) -> Result<(), String> {
    if let Some(required) = schema["required"].as_array() {
        for key in required {
            let name = key.as_str().unwrap_or_default();
            if args.get(name).is_none_or(Value::is_null) {
                return Err(format!("missing argument: {name}"));
            }
        }
    }
    let Some(properties) = schema["properties"].as_object() else {
        return Ok(());
    };
    // A misspelled key used to be dropped silently, so the caller saw success
    // while its intent never reached the helper.
    if let Some(args) = args.as_object() {
        for name in args.keys() {
            if !properties.contains_key(name) {
                return Err(format!("unknown argument: {name}"));
            }
        }
    }
    for (name, spec) in properties {
        let Some(value) = args.get(name).filter(|value| !value.is_null()) else {
            continue;
        };
        match spec["type"].as_str() {
            Some("string") if !value.is_string() => return Err(format!("not a string: {name}")),
            Some("integer") if value.as_i64().is_none() => {
                return Err(format!("not an integer: {name}"));
            }
            Some("number") if value.as_f64().is_none() => {
                return Err(format!("not a number: {name}"));
            }
            Some("boolean") if !value.is_boolean() => {
                return Err(format!("not a boolean: {name}"));
            }
            _ => {}
        }
        if let Some(allowed) = spec["enum"].as_array() {
            if !allowed.contains(value) {
                return Err(format!("invalid {name}: {value}"));
            }
        }
        // number bounds must compare as f64; an integer-only read would call
        // every fractional value out of range.
        let numeric = if spec["type"] == "number" {
            value.as_f64()
        } else {
            value.as_i64().map(|number| number as f64)
        };
        if let Some(min) = spec["minimum"].as_f64() {
            if numeric.is_none_or(|number| number < min) {
                return Err(format!("out of range {name}: {value}"));
            }
        }
        if let Some(min) = spec["exclusiveMinimum"].as_f64() {
            if numeric.is_none_or(|number| number <= min) {
                return Err(format!("out of range {name}: {value}"));
            }
        }
        if let Some(max) = spec["maximum"].as_f64() {
            if numeric.is_none_or(|number| number > max) {
                return Err(format!("out of range {name}: {value}"));
            }
        }
    }
    Ok(())
}

static TOOLS: OnceLock<Vec<Value>> = OnceLock::new();

fn tools() -> Vec<Value> {
    TOOLS.get_or_init(|| {
        let paths = json!({
            "type": "object",
            "properties": {
                "sheet": {"type": "string", "description": "Path to the four-view sheet image"},
                "out": {"type": "string", "description": "Path of the artifact to write"}
            },
            "required": ["sheet", "out"]
        });
        vec![
        json!({
            "name": "walsy_carve",
            "description": "Carve a slice strip from a four-view sheet; it also writes specs.json with the real slice size and artifact paths, and omitting slices derives the count from the sheet",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sheet": {"type": "string", "description": "Path to the four-view sheet image"},
                    "out": {"type": "string", "description": "Path for the carved slice strip"},
                    "compose": {"type": "string", "enum": ["apple", "banana", "grape", "koltuk", "orange", "pear", "sandalye", "sword"], "description": "Generate a named four-view sheet before carving; pass \"-\" for sheet"},
                    "shape": {"type": "string", "description": "Path to a plain-text shape spec (view/poly/rect/line/circle/ellipse, see SKILL.md) that draws the four-view sheet before carving; pass \"-\" for sheet"},
                    "shape_text": {"type": "string", "description": "Plain-text shape spec sent on stdin; draws the four-view sheet and carves in one call. Pass \"-\" for sheet. Do not combine with shape"},
                    "order": {"type": "string", "enum": ["auto", "reading"]},
                    "top_nose": {"type": "string", "enum": ["auto", "up", "down"]},
                    "side_nose": {"type": "string", "enum": ["left", "right"]},
                    "slices": {"type": "integer", "minimum": 0, "maximum": 128, "description": "Omit to derive the count from the sheet; a count under 6 px per slice is refused"},
                    "shade": {"type": "number", "minimum": 0, "maximum": 1, "description": "Depth-shading amount (default 0.2, range 0.0–1.0)"},
                    "round": {"type": "boolean", "description": "Round the slice ends"},
                    "colours": {"type": "integer", "minimum": 0, "maximum": 256, "description": "Palette size limit; 0 keeps every colour"},
                    "dark_thresh": {"type": "integer", "minimum": 0, "maximum": 255, "description": "Outline darkness threshold"},
                    "bg_tol": {"type": "integer", "minimum": 0, "maximum": 255, "description": "Background tolerance against the sheet's corner colour"},
                    "mm_per_px": {"type": "number", "exclusiveMinimum": 0, "description": "Real-world millimetres per generated pixel (> 0, default 1.0)"},
                    "view": {"type": "boolean", "description": "Write a 2x2 four-up check sheet instead of the isometric preview; needs preview"},
                    "size": {"type": "integer", "minimum": 64, "maximum": 2048, "description": "Four-up cell edge in pixels (default 512)"},
                    "svg": {"type": "string", "description": "Path for the four carved views as one SVG"},
                    "preview": {"type": "string", "description": "Path for the check sheet"},
                    "html": {"type": "string", "description": "Path for the HTML viewer"},
                    "spec": {"type": "string", "description": "Path for the generated specs.json (slices, slice size, artifact paths); default beside the strip"},
                    "frames": {"type": "integer", "minimum": 1, "maximum": 32, "description": "Also write <out>-frames.png: that many yaw steps on one shared baseline"},
                    "strict": {"type": "boolean", "description": "Refuse a degenerate carve: exit 3 when there are under 2 slices, a slice is 1px thin, or the views disagree below 0.6"},
                    "normals": {"type": "string", "description": "Path for a normal-map PNG of the carve"},
                    "emissive": {"type": "string", "description": "Path for an emissive-mask PNG of the carve"},
                    "export": {"type": "string", "description": "Path for .obj/.stl/.glb/.3mf/.step mesh export"},
                    "turntable": {"type": "string", "description": "Path for a seven-frame turntable PNG"},
                    "posterize": {"type": "integer", "minimum": 2, "maximum": 255, "description": "RGB levels per channel"},
                    "quantize": {"type": "integer", "minimum": 1, "maximum": 256, "description": "Shared palette colours"}
                },
                "required": []
            }
        }),
        json!({
            "name": "walsy_lint",
            "description": "Run the walsy checks",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mode": {"type": "string", "enum": ["check", "verify"]}
                },
                "required": ["mode"]
            }
        }),
        json!({
            "name": "walsy_preview",
            "description": "Write the four-view check sheet",
            "inputSchema": paths
        }),
        json!({
            "name": "walsy_viewer",
            "description": "Write an HTML turntable viewer",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sheet": {"type": "string", "description": "Path to the four-view sheet image"},
                    "out": {"type": "string", "description": "Path for the HTML viewer"}
                },
                "required": ["sheet", "out"]
            }
        }),
    ]
    }).clone()
}

fn call(name: &str, args: &Value) -> Value {
    let outcome: Result<(String, Option<String>), String> = match name {
        "walsy_carve" => carve(args),
        "walsy_preview" => artifact(args, "--walsy-preview", "preview"),
        "walsy_viewer" => artifact(args, "--walsy-html", "viewer"),
        "walsy_lint" => lint(args).map(|text| (text, None)),
        _ => Err(format!("unknown tool: {name}")),
    };
    let (mut text, is_error, image) = match outcome {
        Ok((text, image)) => (text, false, image),
        Err(text) => (text, true, None),
    };
    let mut content = vec![json!({"type": "text", "text": text.clone()})];
    if let Some(path) = image {
        match image_block(&path) {
            Ok(block) => content.push(block),
            Err(reason) => {
                text.push_str(&format!("; {reason}"));
                content[0] = json!({"type": "text", "text": text});
            }
        }
    }
    json!({"content": content, "isError": is_error})
}

/// An inline PNG block, or the reason it was left out of the reply.
fn image_block(path: &str) -> Result<Value, String> {
    let meta = std::fs::metadata(path)
        .map_err(|e| format!("image omitted: cannot read {path}: {e}"))?;
    if meta.len() > MAX_IMAGE {
        return Err(format!("image omitted: {} bytes", meta.len()));
    }
    let bytes =
        std::fs::read(path).map_err(|e| format!("image omitted: cannot read {path}: {e}"))?;
    Ok(json!({"type": "image", "mimeType": "image/png", "data": base64(&bytes)}))
}

fn base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(TABLE[(n >> 18 & 63) as usize] as char);
        out.push(TABLE[(n >> 12 & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6 & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn journal(tool: &str, ok: bool, elapsed: Duration) {
    let Some(Some(path)) = LOG_PATH.get() else {
        return;
    };
    if let Err(e) = append_journal(path, tool, ok, elapsed) {
        eprintln!("walsy-mcp: log write failed: {e}");
    }
}

fn append_journal(path: &Path, tool: &str, ok: bool, elapsed: Duration) -> io::Result<()> {
    // The log target must already exist: creating directories from a CLI flag
    // would let --log plant files in arbitrary locations.
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        Some(_) => Path::new("."),
        None => return Err(io::Error::new(io::ErrorKind::InvalidInput, "log path has no parent")),
    };
    let parent_meta = std::fs::symlink_metadata(parent)?;
    if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "log parent is not an existing directory",
        ));
    }
    if let Ok(meta) = std::fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "log path is a symlink"));
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let record = json!({"ts": ts, "tool": tool, "ok": ok, "ms": elapsed.as_millis() as u64});
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{record}")
}

fn text_arg(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("missing string argument: {key}"))
}

fn helper(env_key: &str, default_relative: &str) -> Result<PathBuf, String> {
    let env_value = env::var(env_key).ok().filter(|value| !value.is_empty());
    let exe_dir = env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    resolve_helper(env_value.as_deref(), default_relative, exe_dir.as_deref())
}

fn resolve_helper(env_value: Option<&str>, default_relative: &str, exe_dir: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = env_value {
        // An operator-selected helper must be a real, executable file; a stray
        // or symlinked path is never run. Mirrors the shipped CLI's sibling check.
        let metadata = std::fs::symlink_metadata(path)
            .map_err(|e| format!("{path} is set but is not accessible: {e}"))?;
        if metadata.file_type().is_symlink() {
            return Err(format!("{path} is set but is a symlink"));
        }
        if !metadata.is_file() {
            return Err(format!("{path} is set but is not a file"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o111 == 0 {
                return Err(format!("{path} is set but is not executable"));
            }
        }
        return Ok(PathBuf::from(path));
    }
    // Installed layout: the helpers ship next to the server in `bin/`.
    let name = Path::new(default_relative)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    if let Some(dir) = exe_dir {
        let sibling = dir.join(&name);
        if let Ok(metadata) = std::fs::metadata(&sibling)
            && metadata.is_file()
        {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if metadata.permissions().mode() & 0o111 != 0 {
                    return Ok(sibling);
                }
            }
            #[cfg(not(unix))]
            return Ok(sibling);
        }
    }
    Ok(Path::new(env!("CARGO_MANIFEST_DIR")).join(default_relative))
}

fn artifact_ok(path: &str) -> Result<u64, String> {
    let meta = std::fs::metadata(path)
        .map_err(|e| format!("missing artifact {path}: {e}"))?;
    if !meta.is_file() || meta.len() == 0 {
        return Err(format!("empty artifact: {path}"));
    }
    Ok(meta.len())
}

/// Helper deadline; overridable so tests can prove the timeout path cheaply.
fn timeout() -> Duration {
    env::var("WALSY_MCP_TIMEOUT_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .map(Duration::from_millis)
        .unwrap_or(Duration::from_secs(180))
}

fn kill_tree(child: &mut std::process::Child) {
    // SAFETY: plain kill(2) on a pid we spawned; the group id is that pid.
    unsafe { kill(-(child.id() as i32), 9) };
    let _ = child.kill();
}

unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

fn helper_error(label: &str, stderr: &str) -> String {
    let detail = stderr.trim();
    if detail.is_empty() {
        format!("{label} helper failed")
    } else {
        format!("{label} helper failed: {detail}")
    }
}

fn next_poll_interval(current: Duration) -> Duration {
    current.saturating_mul(2).min(Duration::from_millis(100))
}

fn run(
    binary: &Path,
    args: &[String],
    stdin_data: Option<&str>,
) -> Result<(bool, String, String), String> {
    let mut command = Command::new(binary);
    command
        .args(args)
        // Never inherit the client pipe: a helper that reads stdin would eat the
        // JSON-RPC request that follows this call. A shape spec needs its own
        // piped stdin, which is closed right after it is written.
        .stdin(if stdin_data.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Own process group so a deadline kill reaches the helper's grandchildren,
        // which otherwise inherit the pipes and keep the drain alive.
        .process_group(0);
    let mut child = command
        .spawn()
        .map_err(|e| format!("cannot run {}: {e}", binary.display()))?;
    if let Some(data) = stdin_data
        && let Some(mut pipe) = child.stdin.take()
    {
        let _ = pipe.write_all(data.as_bytes());
    }
    // Drain in threads: a helper that streams more than the 64 KiB pipe buffer,
    // or a grandchild that inherits the pipe, must not block the JSON-RPC loop.
    let (tx, rx) = std::sync::mpsc::channel();
    for (index, pipe) in [
        (
            0usize,
            child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>),
        ),
        (
            1usize,
            child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>),
        ),
    ] {
        let Some(mut pipe) = pipe else { continue };
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            let _ = tx.send((index, String::from_utf8_lossy(&buf).into_owned()));
        });
    }
    let deadline = Instant::now() + timeout();
    let mut poll_interval = Duration::from_millis(1);
    let status = loop {
        match child.try_wait() {
            Ok(Some(exit)) => break Some(exit),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(poll_interval);
                poll_interval = next_poll_interval(poll_interval);
            }
            Ok(None) => {
                kill_tree(&mut child);
                let _ = child.wait();
                return Err(format!(
                    "{} timed out after {}ms",
                    binary.display(),
                    timeout().as_millis()
                ));
            }
            Err(e) => {
                // try_wait failing tells us nothing about the child, so it must not
                // be abandoned running and unreaped.
                kill_tree(&mut child);
                let _ = child.wait();
                return Err(format!("cannot run {}: {e}", binary.display()));
            }
        }
    };
    let status = status.expect("a break after try_wait sets the status");
    // A killed grandchild can inherit the pipe; a clean exit has already written it.
    let grace = Duration::from_secs(2);
    let mut pipes = [String::new(), String::new()];
    for _ in 0..2 {
        if let Ok((index, text)) = rx.recv_timeout(grace) {
            pipes[index] = text;
        }
    }
    let [stdout, stderr] = pipes;
    Ok((status.success(), stdout, stderr))
}

fn summary(stdout: &str) -> String {
    // With --walsy-verdict the helper prints one JSON line; surface it verbatim
    // so the agent can branch on ok/slices without another read.
    if let Some(line) = stdout.lines().map(str::trim).find(|line| line.starts_with('{'))
        && let Ok(value) = serde_json::from_str::<Value>(line)
        && value.get("slices").and_then(Value::as_u64).is_some()
    {
        return line.to_owned();
    }
    let Some(line) = stdout.lines().find(|line| line.contains(" slices of ")) else {
        return "slice count unavailable".to_owned();
    };
    let mut parts = line.split_whitespace();
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(count), Some("slices"), Some("of"), Some(width))
            if count.chars().all(|c| c.is_ascii_digit()) =>
        {
            let _ = parts.next();
            let height = parts.next().unwrap_or("?");
            format!("{count} slices of {width} x {height} px")
        }
        _ => "slice count unavailable".to_owned(),
    }
}

// A carve that names only the strip still gets a check sheet and viewer beside
// it, so an agent never spends a turn inventing those paths.
fn beside(path: &str, suffix: &str, ext: &str) -> String {
    let stem = path.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(path);
    format!("{stem}{suffix}.{ext}")
}

fn resolve_out(args: &Value, shape: Option<&str>, shape_text: bool) -> Result<String, String> {
    match args.get("out").and_then(Value::as_str).filter(|v| !v.is_empty()) {
        Some(path) => Ok(path.to_owned()),
        None if shape.is_some() => Ok(beside(shape.unwrap_or("-"), "-slices", "png")),
        None if shape_text => Ok("slices.png".to_owned()),
        None => Err("missing string argument: out".to_owned()),
    }
}

fn carve(args: &Value) -> Result<(String, Option<String>), String> {
    let compose = args.get("compose").and_then(Value::as_str).map(str::to_owned);
    let shape = args.get("shape").and_then(Value::as_str).map(str::to_owned);
    let shape_text = args
        .get("shape_text")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let sheet = args
        .get("sheet")
        .and_then(Value::as_str)
        .map(str::to_owned);
    // A compose preset or a shape spec replaces the sheet, so a real sheet path
    // would be dropped without a word; the CLI rejects those combinations too.
    if compose.is_some() && shape.is_some() {
        return Err("compose and shape both draw the sheet; pick one".to_owned());
    }
    if compose.is_some() && shape_text.is_some() {
        return Err("compose and shape_text both draw the sheet; pick one".to_owned());
    }
    if shape.is_some() && shape_text.is_some() {
        return Err("shape and shape_text both draw the sheet; pick one".to_owned());
    }
    if sheet.is_none() && compose.is_none() && shape.is_none() && shape_text.is_none() {
        return Err("missing argument: sheet (or shape/shape_text)".to_owned());
    }
    if let Some(path) = &sheet
        && (compose.is_some() || shape.is_some() || shape_text.is_some())
        && path != "-"
    {
        return Err(format!(
            "sheet must be \"-\" with compose, shape or shape_text (the preset or spec replaces it): {path}"
        ));
    }
    // `out` is optional when a spec draws the sheet: write the strip beside the
    // spec instead of forcing the caller to invent both a sentinel and a path.
    let out = resolve_out(args, shape.as_deref(), shape_text.is_some())?;
    if let Some(slices) = args.get("slices").filter(|value| !value.is_null()) {
        let n = slices.as_i64().ok_or_else(|| format!("invalid slices: {slices}"))?;
        if !(0..=128).contains(&n) {
            return Err(format!("out of range slices: {n}"));
        }
    }
    // Re-check the numeric ranges here like the slices guard, so a direct call
    // fails fast instead of surfacing an opaque helper error.
    if let Some(shade) = args.get("shade").and_then(Value::as_f64) {
        if !shade.is_finite() || !(0.0..=1.0).contains(&shade) {
            return Err(format!("out of range shade: {shade} (0.0..1.0)"));
        }
    }
    if let Some(mm) = args.get("mm_per_px").and_then(Value::as_f64) {
        if !mm.is_finite() || mm <= 0.0 {
            return Err(format!("out of range mm_per_px: {mm} (>0)"));
        }
    }
    let binary = helper("WALSY_CLI", "../app/target/release/views_to_slices")?;
    let mut argv = Vec::new();
    if let Some(kind) = compose.clone() {
        argv.push("--walsy-compose".to_owned());
        argv.push(kind);
    }
    if let Some(path) = shape.clone() {
        argv.push("--walsy-shape".to_owned());
        argv.push(path);
    }
    // shape_text goes over stdin as `--walsy-shape -`, so one call authors and carves.
    if shape_text.is_some() {
        argv.push("--walsy-shape".to_owned());
        argv.push("-".to_owned());
    }
    for (key, flag) in [
        ("order", "--walsy-order"),
        ("top_nose", "--walsy-top-nose"),
        ("side_nose", "--walsy-side-nose"),
    ] {
        if let Some(value) = args.get(key).and_then(Value::as_str) {
            argv.push(flag.to_owned());
            argv.push(value.to_owned());
        }
    }
    if let Some(slices) = args.get("slices").and_then(Value::as_u64) {
        argv.push("--walsy-slices".to_owned());
        argv.push(slices.to_string());
    }
    if let Some(shade) = args.get("shade").and_then(Value::as_f64) {
        argv.push("--walsy-shade".to_owned());
        argv.push(shade.to_string());
    }
    if args.get("round").and_then(Value::as_bool) == Some(true) {
        argv.push("--walsy-round".to_owned());
    }
    for (key, flag) in [
        ("colours", "--walsy-colours"),
        ("dark_thresh", "--walsy-dark-thresh"),
        ("bg_tol", "--walsy-bg-tol"),
        ("size", "--walsy-size"),
    ] {
        if let Some(n) = args.get(key).and_then(Value::as_i64) {
            argv.push(flag.to_owned());
            argv.push(n.to_string());
        }
    }
    if let Some(n) = args.get("mm_per_px").and_then(Value::as_f64) {
        argv.push("--walsy-mm-per-px".to_owned());
        argv.push(n.to_string());
    }
    if args.get("view").and_then(Value::as_bool) == Some(true) {
        argv.push("--walsy-view".to_owned());
    }
    if let Some(path) = args.get("svg").and_then(Value::as_str) {
        argv.push("--walsy-svg".to_owned());
        argv.push(path.to_owned());
    }
    let preview = args
        .get("preview")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| (out != "-").then(|| beside(&out, "-check", "png")));
    if let Some(path) = &preview {
        argv.push("--walsy-preview".to_owned());
        argv.push(path.clone());
    }
    let html = args
        .get("html")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| (out != "-").then(|| beside(&out, "-viewer", "html")));
    if let Some(path) = &html {
        argv.push("--walsy-html".to_owned());
        argv.push(path.clone());
    }
    // specs.json is generated from the carve, so the agent never hand-guesses
    // slice sizes or view paths that were never written.
    let spec = args
        .get("spec")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| (out != "-").then(|| beside(&out, "-specs", "json")));
    if let Some(path) = &spec {
        argv.push("--walsy-spec".to_owned());
        argv.push(path.clone());
    }
    for (key, flag) in [("normals", "--walsy-normals"), ("emissive", "--walsy-emissive")] {
        if let Some(path) = args.get(key).and_then(Value::as_str) {
            argv.push(flag.to_owned());
            argv.push(path.to_owned());
        }
    }
    for (key, flag) in [("export", "--walsy-export"), ("turntable", "--walsy-turntable")] {
        if let Some(path) = args.get(key).and_then(Value::as_str) {
            argv.push(flag.to_owned());
            argv.push(path.to_owned());
        }
    }
    for (key, flag) in [("posterize", "--walsy-posterize"), ("quantize", "--walsy-quantize")] {
        if let Some(n) = args.get(key).and_then(Value::as_i64) {
            argv.push(flag.to_owned());
            argv.push(n.to_string());
        }
    }
    if let Some(n) = args.get("frames").filter(|value| !value.is_null()) {
        let n = n.as_i64().ok_or_else(|| format!("invalid frames: {n}"))?;
        if !(1..=32).contains(&n) {
            return Err(format!("invalid frames: {n} (1..32)"));
        }
        argv.push("--walsy-frames".to_owned());
        argv.push(n.to_string());
    }
    if args.get("strict").and_then(Value::as_bool) == Some(true) {
        argv.push("--walsy-strict".to_owned());
    }
    // The verdict line is machine-readable, so MCP output alone tells the agent
    // whether to look at the check sheet instead of spending a vision turn.
    argv.push("--walsy-verdict".to_owned());
    // Flags first, then `--`, so a positional that looks like a flag stays positional.
    argv.push("--".to_owned());
    if compose.is_none() && shape.is_none() && shape_text.is_none() {
        argv.push(sheet.ok_or("missing string argument: sheet")?);
    }
    argv.push(out.clone());
    let (ok, stdout, stderr) = run(&binary, &argv, shape_text.as_deref())?;
    if !ok {
        return Err(helper_error("carve", &stderr));
    }
    let bytes = artifact_ok(&out)?;
    let mut details = vec![format!("strip {out} ({bytes} bytes)")];
    let frames = args
        .get("frames")
        .and_then(Value::as_u64)
        .map(|_| beside(&out, "-frames", "png"));
    let normals = args.get("normals").and_then(Value::as_str).map(str::to_owned);
    let emissive = args.get("emissive").and_then(Value::as_str).map(str::to_owned);
    for (label, path) in [
        ("preview", preview),
        ("viewer", html),
        ("spec", spec),
        ("frames", frames),
        ("normals", normals),
        ("emissive", emissive),
    ] {
        if let Some(path) = path {
            let bytes = artifact_ok(&path)?;
            details.push(format!("{label} {path} ({bytes} bytes)"));
        }
    }
    Ok((format!("{}; {}", summary(&stdout), details.join("; ")), Some(out)))
}

/// Removes a scratch file even if the helper is killed mid-call.
struct Scratch(String);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn artifact(
    args: &Value,
    flag: &str,
    label: &str,
) -> Result<(String, Option<String>), String> {
    let binary = helper("WALSY_CLI", "../app/target/release/views_to_slices")?;
    let sheet = text_arg(args, "sheet")?;
    let out = text_arg(args, "out")?;
    let scratch = env::temp_dir().join(format!("walsy-mcp-{}-{label}.png", std::process::id()));
    let _scratch = Scratch(scratch.to_string_lossy().into_owned());
    let argv = vec![
        flag.to_owned(),
        out.clone(),
        "--".to_owned(),
        sheet,
        _scratch.0.clone(),
    ];
    let (ok, _, stderr) = run(&binary, &argv, None)?;
    if !ok {
        return Err(helper_error(label, &stderr));
    }
    let bytes = artifact_ok(&out)?;
    // Only the check sheet is a PNG worth showing; the viewer is HTML.
    let image = (label == "preview").then(|| out.clone());
    Ok((format!("{label} {out} ({bytes} bytes)"), image))
}

fn lint(args: &Value) -> Result<String, String> {
    let mode = text_arg(args, "mode")?;
    if mode != "check" && mode != "verify" {
        return Err(format!("invalid mode: {mode}"));
    }
    let binary = helper("WALSY_LINT", "../lint-skill/target/release/lint-skill")?;
    let (ok, _, stderr) = run(&binary, &[mode.clone()], None)?;
    if !ok {
        return Err(helper_error(&format!("lint {mode}"), &stderr));
    }
    Ok(format!("lint {mode} helper completed"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_are_exactly_four() {
        let list = tools();
        let names: Vec<&str> = list.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["walsy_carve", "walsy_lint", "walsy_preview", "walsy_viewer"]);
    }

    #[test]
    fn carve_schema_offers_compose_presets() {
        let carve = tools()
            .into_iter()
            .find(|t| t["name"] == "walsy_carve")
            .unwrap();
        let props = &carve["inputSchema"]["properties"];
        assert_eq!(props["compose"]["enum"], json!(["apple", "banana", "grape", "koltuk", "orange", "pear", "sandalye", "sword"]));
        assert_eq!(props["side_nose"]["enum"], json!(["left", "right"]));
        assert_eq!(props["slices"]["maximum"], 128);
    }

    #[test]
    fn notifications_get_no_reply() {
        let n = json!({"jsonrpc":"2.0","method":"notifications/cancelled"});
        assert!(handle(n).is_none());
        // A malformed notification is still a notification: answering it would put a
        // stray response on the stream and desync a pipelining client.
        let malformed = json!({"jsonrpc":"1.0","method":"tools/list"});
        assert!(handle(malformed).is_none());
        let idless = json!({"jsonrpc":"2.0"});
        assert!(handle(idless).is_some(), "an id-less non-request still gets an error");
    }

    #[test]
    fn id_requests_always_get_a_reply() {
        let n = json!({"jsonrpc":"2.0","id":7,"method":"notifications/cancelled"});
        assert_eq!(handle(n).unwrap()["error"]["code"], -32601);
    }

    #[test]
    fn slice_count_from_stdout() {
        assert_eq!(summary("36 slices of 30 x 65 px -> /tmp/s.png\npreview -> /tmp/c.png"), "36 slices of 30 x 65 px");
        assert_eq!(summary(""), "slice count unavailable");
    }

    #[test]
    fn base64_matches_a_known_vector() {
        assert_eq!(base64(&[0xfb, 0xff, 0xbf]), "+/+/");
        assert_eq!(base64(b"f"), "Zg==");
    }

    #[test]
    fn poll_interval_doubles_then_caps() {
        let mut interval = Duration::from_millis(1);
        for expected in [2, 4, 8, 16, 32, 64, 100, 100] {
            interval = next_poll_interval(interval);
            assert_eq!(interval.as_millis(), expected);
        }
    }

    #[test]
    fn invalid_requests_get_protocol_errors() {
        let bad = json!({"jsonrpc":"1.0","id":1,"method":"tools/list"});
        assert_eq!(handle(bad).unwrap()["error"]["code"], -32600);
        let unknown = json!({"jsonrpc":"2.0","id":2,"method":"nope"});
        assert_eq!(handle(unknown).unwrap()["error"]["code"], -32601);
        let no_id = json!({"jsonrpc":"2.0","method":"tools/list"});
        assert!(handle(no_id).is_none());
    }

    #[test]
    fn tool_schemas_define_required_arguments() {
        for tool in tools() {
            let schema = &tool["inputSchema"];
            let required = schema["required"].as_array().unwrap();
            if tool["name"] == json!("walsy_carve") {
                // The carve schema accepts sheet, shape or shape_text instead, so
                // the dependency is checked by carve() rather than a required list.
                assert!(required.is_empty(), "carve required drift: {required:?}");
                continue;
            }
            assert!(!required.is_empty());
            for key in required {
                assert!(schema["properties"].get(key.as_str().unwrap()).is_some());
            }
        }
        let carve = tools().into_iter().find(|t| t["name"] == "walsy_carve").unwrap();
        assert_eq!(carve["inputSchema"]["required"], json!([]));
        for key in ["sheet", "out", "shape", "shape_text"] {
            assert!(carve["inputSchema"]["properties"].get(key).is_some(), "carve schema missing {key}");
        }
        assert_eq!(carve["inputSchema"]["properties"]["slices"]["minimum"], 0);
        assert_eq!(carve["inputSchema"]["properties"]["order"]["enum"], json!(["auto", "reading"]));
        assert_eq!(carve["inputSchema"]["properties"]["top_nose"]["enum"], json!(["auto", "up", "down"]));
        let lint_tool = tools().into_iter().find(|t| t["name"] == "walsy_lint").unwrap();
        assert_eq!(lint_tool["inputSchema"]["properties"]["mode"]["enum"], json!(["check", "verify"]));
    }

    #[test]
    fn invalid_calls_return_errors_without_helpers() {
        for request in [
            json!({"params":{"name":"nope","arguments":{}}}),
            json!({"params":{"name":"walsy_carve"}}),
            json!({"params":{"name":"walsy_carve","arguments":[]}}),
            json!({"params":{"name":7,"arguments":{}}}),
        ] {
            let reply = handle(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":request["params"]})).unwrap();
            assert_eq!(reply["error"]["code"], -32602, "reply {reply}");
            assert!(reply.get("result").is_none());
        }
        assert_eq!(text_arg(&json!({}), "sheet").unwrap_err(), "missing string argument: sheet");
        assert_eq!(text_arg(&json!({"sheet":""}), "sheet").unwrap_err(), "missing string argument: sheet");
        assert_eq!(lint(&json!({"mode":"bogus"})).unwrap_err(), "invalid mode: bogus");
    }

    #[test]
    fn validate_rejects_schema_violations() {
        let schema = tools().into_iter().find(|t| t["name"] == "walsy_carve").unwrap()["inputSchema"].clone();
        let good = json!({"sheet":"in.png","out":"out.png","side_nose":"right","slices":128,"shade":0.15,"mm_per_px":2.5});
        assert!(validate(&schema, &good).is_ok());
        let cases = [
            (json!({"sheet":"in.png","out":"out.png","side_nose":"middle"}), "invalid side_nose: \"middle\""),
            (json!({"sheet":"in.png","out":"out.png","slices":129}), "out of range slices: 129"),
            (json!({"sheet":"in.png","out":"out.png","slices":-1}), "out of range slices: -1"),
            (json!({"sheet":"in.png","out":"out.png","slices":1.5}), "not an integer: slices"),
            (json!({"sheet":"in.png","out":"out.png","shade":2.0}), "out of range shade: 2.0"),
            (json!({"sheet":"in.png","out":"out.png","shade":-0.5}), "out of range shade: -0.5"),
            (json!({"sheet":"in.png","out":"out.png","mm_per_px":0}), "out of range mm_per_px: 0"),
            (json!({"sheet":"in.png","out":"out.png","mm_per_px":-1.5}), "out of range mm_per_px: -1.5"),
            (json!({"sheet":7,"out":"out.png"}), "not a string: sheet"),
            (json!({"sheet":"in.png","out":"out.png","shade":"dark"}), "not a number: shade"),
            (json!({"sheet":"in.png","out":"out.png","mm_per_px":"one"}), "not a number: mm_per_px"),
            (json!({"sheet":"in.png","out":"out.png","round":"yes"}), "not a boolean: round"),
            (
                json!({"sheet":"in.png","out":"out.png","mod":"check"}),
                "unknown argument: mod",
            ),
        ];
        for (args, expected) in cases {
            assert_eq!(validate(&schema, &args).unwrap_err(), expected, "args {args}");
        }
    }

    #[test]
    fn carve_refuses_a_sheet_that_compose_would_drop() {
        let args = json!({"sheet":"sheet.png","out":"out.png","compose":"apple"});
        assert_eq!(
            carve(&args).unwrap_err(),
            "sheet must be \"-\" with compose, shape or shape_text (the preset or spec replaces it): sheet.png"
        );
        let args = json!({"sheet":"-","out":"out.png","compose":"apple","shape":"s.shape"});
        assert_eq!(
            carve(&args).unwrap_err(),
            "compose and shape both draw the sheet; pick one"
        );
        let args = json!({"sheet":"sheet.png","out":"out.png","shape":"s.shape"});
        assert_eq!(
            carve(&args).unwrap_err(),
            "sheet must be \"-\" with compose, shape or shape_text (the preset or spec replaces it): sheet.png"
        );
        let args = json!({"out":"out.png"});
        assert_eq!(
            carve(&args).unwrap_err(),
            "missing argument: sheet (or shape/shape_text)"
        );
        let args = json!({"sheet":"in.png"});
        assert_eq!(
            carve(&args).unwrap_err(),
            "missing string argument: out"
        );
    }

    #[test]
    fn carve_omits_the_sentinel_sheet_when_a_spec_draws_it() {
        // A real run without `sheet` used to fail schema validation before carve ran;
        // both spec forms must reach the helper and derive an output path.
        let shape = json!({"shape":"/tmp/walsy-spec.shape"});
        assert_eq!(
            resolve_out(&shape, Some("/tmp/walsy-spec.shape"), false).unwrap(),
            "/tmp/walsy-spec-slices.png",
            "strip beside spec"
        );
        let text = json!({"shape_text":"view 40 40\n"});
        assert_eq!(
            resolve_out(&text, None, true).unwrap(),
            "slices.png",
            "shape_text default strip"
        );
    }

    #[test]
    fn carve_schema_offers_a_shape_spec() {
        let tools = tools();
        let carve = tools
            .iter()
            .find(|tool| tool["name"] == json!("walsy_carve"))
            .unwrap();
        let props = &carve["inputSchema"]["properties"];
        assert_eq!(props["shape"]["type"], json!("string"));
        assert!(props.get("compose").is_some());
    }

    #[test]
    fn invalid_ids_and_methods_are_invalid_requests() {
        for id in [json!(true), json!([1]), json!({"x":1})] {
            let reply = handle(json!({"jsonrpc":"2.0","id":id,"method":"tools/list"})).unwrap();
            assert_eq!(reply["error"]["code"], -32600);
            assert_eq!(reply["id"], Value::Null);
        }
        let reply = handle(json!({"jsonrpc":"2.0","id":7})).unwrap();
        assert_eq!(reply["error"]["code"], -32600);
        assert_eq!(reply["id"], json!(7));
    }

    #[cfg(unix)]
    #[test]
    fn helper_resolves_env_then_sibling_then_build_tree() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("walsy-helper-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let sibling = dir.join("views_to_slices");
        std::fs::write(&sibling, b"x").expect("seed sibling");
        std::fs::set_permissions(&sibling, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        assert_eq!(
            resolve_helper(None, "../app/target/release/views_to_slices", Some(&dir)).unwrap(),
            sibling
        );
        let explicit = dir.join("explicit-cli");
        std::fs::write(&explicit, b"x").expect("seed explicit");
        std::fs::set_permissions(&explicit, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        assert_eq!(
            resolve_helper(Some(explicit.to_str().unwrap()), "../app/target/release/views_to_slices", Some(&dir)).unwrap(),
            explicit
        );
        // a non-executable env path is rejected
        let bad = dir.join("bad-cli");
        std::fs::write(&bad, b"x").expect("seed bad");
        assert!(resolve_helper(Some(bad.to_str().unwrap()), "../app/target/release/views_to_slices", Some(&dir)).is_err());
        // a symlink is rejected
        let link = dir.join("link-cli");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&explicit, &link).expect("symlink");
        assert!(resolve_helper(Some(link.to_str().unwrap()), "../app/target/release/views_to_slices", Some(&dir)).is_err());
        let missing = dir.join("empty");
        std::fs::create_dir_all(&missing).expect("temp dir");
        assert_eq!(
            resolve_helper(None, "../app/target/release/views_to_slices", Some(&missing)).unwrap(),
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/target/release/views_to_slices")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn carve_rejects_bad_slice_counts_before_helpers() {
        let args = json!({"sheet":"in.png","out":"out.png","slices":-1});
        assert_eq!(carve(&args).unwrap_err(), "out of range slices: -1");
        let args = json!({"sheet":"in.png","out":"out.png","slices":129});
        assert_eq!(carve(&args).unwrap_err(), "out of range slices: 129");
        let args = json!({"sheet":"in.png","out":"out.png","slices":1.5});
        assert_eq!(carve(&args).unwrap_err(), "invalid slices: 1.5");
    }

    #[test]
    fn carve_rejects_bad_shade_before_helpers() {
        let args = json!({"sheet":"in.png","out":"out.png","shade":-0.5});
        assert_eq!(carve(&args).unwrap_err(), "out of range shade: -0.5 (0.0..1.0)");
        let args = json!({"sheet":"in.png","out":"out.png","shade":2.0});
        assert_eq!(carve(&args).unwrap_err(), "out of range shade: 2 (0.0..1.0)");
        let args = json!({"sheet":"in.png","out":"out.png","shade":1.5});
        assert_eq!(carve(&args).unwrap_err(), "out of range shade: 1.5 (0.0..1.0)");
    }

    #[test]
    fn carve_rejects_bad_mm_per_px_before_helpers() {
        let args = json!({"sheet":"in.png","out":"out.png","mm_per_px":-1.0});
        assert_eq!(carve(&args).unwrap_err(), "out of range mm_per_px: -1 (>0)");
        let args = json!({"sheet":"in.png","out":"out.png","mm_per_px":0.0});
        assert_eq!(carve(&args).unwrap_err(), "out of range mm_per_px: 0 (>0)");
        let args = json!({"sheet":"in.png","out":"out.png","mm_per_px":-0.001});
        assert_eq!(carve(&args).unwrap_err(), "out of range mm_per_px: -0.001 (>0)");
    }
}
