//! End-to-end contracts that no existing suite pins: malformed GLB headers and
//! lengths, truncated and oversized read inputs, unicode paths, every compose
//! preset, circle/ellipse shape specs, the four export formats plus the blocked
//! one, non-PNG reads, and the exact parse-error surface. Each test drives the
//! shipped binary and throws its scratch tree away.

use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const BIN: &str = env!("CARGO_BIN_EXE_views_to_slices");
const MAX_IMAGE_BYTES: u64 = 64 << 20;

const SPEC: &str = "\
view 28 28
rect 4,4 24,24 fill=#92a0b2 edge=#18181e
view 28 28
rect 4,8 24,20 fill=#be8724 edge=#18181e
view 28 28
rect 8,4 20,24 fill=#92a0b2 edge=#18181e
view 28 28
rect 10,6 18,22 fill=#7a4c2a edge=#18181e
";

const CIRCLE_SPEC: &str = "\
view 32 32
circle 16,16 12 fill=#92a0b2 edge=#18181e
view 32 32
circle 16,16 10 fill=#be8724 edge=#18181e
view 32 32
circle 16,16 8 fill=#92a0b2 edge=#18181e
view 32 32
circle 16,16 14 fill=#7a4c2a edge=#18181e
";

const ELLIPSE_SPEC: &str = "\
view 32 32
ellipse 16,16 14 8 fill=#92a0b2 edge=#18181e
view 32 32
ellipse 16,16 8 14 fill=#be8724 edge=#18181e
view 32 32
ellipse 16,16 12 12 fill=#92a0b2 edge=#18181e
view 32 32
ellipse 16,16 10 14 fill=#7a4c2a edge=#18181e
";

const ZERO_RADIUS_SPEC: &str = "\
view 32 32
rect 4,4 28,28 fill=#92a0b2 edge=#18181e
view 32 32
circle 16,16 0 fill=#be8724 edge=#18181e
view 32 32
rect 4,4 28,28 fill=#92a0b2 edge=#18181e
view 32 32
rect 4,4 28,28 fill=#92a0b2 edge=#18181e
";

/// Scratch tree that removes itself even when an assertion panics.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "walsy-e2e-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .output()
        .expect("spawn views_to_slices")
}

fn combined(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn ok(out: &Output, what: &str) {
    assert!(
        out.status.success(),
        "{what}: exit {:?}\n{}",
        out.status.code(),
        combined(out)
    );
}

fn last_json(out: &Output) -> Value {
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().last().unwrap_or("").trim();
    serde_json::from_str(line).unwrap_or_else(|e| panic!("json line {line:?}: {e}"))
}

fn png_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

/// 12-byte GLB header followed by zero padding up to `file_len`.
fn glb_header(version: u32, total: u32, file_len: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; file_len];
    bytes[..4].copy_from_slice(b"glTF");
    bytes[4..8].copy_from_slice(&version.to_le_bytes());
    bytes[8..12].copy_from_slice(&total.to_le_bytes());
    bytes
}

