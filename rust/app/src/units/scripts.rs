//! Sheet reader and engine front end: flags in, image strips and viewers out.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{Cursor, Read};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Output};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use png::{ColorType, Decoder, Transformations};
use serde_json::{Value, json};

const NAME: &str = "views_to_slices";

const USAGE_TEMPLATE: &str = "usage: views_to_slices [-h] [--walsy-slices WALSY_SLICES]\n                        [--walsy-top-nose {auto,up,down}]\n                        [--walsy-side-nose {left,right}]\n                        [--walsy-order {auto,reading}]\n                        [--walsy-colours WALSY_COLOURS]\n                        [--walsy-compose {COMPOSE}]\n                        [--walsy-shape WALSY_SHAPE]\n                        [--walsy-autorun WALSY_AUTORUN]\n                        [--walsy-autopipeline PRESET]\n                        [--walsy-hd]\n                        [--walsy-shade WALSY_SHADE] [--walsy-round]\n                        [--walsy-dark-thresh WALSY_DARK_THRESH]\n                        [--walsy-bg-tol WALSY_BG_TOL]\n                        [--walsy-preview WALSY_PREVIEW]\n                        [--walsy-html WALSY_HTML]\n                        [--walsy-normals WALSY_NORMALS]\n                        [--walsy-emissive WALSY_EMISSIVE]\n                        [--walsy-spec WALSY_SPEC]\n                        [--walsy-frames WALSY_FRAMES]\n                        [--walsy-inspect WALSY_INSPECT]\n                        [--walsy-mesh WALSY_MESH]\n                        [--walsy-export WALSY_EXPORT]\n                        [--walsy-turntable WALSY_TURNTABLE]\n                        [--walsy-posterize WALSY_POSTERIZE]\n                        [--walsy-quantize WALSY_QUANTIZE]\n                        [--walsy-mm-per-px WALSY_MM_PER_PX]\n                        [--walsy-view] [--walsy-size WALSY_SIZE]\n                        [--walsy-svg WALSY_SVG]\n                        [--walsy-strict] [--walsy-verdict] [-V]\n                        sheet out\n";

const HELP_TEMPLATE: &str = "usage: views_to_slices [-h] [--walsy-slices WALSY_SLICES]\n                        [--walsy-top-nose {auto,up,down}]\n                        [--walsy-side-nose {left,right}]\n                        [--walsy-order {auto,reading}]\n                        [--walsy-colours WALSY_COLOURS]\n                        [--walsy-compose {COMPOSE}]\n                        [--walsy-shape WALSY_SHAPE]\n                        [--walsy-autorun WALSY_AUTORUN]\n                        [--walsy-autopipeline PRESET]\n                        [--walsy-hd]\n                        [--walsy-shade WALSY_SHADE] [--walsy-round]\n                        [--walsy-dark-thresh WALSY_DARK_THRESH]\n                        [--walsy-bg-tol WALSY_BG_TOL]\n                        [--walsy-preview WALSY_PREVIEW]\n                        [--walsy-html WALSY_HTML]\n                        [--walsy-normals WALSY_NORMALS]\n                        [--walsy-emissive WALSY_EMISSIVE]\n                        [--walsy-spec WALSY_SPEC]\n                        [--walsy-frames WALSY_FRAMES]\n                        [--walsy-inspect WALSY_INSPECT]\n                        [--walsy-mesh WALSY_MESH]\n                        [--walsy-export WALSY_EXPORT]\n                        [--walsy-turntable WALSY_TURNTABLE]\n                        [--walsy-posterize WALSY_POSTERIZE]\n                        [--walsy-quantize WALSY_QUANTIZE]\n                        [--walsy-mm-per-px WALSY_MM_PER_PX]\n                        [--walsy-view] [--walsy-size WALSY_SIZE]\n                        [--walsy-svg WALSY_SVG]\n                        [--walsy-strict] [--walsy-verdict] [-V]\n                        sheet out\n\nCarve four orthographic views into a horizontal slice strip.\n\npositional arguments:\n  sheet                 four-view sheet or an assembled four-view image\n  out                   output slice strip PNG (ground slice on the left)\n\noptions:\n  -h, --help            show this help message and exit\n  -V, --version         print the version and exit\n  --walsy-slices WALSY_SLICES\n                        slice count; 0 keeps native slices (default: auto)\n  --walsy-top-nose {auto,up,down}\n                        which end of the top view is the nose (default: auto)\n  --walsy-side-nose {left,right}\n                        which end of the side view is the nose (default: left)\n  --walsy-order {auto,reading}\n                        view order in the sheet (default: auto)\n  --walsy-colours WALSY_COLOURS\n                        palette size (default: 24)\n  --walsy-compose {COMPOSE}\n                        generate the named four-view sheet before carving\n  --walsy-shape WALSY_SHAPE\n                        draw the four-view sheet from a plain-text shape spec\n  --walsy-autorun WALSY_AUTORUN\n                        write slices.png, check.png and viewer.html into the directory\n  --walsy-autopipeline PRESET\n                        one-shot preset sheet, carve, preview+viewer render, two-angle\n                        render, negative control, cargo gate suite, HTML gesture\n                        harness (requires Chrome), lint check/verify and a timing report\n  --walsy-hd            render both autopipeline angles at 1440x1080 instead of 720x540\n                        (output size only; sheet and slice detail stay native)\n  --walsy-shade WALSY_SHADE\n                        depth shading amount (default: 0.2)\n  --walsy-round          round slice ends\n  --walsy-dark-thresh WALSY_DARK_THRESH\n                        dark outline threshold (default: 70)\n  --walsy-bg-tol WALSY_BG_TOL\n                        background tolerance (default: 28)\n  --walsy-preview WALSY_PREVIEW\n                        write an isometric preview PNG\n  --walsy-html WALSY_HTML\n                        write an interactive viewer\n  --walsy-normals WALSY_NORMALS\n                        write a normal-map PNG\n  --walsy-emissive WALSY_EMISSIVE\n                        write an emissive-mask PNG\n  --walsy-spec WALSY_SPEC\n                        write specs.json with the carved slice size and artifact paths\n  --walsy-frames WALSY_FRAMES\n                        also write <out>-frames.png: that many yaw steps on one shared\n                        baseline, 1..32\n  --walsy-inspect WALSY_INSPECT\n                        print a JSON readout of an existing PNG or OBJ/STL/GLB mesh (size,\n                        colours, coverage, sibling specs.json size) and exit\n  --walsy-mesh WALSY_MESH\n                        evaluate one JSON mesh3d spec (or '-' for stdin) and print one JSON\n                        object, then exit\n  --walsy-export WALSY_EXPORT\n                        write the carved volume as .obj/.stl/.glb/.3mf/.step mesh\n  --walsy-turntable WALSY_TURNTABLE\n                        write the seven-frame turntable sheet for the carved volume\n  --walsy-posterize WALSY_POSTERIZE\n                        snap RGB to 2..255 levels per channel before writing artifacts\n  --walsy-quantize WALSY_QUANTIZE\n                        share one 1..256 colour palette across every slice\n  --walsy-strict        exit 3 when the carve is degenerate, a slice is 1px thin, or the\n                        four views disagree below 0.6\n  --walsy-verdict       print one line of JSON with the carve verdict\n  --walsy-mm-per-px WALSY_MM_PER_PX\n                        real-world size of one generated pixel, in millimetres, at the\n                        sheet's native resolution (default: 1.0)\n  --walsy-view          write check.png as a four-up sheet (top, side, front, back on\n                        one 2x2 page) instead of the isometric preview; needs\n                        --walsy-preview or --walsy-autorun\n  --walsy-size WALSY_SIZE\n                        four-up cell edge in pixels, 64..2048 (default: 512)\n  --walsy-svg WALSY_SVG\n                        write the four carved views as one hand-built SVG\n";


fn compose_choices() -> String {
    format!("{{{}}}", scripts_rs::compose::PRESETS.join(","))
}

fn usage() -> String {
    USAGE_TEMPLATE.replace("{COMPOSE}", &compose_choices())
}

fn help() -> String {
    HELP_TEMPLATE.replace("{COMPOSE}", &compose_choices())
}

const MAX_DIM: usize = 10_000;
// Decoded-pixel budget: a 405 KB PNG can still expand to a 10000x10000 RGBA buffer.
const MAX_PIXELS: usize = 1 << 25;
// shortcut: sheet resizing is O(slices^2); 128 covers documented dense strips, add a faster engine before raising.
const MAX_SLICES: i64 = 128;

// Long option names; a unique prefix is accepted, as with argparse.
const OPTIONS: &[(&str, &str)] = &[
    ("--help", ""),
    ("--walsy-slices", "WALSY_SLICES"),
    ("--walsy-top-nose", "{auto,up,down}"),
    ("--walsy-side-nose", "{left,right}"),
    ("--walsy-order", "{auto,reading}"),
    ("--walsy-colours", "WALSY_COLOURS"),
    ("--walsy-compose", "{COMPOSE}"),
    ("--walsy-shape", "WALSY_SHAPE"),
    ("--walsy-autorun", "WALSY_AUTORUN"),
    ("--walsy-autopipeline", "PRESET"),
    ("--walsy-hd", ""),
    ("--walsy-shade", "WALSY_SHADE"),
    ("--walsy-round", ""),
    ("--walsy-dark-thresh", "WALSY_DARK_THRESH"),
    ("--walsy-bg-tol", "WALSY_BG_TOL"),
    ("--walsy-preview", "WALSY_PREVIEW"),
    ("--walsy-html", "WALSY_HTML"),
    ("--walsy-normals", "WALSY_NORMALS"),
    ("--walsy-emissive", "WALSY_EMISSIVE"),
    ("--walsy-spec", "WALSY_SPEC"),
    ("--walsy-frames", "WALSY_FRAMES"),
    ("--walsy-inspect", "WALSY_INSPECT"),
    ("--walsy-mesh", "WALSY_MESH"),
    ("--walsy-export", "WALSY_EXPORT"),

    ("--walsy-turntable", "WALSY_TURNTABLE"),
    ("--walsy-posterize", "WALSY_POSTERIZE"),
    ("--walsy-quantize", "WALSY_QUANTIZE"),
    ("--walsy-strict", ""),
    ("--walsy-verdict", ""),
    ("--walsy-mm-per-px", "WALSY_MM_PER_PX"),
    ("--walsy-view", ""),
    ("--walsy-size", "WALSY_SIZE"),
    ("--walsy-svg", "WALSY_SVG"),
    ("--version", ""),
];

#[derive(Default)]
struct Options {
    sheet: String,
    out: String,
    compose: Option<String>,
    shape: Option<String>,
    autorun: Option<String>,
    autopipeline: Option<String>,
    hd: bool,
    explicit: Vec<&'static str>,
    slices: Option<i64>,
    top_nose: String,
    side_nose: String,
    order: String,
    colours: i64,
    shade: f64,
    rounded: bool,
    dark_thresh: i64,
    bg_tol: i64,
    preview: Option<String>,
    html: Option<String>,
    normals: Option<String>,
    emissive: Option<String>,
    spec: Option<String>,
    frames: Option<usize>,
    inspect: Option<String>,
    mesh: Option<String>,
    export: Option<String>,
    turntable: Option<String>,
    posterize: Option<u8>,
    quantize: Option<i64>,
    strict: bool,
    verdict: bool,
    mm_per_px: f64,
    four_up: bool,
    size: usize,
    svg: Option<String>,
    // Set when the line only asks for text (version, grammar) and must exit 0.
    print: Option<String>,
}

fn fail(message: &str) -> ExitCode {
    eprint!("{}", usage());
    eprintln!("{NAME}: error: {message}");
    ExitCode::from(2)
}

fn one_of(flag: &str, value: &str, allowed: &[&str]) -> Result<(), String> {
    if allowed.contains(&value) {
        return Ok(());
    }
    let list = allowed
        .iter()
        .map(|v| format!("'{v}'"))
        .collect::<Vec<_>>()
        .join(", ");
    Err(format!(
        "argument {flag}: invalid choice: '{value}' (choose from {list})"
    ))
}

fn int_range(flag: &str, value: &str, min: i64, max: i64) -> Result<i64, String> {
    let n: i64 = value
        .parse()
        .map_err(|_| format!("argument {flag}: invalid int value: '{value}'"))?;
    if !(min..=max).contains(&n) {
        return Err(format!("argument {flag}: out of range: '{value}' ({min}..{max})"));
    }
    Ok(n)
}

fn resolve_flag(word: &str) -> Result<&'static str, String> {
    let all = || OPTIONS.iter();
    // A bare `--sli` is shorthand for `--walsy-slices`; `--he` means `--help`.
    if let Some((name, _)) = OPTIONS.iter().find(|(name, _)| *name == word) {
        return Ok(name);
    }
    let short = word.strip_prefix("--").unwrap_or("");
    if short.is_empty() {
        return Err(format!("unrecognized arguments: {word}"));
    }
    let expanded = format!("--walsy-{short}");
    let matches: Vec<&str> = all()
        .filter(|(name, _)| name.starts_with(word) || name.starts_with(&expanded))
        .map(|(name, _)| *name)
        .collect();
    if matches.is_empty() {
        return Err(format!("unrecognized arguments: {word}"));
    }
    match matches.as_slice() {
        [only] => Ok(only),
        _ => Err(format!(
            "ambiguous option: {word} could match {}",
            matches.join(", ")
        )),
    }
}