fn assert_mesh_error(file: &PathBuf, needle: &str) {
    let path = file.to_str().unwrap();
    let out = run(&["--walsy-inspect", path]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "{path}: exit {:?}\n{}",
        out.status.code(),
        combined(&out)
    );
    assert!(
        out.stdout.is_empty(),
        "{path}: no readout on refusal: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    let want = format!("views_to_slices: ERR: {needle}");
    assert!(
        stderr.contains(&want),
        "{path}: missing {want:?} in {stderr:?}"
    );
}

#[test]
fn malformed_glb_headers_and_lengths_report_exact_errors() {
    let s = Scratch::new("glb");

    let mut chunk = glb_header(2, 20, 20);
    chunk[12..16].copy_from_slice(&100u32.to_le_bytes());
    chunk[16..20].copy_from_slice(b"JSON");

    let mut no_json = glb_header(2, 20, 20);
    no_json[12..16].copy_from_slice(&0u32.to_le_bytes());
    no_json[16..20].copy_from_slice(b"BIN\0");

    let cases = [
        ("short.glb", b"glTF".to_vec(), "GLB magic missing"),
        ("version.glb", glb_header(1, 20, 20), "GLB version 1 is not 2"),
        ("length.glb", glb_header(2, 100, 20), "GLB length runs past the file"),
        ("chunk.glb", chunk, "GLB chunk runs past the file"),
        ("nojson.glb", no_json, "GLB has no JSON chunk"),
    ];
    for (name, bytes, needle) in cases {
        let file = s.path(name);
        fs::write(&file, &bytes).unwrap();
        assert_mesh_error(&file, needle);
    }
}

#[test]
fn oversized_and_truncated_inputs_fail_cleanly() {
    let s = Scratch::new("trunc");

    let cases: [(&str, Vec<u8>, &str); 7] = [
        ("no-face.obj", b"v 0 0 0\nv 1 0 0\nv 0 1 0\n".to_vec(), "OBJ has no triangles"),
        (
            "range.obj",
            b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 9\n".to_vec(),
            "OBJ line 4: index 9 out of range",
        ),
        ("utf8.obj", vec![b'v', b' ', 0xff, b'\n'], "OBJ is not UTF-8 text"),
        (
            "half.stl",
            b"solid x\nvertex 0 0 0\nvertex 1 0 0\nendsolid\n".to_vec(),
            "STL has no whole triangles",
        ),
        ("model.3mf", b"PK\x03\x04".to_vec(), "unknown mesh suffix .3mf"),
        ("model.step", b"ISO-10303-21;".to_vec(), "unknown mesh suffix .step"),
        ("model.stl", {
            let mut bytes = vec![0u8; 84];
            bytes[80..84].copy_from_slice(&1u32.to_le_bytes());
            bytes.extend_from_slice(&[0xff; 10]);
            bytes
        }, "STL is not UTF-8 text"),
    ];
    for (name, bytes, needle) in cases {
        let file = s.path(name);
        fs::write(&file, &bytes).unwrap();
        assert_mesh_error(&file, needle);
    }

    // A sparse file over the decode cap is refused before it is loaded.
    let huge = s.path("huge.png");
    fs::File::create(&huge).unwrap().set_len(MAX_IMAGE_BYTES + 1).unwrap();
    let path = huge.to_str().unwrap();
    let out = run(&["--walsy-inspect", path]);
    assert_eq!(out.status.code(), Some(1), "{}", combined(&out));
    let want = format!("views_to_slices: {path}: file too large");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains(&want), "missing {want:?} in {stderr:?}");
}

#[test]
fn unicode_and_space_paths_roundtrip() {
    let s = Scratch::new("ünïcode");
    let sub = s.path("dört görünüm");
    fs::create_dir_all(&sub).unwrap();
    let shape = sub.join("şekil dosyası.shape");
    fs::write(&shape, SPEC).unwrap();
    let strip = sub.join("dilim şeridi.png");
    let sheet = sub.join("dilim şeridi-sheet.png");
    let spec = sub.join("şekil görünüm.json");
    let mesh = sub.join("kabuk çıktısı.glb");
    let shape_path = shape.to_str().unwrap().to_owned();
    let spec_path = spec.to_str().unwrap().to_owned();
    let strip_path = strip.to_str().unwrap().to_owned();
    let mesh_path = mesh.to_str().unwrap().to_owned();

    let out = run(&[
        "--walsy-shape",
        &shape_path,
        &strip_path,
        "--walsy-spec",
        &spec_path,
        "--walsy-export",
        &mesh_path,
        "--walsy-verdict",
    ]);
    ok(&out, "unicode carve");
    let verdict = last_json(&out);
    assert_eq!(verdict["ok"], true, "{verdict}");
    assert!(verdict["mesh_bytes"].as_u64().unwrap_or(0) > 0, "{verdict}");
    assert!(png_magic(&fs::read(&strip).expect("strip")), "strip PNG");
    assert!(png_magic(&fs::read(&sheet).expect("sheet")), "sheet PNG");
    assert!(
        fs::read(&mesh).expect("mesh").starts_with(b"glTF"),
        "mesh GLB"
    );

    let out = run(&["--walsy-inspect", &strip_path]);
    ok(&out, "unicode inspect");
    let readout = last_json(&out);
    assert_eq!(readout["ok"], true, "{readout}");
    assert!(readout["w"].as_u64().unwrap_or(0) > 0, "{readout}");
}

#[test]
fn every_compose_preset_generates_a_sheet() {
    let s = Scratch::new("presets");
    for preset in scripts_rs::compose::PRESETS {
        let strip = s.path(&format!("{preset}.png"));
        let sheet = s.path(&format!("{preset}-sheet.png"));
        let spec = s.path(&format!("{preset}.json"));
        let strip_path = strip.to_str().unwrap().to_owned();
        let spec_path = spec.to_str().unwrap().to_owned();
        let out = run(&[
            "--walsy-compose",
            preset,
            &strip_path,
            "--walsy-spec",
            &spec_path,
            "--walsy-verdict",
        ]);
        ok(&out, preset);
        let verdict = last_json(&out);
        assert_eq!(verdict["ok"], true, "{preset}: {verdict}");
        assert!(
            verdict["slices"].as_u64().unwrap_or(0) > 1,
            "{preset}: {verdict}"
        );
        assert!(
            verdict["strip_bytes"].as_u64().unwrap_or(0) > 0,
            "{preset}: {verdict}"
        );
        assert!(png_magic(&fs::read(&strip).expect("strip")), "{preset} strip");
        assert!(png_magic(&fs::read(&sheet).expect("sheet")), "{preset} sheet");
        let written: Value = serde_json::from_str(&fs::read_to_string(&spec).expect("spec"))
            .unwrap_or_else(|e| panic!("{preset} spec json: {e}"));
        assert!(written.is_object(), "{preset} spec: {written}");
    }
}