// None means help was requested.
fn parse(raw: &[&OsString]) -> Result<Option<Options>, String> {
    let mut o = Options {
        top_nose: "auto".into(),
        side_nose: "left".into(),
        order: "auto".into(),
        colours: 24,
        shade: 0.2,
        dark_thresh: 70,
        bg_tol: 28,
        mm_per_px: 1.0,
        size: 512,
        ..Options::default()
    };
    let mut positional = Vec::new();
    let mut literal = false;
    let mut i = 0;
    while i < raw.len() {
        let word = raw[i].to_string_lossy().into_owned();
        if literal {
            positional.push(word);
            i += 1;
            continue;
        }
        if word == "--" {
            literal = true;
            i += 1;
            continue;
        }
        if word == "-h" {
            return Ok(None);
        }
        // Version answers before any mode runs so it works from an installed
        // skill tree with no checkout nearby.
        if word == "--version" || word == "-V" {
            o.print = Some(format!("{NAME} {}", env!("CARGO_PKG_VERSION")));
            return Ok(Some(o));
        }
        if !word.starts_with("--") {
            positional.push(word);
            i += 1;
            continue;
        }
        let (spelling, inline) = match word.split_once('=') {
            Some((a, b)) => (a, Some(b.to_owned())),
            None => (word.as_str(), None),
        };
        let flag = resolve_flag(spelling)?;
        o.explicit.push(flag);
        if flag == "--help" {
            if inline.is_some() {
                return Err(format!("argument {flag}: ignored explicit argument"));
            }
            return Ok(None);
        }
        let value = if OPTIONS.iter().find(|(name, _)| *name == flag).unwrap().1.is_empty() {
            if inline.is_some() {
                return Err(format!(
                    "argument {flag}: ignored explicit argument '{}'",
                    inline.unwrap_or_default()
                ));
            }
            if flag == "--walsy-round" {
                o.rounded = true;
            }
            if flag == "--walsy-verdict" {
                o.verdict = true;
            }
            if flag == "--walsy-strict" {
                o.strict = true;
            }
            if flag == "--walsy-view" {
                o.four_up = true;
            }
            if flag == "--walsy-hd" {
                o.hd = true;
            }
            i += 1;
            continue;
        } else {
            match inline {
                Some(v) => v,
                None => {
                    i += 1;
                    let v = raw
                        .get(i)
                        .map(|v| v.to_string_lossy().into_owned())
                        .ok_or_else(|| format!("argument {flag}: expected one argument"))?;
                    // A known flag is not a path: `--walsy-spec --walsy-html` used
                    // to swallow the next flag as a filename and drop both silently.
                    if resolve_flag(&v).is_ok() {
                        return Err(format!("argument {flag}: expected one argument"));
                    }
                    v
                }
            }
        };
        match flag {
            "--walsy-compose" => {
                one_of(flag, &value, scripts_rs::compose::PRESETS)?;
                o.compose = Some(value);
            }
            "--walsy-shape" => o.shape = Some(value),
            "--walsy-spec" => o.spec = Some(value),
            "--walsy-autorun" => o.autorun = Some(value),
            "--walsy-autopipeline" => {
                one_of(flag, &value, scripts_rs::compose::PRESETS)?;
                o.autopipeline = Some(value.clone());
                o.compose = Some(value);
            }
            "--walsy-slices" => {
                let n: i64 = value
                    .parse()
                    .map_err(|_| format!("argument {flag}: invalid int value: '{value}'"))?;
                if !(0..=MAX_SLICES).contains(&n) {
                    return Err(format!(
                        "argument {flag}: out of range: '{value}' (max {MAX_SLICES})"
                    ));
                }
                o.slices = Some(n);
            }
            "--walsy-top-nose" => {
                one_of(flag, &value, &["auto", "up", "down"])?;
                o.top_nose = value;
            }
            "--walsy-side-nose" => {
                one_of(flag, &value, &["left", "right"])?;
                o.side_nose = value;
            }
            "--walsy-order" => {
                one_of(flag, &value, &["auto", "reading"])?;
                o.order = value;
            }
            "--walsy-colours" => o.colours = int_range(flag, &value, 0, 256)?,
            "--walsy-shade" => {
                let n: f64 = value
                    .parse()
                    .map_err(|_| format!("argument {flag}: invalid float value: '{value}'"))?;
                if !n.is_finite() || !(0.0..=1.0).contains(&n) {
                    return Err(format!("argument {flag}: out of range: '{value}' (0.0..1.0)"));
                }
                o.shade = n;
            }
            "--walsy-dark-thresh" => o.dark_thresh = int_range(flag, &value, 0, 255)?,
            "--walsy-bg-tol" => o.bg_tol = int_range(flag, &value, 0, 255)?,
            "--walsy-preview" => o.preview = Some(value),
            "--walsy-html" => o.html = Some(value),
            "--walsy-normals" => o.normals = Some(value),
            "--walsy-emissive" => o.emissive = Some(value),
            "--walsy-frames" => {
                let n: usize = value
                    .parse()
                    .map_err(|_| format!("argument {flag}: invalid int value: '{value}'"))?;
                if !(1..=32).contains(&n) {
                    return Err(format!("argument {flag}: out of range: '{value}' (1..32)"));
                }
                o.frames = Some(n);
            }
            "--walsy-inspect" => o.inspect = Some(value),
            "--walsy-mesh" => o.mesh = Some(value),
            "--walsy-export" => o.export = Some(value),
            "--walsy-turntable" => o.turntable = Some(value),
            "--walsy-posterize" => o.posterize = Some(int_range(flag, &value, 2, 255)? as u8),
            "--walsy-quantize" => o.quantize = Some(int_range(flag, &value, 1, 256)?),
            "--walsy-mm-per-px" => {
                let n: f64 = value
                    .parse()
                    .map_err(|_| format!("argument {flag}: invalid float value: '{value}'"))?;
                if !n.is_finite() || n <= 0.0 {
                    return Err(format!("argument {flag}: out of range: '{value}' (0.0..)"));
                }
                o.mm_per_px = n;
            }
            "--walsy-size" => o.size = int_range(flag, &value, 64, 2048)? as usize,
            "--walsy-svg" => o.svg = Some(value),
            _ => return Err(format!("unrecognized arguments: {word}")),
        }
        i += 1;
    }
    if o.inspect.is_some() {
        // inspect reads one PNG and exits; anything else on the line would
        // otherwise be dropped without a word.
        if o.explicit.iter().any(|flag| *flag != "--walsy-inspect") || !positional.is_empty() {
            return Err("argument --walsy-inspect: conflicts with other arguments".into());
        }
        return Ok(Some(o));
    }
    if o.mesh.is_some() {
        if o.explicit.iter().any(|flag| *flag != "--walsy-mesh") || !positional.is_empty() {
            return Err("argument --walsy-mesh: conflicts with other arguments".into());
        }
        return Ok(Some(o));
    }
    if o.shape.is_some() && o.compose.is_some() {
        return Err("argument --walsy-shape: conflicts with --walsy-compose".into());
    }
    if o.autopipeline.is_some() && o.autorun.is_none() {
        return Err("the following arguments are required: --walsy-autorun <dir>".into());
    }
    if let Some(preset) = o.autopipeline.as_deref()
        && o.explicit.contains(&"--walsy-compose")
        && o.compose.as_deref() != Some(preset)
    {
        return Err("argument --walsy-compose: conflicts with --walsy-autopipeline preset".into());
    }
    let autorun_path = |name: &str| {
        o.autorun
            .as_ref()
            .map(|dir| Path::new(dir).join(name).to_string_lossy().into_owned())
    };
    if o.autopipeline.is_some() {
        // The timed run delivers the 3D artifact set from the same carve.
        if o.normals.is_none() {
            o.normals = autorun_path("normals.png");
        }
        if o.emissive.is_none() {
            o.emissive = autorun_path("emissive.png");
        }
        if o.export.is_none() {
            o.export = autorun_path("model.glb");
        }
        if o.turntable.is_none() {
            o.turntable = autorun_path("turntable.png");
        }
    }
    let auto_out = autorun_path("slices.png");
    if let Some(path) = autorun_path("check.png")
        && !o.explicit.contains(&"--walsy-preview")
    {
        o.preview = Some(path);
    }
    if let Some(path) = autorun_path("viewer.html")
        && !o.explicit.contains(&"--walsy-html")
    {
        o.html = Some(path);
    }
    // Autorun above may be the thing that supplies the preview check.png, so the
    // requirement is judged only after that derivation.
    if o.four_up && o.preview.is_none() {
        return Err("argument --walsy-view: requires --walsy-preview".into());
    }
    // A preset sheet and a shape spec both replace the positional sheet argument.
    let product_sheet = o.compose.is_some() || o.shape.is_some();
    if positional.is_empty() {
        if let Some(out) = auto_out {
            if product_sheet {
                o.sheet = "-".into();
                o.out = out;
                return Ok(Some(o));
            }
            return Err("the following arguments are required: sheet".into());
        }
        return Err(if product_sheet {
            "the following arguments are required: out".into()
        } else {
            "the following arguments are required: sheet, out".into()
        });
    }
    if positional.len() == 1 {
        if product_sheet {
            if auto_out.is_some() {
                return Err("unrecognized arguments: positional out with --walsy-autorun".into());
            }
            o.sheet = "-".into();
            o.out = positional.remove(0);
            return Ok(Some(o));
        }
        if let Some(out) = auto_out {
            o.sheet = positional.remove(0);
            o.out = out;
            return Ok(Some(o));
        }
        return Err("the following arguments are required: out".into());
    }
    if positional.len() > 2 {
        return Err(format!(
            "unrecognized arguments: {}",
            positional[2..].join(" ")
        ));
    }
    if product_sheet {
        return Err(format!(
            "unrecognized arguments: positional sheet with --walsy-compose ({})",
            positional[0]
        ));
    }
    o.sheet = positional.remove(0);
    o.out = positional.remove(0);
    Ok(Some(o))
}

fn check_dims(w: usize, h: usize) -> Result<usize, String> {
    // Platform-trap guard: huge dimensions would overflow buffers or exhaust memory.
    if w == 0 || h == 0 {
        return Err("bad image size".into());
    }
    if w > MAX_DIM || h > MAX_DIM {
        return Err("image too large".into());
    }
    let count = w.checked_mul(h).ok_or_else(|| "image too large".to_string())?;
    if count > MAX_PIXELS {
        return Err("image too large".into());
    }
    Ok(count)
}

fn next_token(bytes: &[u8], at: &mut usize) -> Result<Vec<u8>, String> {
    loop {
        while *at < bytes.len() && bytes[*at].is_ascii_whitespace() {
            *at += 1;
        }
        if *at >= bytes.len() {
            return Err("bad PPM".into());
        }
        if bytes[*at] == b'#' {
            while *at < bytes.len() && bytes[*at] != b'\n' {
                *at += 1;
            }
            continue;
        }
        break;
    }
    let start = *at;
    while *at < bytes.len() && !bytes[*at].is_ascii_whitespace() {
        *at += 1;
    }
    Ok(bytes[start..*at].to_vec())
}

fn token_number(token: &[u8]) -> Result<u64, String> {
    let text = std::str::from_utf8(token).map_err(|_| "bad PPM")?;
    text.parse::<u64>().map_err(|_| "bad PPM".into())
}

fn ppm_head(bytes: &[u8]) -> Result<(usize, usize, u64, usize, usize), String> {
    let mut at = 0;
    let magic = next_token(bytes, &mut at)?;
    if magic != b"P3" && magic != b"P6" {
        return Err("bad PPM".into());
    }
    let w = usize::try_from(token_number(&next_token(bytes, &mut at)?)?)
        .map_err(|_| "bad PPM")?;
    let h = usize::try_from(token_number(&next_token(bytes, &mut at)?)?)
        .map_err(|_| "bad PPM")?;
    let max = token_number(&next_token(bytes, &mut at)?)?;
    if max == 0 || max > 255 {
        return Err("bad PPM".into());
    }
    if bytes.get(at) == Some(&b'\r') && bytes.get(at + 1) == Some(&b'\n') {
        at += 2;
    } else if bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    } else {
        return Err("bad PPM".into());
    }
    let count = check_dims(w, h)?;
    Ok((w, h, max, at, count))
}

fn rescale(v: u8, max: u64) -> u8 {
    if max == 255 {
        return v;
    }
    ((u32::from(v) * 255 / max as u32).clamp(0, 255)) as u8
}

fn ppm_ascii(bytes: &[u8]) -> Result<(usize, usize, Vec<[u8; 4]>), String> {
    let (w, h, max, mut at, count) = ppm_head(bytes)?;
    let mut px = Vec::with_capacity(count);
    for _ in 0..count {
        let mut rgba = [0u8; 4];
        for channel in rgba.iter_mut().take(3) {
            let value = token_number(&next_token(bytes, &mut at)?)?;
            *channel = rescale(u8::try_from(value).map_err(|_| "bad PPM")?, max);
        }
        rgba[3] = 255;
        px.push(rgba);
    }
    Ok((w, h, px))
}

fn ppm_binary(bytes: &[u8]) -> Result<(usize, usize, Vec<[u8; 4]>), String> {
    let (w, h, max, mut at, count) = ppm_head(bytes)?;
    let mut px = Vec::with_capacity(count);
    for _ in 0..count {
        let mut rgba = [0u8; 4];
        for channel in rgba.iter_mut().take(3) {
            let value = *bytes.get(at).ok_or("bad PPM")?;
            at += 1;
            *channel = rescale(value, max);
        }
        rgba[3] = 255;
        px.push(rgba);
    }
    Ok((w, h, px))
}

fn at_byte(buf: &[u8], at: usize) -> Result<u8, String> {
    buf.get(at)
        .copied()
        .ok_or_else(|| "bad PNG".into())
}

// Returns the decoded scanlines and their layout untouched: callers read pixels
// through `rgba_at`, so a stats-only pass never materialises an RGBA copy.
fn decode_png(bytes: &[u8]) -> Result<(usize, usize, Vec<u8>, png::OutputInfo), String> {
    let mut decoder = Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let (w, h) = {
        let info = reader.info();
        (info.width as usize, info.height as usize)
    };
    check_dims(w, h)?;
    let size = reader.output_buffer_size().ok_or("bad PNG size")?;
    let mut buf = vec![0; size];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    Ok((w, h, buf, info))
}

fn rgba_at(buf: &[u8], info: &png::OutputInfo, index: usize) -> Result<[u8; 4], String> {
    let at = index * info.color_type.samples();
    Ok(match info.color_type {
        ColorType::Rgba => [
            at_byte(buf, at)?,
            at_byte(buf, at + 1)?,
            at_byte(buf, at + 2)?,
            at_byte(buf, at + 3)?,
        ],
        ColorType::Rgb => [
            at_byte(buf, at)?,
            at_byte(buf, at + 1)?,
            at_byte(buf, at + 2)?,
            255,
        ],
        ColorType::GrayscaleAlpha => {
            let g = at_byte(buf, at)?;
            [g, g, g, at_byte(buf, at + 1)?]
        }
        ColorType::Grayscale => {
            let g = at_byte(buf, at)?;
            [g, g, g, 255]
        }
        ColorType::Indexed => return Err("palette not expanded".into()),
    })
}

// shortcut: macOS-only raster conversion; add a cross-platform decoder when other hosts matter.
fn raster_to_png(path: &str) -> Result<Vec<u8>, String> {
    // Reserve a unique temp path with create_new so a pre-existing
    // symlink/file cannot steer sips; retry on collisions, clean up on error.
    use std::fs::OpenOptions;
    use std::io::ErrorKind;
    let mut attempts = 0u32;
    let temp = loop {
        attempts += 1;
        if attempts > 100 {
            return Err("cannot create temp file".into());
        }
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let candidate = std::env::temp_dir().join(format!(
            "walsy-{}-{}-{}.png",
            std::process::id(),
            nanos,
            attempts
        ));
        match OpenOptions::new().write(true).create_new(true).open(&candidate) {
            Ok(_) => break candidate,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("cannot create temp file: {e}")),
        }
    };
    let output = Command::new("sips")
        .arg("-s")
        .arg("format")
        .arg("png")
        .arg(path)
        .arg("--out")
        .arg(&temp)
        .output()
        .map_err(|e| format!("cannot convert {path} to PNG: {e}"))?;
    let png = if output.status.success() {
        // Reopen without following symlinks; remove on any error below.
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = OpenOptions::new()
            .read(true)
            .custom_flags(0x100) // O_NOFOLLOW on macOS
            .open(&temp)
            .map_err(|e| format!("cannot read converted image: {e}"))?;
        let mut buf = Vec::new();
        std::io::Read::read_to_end(&mut file, &mut buf)
            .map_err(|e| format!("cannot read converted image: {e}"))?;
        Ok(buf)
    } else {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(format!(
            "cannot convert {path} to PNG: {}",
            if detail.is_empty() {
                "unsupported image format".into()
            } else {
                detail
            }
        ))
    };
    let _ = fs::remove_file(&temp);
    png
}

fn rows_from(
    w: usize,
    h: usize,
    get: impl Fn(usize) -> Result<[u8; 4], String>,
) -> Result<Value, String> {
    let mut rows = Vec::with_capacity(h);
    for y in 0..h {
        let mut row = Vec::with_capacity(w);
        for x in 0..w {
            let px = get(y * w + x)?;
            row.push(Value::Array(px.iter().map(|v| json!(v)).collect()));
        }
        rows.push(Value::Array(row));
    }
    Ok(Value::Array(rows))
}

// A sheet or strip is a few MB; opening it as a regular file keeps a device or
// FIFO from streaming forever, and the read is capped in case it grows.
const MAX_IMAGE_BYTES: u64 = 64 << 20;

fn read_capped(path: &str) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let meta = file.metadata().map_err(|e| format!("{path}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{path}: not a regular file"));
    }
    if meta.len() > MAX_IMAGE_BYTES {
        return Err(format!("{path}: file too large"));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{path}: {e}"))?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(format!("{path}: file too large"));
    }
    Ok(bytes)
}