#[test]
fn circle_and_ellipse_shapes_carve_and_reject_zero_radius() {
    let s = Scratch::new("curves");

    for (name, text) in [("circles", CIRCLE_SPEC), ("ellipses", ELLIPSE_SPEC)] {
        let spec = s.path(&format!("{name}.shape"));
        fs::write(&spec, text).unwrap();
        let strip = s.path(&format!("{name}.png"));
        let spec = spec.to_str().unwrap().to_owned();
        let strip = strip.to_str().unwrap().to_owned();
        let out = run(&["--walsy-shape", &spec, &strip]);
        ok(&out, name);
        assert!(png_magic(&fs::read(&strip).expect("strip")), "{name} strip");
    }

    let bad = s.path("bad-radius.shape");
    fs::write(&bad, ZERO_RADIUS_SPEC).unwrap();
    let bad_strip = s.path("bad-radius.png");
    let bad_path = bad.to_str().unwrap().to_owned();
    let bad_strip_path = bad_strip.to_str().unwrap().to_owned();
    let out = run(&["--walsy-shape", &bad_path, &bad_strip_path]);
    assert_eq!(out.status.code(), Some(1), "{}", combined(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("views_to_slices: ERR: ") && stderr.contains(":4: radius needs > 0: '0'"),
        "stderr {stderr:?}"
    );
    assert!(!bad_strip.exists(), "no strip on a refused spec");
}

#[test]
fn export_bridge_emits_every_mesh_format_and_blocks_blend() {
    let s = Scratch::new("formats");
    let spec = s.path("views.shape");
    fs::write(&spec, SPEC).unwrap();
    let spec_path = spec.to_str().unwrap().to_owned();

    for ext in ["stl", "glb", "3mf", "step"] {
        let strip = s.path(&format!("strip-{ext}.png"));
        let mesh = s.path(&format!("mesh-{ext}.{ext}"));
        let strip_path = strip.to_str().unwrap().to_owned();
        let mesh_path = mesh.to_str().unwrap().to_owned();
        let out = run(&[
            "--walsy-shape",
            &spec_path,
            &strip_path,
            "--walsy-export",
            &mesh_path,
            "--walsy-verdict",
        ]);
        ok(&out, ext);
        let verdict = last_json(&out);
        assert!(
            verdict["mesh_bytes"].as_u64().unwrap_or(0) > 0,
            "{ext}: {verdict}"
        );
        let bytes = fs::read(&mesh).unwrap_or_else(|e| panic!("{ext} mesh: {e}"));
        match ext {
            "stl" => {
                assert_eq!(&bytes[..18], b"walsy-3d binary ST", "STL label");
                let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
                assert!(count > 0, "STL triangle count");
                assert_eq!(bytes.len(), 84 + count * 50, "STL byte layout");
            }
            "glb" => {
                assert_eq!(&bytes[..4], b"glTF", "GLB magic");
                let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
                let total = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
                assert_eq!(version, 2, "GLB version");
                assert_eq!(total, bytes.len(), "GLB total length");
            }
            "3mf" => assert_eq!(&bytes[..4], b"PK\x03\x04", "3MF zip magic"),
            "step" => {
                let text = String::from_utf8(bytes).expect("STEP text");
                assert!(text.starts_with("ISO-10303-21;"), "STEP head");
                assert!(text.contains("FACETED_BREP"), "STEP body");
                assert!(
                    text.trim_end().ends_with("END-ISO-10303-21;"),
                    "STEP tail"
                );
            }
            _ => unreachable!(),
        }
    }

    // The full bridge: shape -> posterize/quantize -> mesh + seven-frame turntable.
    let bridge_strip = s.path("bridge.png");
    let bridge_mesh = s.path("bridge.obj");
    let bridge_turn = s.path("bridge-turn.png");
    let bridge_strip_path = bridge_strip.to_str().unwrap().to_owned();
    let bridge_mesh_path = bridge_mesh.to_str().unwrap().to_owned();
    let bridge_turn_path = bridge_turn.to_str().unwrap().to_owned();
    let out = run(&[
        "--walsy-shape",
        &spec_path,
        &bridge_strip_path,
        "--walsy-export",
        &bridge_mesh_path,
        "--walsy-turntable",
        &bridge_turn_path,
        "--walsy-posterize",
        "8",
        "--walsy-quantize",
        "12",
        "--walsy-verdict",
    ]);
    ok(&out, "bridge");
    let verdict = last_json(&out);
    assert!(verdict["mesh_bytes"].as_u64().unwrap_or(0) > 0, "{verdict}");
    assert!(
        verdict["turntable_bytes"].as_u64().unwrap_or(0) > 0,
        "{verdict}"
    );
    assert!(png_magic(&fs::read(&bridge_turn).expect("turntable")), "turntable PNG");

    let blend = s.path("mesh.blend");
    let strip = s.path("strip-blend.png");
    let blend_path = blend.to_str().unwrap().to_owned();
    let strip_path = strip.to_str().unwrap().to_owned();
    let out = run(&[
        "--walsy-shape",
        &spec_path,
        &strip_path,
        "--walsy-export",
        &blend_path,
    ]);
    assert_eq!(out.status.code(), Some(1), "{}", combined(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("views_to_slices: ERR: .blend export is blocked"),
        "stderr {stderr:?}"
    );
    assert!(!blend.exists(), "no blend written");
}

#[test]
fn non_png_inspect_reports_mesh_kinds_and_rejects_unknown() {
    let s = Scratch::new("inspect");
    let spec = s.path("views.shape");
    fs::write(&spec, SPEC).unwrap();
    let spec_path = spec.to_str().unwrap().to_owned();

    for (ext, kind) in [("obj", "obj"), ("stl", "stl"), ("glb", "glb")] {
        let strip = s.path(&format!("strip-{ext}.png"));
        let strip_path = strip.to_str().unwrap().to_owned();
        let mesh = s.path(&format!("probe.{ext}"));
        let mesh_path = mesh.to_str().unwrap().to_owned();
        ok(
            &run(&[
                "--walsy-shape",
                &spec_path,
                &strip_path,
                "--walsy-export",
                &mesh_path,
            ]),
            ext,
        );
        let out = run(&["--walsy-inspect", &mesh_path]);
        ok(&out, ext);
        let readout = last_json(&out);
        assert_eq!(readout["ok"], true, "{ext}: {readout}");
        assert_eq!(readout["kind"], kind, "{ext}: {readout}");
        assert!(readout["vertices"].as_u64().unwrap_or(0) > 0, "{ext}: {readout}");
        assert!(
            readout["triangles"].as_u64().unwrap_or(0) > 0,
            "{ext}: {readout}"
        );
        assert!(readout["bytes"].as_u64().unwrap_or(0) > 0, "{ext}: {readout}");
    }

    let fake = s.path("fake.png");
    fs::write(&fake, b"not a png at all").unwrap();
    let fake_path = fake.to_str().unwrap().to_owned();
    let out = run(&["--walsy-inspect", &fake_path]);
    assert_eq!(out.status.code(), Some(1), "{}", combined(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("views_to_slices: Invalid PNG signature."),
        "stderr {stderr:?}"
    );

    let odd = s.path("mesh.xyz");
    fs::write(&odd, b"x").unwrap();
    let odd_path = odd.to_str().unwrap().to_owned();
    let out = run(&["--walsy-inspect", &odd_path]);
    assert_eq!(out.status.code(), Some(1), "{}", combined(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    let want = "views_to_slices: ERR: unknown mesh suffix .xyz; use obj, stl or glb";
    assert!(stderr.contains(want), "missing {want:?} in {stderr:?}");
}

#[test]
fn conflict_and_usage_errors_keep_exact_contracts() {
    let out = "out.png";

    let cases: [(&[&str], &str); 6] = [
        (
            &["--walsy-shape", "views.shape", "--walsy-compose", "apple", out],
            "argument --walsy-shape: conflicts with --walsy-compose",
        ),
        (
            &["--walsy-compose", "apple", "sheet.png", "out.png"],
            "unrecognized arguments: positional sheet with --walsy-compose (sheet.png)",
        ),
        (
            &["--walsy-inspect", "strip.png", "--walsy-strict"],
            "argument --walsy-inspect: conflicts with other arguments",
        ),
        (
            &["--walsy-view", "sheet.png", "out.png"],
            "argument --walsy-view: requires --walsy-preview",
        ),
        (
            &["--walsy-autopipeline", "apple"],
            "the following arguments are required: --walsy-autorun <dir>",
        ),
        (
            &["--walsy-compose", "nope", out],
            "argument --walsy-compose: invalid choice: 'nope'",
        ),
    ];
    for (args, needle) in cases {
        let out = run(args);
        let text = combined(&out);
        assert_eq!(
            out.status.code(),
            Some(2),
            "want exit 2 for {args:?}: {text}"
        );
        assert!(
            text.starts_with("usage: views_to_slices"),
            "usage first for {args:?}: {text}"
        );
        assert!(text.contains(needle), "missing {needle:?} in {text:?}");
    }

    // The binary also refuses a shape spec that is not a regular file.
    let s = Scratch::new("contracts");
    let dir = s.path("looks-like-a.shape");
    fs::create_dir_all(&dir).unwrap();
    let strip = s.path("out.png");
    let dir_path = dir.to_str().unwrap().to_owned();
    let strip_path = strip.to_str().unwrap().to_owned();
    let out = run(&["--walsy-shape", &dir_path, &strip_path]);
    assert_eq!(out.status.code(), Some(1), "{}", combined(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("views_to_slices: ERR: ") && stderr.contains("not a regular file"),
        "stderr {stderr:?}"
    );
    assert!(!strip.exists(), "no strip from a directory spec");
}

#[test]
fn help_lists_every_compose_preset_from_the_source() {
    let out = run(&["--help"]);
    ok(&out, "help");
    let text = String::from_utf8_lossy(&out.stdout);
    let stale = "{apple,banana,canta,fener,grape,koltuk,kule,orange,pear,sandalye,sword}";
    assert!(
        !text.contains(stale),
        "stale 11-name compose list still in help: {text}"
    );
    let expected = format!("{{{}}}", scripts_rs::compose::PRESETS.join(","));
    assert!(
        text.contains(&expected),
        "help missing preset list {expected:?}: {text}"
    );
    for preset in scripts_rs::compose::PRESETS {
        assert!(text.contains(preset), "help missing preset {preset:?}");
    }
}