fn load_image(path: &str) -> Result<Value, String> {
    let bytes = read_capped(path)?;
    if bytes.starts_with(b"P3") && bytes.get(2).is_some_and(u8::is_ascii_whitespace) {
        let (w, h, px) = ppm_ascii(&bytes)?;
        rows_from(w, h, |i| {
            px.get(i)
                .copied()
                .ok_or_else(|| "bad image size".to_owned())
        })
    } else if bytes.starts_with(b"P6") && bytes.get(2).is_some_and(u8::is_ascii_whitespace) {
        let (w, h, px) = ppm_binary(&bytes)?;
        rows_from(w, h, |i| {
            px.get(i)
                .copied()
                .ok_or_else(|| "bad image size".to_owned())
        })
    } else {
        let png = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            bytes
        } else {
            raster_to_png(path)?
        };
        let (w, h, buf, info) = decode_png(&png)?;
        rows_from(w, h, |i| rgba_at(&buf, &info, i))
    }
}

fn write_image(path: &str, w: usize, h: usize, pixels: &[[u8; 4]]) -> Result<(), String> {
    fs::write(path, scripts_rs::engine::png_bytes(w, h, pixels)).map_err(|e| e.to_string())
}

// The generated sheet is staged beside its destination so a strict refusal
// never replaces a sheet the caller already has; Drop removes an uncommitted
// stage.
struct StagedPng {
    tmp: PathBuf,
    dest: String,
}

impl StagedPng {
    fn commit(self) -> Result<(), String> {
        fs::rename(&self.tmp, &self.dest).map_err(|e| format!("{}: {e}", self.dest))
    }
}

impl Drop for StagedPng {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.tmp);
    }
}

// Written only when --walsy-spec is set; the sheet holds all four views.
fn stage_spec_sheet(
    o: &Options,
    w: usize,
    h: usize,
    pixels: &[[u8; 4]],
) -> Result<Option<StagedPng>, String> {
    if o.spec.is_none() {
        return Ok(None);
    }
    let dest = beside(&o.out, "-sheet", "png");
    ensure_parent(&dest)?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = format!("{dest}.{}.{nanos}.tmp", std::process::id());
    fs::write(&tmp, scripts_rs::engine::png_bytes(w, h, pixels))
        .map_err(|e| format!("{tmp}: {e}"))?;
    Ok(Some(StagedPng {
        tmp: PathBuf::from(tmp),
        dest,
    }))
}

fn beside(path: &str, suffix: &str, ext: &str) -> String {
    let file = Path::new(path);
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = Path::new(&name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or(name);
    file.with_file_name(format!("{stem}{suffix}.{ext}"))
        .to_string_lossy()
        .into_owned()
}

// The drawn sheet a carve writes beside the strip, when one is written at all.
fn sheet_path(o: &Options) -> Option<String> {
    (o.spec.is_some() && (o.shape.is_some() || o.compose.is_some()))
        .then(|| beside(&o.out, "-sheet", "png"))
}

fn png_dims(path: &str) -> Option<(usize, usize)> {
    let mut head = [0u8; 24];
    fs::File::open(path).ok()?.read_exact(&mut head).ok()?;
    if head[..8] != *b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let w = u32::from_be_bytes(head[16..20].try_into().ok()?) as usize;
    let h = u32::from_be_bytes(head[20..24].try_into().ok()?) as usize;
    (w > 0 && h > 0).then_some((w, h))
}

fn sheet_value(w: usize, h: usize, pixels: &[[u8; 4]]) -> Value {
    Value::Array(
        (0..h)
            .map(|y| {
                Value::Array(
                    (0..w)
                        .map(|x| {
                            let px = pixels[y * w + x];
                            Value::Array(px.iter().map(|v| json!(v)).collect())
                        })
                        .collect(),
                )
            })
            .collect(),
    )
}

fn px_byte(px: &[Value], at: usize) -> Result<u8, String> {
    px.get(at)
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok())
        .ok_or_else(|| "bad volume".into())
}

fn flatten(volume: &Value) -> Result<(usize, usize, Vec<[u8; 4]>), String> {
    let planes = volume.as_array().ok_or("bad volume")?;
    let rows = planes
        .first()
        .and_then(Value::as_array)
        .ok_or("bad volume")?;
    let (z, h, w) = (
        planes.len(),
        rows.len(),
        rows.first().and_then(Value::as_array).map_or(0, Vec::len),
    );
    let count = z
        .checked_mul(h)
        .and_then(|n| n.checked_mul(w))
        .ok_or("bad volume")?;
    let mut pixels = Vec::with_capacity(count);
    for y in 0..h {
        for plane in planes {
            let cols = plane.as_array().ok_or("bad volume")?;
            let row = cols.get(y).and_then(Value::as_array).ok_or("bad volume")?;
            if row.len() != w {
                return Err("bad volume".into());
            }
            for x in 0..w {
                let px = row.get(x).and_then(Value::as_array).ok_or("bad volume")?;
                pixels.push([
                    px_byte(px, 0)?,
                    px_byte(px, 1)?,
                    px_byte(px, 2)?,
                    px_byte(px, 3)?,
                ]);
            }
        }
    }
    Ok((z * w, h, pixels))
}

fn ensure_parent(path: &str) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    Ok(())
}

// Fraction of the shared axis covered by opaque pixels: start, end and fill
// ratio. Comparing extents instead of raw pixel sizes keeps long thin solids
// honest without penalising their anisotropic panels.
fn view_profile(view: &Value, along_rows: bool) -> Option<Vec<Option<f64>>> {
    let rows = view.as_array()?;
    let row_count = rows.len();
    let col_count = rows.first()?.as_array()?.len();
    let cells = if along_rows { col_count } else { row_count };
    let line_len = if along_rows { row_count } else { col_count };
    if cells == 0 || line_len == 0 {
        return None;
    }
    let mut first = None;
    let mut last = None;
    let mut covered = 0.0;
    for outer in 0..line_len {
        let mut opaque = false;
        for inner in 0..cells {
            let (row, col) = if along_rows { (outer, inner) } else { (inner, outer) };
            if rows.get(row)?.get(col)?.get(3)?.as_u64()? >= 128 {
                opaque = true;
                break;
            }
        }
        if opaque {
            first.get_or_insert(outer as f64);
            last = Some(outer as f64);
            covered += 1.0;
        }
    }
    let (Some(first), Some(last)) = (first, last) else {
        return Some(vec![None, None, None]);
    };
    let len = line_len as f64;
    Some(vec![
        Some(first / len),
        Some((last + 1.0) / len),
        Some(covered / len),
    ])
}

fn profile_similarity(a: &[Option<f64>], b: &[Option<f64>]) -> f64 {
    let (mut error, mut n) = (0.0_f64, 0.0_f64);
    for (a, b) in a.iter().zip(b) {
        match (a, b) {
            (None, None) => {}
            (Some(a), None) => { error += a.abs(); n += 1.0; }
            (None, Some(b)) => { error += b.abs(); n += 1.0; }
            (Some(a), Some(b)) => { error += (a - b).abs(); n += 1.0; }
        }
    }
    if n == 0.0 { 1.0 } else { 1.0 - error / n }
}

// The four views do not share pixel dimensions: top/side share length, top/front
// share width, and side/front share depth. Compare silhouettes along those
// shared axes instead of raw sizes — a long banana has different-sized panels
// but still describes one solid.
fn view_agreement(views: &Value) -> f64 {
    let Some(views) = views.as_array() else {
        return 0.0;
    };
    let (Some(top), Some(side)) = (views.first(), views.get(1)) else {
        return 0.0;
    };
    let mut scores = Vec::new();
    let mut compare = |a: Option<Vec<Option<f64>>>, b: Option<Vec<Option<f64>>>| {
        if let (Some(a), Some(b)) = (a, b) {
            scores.push(profile_similarity(&a, &b));
        }
    };
    // Shared axes: top rows are depth, side cols are depth; top cols and
    // front/back cols are width; side rows and front/back rows are height.
    compare(view_profile(top, true), view_profile(side, false));
    for other in views.iter().skip(2) {
        compare(view_profile(top, false), view_profile(other, false));
        compare(view_profile(side, true), view_profile(other, true));
    }
    if scores.is_empty() {
        return 0.0;
    }
    let worst = scores.iter().copied().fold(1.0_f64, f64::min);
    (worst * 1000.0).round() / 1000.0
}

// Visible pixels and distinct RGB colours in one pass over the scanlines. A 2 MB
// bitmask over the 24-bit colour space keeps memory constant on any input size.
fn stats(w: usize, h: usize, buf: &[u8], info: &png::OutputInfo) -> Result<(usize, usize), String> {
    let pixels = w.checked_mul(h).ok_or("bad image size")?;
    let mut seen = vec![0u8; 1 << 21];
    let mut visible = 0usize;
    for i in 0..pixels {
        let p = rgba_at(buf, info, i)?;
        if p[3] > 0 {
            visible += 1;
            let idx = (usize::from(p[0]) << 16) | (usize::from(p[1]) << 8) | usize::from(p[2]);
            seen[idx >> 3] |= 1 << (idx & 7);
        }
    }
    let colours: usize = seen.iter().map(|b| b.count_ones() as usize).sum();
    Ok((visible, colours))
}

// A specs.json beside a strip is untrusted text: accept its sliceWidth only
// when it names this exact strip and its recorded dimensions match the PNG.
fn spec_slice_width(spec: Option<&Path>, path: &str, w: usize, h: usize) -> Option<usize> {
    let spec = spec?;
    let text = fs::read_to_string(spec).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let strip = Path::new(value["strip"].as_str()?);
    let strip = if strip.is_absolute() {
        strip.to_owned()
    } else {
        spec.parent().unwrap_or_else(|| Path::new("")).join(strip)
    };
    let (Ok(strip), Ok(here)) = (fs::canonicalize(strip), fs::canonicalize(path)) else {
        return None;
    };
    if strip != here {
        return None;
    }
    let slices = usize::try_from(value["slices"].as_u64()?).ok()?;
    let slice_w = usize::try_from(value["sliceWidth"].as_u64()?).ok()?;
    let slice_h = usize::try_from(value["sliceHeight"].as_u64()?).ok()?;
    (slices >= 2 && slice_w > 0 && slice_h == h && slices * slice_w == w).then_some(slice_w)
}

// Without a spec that vouches for itself, the most repeated inked-run width is
// the slice width the pixels actually show.
fn run_slice_width(runs: &[(usize, usize)]) -> usize {
    let mut widths: Vec<usize> = runs
        .iter()
        .filter(|(_, op)| *op == 1)
        .map(|(n, _)| *n)
        .collect();
    widths.sort_unstable();
    let mut best = (0usize, 0usize); // (repeats, width)
    let mut i = 0;
    while i < widths.len() {
        let mut j = i + 1;
        while j < widths.len() && widths[j] == widths[i] {
            j += 1;
        }
        if j - i > best.0 || (j - i == best.0 && widths[i] > best.1) {
            best = (j - i, widths[i]);
        }
        i = j;
    }
    best.1
}

fn inspect(path: &str) -> Result<(), String> {
    let bytes = read_capped(path)?;
    let (w, h, buf, info) = decode_png(&bytes)?;
    let (visible, colours) = stats(w, h, &buf, &info)?;
    let total = (w * h).max(1) as f64;
    let coverage = (visible as f64 / total * 1000.0).round() / 1000.0;
    // Per-column measurement: a strip is slices side by side, so an empty
    // column is a gap between them and an inked run one column wide is a 1px
    // sliver that will blink as the stack turns.
    let mut inked = vec![false; w];
    for row in 0..h {
        for (col, cell) in inked.iter_mut().enumerate() {
            if !*cell {
                *cell = rgba_at(&buf, &info, row * w + col)?[3] > 0;
            }
        }
    }
    let mut runs: Vec<(usize, usize)> = Vec::new(); // (width, inked as 0/1)
    let mut x = 0;
    while x < w {
        let op = inked[x];
        let mut end = x + 1;
        while end < w && inked[end] == op {
            end += 1;
        }
        runs.push((end - x, u8::from(op) as usize));
        x = end;
    }
    let gap = runs
        .iter()
        .filter(|(_, op)| *op == 0)
        .map(|(n, _)| *n)
        .max()
        .unwrap_or(0);
    let thin = runs.iter().filter(|(n, op)| *op == 1 && *n == 1).count();
    let slices = runs.iter().filter(|(_, op)| *op == 1).count();
    // Only the size: a specs.json planted beside a strip is untrusted text and
    // echoing it would hand an agent a prompt.
    // MCP carves default to `<stem>-specs.json`, the CLI to `specs.json`; look
    // for both so a strip made either way still reports its spec size.
    let stem = Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let spec_path = Path::new(path)
        .parent()
        .map(|dir| [dir.join("specs.json"), dir.join(format!("{stem}-specs.json"))])
        .into_iter()
        .flatten()
        .find(|p| p.is_file());
    let spec = spec_path
        .as_ref()
        .and_then(|p| fs::metadata(p).ok())
        .map(|m| json!({ "bytes": m.len() }))
        .unwrap_or(Value::Null);
    // An inked run wider than one slice means two slices touch, so the carve
    // grabbed both and they will ride the stack as one block. Only a spec that
    // names this exact strip may set the width; any other specs.json is a guess.
    let slice_w = spec_slice_width(spec_path.as_deref(), path, w, h)
        .unwrap_or_else(|| run_slice_width(&runs));
    // A slice inked at both its outer columns runs across the slice seam, so it
    // will weld to its neighbour once the stack turns.
    let overlap = if slice_w > 0 && w % slice_w == 0 {
        let step = slice_w;
        (0..w / step)
            .filter(|k| inked[k * step] && inked[k * step + step - 1])
            .count()
    } else {
        0
    };
    println!(
        "{}",
        json!({
            "ok": visible > 0,
            "w": w,
            "h": h,
            "bytes": bytes.len(),
            "colours": colours,
            "coverage": coverage,
            "gap": gap,
            "thin": thin,
            "overlap": overlap,
            "slices": slices,
            "spec": spec,
        })
    );
    Ok(())
}

fn execute(o: &mut Options) -> Result<(), String> {
    if let Some(path) = o.inspect.clone() {
        if Path::new(&path)
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        {
            return inspect(&path);
        }
        let report = scripts_rs::scene::inspect(&path).map_err(|e| format!("ERR: {e}"))?;
        println!("{report}");
        return Ok(());
    }
    if let Some(spec) = o.mesh.clone() {
        let text = if spec == "-" {
            let mut input = String::new();
            std::io::stdin()
                .read_to_string(&mut input)
                .map_err(|e| format!("mesh: stdin: {e}"))?;
            input
        } else {
            spec
        };
        let value: Value =
            serde_json::from_str(&text).map_err(|e| format!("mesh: invalid JSON: {e}"))?;
        let report = scripts_rs::mesh3d::eval(&value).map_err(|e| format!("mesh: {e}"))?;
        println!("{report}");
        return Ok(());
    }
    // The generated sheet is staged, not written: a strict refusal or a failed
    // strip write must leave any sheet the caller already has untouched.
    let mut staged = None;
    let sheet = if let Some(path) = o.shape.clone() {
        // A shape spec is already laid out in reading order.
        if !o.explicit.contains(&"--walsy-order") {
            o.order = "reading".into();
        }
        let (w, h, pixels) =
            scripts_rs::compose::shape(&path).map_err(|e| format!("ERR: {e}"))?;
        staged = stage_spec_sheet(o, w, h, &pixels)?;
        sheet_value(w, h, &pixels)
    } else if let Some(kind) = o.compose.clone() {
        let d = scripts_rs::compose::defaults(&kind)
            .ok_or_else(|| format!("unknown compose preset: {kind}"))?;
        if !o.explicit.contains(&"--walsy-slices") {
            o.slices = Some(d.slices);
        }
        if !o.explicit.contains(&"--walsy-top-nose") {
            o.top_nose = d.top_nose.into();
        }
        if !o.explicit.contains(&"--walsy-side-nose") {
            o.side_nose = d.side_nose.into();
        }
        if !o.explicit.contains(&"--walsy-order") {
            o.order = d.order.into();
        }
        if !o.explicit.contains(&"--walsy-colours") {
            o.colours = d.colours;
        }
        if !o.explicit.contains(&"--walsy-shade") {
            o.shade = d.shade;
        }
        if !o.explicit.contains(&"--walsy-round") {
            o.rounded = d.rounded;
        }
        if !o.explicit.contains(&"--walsy-dark-thresh") {
            o.dark_thresh = d.dark_thresh;
        }
        if !o.explicit.contains(&"--walsy-bg-tol") {
            o.bg_tol = d.bg_tol;
        }
        let (w, h, pixels) = scripts_rs::compose::sheet(&kind)?;
        staged = stage_spec_sheet(o, w, h, &pixels)?;
        sheet_value(w, h, &pixels)
    } else {
        load_image(&o.sheet)?
    };
    let pair = scripts_rs::engine::views_to_slices(
        sheet,
        o.slices,
        o.top_nose.clone(),
        o.side_nose.clone(),
        o.order.clone(),
        o.colours,
        o.shade,
        o.dark_thresh,
        o.bg_tol,
        o.rounded,
    )?;
    let Value::Array(mut pair) = pair else {
        return Err("bad slices".into());
    };
    if pair.len() != 2 {
        return Err("bad slices".into());
    }
    let views = match pair.pop() {
        Some(Value::Array(v)) => Value::Array(v),
        _ => return Err("bad views".into()),
    };
    let mut volume = pair.pop().ok_or("bad volume")?;
    if let Some(levels) = o.posterize {
        volume = scripts_rs::scene::posterize(&volume, levels).map_err(|e| format!("ERR: {e}"))?;
    }
    if let Some(colours) = o.quantize {
        volume = scripts_rs::scene::quantize(&volume, colours).map_err(|e| format!("ERR: {e}"))?;
    }
    let planes = volume.as_array().ok_or("bad volume")?;
    let z = planes.len();
    let h = planes.first().and_then(Value::as_array).map_or(0, Vec::len);
    let (strip_w, strip_h, pixels) = flatten(&volume)?;
    let agreement = view_agreement(&views);
    let thin = scripts_rs::engine::thin_runs(&volume, 3)?;
    // Strict is a refusal, not a warning: the strip is not written and the
    // generated sheet is only staged, so a caller that ignores the exit code
    // neither gets a broken strip nor loses the sheet it already had.
    if o.strict {
        let mut failures = Vec::new();
        if z < 2 {
            failures.push("fewer than 2 slices".to_string());
        }
        if pixels.is_empty() {
            failures.push("empty strip".to_string());
        }
        if agreement < 0.6 {
            failures.push(format!("view agreement {agreement:.3} below 0.6"));
        }
        if !thin.is_empty() {
            failures.push(format!("{} one-pixel-thin run(s)", thin.len()));
        }
        if !failures.is_empty() {
            if o.verdict {
                println!(
                    "{}",
                    json!({
                        "ok": false,
                        "slices": z,
                        "sliceW": strip_w / z.max(1),
                        "sliceH": strip_h,
                        "w": strip_w,
                        "h": strip_h,
                        "strip_bytes": Value::Null,
                        "frames_bytes": Value::Null,
                        "preview_bytes": Value::Null,
                        "viewer_bytes": Value::Null,
                        "views": views.as_array().map_or(0, Vec::len),
                        "agreement": agreement,
                        "spec": Value::Null,
                        "strict": failures,
                    })
                );
            }
            return Err(format!("ERR: strict: {}", failures.join("; ")));
        }
    }
    ensure_parent(&o.out)?;
    write_image(&o.out, strip_w, strip_h, &pixels)?;
    if let Some(staged) = staged.take() {
        staged.commit()?;
    }
    // Spec truth comes from the strip on disk, not from the sheet spec.
    let (strip_w, strip_h) = png_dims(&o.out).unwrap_or((strip_w, strip_h));
    let slice_w = strip_w / z.max(1);
    if !o.verdict {
        println!("{z} slices of {slice_w} x {h} px -> {}", o.out);
    }

    for run in &thin {
        let a = run
            .get(0)
            .and_then(Value::as_u64)
            .ok_or("bad run")?;
        let b = run
            .get(1)
            .and_then(Value::as_u64)
            .ok_or("bad run")?;
        if !o.verdict {
            println!(
                "warning: slices {a}-{b} hold a 1px-thin part; it will blink as the stack turns. Draw posts, ropes and antennas at least 2px wide in the views."
            );
        }
    }

    // Generated files, in the order they are produced, so a caller can name
    // every artifact from one JSON line instead of guessing beside-paths.
    let mut generated: Vec<String> = vec![o.out.clone()];
    if let Some(path) = sheet_path(o) {
        generated.push(path);
    }
    if let Some(path) = &o.normals {
        generated.push(path.clone());
    }
    if let Some(path) = &o.emissive {
        generated.push(path.clone());
    }
    if let Some(path) = &o.preview {
        generated.push(path.clone());
    }
    if o.frames.is_some() {
        generated.push(beside(&o.out, "-frames", "png"));
    }
    if let Some(path) = &o.html {
        generated.push(path.clone());
    }
    if let Some(path) = &o.spec {
        generated.push(path.clone());
    }
    if let Some(path) = &o.svg {
        generated.push(path.clone());
    }
    if let Some(path) = &o.export {
        generated.push(path.clone());
    }
    if let Some(path) = &o.turntable {
        generated.push(path.clone());
    }

    if let Some(path) = &o.normals {
        ensure_parent(path)?;
        let norm = scripts_rs::engine::compute_normals(&volume)?;
        let (w, h, px) = flatten(&norm)?;
        write_image(path, w, h, &px)?;
        if !o.verdict {
            println!("normals -> {path}");
        }
    }
    if let Some(path) = &o.emissive {
        ensure_parent(path)?;
        let glow = scripts_rs::engine::detect_emissive(&volume)?;
        let (w, h, px) = flatten(&glow)?;
        write_image(path, w, h, &px)?;
        if !o.verdict {
            println!("emissive -> {path}");
        }
    }
    if let Some(path) = &o.preview {
        ensure_parent(path)?;
        if o.four_up {
            scripts_rs::engine::build_four_up(&volume, &views, &json!(path), o.size)?;
        } else {
            scripts_rs::engine::build_preview(&volume, &views, &json!(path))?;
        }
        if !o.verdict {
            println!("preview -> {path}");
        }
    }
    if let Some(path) = &o.svg {
        ensure_parent(path)?;
        scripts_rs::engine::build_svg(&views, &json!(path))?;
        if !o.verdict {
            println!("svg -> {path}");
        }
    }
    if let Some(count) = o.frames {
        let path = beside(&o.out, "-frames", "png");
        ensure_parent(&path)?;
        scripts_rs::engine::frames_sheet(&volume, count, &json!(path))?;
        if !o.verdict {
            println!("frames -> {path} ({count} steps)");
        }
    }
    if let Some(path) = &o.export {
        ensure_parent(path)?;
        let mesh = scripts_rs::io::volume_to_mesh(&volume, o.mm_per_px).map_err(|e| format!("ERR: {e}"))?;
        scripts_rs::io::write_mesh(path, &mesh).map_err(|e| format!("ERR: {e}"))?;
        if !o.verdict {
            println!("mesh -> {path}");
        }
        if o.autopipeline.is_some() {
            // One carve, every native mesh format: the harness checks all five.
            let stem = Path::new(path).with_extension("");
            for ext in ["stl", "obj", "3mf", "step"] {
                let extra = stem.with_extension(ext).to_string_lossy().into_owned();
                scripts_rs::io::write_mesh(&extra, &mesh).map_err(|e| format!("ERR: {e}"))?;
                if !o.verdict {
                    println!("mesh -> {extra}");
                }
            }
        }
    }
    if let Some(path) = &o.turntable {
        ensure_parent(path)?;
        scripts_rs::frames::turntable(&volume, path).map_err(|e| format!("ERR: {e}"))?;
        if !o.verdict {
            println!("turntable -> {path} (7 frames)");
        }
    }
    if let Some(path) = &o.html {
        ensure_parent(path)?;
        let title = Path::new(&o.out)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        scripts_rs::engine::build_html_viewer(&volume, &views, &json!(path), title)?;
        if !o.verdict {
            println!("viewer -> {path}");
        }
    }
    if let Some(path) = &o.spec {
        let title = Path::new(&o.out)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let sheet = if o.shape.is_some() || o.compose.is_some() {
            beside(&o.out, "-sheet", "png")
        } else {
            o.sheet.clone()
        };
        let spec = json!({
            "title": title,
            "slices": z,
            "sliceWidth": slice_w,
            "sliceHeight": strip_h,
            "sheet": &sheet,
            "top": &sheet,
            "side": &sheet,
            "front": &sheet,
            "back": &sheet,
            "strip": &o.out,
            "check": &o.preview,
            "viewer": &o.html,
            "mmPerPx": o.mm_per_px,
            "sliceHeightMm": (strip_h as f64 * o.mm_per_px * 1000.0).round() / 1000.0,
            "sliceWidthMm": (slice_w as f64 * o.mm_per_px * 1000.0).round() / 1000.0,
        });
        ensure_parent(path)?;
        let text = serde_json::to_string_pretty(&spec).map_err(|e| e.to_string())?;
        fs::write(path, text).map_err(|e| format!("{path}: {e}"))?;
        if !o.verdict {
            println!("spec -> {path}");
        }
    }
    if o.verdict {
        let strip_bytes = fs::metadata(&o.out).map(|m| m.len()).unwrap_or(0);
        let frames_bytes = o
            .frames
            .map(|_| beside(&o.out, "-frames", "png"))
            .map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0));
        let preview_bytes = o
            .preview
            .as_ref()
            .map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0));
        let viewer_bytes = o
            .html
            .as_ref()
            .map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0));
        let views_n = views.as_array().map_or(0, Vec::len);
        let preview_ok = o.preview.is_none() || preview_bytes.is_some_and(|b| b > 0);
        let ok = z > 1 && strip_bytes > 0 && preview_ok;
        // Per-slice ink so a caller can see which layer is empty without
        // reopening the strip: a slice whose ink is 0 was a blank row in the sheet.
        let mut per_slice = Vec::with_capacity(z);
        for i in 0..z {
            let x0 = i * slice_w;
            let x1 = (x0 + slice_w).min(strip_w);
            let mut ink = 0usize;
            for y in 0..strip_h {
                for x in x0..x1 {
                    if pixels[y * strip_w + x][3] > 0 {
                        ink += 1;
                    }
                }
            }
            per_slice.push(json!({ "slice": i, "ink": ink }));
        }
        let warnings: Vec<String> = thin
            .iter()
            .filter_map(|run| {
                let a = run.get(0)?.as_u64()?;
                let b = run.get(1)?.as_u64()?;
                Some(format!("slices {a}-{b} hold a 1px-thin part"))
            })
            .collect();
        let svg_bytes = o
            .svg
            .as_ref()
            .map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0));
        let mesh_bytes = o
            .export
            .as_ref()
            .map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0));
        let turntable_bytes = o
            .turntable
            .as_ref()
            .map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0));
        println!(
            "{}",
            json!({
                "ok": ok,
                "slices": z,
                "sliceW": slice_w,
                "sliceH": strip_h,
                "w": strip_w,
                "h": strip_h,
                "strip_bytes": strip_bytes,
                "frames_bytes": frames_bytes,
                "preview_bytes": preview_bytes,
                "viewer_bytes": viewer_bytes,
                "svg_bytes": svg_bytes,
                "mesh_bytes": mesh_bytes,
                "turntable_bytes": turntable_bytes,
                "views": views_n,
                "agreement": agreement,
                "spec": &o.spec,
                "mmPerPx": o.mm_per_px,
                "per_slice": per_slice,
                "warnings": warnings,
                "files": generated,
            })
        );
    }
    Ok(())
}

struct PipelineRow {
    step: &'static str,
    command: String,
    elapsed_us: u128,
    unit: String,
    evidence: String,
    status: &'static str,
    // Keşif yüzeyi: adımın başlattığı çocuk süreç sayısı ve kaynak giriş noktası.
    spawns: usize,
    entry: &'static str,
}

const PIPELINE_TESTS: [&str; 26] = [
    "global_a1_cli_contract",
    "global_a1_pipeline_index",
    "global_a3_mesh_bridge",
    "global_a1_global_html",
    "global_a1_skill_gate",
    "global_a1_autopipeline_gates",
    "global_a2_frames_strict_inspect",
    "global_a2_front_back_mirror",
    "global_a2_shape_spec",
    "global_a2_shape_stdin_verdict",
    "global_a2_side_nose",
    "global_a2_slices_max",
    "global_a2_slices_one",
    "global_a2_slices_zero",
    "global_t01_payload_contract",
    "global_t02_slice_contract",
    "global_t03_dog_parity",
    "global_t04_turntable",
    "global_t05_zoom_anchor",
    "global_t06_slide_scan",
    "global_t07_projection",
    "global_t08_html_links",
    "global_t10_gate_chain",
    "global_t12_viewer_keys",
    "global_t12_viewer_script_drift",
    "global_t_presets",
];

const MCP_PIPELINE_TESTS: [&str; 1] = ["global_t11_mcp_protocol"];
const LINT_PIPELINE_TESTS: [&str; 1] = ["global_t09_lint_negative"];

fn file_url(path: &Path) -> String {
    let mut url = String::from("file://");
    for &b in path.to_string_lossy().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            url.push(b as char);
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    url
}

// shortcut: Chrome has no internal watchdog; a stalled renderer would hang the CLI forever. Raise only with a real renderer that can exceed a minute.
const CHROME_LIMIT: Duration = Duration::from_secs(60);
fn chrome_run(mut command: Command, limit: Duration) -> Result<Output, String> {
    use std::io::Read;
    use std::process::Stdio;
    scripts_rs::runner::sweep_stale_temps();
    // Own process group so a deadline kill also takes a grandchild renderer/compiler.
    command.process_group(0);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|e| format!("chrome spawn failed: {e}"))?;
    let (out_tx, out_rx) = std::sync::mpsc::channel();
    let mut out_pipe = child.stdout.take();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = out_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        let _ = out_tx.send(buf);
    });
    let (err_tx, err_rx) = std::sync::mpsc::channel();
    let mut err_pipe = child.stderr.take();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = err_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        let _ = err_tx.send(buf);
    });
    let deadline = Instant::now() + limit;
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                timed_out = true;
                scripts_rs::runner::kill_tree(&mut child);
                break child
                    .wait()
                    .map_err(|e| format!("chrome wait failed: {e}"))?;
            }
            Err(e) => {
                scripts_rs::runner::kill_tree(&mut child);
                return Err(format!("chrome wait failed: {e}"));
            }
        }
    };
    if timed_out {
        return Err(format!("chrome timed out after {}ms; killed", limit.as_millis()));
    }
    // A grandchild may keep the pipe open after exit, so never join the readers unbounded.
    // Use what is left of the caller's horizon instead of a fixed 2 s: a clean exit that
    // flushed slowly used to come back with an empty stdout and fail the caller.
    let grace = deadline
        .saturating_duration_since(Instant::now())
        .max(Duration::from_secs(2));
    Ok(Output {
        status,
        stdout: out_rx.recv_timeout(grace).unwrap_or_default(),
        stderr: err_rx.recv_timeout(grace).unwrap_or_default(),
    })
}

/// Only Chrome's own launch race earns a retry; a harness that prints the same
/// markers as evidence of a real failure must stay a failure.
fn chrome_launch_race(success: bool, stdout: &str, stderr: &str) -> bool {
    !success
        && stderr.contains("code_sign_clone")
        && stderr.contains("Google Chrome Framework")
        && !stdout.contains("code_sign_clone")
}

// A stalled renderer must not burn the whole 60 s watchdog during delivery.
const CHROME_RENDER_LIMIT: Duration = Duration::from_secs(20);

fn chrome_retryable(error: &str) -> bool {
    error.contains("timed out") || error.contains("spawn failed")
}

fn render_angle(viewer: &Path, dir: &Path, preset: &str, angle: i32, hd: bool) -> Result<(String, String, u128), String> {
    // Render-only override: the harness and lint visual gate keep WALSY_CHROME;
    // this path alone may use the faster headless shell.
    let chrome = std::env::var("WALSY_RENDER_CHROME")
        .ok()
        .filter(|path| !path.is_empty())
        .or_else(|| scripts_rs::gate::chrome_path())
        .ok_or("no Chrome binary found (set WALSY_CHROME)")?;
    let html = fs::canonicalize(viewer)
        .map_err(|e| format!("cannot resolve {}: {e}", viewer.display()))?;
    let shot = dir.join(format!("{preset}-angle-{angle}.png"));
    let url = format!("{}?angle={angle}&playing=0", file_url(&html));
    let screenshot = format!("--screenshot={}", shot.display());
    let window = format!("--window-size={}", if hd { "1440,1080" } else { "720,540" });
    // One Chrome run yields both the screenshot and the DOM; a second launch cost ~1.2s/angle.
    let command = format!(
        "{chrome} --headless=new --disable-gpu --hide-scrollbars --no-first-run --no-default-browser-check {window} --virtual-time-budget=1500 {screenshot} --dump-dom {url}"
    );
    let start = Instant::now();
    let mut attempt = 0;
    let output = loop {
        // A shared default profile makes concurrent pipelines kill each other's Chrome.
        let profile = TempDir(std::env::temp_dir().join(format!(
            "walsy-render-{}-{angle}-{attempt}",
            std::process::id()
        )));
        let profile_arg = format!("--user-data-dir={}", profile.0.display());
        let mut runner = Command::new(&chrome);
        runner.args([
            "--headless=new",
            "--disable-gpu",
            "--hide-scrollbars",
            "--no-first-run",
            "--no-default-browser-check",
            &window,
            "--virtual-time-budget=1500",
            &screenshot,
            "--dump-dom",
            &url,
            &profile_arg,
        ]);
        let out = match chrome_run(runner, CHROME_RENDER_LIMIT) {
            Ok(out) => out,
            Err(error) if attempt < 2 && chrome_retryable(&error) => {
                attempt += 1;
                std::thread::sleep(Duration::from_millis(250 * attempt));
                continue;
            }
            Err(error) => return Err(error),
        };
        // Concurrent macOS Chrome launches can race on the code-sign clone; retry
        // only that launch failure, never a real render/DOM result.
        let race = chrome_launch_race(
            out.status.success(),
            &String::from_utf8_lossy(&out.stdout),
            &String::from_utf8_lossy(&out.stderr),
        );
        if !race || attempt == 2 {
            break out;
        }
        attempt += 1;
        std::thread::sleep(Duration::from_millis(250 * attempt));
    };
    let elapsed_us = start.elapsed().as_micros();
    let size = fs::metadata(&shot).map(|m| m.len()).unwrap_or(0);
    if !output.status.success() || size == 0 {
        let err = String::from_utf8_lossy(&output.stderr);
        let tail = err.lines().rev().take(3).collect::<Vec<_>>().join(" | ");
        return Err(format!(
            "chrome angle {angle}: status={} bytes={size} stderr={tail}",
            output.status
        ));
    }
    let (want_w, want_h) = if hd { (1440, 1080) } else { (720, 540) };
    let (got_w, got_h) = png_dims(&shot.to_string_lossy())
        .ok_or_else(|| format!("chrome angle {angle}: unreadable PNG header in {}", shot.display()))?;
    if (got_w, got_h) != (want_w, want_h) {
        return Err(format!(
            "chrome angle {angle}: rendered {got_w}x{got_h}, requested {want_w}x{want_h}"
        ));
    }
    let expected_ready = format!("data-walsy-ready=\"{}\"", ((angle % 360) + 360) % 360);
    let expected_render = "data-walsy-render=\"ok\"";
    let dom_text = String::from_utf8_lossy(&output.stdout);
    if !dom_text.contains(&expected_ready) || !dom_text.contains(expected_render) {
        return Err(format!(
            "chrome angle {angle}: viewer not ready/rendered ({expected_ready}, {expected_render})"
        ));
    }
    // Output size is the HD contract, so measure the file instead of trusting the flag.
    Ok((command, format!("{} ({}x{})", shot.display(), got_w, got_h), elapsed_us))
}

fn payload_keys(html: &str) -> Result<Vec<String>, String> {
    let rest = html
        .split_once("const EMBEDDED = ")
        .map(|(_, rest)| rest)
        .ok_or("viewer payload missing")?;
    let end = rest
        .find(";\nconst DEG")
        .or_else(|| rest.find(';'))
        .ok_or("viewer payload unterminated")?;
    let value: Value = serde_json::from_str(&rest[..end])
        .map_err(|e| format!("viewer payload invalid JSON: {e}"))?;
    let object = value.as_object().ok_or("viewer payload not an object")?;
    let mut keys: Vec<String> = object.keys().cloned().collect();
    keys.sort();
    Ok(keys)
}

fn negative_control(viewer: &Path, dir: &Path) -> Result<String, String> {
    let html = fs::read_to_string(viewer)
        .map_err(|e| format!("cannot read {}: {e}", viewer.display()))?;
    let expected: Vec<String> = [
        "back", "front", "sheet", "side", "sliceHeight", "sliceWidth", "slices", "title", "top",
    ]
    .iter()
    .map(|key| key.to_string())
    .collect();
    let clean = payload_keys(&html)?;
    if clean != expected {
        return Err(format!("payload keys {clean:?} != 9-key contract {expected:?}"));
    }
    let renamed = html.replacen("\"back\":", "\"rear\":", 1);
    if renamed == html {
        return Err("negative control could not rename \"back\": in viewer payload".into());
    }
    let broken = payload_keys(&renamed)?;
    if broken == clean {
        return Err("negative control still passes after renaming back -> rear".into());
    }
    let message = format!(
        "PASS: viewer has 9 keys; renaming back -> rear changes key set to {broken:?}"
    );
    fs::write(dir.join("negative-control.txt"), format!("{message}\n"))
        .map_err(|e| format!("cannot write negative-control.txt: {e}"))?;
    Ok(message)
}

const A6_LINKEDIN: &str = "my linkedin → https://www.linkedin.com/in/kerem-urhan-225870436/";
const A6_GITHUB: &str = "github star me → https://github.com/walsykerem/walsy-3d";
const A6_MARKER: &str = "/*__EMBEDDED_STACK__*/null";

fn a6_contract(root: &Path) -> Result<(), String> {
    for name in ["global_a6_gesture"] {
        let path = root.join("tests/global").join(format!("{name}.html"));
        let source = fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        for pair in [A6_LINKEDIN, A6_GITHUB] {
            if !source.contains(pair) {
                return Err(format!("{name} missing exact pair: {pair}"));
            }
        }
    }
    let template = root.join("rust/scripts-rs/src/viewer.html");
    let source = fs::read_to_string(&template)
        .map_err(|e| format!("cannot read {}: {e}", template.display()))?;
    if source.matches(A6_MARKER).count() != 1 {
        return Err("viewer template payload marker count != 1".into());
    }
    Ok(())
}

fn a6_chrome(root: &Path, negative: bool, dir: &Path) -> Result<Value, String> {
    let chrome = scripts_rs::gate::chrome_path().ok_or("no Chrome binary found (set WALSY_CHROME)")?;
    let (harness, profile) = if negative {
        let original = root.join("tests/global/global_a6_gesture.html");
        let source = fs::read_to_string(&original)
            .map_err(|e| format!("cannot read {}: {e}", original.display()))?;
        let shipped = file_url(&root.join("examples/dancing-dog/dancing-dog.html"));
        let mutated = source
            .replace("const NEGATIVE = false;", "const NEGATIVE = true;")
            .replace(
                "src=\"../../examples/dancing-dog/dancing-dog.html\"",
                &format!("src=\"{shipped}\""),
            );
        let path = dir.join("global_a6_gesture_negative.html");
        fs::write(&path, mutated).map_err(|e| format!("cannot write negative harness: {e}"))?;
        (path, dir.join("negative"))
    } else {
        (
            root.join("tests/global/global_a6_gesture.html"),
            dir.join("positive"),
        )
    };
    fs::create_dir_all(&profile).map_err(|e| format!("cannot create {}: {e}", profile.display()))?;
    let mut runner = Command::new(&chrome);
    runner
        .args([
            "--headless=new",
            "--no-sandbox",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--allow-file-access-from-files",
            "--virtual-time-budget=4000",
            "--window-size=900,700",
            "--dump-dom",
        ])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(file_url(&harness));
    let output = chrome_run(runner, CHROME_LIMIT)?;
    let dom = String::from_utf8_lossy(&output.stdout);
    let json = dom
        .split_once("<pre id=\"result\">")
        .and_then(|(_, rest)| rest.split_once("</pre>"))
        .map(|(json, _)| json)
        .ok_or("gesture harness did not emit <pre id=\"result\">")?;
    serde_json::from_str(json).map_err(|e| format!("gesture harness bad result: {e}"))
}

const A7_MARKER: &str = "walsySortStacks";

fn a7_contract(root: &Path) -> Result<(), String> {
    let name = "global_a7_multisort";
    let path = root.join("tests/global").join(format!("{name}.html"));
    let source = fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    for pair in [A6_LINKEDIN, A6_GITHUB] {
        if !source.contains(pair) {
            return Err(format!("{name} missing exact pair: {pair}"));
        }
    }
    for rel in [
        "rust/scripts-rs/src/viewer.html",
        "examples/dancing-dog/viewer.html",
    ] {
        let path = root.join(rel);
        let source = fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        if !source.contains(A7_MARKER) {
            return Err(format!("{rel} missing {A7_MARKER}"));
        }
    }
    Ok(())
}

fn a7_chrome(root: &Path, negative: bool, dir: &Path) -> Result<Value, String> {
    let chrome = scripts_rs::gate::chrome_path().ok_or("no Chrome binary found (set WALSY_CHROME)")?;
    let (harness, profile) = if negative {
        let original = root.join("tests/global/global_a7_multisort.html");
        let source = fs::read_to_string(&original)
            .map_err(|e| format!("cannot read {}: {e}", original.display()))?;
        let shipped = file_url(&root.join("examples/dancing-dog/viewer.html"));
        let mutated = source
            .replace("const NEGATIVE = false;", "const NEGATIVE = true;")
            .replace(
                "src=\"../../examples/dancing-dog/viewer.html\"",
                &format!("src=\"{shipped}\""),
            );
        let path = dir.join("global_a7_multisort_negative.html");
        fs::write(&path, mutated).map_err(|e| format!("cannot write negative harness: {e}"))?;
        (path, dir.join("a7-negative"))
    } else {
        (
            root.join("tests/global/global_a7_multisort.html"),
            dir.join("a7-positive"),
        )
    };
    fs::create_dir_all(&profile).map_err(|e| format!("cannot create {}: {e}", profile.display()))?;
    let mut runner = Command::new(&chrome);
    runner
        .args([
            "--headless=new",
            "--no-sandbox",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--allow-file-access-from-files",
            "--virtual-time-budget=4000",
            "--window-size=900,700",
            "--dump-dom",
        ])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(file_url(&harness));
    let output = chrome_run(runner, CHROME_LIMIT)?;
    let dom = String::from_utf8_lossy(&output.stdout);
    let json = dom
        .split_once("<pre id=\"result\">")
        .and_then(|(_, rest)| rest.split_once("</pre>"))
        .map(|(json, _)| json)
        .ok_or("multisort harness did not emit <pre id=\"result\">")?;
    serde_json::from_str(json).map_err(|e| format!("multisort harness bad result: {e}"))
}

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn html_harnesses(root: &Path, log: &mut String) -> Result<String, String> {
    a6_contract(root)?;
    a7_contract(root)?;
    let dir = TempDir(std::env::temp_dir().join(format!(
        "walsy-a6-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )));
    // The negative arm writes the mutated harness at the temp root before its
    // profile dir exists, and the two arms race; create the root first.
    fs::create_dir_all(&dir.0).map_err(|e| format!("cannot create harness dir: {e}"))?;
    // Each run owns its Chrome profile dir, so the pairs never share state.
    let (positive, negative, a7_positive, a7_negative) = std::thread::scope(|scope| {
        let positive = scope.spawn(|| a6_chrome(root, false, &dir.0));
        let negative = scope.spawn(|| a6_chrome(root, true, &dir.0));
        let a7_positive = scope.spawn(|| a7_chrome(root, false, &dir.0));
        let a7_negative = scope.spawn(|| a7_chrome(root, true, &dir.0));
        (
            positive
                .join()
                .unwrap_or_else(|_| Err("gesture positive: harness thread panicked".into())),
            negative
                .join()
                .unwrap_or_else(|_| Err("gesture negative: harness thread panicked".into())),
            a7_positive
                .join()
                .unwrap_or_else(|_| Err("multisort positive: harness thread panicked".into())),
            a7_negative
                .join()
                .unwrap_or_else(|_| Err("multisort negative: harness thread panicked".into())),
        )
    });
    let positive = positive?;
    let negative = negative?;
    let a7_positive = a7_positive?;
    let a7_negative = a7_negative?;
    log.push_str(&format!(
        "=== global_a6_gesture ===\npositive: {positive}\nnegative: {negative}\n"
    ));
    for key in [
        "loaded", "linked", "drag_ok", "sun_ok", "key_ok", "zoom_changed", "clamp_ok",
    ] {
        if !positive.get(key).and_then(Value::as_bool).unwrap_or(false) {
            return Err(format!("gesture positive {key} false: {positive}"));
        }
    }
    let drift = positive
        .get("max_drift_px")
        .and_then(Value::as_f64)
        .unwrap_or(f64::INFINITY);
    if drift > 1.0 {
        return Err(format!("gesture positive drift {drift}px > 1px"));
    }
    if positive.get("negative").and_then(Value::as_bool).unwrap_or(true)
        || !negative.get("negative").and_then(Value::as_bool).unwrap_or(false)
        || negative.get("ok").and_then(Value::as_bool).unwrap_or(true)
    {
        return Err(format!("gesture negative control failed: {negative}"));
    }
    let negative_drift = negative
        .get("max_drift_px")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    if negative_drift <= 1.0 {
        return Err(format!(
            "gesture negative control did not drift: {negative_drift}px"
        ));
    }
    log.push_str(&format!(
        "=== global_a7_multisort ===\npositive: {a7_positive}\nnegative: {a7_negative}\n"
    ));
    for key in [
        "ok", "loaded", "helper", "order_ok", "contiguous_ok", "single_ok", "linked",
    ] {
        if !a7_positive.get(key).and_then(Value::as_bool).unwrap_or(false) {
            return Err(format!("multisort positive {key} false: {a7_positive}"));
        }
    }
    if a7_positive.get("negative").and_then(Value::as_bool).unwrap_or(true)
        || a7_positive.get("angles").and_then(Value::as_u64).unwrap_or(0) == 0
    {
        return Err(format!(
            "multisort positive flag or angles invalid: {a7_positive}"
        ));
    }
    if !a7_negative.get("negative").and_then(Value::as_bool).unwrap_or(false)
        || a7_negative.get("ok").and_then(Value::as_bool).unwrap_or(true)
        || a7_negative.get("order_ok").and_then(Value::as_bool).unwrap_or(true)
        || a7_negative
            .get("contiguous_ok")
            .and_then(Value::as_bool)
            .unwrap_or(true)
    {
        return Err(format!("multisort negative control failed: {a7_negative}"));
    }
    Ok(format!(
        "gesture NEGATIVE=true -> ok=false, drift {negative_drift}px (positive {drift}px); \
         multisort NEGATIVE=true -> ok=false, order_ok=false, contiguous_ok=false"
    ))
}

/// Resolve the checkout the operator selected: WALSY_ROOT, then the installed
/// tree beside the running exe, then the build tree baked into this binary.
/// An installed binary's CARGO_MANIFEST_DIR points at a build machine, so it
/// cannot be the only fallback once WALSY_ROOT is unset.
fn workspace_root(root_env: Option<&OsStr>, built: &Path, exe: Option<&Path>) -> PathBuf {
    if let Some(root) = root_env.filter(|value| !value.is_empty()) {
        return PathBuf::from(root);
    }
    if let Some(root) = exe
        .and_then(Path::parent)
        .and_then(|dir| dir.ancestors().find(|dir| dir.join("SKILL.md").is_file()))
    {
        return root.to_path_buf();
    }
    built
        .parent()
        .and_then(Path::parent)
        .unwrap_or(built)
        .to_path_buf()
}

fn pipeline_tests(dir: &Path, spawns: &mut usize) -> Result<(String, u128, usize, String), String> {
    let built = Path::new(env!("CARGO_MANIFEST_DIR"));
    let exe = std::env::current_exe().ok();
    let root = workspace_root(
        std::env::var_os("WALSY_ROOT").as_deref(),
        built,
        exe.as_deref(),
    );
    let suites: [(&str, &[&str]); 3] = [
        ("rust/app/Cargo.toml", &PIPELINE_TESTS),
        ("rust/mcp/Cargo.toml", &MCP_PIPELINE_TESTS),
        ("rust/lint-skill/Cargo.toml", &LINT_PIPELINE_TESTS),
    ];
    let start = Instant::now();
    let log_path = dir.join("tests.log");
    let key = scripts_rs::gate::key(&root, &scripts_rs::gate::chrome_path().unwrap_or_default());
    // The CLI gate arm proves the gesture harness only, so a cached verdict without
    // the multisort marker is a partial gate: run the suite instead of trusting it.
    if let Some((cached_log, controls)) = scripts_rs::gate::read(&root, &key)
        && controls.contains("multisort")
    {
        fs::write(&log_path, cached_log).map_err(|e| format!("cannot write tests.log: {e}"))?;
        // No process was spawned: the full gate passed on this exact source fingerprint.
        return Ok((
            log_path.display().to_string(),
            start.elapsed().as_micros(),
            0,
            controls,
        ));
    }
    // One cargo build per manifest, counted as spawned work even when a build fails.
    *spawns += suites.len();
    let mut log = String::new();
    let mut bins = Vec::new();
    let mut groups: Vec<(&str, usize, usize)> = Vec::new();
    // Manifestler ayrı target dizinlerine derlenir; eşzamanlı cargo build üç seri derlemeyi bire indirir.
    let built: Vec<(&str, Result<Vec<scripts_rs::runner::Bin>, String>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = suites
            .iter()
            .map(|(manifest_rel, tests)| {
                let root = &root;
                scope.spawn(move || {
                    (
                        *manifest_rel,
                        scripts_rs::runner::build_tests(&root.join(manifest_rel), tests),
                    )
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or(("", Err("build thread panicked".into())))
            })
            .collect()
    });
    for (manifest_rel, build) in built {
        let begin = bins.len();
        match build {
            Ok(mut ok) => bins.append(&mut ok),
            Err(e) => {
                log.push_str(&format!("=== {manifest_rel} ===\n{e}\n"));
                fs::write(&log_path, log).map_err(|e| format!("cannot write tests.log: {e}"))?;
                return Err(format!("cargo test failed; see {}", log_path.display()));
            }
        }
        groups.push((manifest_rel, begin, bins.len()));
    }
    *spawns += bins.len();
    let runs = scripts_rs::runner::run_all(&bins);
    for (manifest_rel, begin, end) in groups {
        log.push_str(&format!("=== {manifest_rel} ===\n"));
        for (name, status, stdout, stderr) in &runs[begin..end] {
            log.push_str(&format!(
                "=== {name} ===\nstatus: {status}\n\nstdout:\n{stdout}\nstderr:\n{stderr}\n"
            ));
        }
    }
    if scripts_rs::runner::failed(&runs) {
        fs::write(&log_path, log).map_err(|e| format!("cannot write tests.log: {e}"))?;
        return Err(format!("cargo test failed; see {}", log_path.display()));
    }
    // `--test` flags name integration targets only; without this the crates' own
    // `#[cfg(test)]` suites never run in the pipeline at all.
    let unit_suites = [
        ("rust/scripts-rs/Cargo.toml", "--lib"),
        ("rust/app/Cargo.toml", "--bins"),
        ("rust/mcp/Cargo.toml", "--bins"),
        ("rust/lint-skill/Cargo.toml", "--bins"),
    ];
    for (manifest, target) in unit_suites {
        *spawns += 1;
        let mut command = Command::new("cargo");
        command
            .args(["test", "--offline", "-q", "--release", target, "--manifest-path"])
            .arg(root.join(manifest));
        let out = chrome_run(command, Duration::from_secs(600))?;
        log.push_str(&format!(
            "=== {manifest} {target} ===\nstatus: {}\nstdout:\n{}\nstderr:\n{}\n",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ));
        if !out.status.success() {
            fs::write(&log_path, &log).map_err(|e| format!("cannot write tests.log: {e}"))?;
            return Err(format!("{manifest} unit tests failed; see {}", log_path.display()));
        }
    }
    let controls = match html_harnesses(&root, &mut log) {
        Ok(controls) => controls,
        Err(e) => {
            fs::write(&log_path, &log).map_err(|e| format!("cannot write tests.log: {e}"))?;
            return Err(e);
        }
    };
    let elapsed_us = start.elapsed().as_micros();
    fs::write(&log_path, &log).map_err(|e| format!("cannot write tests.log: {e}"))?;
    // Cache only a fully passing gate; a tree with any changed source/key reruns. The
    // suites above may rebuild binaries, so store under the key the next run computes.
    let key = scripts_rs::gate::key(&root, &scripts_rs::gate::chrome_path().unwrap_or_default());
    scripts_rs::gate::write(&root, &key, &log, &controls);
    Ok((
        log_path.display().to_string(),
        elapsed_us,
        bins.len() + unit_suites.len(),
        controls,
    ))
}

fn lint_binary_fresh(crate_dir: &Path, binary: &Path) -> bool {
    let Some(built) = fs::metadata(binary).and_then(|m| m.modified()).ok() else {
        return false;
    };
    [crate_dir.join("Cargo.toml"), crate_dir.join("Cargo.lock")]
        .iter()
        .chain(std::iter::once(&crate_dir.join("src")))
        .all(|source| scripts_rs::gate::newest_mtime(source).is_some_and(|newest| newest <= built))
}

/// Resolves the lint-skill binary. `WALSY_LINT` wins and is never silently ignored, so a
/// pipeline run inside a prebuilt tree does not pay for a second cold release build;
/// returns the binary plus whether it must be built first.
fn lint_binary(root: &Path, override_path: Option<&OsStr>) -> Result<(PathBuf, bool), String> {
    if let Some(path) = override_path {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Ok((path, false));
        }
        return Err(format!(
            "WALSY_LINT is set but is not a file: {}",
            path.display()
        ));
    }
    let crate_dir = root.join("rust/lint-skill");
    if let Some(exe) = std::env::current_exe().ok() {
        if let Some(sibling) = exe.parent().map(|dir| dir.join("lint-skill")) {
            if sibling.is_file() && lint_binary_fresh(&crate_dir, &sibling) {
                return Ok((sibling, false));
            }
        }
    }
    let binary = crate_dir.join("target/release/lint-skill");
    Ok((binary.clone(), !lint_binary_fresh(&crate_dir, &binary)))
}

// `verify` always carves the same fixed sheet, so its verdict only moves with the
// carve/lint sources or that sheet. Key on source identity, not the built binaries:
// the gate suite relinks them, which would invalidate the memo the prewarm wrote.
// Memoise it: otherwise every preset paid ~2 s and launched a third Chrome beside
// the two angle renders.
fn lint_verify_key(root: &Path) -> Option<(PathBuf, String)> {
    use std::hash::{Hash, Hasher};
    let nanos = |t: SystemTime| t.duration_since(UNIX_EPOCH).ok().map(|d| d.as_nanos());
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for dir in [
        root.join("rust/lint-skill/src"),
        root.join("rust/app/src"),
        root.join("rust/scripts-rs/src"),
    ] {
        scripts_rs::gate::newest_mtime(&dir)
            .and_then(nanos)
            .hash(&mut h);
    }
    for file in [
        root.join("rust/lint-skill/Cargo.toml"),
        root.join("rust/app/Cargo.toml"),
        root.join("rust/scripts-rs/src/viewer.html"),
        root.join("SKILL.md"),
        root.join("examples/dancing-dog/sheet.png"),
    ] {
        let m = fs::metadata(&file).ok()?;
        (m.len(), nanos(m.modified().ok()?)).hash(&mut h);
    }
    Some((
        root.join("env/walsy-lint-verify.json"),
        format!("{:016x}", h.finish()),
    ))
}

fn verify_memo_read(path: &Path, key: &str) -> Option<String> {
    let v: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    if v.get("key")?.as_str()? != key {
        return None;
    }
    Some(v.get("log")?.as_str()?.to_string())
}

fn verify_memo_write(path: &Path, key: &str, log: &str) {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(path, json!({ "key": key, "log": log }).to_string());
}

fn lint_gate(dir: &Path, mode: &str, spawns: &mut usize) -> Result<(String, u128), String> {
    let built = Path::new(env!("CARGO_MANIFEST_DIR"));
    let exe = std::env::current_exe().ok();
    let root = workspace_root(
        std::env::var_os("WALSY_ROOT").as_deref(),
        built,
        exe.as_deref(),
    );
    let crate_dir = root.join("rust/lint-skill");
    let (binary, stale) = lint_binary(&root, std::env::var_os("WALSY_LINT").as_deref())?;
    let start = Instant::now();
    let memo = if mode == "verify" { lint_verify_key(&root) } else { None };
    if let Some((path, key)) = &memo {
        if let Some(log) = verify_memo_read(path, key) {
            let log_path = dir.join(format!("lint-{mode}.log"));
            let log = format!("cached verify: lint and carve sources unchanged\n{log}");
            fs::write(&log_path, log).map_err(|e| format!("cannot write lint-{mode}.log: {e}"))?;
            return Ok((log_path.display().to_string(), start.elapsed().as_micros()));
        }
    }
    // Taze önceden derlenmiş sürüm varsa doğrudan çalıştır: `cargo run` sarmalayıcısını ödemeyiz.
    // Kaynaklar yeniyse yalnız crates-özel target'e derle, sonra ikiliyi devralınan env ile koştur
    // (lint verify'in kendi uygulama derlemesi sıcak CARGO_TARGET_DIR'i korusun).
    // Every spawn is counted so the report never guesses: fresh binary = 1, stale = build + binary.
    let output = if !stale {
        *spawns += 1;
        Command::new(&binary)
            .arg(mode)
            .output()
            .map_err(|e| format!("lint {mode} spawn failed: {e}"))?
    } else {
        *spawns += 1;
        let build = Command::new("cargo")
            .arg("build")
            .arg("--offline")
            .arg("--quiet")
            .arg("--release")
            .arg("--manifest-path")
            .arg(crate_dir.join("Cargo.toml"))
            .env("CARGO_TARGET_DIR", crate_dir.join("target"))
            .output()
            .map_err(|e| format!("cargo lint {mode} spawn failed: {e}"))?;
        if build.status.success() {
            *spawns += 1;
            Command::new(&binary)
                .arg(mode)
                .output()
                .map_err(|e| format!("lint {mode} spawn failed: {e}"))?
        } else {
            build
        }
    };
    let elapsed_us = start.elapsed().as_micros();
    let log_path = dir.join(format!("lint-{mode}.log"));
    let log = format!(
        "status: {}\n\nstdout:\n{}\nstderr:\n{}\n",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    fs::write(&log_path, &log).map_err(|e| format!("cannot write lint-{mode}.log: {e}"))?;
    if !output.status.success() {
        return Err(format!("lint {mode} failed; see {}", log_path.display()));
    }
    if let Some((path, key)) = &memo {
        verify_memo_write(path, key, &log);
    }
    Ok((log_path.display().to_string(), elapsed_us))
}

fn write_pipeline_report(dir: &Path, preset: &str, rows: &[PipelineRow], total_us: u128) -> Result<String, String> {
    let mut md = format!("# walsy autopipeline: {preset}\n\n");
    md.push_str("| işlem | komut | süre | normalize birim | kanıt yolu | durum | spawns | entry |\n");
    md.push_str("|---|---|---:|---|---|---||---:|---|\n");
    for row in rows {
        let command = row.command.replace('|', "\\|");
        let evidence = row.evidence.replace('|', "\\|");
        md.push_str(&format!(
            "| {} | `{}` | {} µs | {} | `{}` | {} | {} | `{}` |\n",
            row.step, command, row.elapsed_us, row.unit, evidence, row.status, row.spawns, row.entry
        ));
    }
    md.push_str(&format!(
        "\nToplam: {total_us} µs/run ({:.3} runs/s). ← bare wall-clock değil; normalize birim µs/run, µs/view, µs/check, µs/test-binary.\n",
        1_000_000.0 / total_us.max(1) as f64
    ));
    let mut names: Vec<String> = fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_file())
        // The report is written after this listing, so counting it here would
        // either double-count a rerun's stale copy or quote its old size.
        .filter(|entry| entry.file_name() != "autopipeline-report.md")
        // The report is written after this listing, so its own size would be stale on a rerun.
        .filter(|entry| entry.file_name() != "autopipeline-report.md")
        .map(|entry| {
            format!(
                "{} ({} B)",
                entry.file_name().to_string_lossy(),
                entry.metadata().map(|m| m.len()).unwrap_or(0)
            )
        })
        .collect();
    names.sort();
    md.push_str(&format!(
        "\nartifacts ({} files in dir, this report included): {}\n",
        names.len() + 1,
        names.join(", ")
    ));
    let path = dir.join("autopipeline-report.md");
    fs::write(&path, md).map_err(|e| format!("cannot write report: {e}"))?;
    Ok(path.display().to_string())
}

fn artifact3d_rows(dir: &Path, mesh: &str) -> (Vec<PipelineRow>, Vec<String>) {
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    for (name, step) in [
        ("normals.png", "3d normals"),
        ("emissive.png", "3d emissive"),
        ("model.glb", "3d glb"),
        ("model.stl", "3d stl"),
        ("model.obj", "3d obj"),
        ("model.3mf", "3d 3mf"),
        ("model.step", "3d step"),
        ("turntable.png", "3d turntable"),
    ] {
        let path = dir.join(name);
        let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if bytes == 0 {
            errors.push(format!("3D artifact missing or empty: {}", path.display()));
        }
        rows.push(PipelineRow {
            step,
            command: format!("stat {}", path.display()),
            elapsed_us: 0,
            unit: "µs/artifact".into(),
            evidence: format!("{bytes} B"),
            status: if bytes > 0 { "PASS" } else { "FAIL" },
            spawns: 0,
            entry: "execute",
        });
    }
    let mesh_path = dir.join(mesh);
    let started = Instant::now();
    let report = scripts_rs::scene::inspect(&mesh_path.to_string_lossy().into_owned());
    let elapsed_us = started.elapsed().as_micros();
    let ok = report
        .as_ref()
        .map(|v| v.get("ok").and_then(Value::as_bool).unwrap_or(false))
        .unwrap_or(false);
    let body = match &report {
        Ok(v) => serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string()),
        Err(e) => json!({ "ok": false, "error": e }).to_string(),
    };
    let dest = dir.join("inspect-result.json");
    let written = fs::write(&dest, format!("{body}\n")).is_ok();
    if !ok {
        errors.push(format!("inspect round-trip failed: {body}"));
    }
    if !written {
        errors.push(format!("cannot write {}", dest.display()));
    }
    rows.push(PipelineRow {
        step: "inspect round-trip".into(),
        command: format!("inspect {}", mesh_path.display()),
        elapsed_us,
        unit: "µs/inspect".into(),
        evidence: format!("{} -> {}", dest.display(), body.replace('\n', " ")),
        status: if ok && written { "PASS" } else { "FAIL" },
        spawns: 0,
        entry: "scene::inspect",
    });
    (rows, errors)
}

fn autopipeline(o: &Options, execute_us: u128) -> Result<(), String> {
    let preset = o.autopipeline.as_deref().ok_or("autopipeline preset missing")?;
    let dir = PathBuf::from(o.autorun.as_deref().ok_or("--walsy-autorun <dir> required")?);
    let viewer = Path::new(o.html.as_deref().ok_or("--walsy-html <path> required")?);
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create out dir: {e}"))?;
    let total = Instant::now();
    let mut command = format!(
        "views_to_slices --walsy-autopipeline {preset} --walsy-autorun {}",
        dir.display()
    );
    if viewer != dir.join("viewer.html") {
        command.push_str(&format!(" --walsy-html {}", viewer.display()));
    }
    if o.hd {
        command.push_str(" --walsy-hd");
    }
    let mut rows = vec![PipelineRow {
        step: "sheet+carve+preview+viewer",
        command: command.clone(),
        elapsed_us: execute_us,
        unit: "µs/run".into(),
        evidence: format!(
            "{} | {} | {}",
            o.out,
            o.preview.as_deref().unwrap_or("-"),
            o.html.as_deref().unwrap_or("-")
        ),
        status: "PASS",
        spawns: 0,
        entry: "execute",
    }];
    let mut errors: Vec<String> = Vec::new();
    let (rows_3d, errors_3d) = artifact3d_rows(&dir, "model.glb");
    rows.extend(rows_3d);
    errors.extend(errors_3d);

    // Distinct pid+angle browser profiles; both renders exercise the same DOM gates.
    let dir_ref = dir.as_path();
    // Lint spends its time waiting on its own Chrome shots, so it overlaps the angle
    // renders instead of following them; rows still report in pipeline order.
    let (rendered, linted): (
        Vec<(i32, Result<(String, String, u128), String>, u128)>,
        Vec<(&str, Result<(String, u128), String>, usize, u128)>,
    ) = std::thread::scope(|scope| {
        let lint = scope.spawn(move || {
            ["check", "verify"]
                .into_iter()
                .map(|mode| {
                    let started = Instant::now();
                    let mut spawns = 0usize;
                    let result = lint_gate(dir_ref, mode, &mut spawns);
                    (mode, result, spawns, started.elapsed().as_micros())
                })
                .collect()
        });
        let rendered = [20, 115]
            .map(|angle| {
                scope.spawn(move || {
                    let started = Instant::now();
                    let result = render_angle(viewer, dir_ref, preset, angle, o.hd);
                    (angle, result, started.elapsed().as_micros())
                })
            })
            .into_iter()
            .zip([20, 115])
            .map(|(handle, angle)| {
                handle.join().unwrap_or_else(|_| {
                    (angle, Err("render thread panicked".into()), 0)
                })
            })
            .collect();
        (rendered, lint.join().unwrap_or_default())
    });
    for (angle, result, started_us) in rendered {
        match result {
            Ok((cmd, evidence, us)) => rows.push(PipelineRow {
                step: if angle == 20 { "render angle 20" } else { "render angle 115" },
                command: cmd,
                elapsed_us: us,
                spawns: 1,
                entry: "render_angle",
                unit: "µs/view".into(),
                evidence,
                status: "PASS",
            }),
            Err(e) => {
                rows.push(PipelineRow {
                    step: if angle == 20 { "render angle 20" } else { "render angle 115" },
                    command: command.clone(),
                    spawns: 1,
                    entry: "render_angle",
                    elapsed_us: started_us,
                    unit: "µs/view".into(),
                    evidence: format!("{}: {}", dir.join(format!("{preset}-angle-{angle}.png")).display(), e),
                    status: "FAIL",
                });
                errors.push(e);
            }
        }
    }

    let started = Instant::now();
    match negative_control(viewer, &dir) {
        Ok(message) => rows.push(PipelineRow {
            step: "negative control",
            command: "rename back -> rear in viewer payload".into(),
            spawns: 0,
            entry: "negative_control",
            elapsed_us: started.elapsed().as_micros(),
            unit: "µs/check".into(),
            evidence: format!(
                "{}: {}",
                dir.join("negative-control.txt").display(),
                message
            ),
            status: "PASS",
        }),
        Err(e) => {
            rows.push(PipelineRow {
                step: "negative control",
                command: "rename back -> rear in viewer payload".into(),
                spawns: 0,
                entry: "negative_control",
                elapsed_us: started.elapsed().as_micros(),
                unit: "µs/check".into(),
                evidence: e.clone(),
                status: "FAIL",
            });
            errors.push(e);
        }
    }

    let started = Instant::now();
    let mut spawns = 0usize;
    match pipeline_tests(&dir, &mut spawns) {
        Ok((evidence, us, count, controls)) => {
            rows.push(PipelineRow {
                step: "tests",
                command: format!("cargo test --offline -q --test × {count}"),
                spawns,
                entry: "pipeline_tests",
                elapsed_us: us,
                unit: "µs/test-binary".into(),
                evidence: format!("{evidence}; browser controls: {controls}"),
                status: "PASS",
            })
        }
        Err(e) => {
            rows.push(PipelineRow {
                step: "tests",
                command: "cargo test --offline -q --test".into(),
                // Measured: builds + binaries + unit suites, even when one of them failed.
                spawns,
                entry: "pipeline_tests",
                elapsed_us: started.elapsed().as_micros(),
                unit: "µs/test-binary".into(),
                evidence: dir.join("tests.log").display().to_string(),
                status: "FAIL",
            });
            errors.push(e);
        }
    }

    for (mode, result, spawns, started_us) in linted {
        let step = if mode == "check" { "lint check" } else { "lint verify" };
        let command = format!(
            "rust/lint-skill/target/release/lint-skill {mode} (rebuilds via cargo only when stale)"
        );
        match result {
            Ok((evidence, us)) => rows.push(PipelineRow {
                step,
                command,
                elapsed_us: us,
                spawns,
                entry: "lint_gate",
                unit: "µs/check".into(),
                evidence,
                status: "PASS",
            }),
            Err(e) => {
                rows.push(PipelineRow {
                    step,
                    command,
                    elapsed_us: started_us,
                    spawns,
                    entry: "lint_gate",
                    unit: "µs/check".into(),
                    evidence: e.clone(),
                    status: "FAIL",
                });
                errors.push(e);
            }
        }
    }

    let total_us = total.elapsed().as_micros() + execute_us;
    let total_spawns: usize = rows.iter().map(|row| row.spawns).sum();
    rows.push(PipelineRow {
        step: "total",
        command: command.clone(),
        spawns: total_spawns,
        entry: "autopipeline",
        elapsed_us: total_us,
        unit: format!("µs/run; {:.3} runs/s", 1_000_000.0 / total_us.max(1) as f64),
        evidence: dir.join("autopipeline-report.md").display().to_string(),
        status: if errors.is_empty() {
            "PASS"
        } else {
            "FAIL"
        },
    });
    let report = write_pipeline_report(&dir, preset, &rows, total_us)?;
    println!("autopipeline report -> {report}");
    for row in &rows {
        println!(
            "{}: {} µs ({}) -> {}",
            row.step, row.elapsed_us, row.unit, row.evidence
        );
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!("{}; report: {report}", errors.join("; ")))
    }
}

pub fn run() -> ExitCode {
    // Read argv directly so a literal `--` separator survives unchanged.
    let raw: Vec<OsString> = std::env::args_os().skip(1).collect();
    let refs: Vec<&OsString> = raw.iter().collect();
    let mut opts = match parse(&refs) {
        Ok(Some(opts)) => opts,
        Ok(None) => {
            print!("{}", help());
            return ExitCode::SUCCESS;
        }
        Err(message) => return fail(&message),
    };
    if let Some(text) = opts.print.take() {
        println!("{text}");
        return ExitCode::SUCCESS;
    }
    let started = Instant::now();
    if let Err(e) = execute(&mut opts) {
        eprintln!("{NAME}: {e}");
        let code = if e.starts_with("ERR: strict: ") { 3 } else { 1 };
        return ExitCode::from(code);
    }
    let execute_us = started.elapsed().as_micros();
    if opts.autopipeline.is_some()
        && let Err(e) = autopipeline(&opts, execute_us)
    {
        eprintln!("{NAME}: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn chrome_launch_race_retries_only_a_browser_launch_failure() {
        let markers = "code_sign_clone: ... Google Chrome Framework";
        assert!(chrome_launch_race(false, "", markers));
        assert!(!chrome_launch_race(true, "", markers));
        assert!(!chrome_launch_race(false, markers, ""));
        assert!(!chrome_launch_race(false, "", "some other chrome error"));
    }

    #[test]
    fn workspace_root_prefers_the_caller_checkout() {
        let built = Path::new("/build/worktree/rust/app");
        assert_eq!(
            workspace_root(Some(OsStr::new("/caller/checkout")), built, None),
            PathBuf::from("/caller/checkout")
        );
        assert_eq!(
            workspace_root(Some(OsStr::new("")), built, None),
            PathBuf::from("/build/worktree")
        );
        assert_eq!(workspace_root(None, built, None), PathBuf::from("/build/worktree"));
    }

    #[test]
    fn workspace_root_finds_the_installed_tree_without_walsy_root() {
        let skill = temp_dir("installed-root");
        fs::write(skill.join("SKILL.md"), b"# skill").unwrap();
        let exe = skill.join("bin/views_to_slices");
        let built = Path::new("/build/worktree/rust/app");
        assert_eq!(workspace_root(None, built, Some(&exe)), skill);
        assert_eq!(workspace_root(Some(OsStr::new("")), built, Some(&exe)), skill);
        assert_eq!(
            workspace_root(Some(OsStr::new("/caller/checkout")), built, Some(&exe)),
            PathBuf::from("/caller/checkout")
        );
        fs::remove_dir_all(&skill).unwrap();
    }

    #[test]
    fn ppm_head_skips_comments() {
        let bytes = b"P6\n# 255 in comment\n2 1\n255\n\x00\xff\x20\x30\x40\x50";
        let (w, h, max, at, count) = ppm_head(bytes).unwrap();
        assert_eq!((w, h, max, at, count), (2, 1, 255, 28, 2));
        let (_, _, px) = ppm_binary(bytes).unwrap();
        assert_eq!(px, vec![[0, 255, 32, 255], [48, 64, 80, 255]]);
    }

    #[test]
    fn ppm_rejects_wide_and_zero_max() {
        assert_eq!(
            ppm_binary(b"P6\n1 1\n65535\n\x00\x00\x00"),
            Err("bad PPM".into())
        );
        assert_eq!(
            ppm_ascii(b"P3\n1 1\n0\n0 0 0"),
            Err("bad PPM".into())
        );
    }

    #[test]
    fn ppm_rejects_huge_dimensions() {
        assert_eq!(
            ppm_binary(b"P6\n10001 1\n255\n"),
            Err("image too large".into())
        );
        assert_eq!(check_dims(10001, 1), Err("image too large".into()));
    }

    #[test]
    fn rejects_over_budget_pixel_count() {
        assert_eq!(check_dims(8192, 4096), Ok(MAX_PIXELS));
        assert_eq!(check_dims(8193, 4096), Err("image too large".into()));
    }

    #[test]
    fn parse_accepts_native_slice_count() {
        let args = raw(&["sheet", "out", "--walsy-slices", "0"]);
        let refs: Vec<&OsString> = args.iter().collect();
        let o = parse(&refs).unwrap().unwrap();
        assert_eq!(o.slices, Some(0));
        let args = raw(&["sheet", "out", "--walsy-slices", "-1"]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert_eq!(
            parse(&refs).err().as_deref(),
            Some("argument --walsy-slices: out of range: '-1' (max 128)")
        );
        let args = raw(&["sheet", "out", "--walsy-slices", "129"]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert_eq!(
            parse(&refs).err().as_deref(),
            Some("argument --walsy-slices: out of range: '129' (max 128)")
        );
        let args = raw(&["sheet", "out", "--walsy-slices", "9223372036854775807"]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert!(parse(&refs).is_err());
    }

    #[test]
    fn parse_accepts_abbreviations_and_rejects_ambiguous() {
        let args = raw(&["a", "b", "--sli=0", "--side=right", "--rou"]);
        let refs: Vec<&OsString> = args.iter().collect();
        let o = parse(&refs).unwrap().unwrap();
        assert_eq!(o.slices, Some(0));
        assert_eq!(o.side_nose, "right");
        assert!(o.rounded);
        assert_eq!(o.sheet, "a");
        assert_eq!(o.out, "b");
        let args = raw(&["a", "b", "--", "-x"]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert_eq!(
            parse(&refs).err().as_deref(),
            Some("unrecognized arguments: -x")
        );
        let args = raw(&["a", "b", "--walsy-s"]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert!(parse(&refs).is_err());
    }

    #[test]
    fn parse_rejects_side_nose_auto() {
        let args = raw(&["a", "b", "--walsy-side-nose=auto"]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert!(parse(&refs).is_err());
    }

    #[test]
    fn parse_help_and_usage_errors() {
        let args = raw(&["--he"]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert!(parse(&refs).unwrap().is_none());
        let args = raw(&["a"]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert_eq!(
            parse(&refs).err(),
            Some("the following arguments are required: out".into())
        );
    }

    #[test]
    fn parse_autorun_derives_outputs_and_keeps_explicit() {
        let args = raw(&["--walsy-compose", "grape", "--walsy-autorun", "out"]);
        let refs: Vec<&OsString> = args.iter().collect();
        let o = parse(&refs).unwrap().unwrap();
        assert_eq!(o.sheet, "-");
        assert_eq!(o.out, Path::new("out").join("slices.png").to_string_lossy());
        assert_eq!(
            o.preview.as_deref(),
            Some(Path::new("out").join("check.png").to_string_lossy().as_ref())
        );
        assert_eq!(
            o.html.as_deref(),
            Some(Path::new("out").join("viewer.html").to_string_lossy().as_ref())
        );

        let args = raw(&[
            "sheet.png",
            "--walsy-autorun",
            "out",
            "--walsy-html",
            "custom.html",
        ]);
        let refs: Vec<&OsString> = args.iter().collect();
        let o = parse(&refs).unwrap().unwrap();
        assert_eq!(o.sheet, "sheet.png");
        assert_eq!(o.out, Path::new("out").join("slices.png").to_string_lossy());
        assert_eq!(o.html.as_deref(), Some("custom.html"));
    }

    #[test]
    fn parse_view_accepts_the_autorun_preview() {
        // Autorun derives check.png as the preview, so --walsy-view is satisfied
        // by that derivation and must not demand an explicit --walsy-preview.
        let args = raw(&[
            "--walsy-compose",
            "apple",
            "--walsy-autorun",
            "out",
            "--walsy-view",
        ]);
        let refs: Vec<&OsString> = args.iter().collect();
        let o = parse(&refs).unwrap().unwrap();
        assert!(o.four_up);
        assert_eq!(
            o.preview.as_deref(),
            Some(Path::new("out").join("check.png").to_string_lossy().as_ref())
        );

        // Without autorun or an explicit preview the requirement still holds.
        let args = raw(&["sheet.png", "out.png", "--walsy-view"]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert_eq!(
            parse(&refs).err(),
            Some("argument --walsy-view: requires --walsy-preview".into())
        );
    }

    #[test]
    fn parse_compose_rejects_silent_sheet_positional() {
        let args = raw(&["--walsy-compose", "apple", "sheet.png", "out.png"]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert_eq!(
            parse(&refs).err(),
            Some("unrecognized arguments: positional sheet with --walsy-compose (sheet.png)".into())
        );
        let args = raw(&["--walsy-compose", "apple", "out.png"]);
        let refs: Vec<&OsString> = args.iter().collect();
        let o = parse(&refs).unwrap().unwrap();
        assert_eq!(o.sheet, "-");
        assert_eq!(o.out, "out.png");
    }

    #[test]
    fn parse_rejects_inspect_next_to_a_carve() {
        // inspect reads one PNG and exits; a carve flag in the same line would
        // otherwise be silently ignored.
        let args = raw(&["--walsy-inspect", "strip.png", "--walsy-strict"]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert_eq!(
            parse(&refs).err(),
            Some("argument --walsy-inspect: conflicts with other arguments".into())
        );
    }

    #[test]
    fn mesh_mode_is_exclusive() {
        let args = raw(&["--walsy-mesh", r#"{"op":"box"}"#]);
        let refs: Vec<&OsString> = args.iter().collect();
        let o = parse(&refs).unwrap().unwrap();
        assert_eq!(o.mesh.as_deref(), Some(r#"{"op":"box"}"#));

        let args = raw(&["--walsy-mesh", "{}", "--walsy-strict"]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert_eq!(
            parse(&refs).err(),
            Some("argument --walsy-mesh: conflicts with other arguments".into())
        );
    }

    #[test]
    fn inspect_refuses_a_non_file_path() {
        // A device or FIFO would stream forever; the type check fails first.
        assert_eq!(
            inspect(".").err(),
            Some(".: not a regular file".into())
        );
        // The positional sheet takes the same bounded reader.
        assert_eq!(load_image(".").err(), Some(".: not a regular file".into()));
    }

    #[test]
    fn parse_refuses_a_boolean_flag_as_a_value() {
        // `--walsy-spec --walsy-html` used to write a file named `--walsy-html`.
        let args = raw(&["--walsy-spec", "--walsy-html", "out.png"]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert_eq!(
            parse(&refs).err(),
            Some("argument --walsy-spec: expected one argument".into())
        );
    }

    #[test]
    fn parse_autopipeline_requires_preset_and_autorun() {
        let args = raw(&[
            "--walsy-autopipeline",
            "koltuk",
            "--walsy-autorun",
            "out",
        ]);
        let refs: Vec<&OsString> = args.iter().collect();
        let o = parse(&refs).unwrap().unwrap();
        assert_eq!(o.autopipeline.as_deref(), Some("koltuk"));
        assert_eq!(o.compose.as_deref(), Some("koltuk"));
        assert_eq!(o.sheet, "-");
        assert_eq!(o.out, Path::new("out").join("slices.png").to_string_lossy());

        let args = raw(&["--walsy-autopipeline", "koltuk"]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert_eq!(
            parse(&refs).err(),
            Some("the following arguments are required: --walsy-autorun <dir>".into())
        );

        let args = raw(&["--walsy-autopipeline", "nope", "--walsy-autorun", "out"]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert!(parse(&refs).is_err());
    }

    #[test]
    fn parse_sets_hd_only_when_asked() {
        let args = raw(&[
            "--walsy-autopipeline",
            "pear",
            "--walsy-hd",
            "--walsy-autorun",
            "out",
        ]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert!(parse(&refs).unwrap().unwrap().hd);
        let args = raw(&["--walsy-autopipeline", "pear", "--walsy-autorun", "out"]);
        let refs: Vec<&OsString> = args.iter().collect();
        assert!(!parse(&refs).unwrap().unwrap().hd);
    }

    #[test]
    fn png_dims_reads_ihdr_and_rejects_non_png() {
        let dir = std::env::temp_dir().join(format!("walsy-png-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let good = dir.join("good.png");
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&1440u32.to_be_bytes());
        bytes.extend_from_slice(&1080u32.to_be_bytes());
        fs::write(&good, &bytes).unwrap();
        assert_eq!(png_dims(&good.to_string_lossy()), Some((1440, 1080)));
        let bad = dir.join("bad.png");
        fs::write(&bad, b"not a png at all").unwrap();
        assert_eq!(png_dims(&bad.to_string_lossy()), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn negative_control_detects_renamed_key() {
        let html = "const EMBEDDED = {\"title\":\"x\",\"back\":\"a\"};\nconst DEG = 1;";
        assert_eq!(
            payload_keys(html).unwrap(),
            vec!["back".to_string(), "title".to_string()]
        );
        let broken = html.replacen("\"back\":", "\"rear\":", 1);
        assert_eq!(
            payload_keys(&broken).unwrap(),
            vec!["rear".to_string(), "title".to_string()]
        );
    }

    #[test]
    fn flatten_rejects_ragged_volume() {
        let vol = json!([[[[0, 0, 0, 255]]], [[]]]);
        assert!(flatten(&vol).is_err());
    }

    #[test]
    fn file_url_escapes_path_separators_and_reserved_bytes() {
        assert_eq!(
            file_url(Path::new("/tmp/walsy auto #1/viewer.html")),
            "file:///tmp/walsy%20auto%20%231/viewer.html"
        );
    }

    #[test]
    fn lint_binary_honours_walsy_lint_and_never_falls_back() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let (default, _) = lint_binary(&root, None).expect("default");
        assert_eq!(
            default,
            root.join("rust/lint-skill/target/release/lint-skill")
        );
        let missing = root.join("rust/lint-skill/missing-lint-skill");
        let error = lint_binary(&root, Some(missing.as_os_str())).expect_err("no fallback");
        assert!(
            error.contains("WALSY_LINT is set but is not a file"),
            "{error}"
        );
        let cargo = root.join("rust/lint-skill/Cargo.toml");
        let (chosen, stale) = lint_binary(&root, Some(cargo.as_os_str())).expect("override");
        assert_eq!(chosen, cargo);
        assert!(!stale, "an override must never trigger a rebuild");
    }

    #[test]
    fn view_agreement_compares_silhouettes_not_raw_dimensions() {
        let plane = |rows: usize, cols: usize, filled_rows: usize| {
            json!((0..rows).map(|r| (0..cols).map(|_| {
                let a = if r < filled_rows { 255 } else { 0 };
                [1, 2, 3, a]
            }).collect::<Vec<_>>()).collect::<Vec<_>>())
        };
        // Same silhouette on four differently sized panels: old size-only code
        // scored 0.628 on this shape; shared-axis profiles must agree fully.
        let consistent = json!([
            plane(4, 8, 4),
            plane(4, 3, 4),
            plane(3, 8, 3),
            plane(3, 8, 3),
        ]);
        assert_eq!(view_agreement(&consistent), 1.0);
        let broken = json!([
            plane(4, 8, 4),
            plane(4, 3, 1),
            plane(3, 8, 3),
            plane(3, 8, 3),
        ]);
        assert!(view_agreement(&broken) < 0.6, "{}", view_agreement(&broken));
    }

    #[test]
    fn view_agreement_maps_shared_axes_not_depth_to_height() {
        let view = |rows: usize, cols: usize, filled: fn(usize, usize) -> bool| {
            json!((0..rows).map(|r| (0..cols).map(|c| {
                let a = if filled(r, c) { 255 } else { 0 };
                [1, 2, 3, a]
            }).collect::<Vec<_>>()).collect::<Vec<_>>())
        };
        // top: depth rows 1..=2, width cols 1..=4; side: height rows 1..=2,
        // depth cols 1..=2; front/back: height rows 1..=2, width cols 1..=4.
        let top = view(4, 6, |r, c| (1..=2).contains(&r) && (1..=4).contains(&c));
        let side = view(3, 4, |r, c| (1..=2).contains(&r) && (1..=2).contains(&c));
        let front = view(3, 6, |r, c| (1..=2).contains(&r) && (1..=4).contains(&c));
        let views = json!([top, side, front.clone(), front]);
        assert_eq!(view_agreement(&views), 1.0);
    }

    #[test]
    fn chrome_retryable_covers_only_transient_failures() {
        assert!(chrome_retryable("chrome timed out after 20000ms; killed"));
        assert!(chrome_retryable("chrome spawn failed: no such file"));
        assert!(!chrome_retryable("chrome exit 5: bad --screenshot path"));
    }

    #[test]
    #[cfg(unix)]
    fn chrome_run_kills_a_hung_child_at_the_deadline() {
        let start = Instant::now();
        let mut command = Command::new("sleep");
        command.arg("30");
        let result = chrome_run(command, Duration::from_millis(300));
        let error = result.expect_err("hung chrome must not return Ok");
        assert!(error.contains("timed out"), "{error}");
        // A loaded gate host can delay a 300 ms deadline check by seconds; 15 s still
        // catches a failed kill_tree (the child sleeps 30 s) without a flaky gate.
        assert!(start.elapsed() < Duration::from_secs(15), "deadline not enforced");
    }

    #[test]
    fn a6_harness_contract_and_negative_result_parsing() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        a6_contract(&root).expect("a6 contract");
        a7_contract(&root).expect("a7 contract");
        let good: Value =
            serde_json::from_str(r#"{"ok":true,"negativeControl":true,"keys":9}"#).unwrap();
        assert!(good.get("ok").and_then(Value::as_bool).unwrap());
        assert!(good.get("negativeControl").and_then(Value::as_bool).unwrap());
        assert_eq!(good.get("keys").and_then(Value::as_u64), Some(9));
        let bad: Value = serde_json::from_str(r#"{"ok":false,"negative":true}"#).unwrap();
        assert!(!bad.get("ok").and_then(Value::as_bool).unwrap());
        assert!(bad.get("negative").and_then(Value::as_bool).unwrap());
    }

    #[test]
    #[ignore = "manual: runs two headless Chrome arms"]
    fn a7_chrome_positive_and_negative_control() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = temp_dir("a7-chrome");
        let positive = a7_chrome(&root, false, &dir).expect("a7 positive");
        let negative = a7_chrome(&root, true, &dir).expect("a7 negative");
        for key in [
            "ok", "loaded", "helper", "order_ok", "contiguous_ok", "single_ok", "linked",
        ] {
            assert!(
                positive.get(key).and_then(Value::as_bool).unwrap_or(false),
                "{key} false: {positive}"
            );
        }
        assert!(!positive.get("negative").and_then(Value::as_bool).unwrap_or(true));
        assert!(negative.get("negative").and_then(Value::as_bool).unwrap_or(false));
        assert!(!negative.get("ok").and_then(Value::as_bool).unwrap_or(true));
        assert!(!negative.get("order_ok").and_then(Value::as_bool).unwrap_or(true));
        assert!(
            !negative
                .get("contiguous_ok")
                .and_then(Value::as_bool)
                .unwrap_or(true)
        );
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("walsy-scripts-{tag}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn strict_refusal_leaves_an_existing_sheet_untouched() {
        let dir = temp_dir("strict-sheet");
        let shape = dir.join("views.shape");
        fs::write(
            &shape,
            "view 40 40\nrect 4,14 36,26 fill=#be8724 edge=#18181e\n\
             view 40 40\nrect 12,4 28,36 fill=#92a0b2 edge=#18181e\n\
             view 40 40\nrect 14,6 26,34 fill=#7a4c2a edge=#18181e\n\
             view 40 40\nrect 4,14 36,26 fill=#be8724 edge=#18181e\n",
        )
        .unwrap();
        let out = dir.join("slices.png");
        let sheet = dir.join("slices-sheet.png");
        fs::write(&sheet, b"keep me").unwrap();
        let spec_out = dir.join("specs.json");
        let args = raw(&[
            "--walsy-shape",
            shape.to_str().unwrap(),
            out.to_str().unwrap(),
            "--walsy-spec",
            spec_out.to_str().unwrap(),
            "--walsy-slices",
            "1",
            "--walsy-strict",
        ]);
        let refs: Vec<&OsString> = args.iter().collect();
        let mut o = parse(&refs).unwrap().expect("parsed options");
        let error = execute(&mut o).expect_err("one slice must fail strict");
        assert!(error.contains("fewer than 2 slices"), "{error}");
        assert_eq!(fs::read(&sheet).unwrap(), b"keep me", "sheet must survive refusal");
        assert!(!out.exists(), "no strip on refusal");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn inspect_ignores_a_foreign_specs_slice_width() {
        let dir = temp_dir("inspect-spec");
        let strip = dir.join("slices.png");
        let path = strip.to_str().unwrap();
        write_image(path, 8, 2, &[[0, 0, 0, 255]; 16]).unwrap();
        let spec = dir.join("specs.json");
        let write = |value: Value| fs::write(&spec, value.to_string()).unwrap();
        write(json!({"strip": "other.png", "slices": 2, "sliceWidth": 4, "sliceHeight": 2}));
        assert_eq!(spec_slice_width(Some(&spec), path, 8, 2), None, "foreign strip");
        write(json!({"strip": "slices.png", "slices": 2, "sliceWidth": 4, "sliceHeight": 2}));
        assert_eq!(spec_slice_width(Some(&spec), path, 8, 2), Some(4), "own strip");
        write(json!({"strip": "slices.png", "slices": 2, "sliceWidth": 5, "sliceHeight": 2}));
        assert_eq!(spec_slice_width(Some(&spec), path, 8, 2), None, "width mismatch");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn verdict_lists_the_generated_sheet() {
        let args = raw(&[
            "--walsy-shape",
            "views.shape",
            "--walsy-spec",
            "specs.json",
            "out/slices.png",
        ]);
        let refs: Vec<&OsString> = args.iter().collect();
        let o = parse(&refs).unwrap().expect("parsed options");
        assert_eq!(sheet_path(&o).as_deref(), Some("out/slices-sheet.png"));
        let args = raw(&["--walsy-shape", "views.shape", "out/slices.png"]);
        let refs: Vec<&OsString> = args.iter().collect();
        let o = parse(&refs).unwrap().expect("parsed options");
        assert_eq!(sheet_path(&o), None, "no sheet without --walsy-spec");
    }

    #[test]
    fn beside_keeps_the_parent_and_adds_the_extension() {
        assert_eq!(beside("a.b/slices", "-sheet", "png"), "a.b/slices-sheet.png");
        assert_eq!(
            beside("/tmp/a.b/slices.png", "-sheet", "png"),
            "/tmp/a.b/slices-sheet.png"
        );
        assert_eq!(beside("slices", "-sheet", "png"), "slices-sheet.png");
    }
}
