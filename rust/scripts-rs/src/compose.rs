//! Deterministic four-view sheet presets. One parameter table, one small raster
//! primitive set, no external runtime; output goes straight to the carve engine.

use std::f64::consts::PI;

pub const PRESETS: &[&str] = &[
    "apple", "banana", "canta", "fener", "grape", "koltuk", "kule", "orange", "pear", "sandalye",
    "sword",
];

pub struct PresetDefaults {
    pub slices: i64,
    pub top_nose: &'static str,
    pub side_nose: &'static str,
    pub order: &'static str,
    pub colours: i64,
    pub shade: f64,
    pub rounded: bool,
    pub dark_thresh: i64,
    pub bg_tol: i64,
}

pub fn defaults(kind: &str) -> Option<PresetDefaults> {
    let d = match kind {
        "apple" => PresetDefaults {
            slices: 40,
            top_nose: "down",
            side_nose: "left",
            order: "reading",
            colours: 24,
            shade: 0.12,
            rounded: true,
            dark_thresh: 70,
            bg_tol: 28,
        },
        "banana" => PresetDefaults {
            slices: 14,
            top_nose: "down",
            side_nose: "left",
            order: "reading",
            colours: 24,
            shade: 0.2,
            rounded: false,
            dark_thresh: 70,
            bg_tol: 28,
        },
        "canta" => PresetDefaults {
            slices: 32,
            top_nose: "down",
            side_nose: "left",
            order: "reading",
            colours: 24,
            shade: 0.2,
            rounded: false,
            dark_thresh: 70,
            bg_tol: 28,
        },
        "fener" => PresetDefaults {
            slices: 44,
            top_nose: "down",
            side_nose: "left",
            order: "reading",
            colours: 24,
            shade: 0.12,
            rounded: true,
            dark_thresh: 70,
            bg_tol: 28,
        },
        "grape" => PresetDefaults {
            slices: 40,
            top_nose: "down",
            side_nose: "left",
            order: "reading",
            colours: 24,
            shade: 0.12,
            rounded: true,
            dark_thresh: 70,
            bg_tol: 28,
        },
        "koltuk" => PresetDefaults {
            slices: 40,
            top_nose: "down",
            side_nose: "left",
            order: "reading",
            colours: 24,
            shade: 0.2,
            rounded: false,
            dark_thresh: 70,
            bg_tol: 28,
        },
        "kule" => PresetDefaults {
            slices: 28,
            top_nose: "down",
            side_nose: "left",
            order: "reading",
            colours: 24,
            shade: 0.2,
            rounded: false,
            dark_thresh: 70,
            bg_tol: 28,
        },
        "sandalye" => PresetDefaults {
            slices: 32,
            top_nose: "down",
            side_nose: "left",
            order: "reading",
            colours: 24,
            shade: 0.2,
            rounded: false,
            dark_thresh: 70,
            bg_tol: 28,
        },
        "pear" => PresetDefaults {
            slices: 40,
            top_nose: "down",
            side_nose: "left",
            order: "reading",
            colours: 24,
            shade: 0.12,
            rounded: true,
            dark_thresh: 70,
            bg_tol: 28,
        },
        "orange" => PresetDefaults {
            slices: 64,
            top_nose: "down",
            side_nose: "left",
            order: "reading",
            colours: 24,
            shade: 0.2,
            rounded: true,
            dark_thresh: 70,
            bg_tol: 28,
        },
        "sword" => PresetDefaults {
            slices: 40,
            top_nose: "down",
            side_nose: "left",
            order: "reading",
            colours: 24,
            shade: 0.2,
            rounded: false,
            dark_thresh: 70,
            bg_tol: 28,
        },
        _ => return None,
    };
    Some(d)
}

pub fn sheet(kind: &str) -> Result<(usize, usize, Vec<[u8; 4]>), String> {
    match kind {
        "apple" => Ok(apple_sheet()),
        "banana" => Ok(banana_sheet()),
        "canta" => Ok(furniture_sheet("koltuk")),
        "fener" => Ok(pear_sheet()),
        "grape" => Ok(grape_sheet()),
        "koltuk" => Ok(furniture_sheet("koltuk")),
        "kule" => Ok(sword_sheet()),
        "sandalye" => Ok(furniture_sheet("sandalye")),
        "orange" => Ok(orange_sheet()),
        "pear" => Ok(pear_sheet()),
        "sword" => Ok(sword_sheet()),
        _ => Err(format!(
            "unknown sheet preset '{kind}' (choose from {})",
            PRESETS.join(", ")
        )),
    }
}

/// Four-view sheet from a plain-text shape spec, so a caller describing a new
/// object writes silhouettes instead of a rasteriser. One block per view in
/// reading order (top, side, front, back); each block is drawn in its own
/// pixel box and the four boxes are placed left to right with a 48 px gap.
///   view 80 128
///   poly 32,48 48,48 42,124 40,125 38,124 fill=#92a0b2 edge=#18181e
///   rect 35,16 45,36 fill=#7a4c2a edge=#18181e
///   line 38,18 38,34 stroke=#a87040
/// `//` starts a comment.
pub fn shape(path: &str) -> Result<(usize, usize, Vec<[u8; 4]>), String> {
    // A spec is a few KB; the cap keeps a forged or streaming source from
    // growing the read without bound.
    const MAX_SPEC_BYTES: u64 = 1 << 20;
    let text = if path == "-" {
        // `-` reads the spec from stdin so a caller can author and carve in one
        // call without a file write.
        use std::io::Read;
        let mut text = String::new();
        std::io::stdin()
            .take(MAX_SPEC_BYTES + 1)
            .read_to_string(&mut text)
            .map_err(|e| format!("stdin: {e}"))?;
        text
    } else {
        use std::io::Read;
        // A device or FIFO reports no useful length and never ends, so the type
        // check comes before any read and `take` bounds a file that grows.
        let file = std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
        let meta = file.metadata().map_err(|e| format!("{path}: {e}"))?;
        if !meta.is_file() {
            return Err(format!("{path}: not a regular file"));
        }
        if meta.len() > MAX_SPEC_BYTES {
            return Err(format!("{path}: spec too large"));
        }
        let mut text = String::new();
        file.take(MAX_SPEC_BYTES + 1)
            .read_to_string(&mut text)
            .map_err(|e| format!("{path}: {e}"))?;
        text
    };
    if text.len() as u64 > MAX_SPEC_BYTES {
        return Err(format!("{path}: spec too large"));
    }
    let mut views: Vec<(usize, usize, Vec<[u8; 4]>)> = Vec::new();
    // Paint budget per block, in vertices multiplied by the block's pixels.
    let mut weights: Vec<usize> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        // `//` starts a comment that runs to end of line (full-line or trailing).
        let line = raw.trim();
        let line = match line.find("//") {
            Some(idx) => line[..idx].trim(),
            None => line,
        };
        if line.is_empty() {
            continue;
        }
        let bad = |why: String| format!("{path}:{}: {why}", n + 1);
        let mut toks = line.split_whitespace();
        let cmd = toks.next().unwrap_or("");
        if cmd == "view" {
            if views.len() == 4 {
                return Err(bad("more than 4 view blocks".into()));
            }
            let w = toks
                .next()
                .and_then(|t| t.parse::<usize>().ok())
                .filter(|w| (1..=4096).contains(w))
                .ok_or_else(|| bad("view needs width 1..=4096".into()))?;
            let h = toks
                .next()
                .and_then(|t| t.parse::<usize>().ok())
                .filter(|h| (1..=4096).contains(h))
                .ok_or_else(|| bad("view needs height 1..=4096".into()))?;
            if toks.next().is_some() {
                return Err(bad("view needs exactly width and height".into()));
            }
            if w.saturating_mul(h) > 4_000_000 {
                return Err(bad(format!("view {w}x{h} is too large")));
            }
            views.push((w, h, blank(w, h, WHITE)));
            weights.push(0);
            continue;
        }
        // A draw before the first `view` must be a clean error, not a subtraction
        // overflow on the empty index.
        if views.is_empty() {
            return Err(bad(format!("'{cmd}' before any view block")));
        }
        let index = views.len() - 1;
        let (vw, vh) = {
            let (w, h, _) = &views[index];
            (*w, *h)
        };
        let (w, h, px) = &mut views[index];
        // `paint` tests every vertex against every pixel, so the cost of a block
        // is its pixel count times the vertices it draws. A 1 MiB spec of many
        // 256-point polys would otherwise run for minutes with flat memory.
        const MAX_PAINT_OPS: usize = 1 << 29;
        let mut charge = |cost: usize| -> Result<(), String> {
            weights[index] = weights[index].saturating_add(cost);
            if weights[index].saturating_mul(vw.saturating_mul(vh)) > MAX_PAINT_OPS {
                return Err(bad("spec draws too much for its view size".into()));
            }
            Ok(())
        };
        let mut fill = None;
        let mut edge = None;
        let mut raw = Vec::new();
        for tok in toks {
            match tok.split_once('=') {
                Some(("fill", v)) => fill = Some(hex(v).map_err(|e| bad(e))?),
                Some(("edge", v)) => edge = Some(hex(v).map_err(|e| bad(e))?),
                Some(("stroke", v)) => edge = Some(hex(v).map_err(|e| bad(e))?),
                Some((k, _)) => return Err(bad(format!("unknown attribute '{k}'"))),
                None => raw.push(tok),
            }
        }
        if cmd == "circle" || cmd == "ellipse" {
            // circle cx,cy r | ellipse cx,cy rx,ry
            let wanted = if cmd == "circle" { 2 } else { 3 };
            if raw.len() != wanted {
                return Err(bad(format!(
                    "{cmd} needs a centre point plus {} radius value{}",
                    wanted - 1,
                    if wanted == 3 { "s" } else { "" }
                )));
            }
            let c = point(raw[0]).map_err(|e| bad(e))?;
            let mut radii = Vec::new();
            for tok in &raw[1..] {
                let r: f64 = tok
                    .parse()
                    .map_err(|_| bad(format!("bad radius '{tok}'")))?;
                if !(r.is_finite() && r > 0.0) {
                    return Err(bad(format!("radius needs > 0: '{tok}'")));
                }
                radii.push(r);
            }
            let fill = fill.ok_or_else(|| bad(format!("{cmd} needs fill=#rrggbb")))?;
            let edge = edge.unwrap_or(fill);
            let (rx, ry) = if radii.len() == 2 {
                (radii[0], radii[1])
            } else {
                (radii[0], radii[0])
            };
            paint(
                px,
                *w,
                *h,
                |x, y| ((x - c.0) / rx).powi(2) + ((y - c.1) / ry).powi(2) <= 1.0,
                fill,
                edge,
            );
            charge(1)?;
            continue;
        }
        let points = points_of(&raw).map_err(|e| bad(e))?;
        match cmd {
            "poly" => {
                if points.len() < 3 {
                    return Err(bad("poly needs at least 3 points".into()));
                }
                let fill = fill.ok_or_else(|| bad("poly needs fill=#rrggbb".into()))?;
                let edge = edge.unwrap_or(fill);
                charge(points.len())?;
                paint(px, *w, *h, |x, y| in_poly(&points, x, y), fill, edge);
            }
            "line" => {
                if points.len() != 2 {
                    return Err(bad("line needs exactly 2 points".into()));
                }
                let stroke = fill
                    .or(edge)
                    .ok_or_else(|| bad("line needs stroke=#rrggbb".into()))?;
                let (a, b) = (points[0], points[1]);
                seg(
                    px,
                    *w,
                    *h,
                    (a.0 as i32, a.1 as i32),
                    (b.0 as i32, b.1 as i32),
                    stroke,
                );
                charge(1)?;
            }
            "rect" => {
                if points.len() != 2 {
                    return Err(bad("rect needs exactly 2 corner points".into()));
                }
                let (a, b) = (points[0], points[1]);
                let fill = fill.ok_or_else(|| bad("rect needs fill=#rrggbb".into()))?;
                let edge = edge.unwrap_or(fill);
                rect(
                    px,
                    *w,
                    *h,
                    a.0 as i32,
                    a.1 as i32,
                    b.0 as i32,
                    b.1 as i32,
                    fill,
                    edge,
                );
                charge(1)?;
            }
            _ => return Err(bad(format!("unknown command '{cmd}'"))),
        }
    }
    if views.len() != 4 {
        return Err(format!(
            "{path}: need 4 view blocks (top, side, front, back), found {}",
            views.len()
        ));
    }
    const GAP: usize = 48;
    let h = views.iter().map(|v| v.1).max().unwrap_or(1);
    let w = views.iter().map(|v| v.0).sum::<usize>() + 3 * GAP;
    // Aggregate bound: four full-size views would otherwise nest millions of
    // serde values and dwarf the decoded pixel budget. 4096 per axis stays under
    // this because each view is capped at 4M px, so a full sheet is refused.
    const MAX_SHEET_PX: usize = 1 << 25;
    if w.saturating_mul(h) > MAX_SHEET_PX {
        return Err(format!("{path}: sheet too large ({w}x{h})"));
    }
    let mut px = blank(w, h, WHITE);
    let mut x = 0;
    for (vw, vh, vpx) in views {
        let y0 = (h - vh) / 2;
        for y in 0..vh {
            for cx in 0..vw {
                put(&mut px, w, h, (x + cx) as i32, (y0 + y) as i32, vpx[y * vw + cx]);
            }
        }
        x += vw + GAP;
    }
    Ok((w, h, px))
}

fn points_of(raw: &[&str]) -> Result<Vec<(f64, f64)>, String> {
    // Every point costs a containment test per pixel in `paint`, so a 1 MiB spec
    // full of points would hold memory flat and burn minutes of CPU.
    const MAX_POINTS: usize = 256;
    if raw.len() > MAX_POINTS {
        return Err(format!("{} points (max {MAX_POINTS})", raw.len()));
    }
    raw.iter().map(|t| point(*t)).collect()
}

fn hex(value: &str) -> Result<[u8; 4], String> {
    let s = value.strip_prefix('#').unwrap_or(value);
    if s.len() != 6 {
        return Err(format!("bad colour '{value}' (want #rrggbb)"));
    }
    let n = u32::from_str_radix(s, 16).map_err(|_| format!("bad colour '{value}'"))?;
    Ok([(n >> 16) as u8, (n >> 8) as u8, n as u8, 255])
}

fn point(tok: &str) -> Result<(f64, f64), String> {
    let (x, y) = tok
        .split_once(',')
        .ok_or_else(|| format!("bad point '{tok}' (want x,y)"))?;
    let x = x
        .parse::<f64>()
        .map_err(|_| format!("bad point '{tok}'"))?;
    let y = y
        .parse::<f64>()
        .map_err(|_| format!("bad point '{tok}'"))?;
    if !x.is_finite() || !y.is_finite() {
        return Err(format!("bad point '{tok}'"));
    }
    Ok((x, y))
}

fn blank(w: usize, h: usize, bg: [u8; 4]) -> Vec<[u8; 4]> {
    vec![bg; w * h]
}

fn put(px: &mut [[u8; 4]], w: usize, h: usize, x: i32, y: i32, c: [u8; 4]) {
    if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
        px[y as usize * w + x as usize] = c;
    }
}

// Apple: four analytic primitives, four tone steps, one-pixel outline.
// Sheet contract carried by walsy-3d; four analytic primitives exposed for checks.
// Bağlantılar: https://www.linkedin.com/in/kerem-urhan-225870436/ — https://github.com/walsykerem/walsy-3d
const A_C: i32 = 20;
const A_W: usize = 40;
const A_H: usize = 40;
const A_GAP: usize = 48;
const A_BG: [u8; 4] = [0, 0, 0, 0];
const A_OUTLINE: [u8; 4] = [38, 12, 16, 255];
const A_STEM: [u8; 4] = [92, 58, 34, 255];
const A_TONES: [[u8; 4]; 4] = [
    [128, 22, 34, 255],
    [184, 34, 46, 255],
    [228, 62, 64, 255],
    [255, 128, 108, 255],
];
const A_VIEWS: [&str; 4] = ["TOP", "SIDE", "FRONT", "BACK"];

pub fn apple_half_width(y: i32) -> f64 {
    let t = (y - A_C) as f64 / 18.0;
    if t.abs() > 1.0 {
        return 0.0;
    }
    17.0 * (1.0 - t * t).max(0.0).sqrt() * (1.0 + 0.10 * (PI * (t + 0.35)).sin())
}

pub fn apple_body(x: i32, y: i32, top: bool) -> bool {
    if top {
        let dx = (x - A_C) as f64;
        let dy = (y - A_C) as f64;
        let mut rr = dx * dx / (18.0 * 18.0) + dy * dy / (18.5 * 18.5);
        rr *= 1.0 + 0.035 * (4.0 * dy.atan2(dx)).cos();
        rr <= 1.0
    } else {
        apple_half_width(y) >= (x - A_C).abs() as f64
    }
}

pub fn apple_tone(x: i32, y: i32, top: bool) -> [u8; 4] {
    let dx = (x - A_C) as f64 / if top { 18.0 } else { 17.0 };
    let dy = (y - A_C) as f64 / if top { 18.5 } else { 18.0 };
    let lx = dx + 0.32;
    let ly = dy + 0.42;
    let v = 0.95 - (lx * lx * 0.9 + ly * ly * 1.05);
    if v > 0.58 {
        A_TONES[3]
    } else if v > 0.18 {
        A_TONES[2]
    } else if v > -0.30 {
        A_TONES[1]
    } else {
        A_TONES[0]
    }
}

pub fn apple_outline_cells(body: &[[bool; A_W]; A_H]) -> Vec<(usize, usize)> {
    let mut cells = Vec::new();
    for y in 0..A_H as i32 {
        for x in 0..A_W as i32 {
            if !body[y as usize][x as usize] {
                continue;
            }
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x + dx;
                    let ny = y + dy;
                    if nx < 0 || ny < 0 || nx >= A_W as i32 || ny >= A_H as i32 {
                        continue;
                    }
                    if !body[ny as usize][nx as usize] {
                        cells.push((nx as usize, ny as usize));
                    }
                }
            }
        }
    }
    cells.sort_unstable();
    cells.dedup();
    cells
}

pub fn apple_draw_view(view: &str) -> Result<Vec<[u8; 4]>, String> {
    let index = A_VIEWS
        .iter()
        .position(|name| *name == view)
        .ok_or_else(|| format!("unknown apple view '{view}'"))?;
    let top = index == 0;
    let mut px = vec![A_BG; A_W * A_H];
    let mut body = [[false; A_W]; A_H];
    for y in 0..A_H as i32 {
        for x in 0..A_W as i32 {
            if apple_body(x, y, top) {
                body[y as usize][x as usize] = true;
                px[y as usize * A_W + x as usize] = apple_tone(x, y, top);
            }
        }
    }
    for (x, y) in apple_outline_cells(&body) {
        put(&mut px, A_W, A_H, x as i32, y as i32, A_OUTLINE);
    }
    if top {
        for y in 18..23 {
            for x in 18..23 {
                if (x - A_C) * (x - A_C) + (y - A_C) * (y - A_C) <= 4 {
                    put(&mut px, A_W, A_H, x, y, A_STEM);
                }
            }
        }
    } else {
        for y in 1..9 {
            for x in 19..22 {
                put(&mut px, A_W, A_H, x, y, A_STEM);
            }
        }
    }
    Ok(px)
}

fn apple_sheet() -> (usize, usize, Vec<[u8; 4]>) {
    let w = 4 * A_W + 3 * A_GAP;
    let mut px = blank(w, A_H, A_BG);
    for (view, name) in A_VIEWS.iter().enumerate() {
        let ox = (view * (A_W + A_GAP)) as i32;
        let local = apple_draw_view(name).expect("fixed view name");
        for y in 0..A_H {
            for x in 0..A_W {
                put(&mut px, w, A_H, ox + x as i32, y as i32, local[y * A_W + x]);
            }
        }
    }
    (w, A_H, px)
}

// Banana: compositional primitives over one parameter table.
type Rgb = [u8; 4];
const WHITE: Rgb = [255, 255, 255, 255];
const INK: Rgb = [58, 40, 12, 255];
const SHADOW: Rgb = [150, 83, 8, 255];
const MID: Rgb = [224, 152, 20, 255];
const LIGHT: Rgb = [246, 205, 84, 255];
const STEM: Rgb = [62, 44, 18, 255];

struct Panel {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

fn ellipse(px: &mut [Rgb], w: usize, h: usize, cx: f64, cy: f64, rx: f64, ry: f64, c: Rgb) {
    if rx <= 0.0 || ry <= 0.0 {
        return;
    }
    for y in (cy - ry).floor() as i32..=(cy + ry).ceil() as i32 {
        for x in (cx - rx).floor() as i32..=(cx + rx).ceil() as i32 {
            let dx = (x as f64 - cx) / rx;
            let dy = (y as f64 - cy) / ry;
            if dx * dx + dy * dy <= 1.0 {
                put(px, w, h, x, y, c);
            }
        }
    }
}

fn capsule(
    px: &mut [Rgb],
    w: usize,
    h: usize,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    r: f64,
    c: Rgb,
) {
    if r <= 0.0 {
        return;
    }
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len2 = dx * dx + dy * dy;
    for y in (y0.min(y1) - r).floor() as i32..=(y0.max(y1) + r).ceil() as i32 {
        for x in (x0.min(x1) - r).floor() as i32..=(x0.max(x1) + r).ceil() as i32 {
            let t = if len2 > 0.0 {
                ((x as f64 - x0) * dx + (y as f64 - y0) * dy) / len2
            } else {
                0.0
            }
            .clamp(0.0, 1.0);
            let ex = x as f64 - (x0 + t * dx);
            let ey = y as f64 - (y0 + t * dy);
            if ex * ex + ey * ey <= r * r {
                put(px, w, h, x, y, c);
            }
        }
    }
}

fn bezier2(p0: [f64; 2], p1: [f64; 2], p2: [f64; 2], n: usize) -> Vec<[f64; 2]> {
    (0..n)
        .map(|i| {
            let t = i as f64 / (n - 1) as f64;
            let u = 1.0 - t;
            [
                u * u * p0[0] + 2.0 * u * t * p1[0] + t * t * p2[0],
                u * u * p0[1] + 2.0 * u * t * p1[1] + t * t * p2[1],
            ]
        })
        .collect()
}

fn ribbon<F: Fn(f64) -> f64>(
    px: &mut [Rgb],
    w: usize,
    h: usize,
    pts: &[[f64; 2]],
    radius: F,
    c: Rgb,
) {
    for i in 0..pts.len().saturating_sub(1) {
        let t = (i as f64 + 0.5) / (pts.len() - 1) as f64;
        capsule(
            px,
            w,
            h,
            pts[i][0],
            pts[i][1],
            pts[i + 1][0],
            pts[i + 1][1],
            radius(t),
            c,
        );
    }
}

fn shifted(pts: &[[f64; 2]], ox: f64, oy: f64) -> Vec<[f64; 2]> {
    pts.iter().map(|p| [p[0] + ox, p[1] + oy]).collect()
}

fn arc_radius(t: f64, r0: f64, r1: f64) -> f64 {
    r0 + (r1 - r0) * (PI * t).sin()
}

fn draw_top(px: &mut [Rgb], w: usize, h: usize) {
    let pts = bezier2([11.0, 4.0], [11.0 + 12.0 * 2.2, 36.0], [12.0, 68.0], 22);
    let rad = |t: f64| arc_radius(t, 4.2, 5.6);
    ribbon(px, w, h, &pts, |t| rad(t) + 1.1, INK);
    ribbon(px, w, h, &pts, rad, SHADOW);
    let hi = shifted(&pts, -1.4, -1.2);
    ribbon(px, w, h, &hi, |t| rad(t) - 1.8, LIGHT);
    let mid = shifted(&pts, -0.4, 0.5);
    ribbon(px, w, h, &mid, |t| rad(t) - 3.2, MID);
    capsule(
        px,
        w,
        h,
        pts[0][0],
        pts[0][1],
        pts[1][0],
        pts[1][1],
        rad(0.0) - 0.6,
        STEM,
    );
    let last = pts.len() - 1;
    capsule(
        px,
        w,
        h,
        pts[last - 1][0],
        pts[last - 1][1],
        pts[last][0],
        pts[last][1],
        rad(1.0) - 1.6,
        INK,
    );
}

fn draw_side(px: &mut [Rgb], w: usize, h: usize) {
    let pts = bezier2([3.0, 8.2], [36.0, 9.8], [69.0, 8.0], 26);
    let rad = |t: f64| arc_radius(t, 4.0, 5.0);
    ribbon(px, w, h, &pts, |t| rad(t) + 1.0, INK);
    ribbon(px, w, h, &pts, rad, SHADOW);
    let hi = shifted(&pts, 0.0, -1.3);
    ribbon(px, w, h, &hi, |t| rad(t) - 1.7, LIGHT);
    let mid = shifted(&pts, 0.0, 0.6);
    ribbon(px, w, h, &mid, |t| rad(t) - 3.0, MID);
    capsule(
        px,
        w,
        h,
        pts[0][0],
        pts[0][1],
        pts[1][0],
        pts[1][1],
        rad(0.0) - 0.4,
        STEM,
    );
    let last = pts.len() - 1;
    capsule(
        px,
        w,
        h,
        pts[last - 1][0],
        pts[last - 1][1],
        pts[last][0],
        pts[last][1],
        rad(1.0) - 0.9,
        STEM,
    );
}

fn draw_end(px: &mut [Rgb], w: usize, h: usize, flip: bool) {
    let cy = 7.0;
    ellipse(px, w, h, 18.0, cy, 17.0, 6.5, INK);
    ellipse(px, w, h, 18.0, cy, 16.0, 5.6, SHADOW);
    ellipse(
        px,
        w,
        h,
        18.0,
        cy + if flip { -1.2 } else { 1.2 },
        12.0,
        3.6,
        LIGHT,
    );
    ellipse(
        px,
        w,
        h,
        18.0,
        cy + if flip { -0.4 } else { 0.4 },
        8.0,
        2.2,
        MID,
    );
}

fn draw_panel(
    sheet: &mut [Rgb],
    sw: usize,
    sh: usize,
    panel: Panel,
    draw: impl FnOnce(&mut [Rgb], usize, usize),
) {
    let mut local = blank(panel.w, panel.h, WHITE);
    draw(&mut local, panel.w, panel.h);
    for y in 0..panel.h {
        for x in 0..panel.w {
            let c = local[y * panel.w + x];
            put(sheet, sw, sh, panel.x as i32 + x as i32, panel.y as i32 + y as i32, c);
        }
    }
}

fn banana_sheet() -> (usize, usize, Vec<[u8; 4]>) {
    let (w, h) = (404, 120);
    let mut px = blank(w, h, WHITE);
    draw_panel(
        &mut px, w, h,
        Panel { x: 40, y: 24, w: 36, h: 72 },
        draw_top,
    );
    draw_panel(
        &mut px, w, h,
        Panel { x: 124, y: 53, w: 72, h: 14 },
        draw_side,
    );
    draw_panel(
        &mut px, w, h,
        Panel { x: 244, y: 42, w: 36, h: 14 },
        |p, pw, ph| draw_end(p, pw, ph, false),
    );
    draw_panel(
        &mut px, w, h,
        Panel { x: 328, y: 42, w: 36, h: 14 },
        |p, pw, ph| draw_end(p, pw, ph, true),
    );
    (w, h, px)
}

// Grape: four analytic views of one bunch; berry, stem and leaf stay separate primitives.
// Bağlantılar: https://www.linkedin.com/in/kerem-urhan-225870436/ — https://github.com/walsykerem/walsy-3d
const G_W: usize = 40;
const G_H: usize = 40;
const G_GAP: usize = 48;
const G_BG: [u8; 4] = [0, 0, 0, 0];
const G_OUTLINE: [u8; 4] = [44, 16, 58, 255];
const G_STEM: [u8; 4] = [96, 66, 30, 255];
const G_LEAF: [u8; 4] = [74, 138, 58, 255];
const G_TONES: [[u8; 4]; 4] = [
    [82, 32, 124, 255],
    [116, 48, 158, 255],
    [152, 72, 186, 255],
    [190, 112, 210, 255],
];
const G_VIEWS: [&str; 4] = ["TOP", "SIDE", "FRONT", "BACK"];
const G_BERRIES: [[i32; 3]; 8] = [
    [20, 16, 6],
    [13, 21, 6],
    [27, 21, 6],
    [20, 24, 6],
    [9, 28, 5],
    [31, 28, 5],
    [15, 32, 6],
    [25, 32, 6],
];

pub fn grape_berry(x: i32, y: i32, cx: i32, cy: i32, r: i32) -> bool {
    let dx = x - cx;
    let dy = y - cy;
    dx * dx + dy * dy <= r * r
}

// Berry index, centre and radius under the cursor; side views nudge alternating berries.
pub fn grape_berry_at(x: i32, y: i32, top: bool) -> Option<(usize, i32, i32, i32)> {
    for (i, b) in G_BERRIES.iter().enumerate() {
        let cx = b[0] + if top { 0 } else { (i % 2) as i32 };
        if grape_berry(x, y, cx, b[1], b[2]) {
            return Some((i, cx, b[1], b[2]));
        }
    }
    None
}

pub fn grape_stem(x: i32, y: i32) -> bool {
    (19..=21).contains(&x) && (2..=10).contains(&y)
}

pub fn grape_leaf(x: i32, y: i32, top: bool) -> bool {
    if top {
        (23..=30).contains(&x)
            && (4..=10).contains(&y)
            && (x - 23) * (x - 23) + (y - 7) * (y - 7) <= 12
    } else {
        (10..=17).contains(&x)
            && (3..=8).contains(&y)
            && (x - 13) * (x - 13) + (y - 5) * (y - 5) <= 8
    }
}

pub fn grape_body(x: i32, y: i32, top: bool) -> bool {
    grape_berry_at(x, y, top).is_some() || grape_stem(x, y) || grape_leaf(x, y, top)
}

pub fn grape_tone(x: i32, y: i32, top: bool) -> [u8; 4] {
    if grape_stem(x, y) {
        return G_STEM;
    }
    if grape_leaf(x, y, top) {
        return G_LEAF;
    }
    if let Some((_, cx, cy, r)) = grape_berry_at(x, y, top) {
        let u = ((x - cx) + (y - cy) + r) * 3 / (2 * r + 1);
        return G_TONES[u.clamp(0, 3) as usize];
    }
    G_BG
}

pub fn grape_outline_cells(body: &[[bool; G_W]; G_H]) -> Vec<(usize, usize)> {
    let mut cells = Vec::new();
    for y in 0..G_H as i32 {
        for x in 0..G_W as i32 {
            if !body[y as usize][x as usize] {
                continue;
            }
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x + dx;
                    let ny = y + dy;
                    if nx < 0 || ny < 0 || nx >= G_W as i32 || ny >= G_H as i32 {
                        continue;
                    }
                    if !body[ny as usize][nx as usize] {
                        cells.push((nx as usize, ny as usize));
                    }
                }
            }
        }
    }
    cells.sort_unstable();
    cells.dedup();
    cells
}

pub fn grape_draw_view(view: &str) -> Result<Vec<[u8; 4]>, String> {
    let index = G_VIEWS
        .iter()
        .position(|name| *name == view)
        .ok_or_else(|| format!("unknown grape view '{view}'"))?;
    let top = index == 0;
    let mut px = vec![G_BG; G_W * G_H];
    let mut body = [[false; G_W]; G_H];
    for y in 0..G_H as i32 {
        for x in 0..G_W as i32 {
            if grape_body(x, y, top) {
                body[y as usize][x as usize] = true;
                px[y as usize * G_W + x as usize] = grape_tone(x, y, top);
            }
        }
    }
    for (x, y) in grape_outline_cells(&body) {
        put(&mut px, G_W, G_H, x as i32, y as i32, G_OUTLINE);
    }
    Ok(px)
}

fn grape_sheet() -> (usize, usize, Vec<[u8; 4]>) {
    let w = 4 * G_W + 3 * G_GAP;
    let mut px = blank(w, G_H, G_BG);
    for (view, name) in G_VIEWS.iter().enumerate() {
        let ox = (view * (G_W + G_GAP)) as i32;
        let local = grape_draw_view(name).expect("fixed view name");
        for y in 0..G_H {
            for x in 0..G_W {
                put(&mut px, w, G_H, ox + x as i32, y as i32, local[y * G_W + x]);
            }
        }
    }
    (w, G_H, px)
}

// Pear: narrow neck widening into a round base; stem and leaf stay separate primitives.
// Bağlantılar: https://www.linkedin.com/in/kerem-urhan-225870436/ — https://github.com/walsykerem/walsy-3d
const P_W: usize = 40;
const P_H: usize = 40;
const P_GAP: usize = 48;
const P_BG: [u8; 4] = [0, 0, 0, 0];
const P_OUTLINE: [u8; 4] = [58, 54, 20, 255];
const P_STEM: [u8; 4] = [96, 66, 30, 255];
const P_LEAF: [u8; 4] = [74, 138, 58, 255];
const P_TONES: [[u8; 4]; 4] = [
    [150, 158, 44, 255],
    [178, 184, 56, 255],
    [206, 206, 76, 255],
    [232, 226, 108, 255],
];
const P_VIEWS: [&str; 4] = ["TOP", "SIDE", "FRONT", "BACK"];

pub fn pear_half_width(y: i32) -> f64 {
    let t = ((y - 10) as f64 / 24.0).clamp(0.0, 1.0);
    let mut r = 5.0 + 11.0 * t.sqrt();
    if y > 30 {
        r *= ((36 - y) as f64 / 6.0).clamp(0.0, 1.0).sqrt();
    }
    r
}

pub fn pear_flesh(x: i32, y: i32) -> bool {
    (11..=36).contains(&y) && (x as f64 - 20.0).abs() <= pear_half_width(y)
}

pub fn pear_stem(x: i32, y: i32) -> bool {
    (19..=21).contains(&x) && (2..=10).contains(&y)
}

pub fn pear_leaf(x: i32, y: i32, top: bool) -> bool {
    let (cx, cy, r) = if top { (26, 7, 12) } else { (13, 5, 8) };
    (cx - 3..=cx + 3).contains(&x)
        && (cy - 3..=cy + 3).contains(&y)
        && (x - cx) * (x - cx) + (y - cy) * (y - cy) <= r
}

pub fn pear_body(x: i32, y: i32, top: bool) -> bool {
    pear_flesh(x, y) || pear_stem(x, y) || pear_leaf(x, y, top)
}

pub fn pear_tone(x: i32, y: i32, top: bool) -> [u8; 4] {
    if pear_stem(x, y) {
        return P_STEM;
    }
    if pear_leaf(x, y, top) {
        return P_LEAF;
    }
    if pear_flesh(x, y) {
        let r = pear_half_width(y);
        let dx = (x as f64 - 20.0).abs();
        let step = (3.0 * (1.0 - dx / r)).round() as usize;
        return P_TONES[step.clamp(0, 3)];
    }
    P_BG
}

pub fn pear_outline_cells(body: &[[bool; P_W]; P_H]) -> Vec<(usize, usize)> {
    let mut cells = Vec::new();
    for y in 0..P_H as i32 {
        for x in 0..P_W as i32 {
            if !body[y as usize][x as usize] {
                continue;
            }
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x + dx;
                    let ny = y + dy;
                    if nx < 0 || ny < 0 || nx >= P_W as i32 || ny >= P_H as i32 {
                        continue;
                    }
                    if !body[ny as usize][nx as usize] {
                        cells.push((nx as usize, ny as usize));
                    }
                }
            }
        }
    }
    cells.sort_unstable();
    cells.dedup();
    cells
}

pub fn pear_draw_view(view: &str) -> Result<Vec<[u8; 4]>, String> {
    let index = P_VIEWS
        .iter()
        .position(|name| *name == view)
        .ok_or_else(|| format!("unknown pear view '{view}'"))?;
    let top = index == 0;
    let mut px = vec![P_BG; P_W * P_H];
    let mut body = [[false; P_W]; P_H];
    for y in 0..P_H as i32 {
        for x in 0..P_W as i32 {
            if pear_body(x, y, top) {
                body[y as usize][x as usize] = true;
                px[y as usize * P_W + x as usize] = pear_tone(x, y, top);
            }
        }
    }
    for (x, y) in pear_outline_cells(&body) {
        put(&mut px, P_W, P_H, x as i32, y as i32, P_OUTLINE);
    }
    Ok(px)
}

fn pear_sheet() -> (usize, usize, Vec<[u8; 4]>) {
    let w = 4 * P_W + 3 * P_GAP;
    let mut px = blank(w, P_H, P_BG);
    for (view, name) in P_VIEWS.iter().enumerate() {
        let ox = (view * (P_W + P_GAP)) as i32;
        let local = pear_draw_view(name).expect("fixed view name");
        for y in 0..P_H {
            for x in 0..P_W {
                put(&mut px, w, P_H, ox + x as i32, y as i32, local[y * P_W + x]);
            }
        }
    }
    (w, P_H, px)
}

// Koltuk/sandalye: four analytic orthographic views; the box silhouettes are
// built from the same 40x40 primitives so carve sees consistent spans.
// Bağlantılar: https://www.linkedin.com/in/kerem-urhan-225870436/ — https://github.com/walsykerem/walsy-3d
#[derive(Clone, Copy)]
struct FurnitureSpec {
    left: i32,
    right: i32,
    back: i32,
    seat: i32,
    foot: i32,
    arms: bool,
    tones: [[u8; 4]; 4],
    wood: [u8; 4],
    outline: [u8; 4],
}

fn furniture_spec(kind: &str) -> Option<FurnitureSpec> {
    Some(match kind {
        "koltuk" => FurnitureSpec {
            left: 6,
            right: 34,
            back: 6,
            seat: 26,
            foot: 36,
            arms: true,
            tones: [
                [104, 48, 42, 255],
                [138, 62, 52, 255],
                [172, 80, 66, 255],
                [202, 108, 90, 255],
            ],
            wood: [78, 48, 24, 255],
            outline: [52, 24, 22, 255],
        },
        "sandalye" => FurnitureSpec {
            left: 12,
            right: 28,
            back: 6,
            seat: 24,
            foot: 36,
            arms: false,
            tones: [
                [96, 66, 30, 255],
                [132, 92, 42, 255],
                [168, 122, 58, 255],
                [204, 158, 82, 255],
            ],
            wood: [72, 44, 20, 255],
            outline: [44, 28, 16, 255],
        },
        _ => return None,
    })
}

fn furniture_leg(s: FurnitureSpec, x: i32, y: i32) -> bool {
    ((s.left + 1..=s.left + 3).contains(&x) || (s.right - 3..=s.right - 1).contains(&x))
        && (s.seat + 5..=s.foot).contains(&y)
}

fn furniture_body(s: FurnitureSpec, x: i32, y: i32, view: usize) -> bool {
    let legs = (s.left + 1..=s.left + 3).contains(&x)
        || (s.right - 3..=s.right - 1).contains(&x);
    let legs = legs && (s.seat + 5..=s.foot).contains(&y);
    match view {
        0 => (s.left..=s.right).contains(&x) && (s.back..=s.foot).contains(&y),
        1 => {
            let back = (s.left..=s.left + 3).contains(&x) && (s.back..=s.seat).contains(&y);
            let seat = (s.left..=s.right).contains(&x) && (s.seat..=s.seat + 5).contains(&y);
            let arm = s.arms
                && (s.left..=s.right).contains(&x)
                && (s.seat - 4..=s.seat).contains(&y);
            back || seat || arm || legs
        }
        2 => {
            let back = (s.left..=s.right).contains(&x) && (s.back..=s.seat).contains(&y);
            let seat = (s.left..=s.right).contains(&x) && (s.seat..=s.seat + 5).contains(&y);
            let arms = s.arms
                && ((s.left..=s.left + 3).contains(&x) || (s.right - 3..=s.right).contains(&x))
                && (s.seat - 8..=s.seat + 5).contains(&y);
            back || seat || arms || legs
        }
        _ => {
            let back = (s.left + 2..=s.right - 2).contains(&x)
                && (s.back..=s.seat + 5).contains(&y);
            back || legs
        }
    }
}

fn furniture_tone(s: FurnitureSpec, x: i32, y: i32, top: bool) -> [u8; 4] {
    if !top && furniture_leg(s, x, y) {
        return s.wood;
    }
    let step = ((x - s.left + y - s.back).max(0) / 7) as usize;
    s.tones[step.min(3)]
}

pub fn furniture_draw_view(kind: &str, view: &str) -> Result<Vec<[u8; 4]>, String> {
    let s = furniture_spec(kind).ok_or_else(|| format!("unknown furniture preset '{kind}'"))?;
    let index = G_VIEWS
        .iter()
        .position(|name| *name == view)
        .ok_or_else(|| format!("unknown {kind} view '{view}'"))?;
    let top = index == 0;
    let mut px = vec![G_BG; G_W * G_H];
    let mut body = [[false; G_W]; G_H];
    for y in 0..G_H as i32 {
        for x in 0..G_W as i32 {
            if furniture_body(s, x, y, index) {
                body[y as usize][x as usize] = true;
                px[y as usize * G_W + x as usize] = furniture_tone(s, x, y, top);
            }
        }
    }
    for (x, y) in grape_outline_cells(&body) {
        put(&mut px, G_W, G_H, x as i32, y as i32, s.outline);
    }
    Ok(px)
}

fn furniture_sheet(kind: &str) -> (usize, usize, Vec<[u8; 4]>) {
    let w = 4 * G_W + 3 * G_GAP;
    let mut px = blank(w, G_H, G_BG);
    for (view, name) in G_VIEWS.iter().enumerate() {
        let ox = (view * (G_W + G_GAP)) as i32;
        let local = furniture_draw_view(kind, name).expect("fixed view name");
        for y in 0..G_H {
            for x in 0..G_W {
                put(&mut px, w, G_H, ox + x as i32, y as i32, local[y * G_W + x]);
            }
        }
    }
    (w, G_H, px)
}

// Orange: flat analytic disk, no bands; shading comes from the carve engine.
fn orange_sheet() -> (usize, usize, Vec<[u8; 4]>) {
    let (cell, gap, views) = (128usize, 44usize, 4usize);
    let w = cell * views + gap * (views - 1);
    let h = cell;
    let mut px = blank(w, h, WHITE);
    let base: Rgb = [232, 123, 18, 255];
    let stem: Rgb = [122, 62, 12, 255];
    for v in 0..views {
        let ox = v * (cell + gap);
        for y in 0..cell as i32 {
            for x in 0..cell as i32 {
                let dx = x - 64;
                let dy = y - 64;
                let body = dx * dx + dy * dy <= 60 * 60;
                let stick = (59..=69).contains(&x) && y >= 122;
                if body {
                    put(&mut px, w, h, ox as i32 + x, y, base);
                } else if stick {
                    put(&mut px, w, h, ox as i32 + x, y, stem);
                }
            }
        }
    }
    (w, h, px)
}

// Sword: steel blade, gold guard and pommel; four analytic views in engine order
// (face, profile rotated to length-along-x, then two end-on views).
const S_W: usize = 80;
const S_D: usize = 40;
const S_L: usize = 128;
const S_GAP: usize = 48;
const S_INK: Rgb = [24, 24, 30, 255];
const S_STEEL: Rgb = [146, 160, 178, 255];
const S_STEEL_D: Rgb = [86, 98, 116, 255];
const S_STEEL_H: Rgb = [218, 228, 238, 255];
const S_GOLD: Rgb = [190, 135, 36, 255];
const S_GOLD_H: Rgb = [238, 188, 74, 255];
const S_GRIP: Rgb = [122, 76, 42, 255];
const S_GRIP_H: Rgb = [168, 112, 64, 255];

fn in_poly(pts: &[(f64, f64)], x: f64, y: f64) -> bool {
    if pts.is_empty() {
        return false;
    }
    let mut inside = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (xi, yi) = pts[i];
        let (xj, yj) = pts[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

// Analytic silhouette painter: fill inside, one-pixel outline ring.
fn paint(
    px: &mut [Rgb],
    w: usize,
    h: usize,
    inside: impl Fn(f64, f64) -> bool,
    fill: Rgb,
    edge: Rgb,
) {
    for y in 0..h {
        for x in 0..w {
            let on = |x: usize, y: usize| inside(x as f64 + 0.5, y as f64 + 0.5);
            if !on(x, y) {
                continue;
            }
            let ring = x == 0
                || y == 0
                || x + 1 == w
                || y + 1 == h
                || !on(x - 1, y)
                || !on(x + 1, y)
                || !on(x, y - 1)
                || !on(x, y + 1);
            px[y * w + x] = if ring { edge } else { fill };
        }
    }
}

// A spec coordinate may saturate to i32::MAX and the walk length is set by the
// endpoints, so every loop runs over a span clipped to the canvas. A shape whose
// span is empty is skipped: clamping each endpoint instead would park a dot in
// the corner for a shape that never touches the sheet.
fn span(lo: i32, hi: i32, len: usize) -> Option<(i32, i32)> {
    if len == 0 {
        return None;
    }
    let (lo, hi) = (lo.min(hi), lo.max(hi));
    let last = len as i32 - 1;
    let (lo, hi) = (lo.max(0), hi.min(last));
    (lo <= hi).then_some((lo, hi))
}

fn seg(px: &mut [Rgb], w: usize, h: usize, a: (i32, i32), b: (i32, i32), c: Rgb) {
    // Liang-Barsky: the visible part of the segment, or nothing.
    let (x0, y0) = (a.0 as f64, a.1 as f64);
    // Saturating i32 casts put a far point at i32::MIN/MAX, where subtraction
    // overflows; widening first keeps the delta finite.
    let (dx, dy) = (b.0 as f64 - x0, b.1 as f64 - y0);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [
        (-dx, x0),
        (dx, (w as f64 - 1.0) - x0),
        (-dy, y0),
        (dy, (h as f64 - 1.0) - y0),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    if t0 > t1 {
        return;
    }
    let at = |t: f64| ((x0 + dx * t).round() as i32, (y0 + dy * t).round() as i32);
    let (a, b) = (at(t0), at(t1));
    let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
    for i in 0..=n {
        put(px, w, h, a.0 + (b.0 - a.0) * i / n, a.1 + (b.1 - a.1) * i / n, c);
    }
}

fn rect(px: &mut [Rgb], w: usize, h: usize, x0: i32, y0: i32, x1: i32, y1: i32, fill: Rgb, edge: Rgb) {
    // The outline belongs on the requested corners, not the clipped ones: a rect
    // that leaves the canvas must not grow an edge along the canvas border.
    let (ox0, ox1, oy0, oy1) = (x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1));
    let (Some((x0, x1)), Some((y0, y1))) = (span(x0, x1, w), span(y0, y1, h)) else {
        return;
    };
    for y in y0..=y1 {
        for x in x0..=x1 {
            let ring = x == ox0 || y == oy0 || x == ox1 || y == oy1;
            put(px, w, h, x, y, if ring { edge } else { fill });
        }
    }
}

fn sword_face(px: &mut [Rgb], w: usize, h: usize) {
    let cx = 40.0;
    // Width x length. Every span here reappears in sword_profile (length x depth)
    // and sword_end (width x depth), so the three projections agree cell for cell.
    let blade = [(cx - 7.0, 48.0), (cx + 7.0, 48.0), (cx + 2.0, 124.0), (cx, 125.0), (cx - 2.0, 124.0)];
    paint(px, w, h, |x, y| in_poly(&blade, x, y), S_STEEL, S_INK);
    seg(px, w, h, (38, 50), (40, 120), S_STEEL_H);
    seg(px, w, h, (34, 50), (35, 110), S_STEEL_D);
    rect(px, w, h, 35, 16, 45, 36, S_GRIP, S_INK);
    seg(px, w, h, (37, 18), (37, 34), S_GRIP_H);
    rect(px, w, h, 8, 36, 72, 47, S_GOLD, S_INK);
    seg(px, w, h, (12, 38), (68, 38), S_GOLD_H);
    paint(px, w, h, |x, y| (x - cx).powi(2) / 81.0 + (y - 10.0).powi(2) / 36.0 <= 1.0, S_GOLD, S_INK);
    seg(px, w, h, (34, 7), (46, 7), S_GOLD_H);
}

fn sword_profile(px: &mut [Rgb], w: usize, h: usize) {
    let cy = 20.0;
    // Length x depth: the guard here is as thin as its end-on bar (12 deep), not a
    // 36-px wall, so the carve's intersection keeps the crossguard thin.
    let blade = [(48.0, cy - 3.0), (48.0, cy + 3.0), (124.0, cy + 2.0), (125.0, cy), (124.0, cy - 2.0)];
    paint(px, w, h, |x, y| in_poly(&blade, x, y), S_STEEL, S_INK);
    seg(px, w, h, (50, 19), (120, 19), S_STEEL_H);
    rect(px, w, h, 16, 15, 36, 25, S_GRIP, S_INK);
    seg(px, w, h, (18, 17), (34, 17), S_GRIP_H);
    rect(px, w, h, 36, 14, 47, 25, S_GOLD, S_INK);
    seg(px, w, h, (37, 15), (37, 25), S_GOLD_H);
    paint(px, w, h, |x, y| (x - 10.0).powi(2) / 36.0 + (y - cy).powi(2) / 81.0 <= 1.0, S_GOLD, S_INK);
    seg(px, w, h, (6, 20), (14, 20), S_GOLD_H);
}

fn sword_end(px: &mut [Rgb], w: usize, h: usize) {
    let cx = 40.0;
    // Width x depth, drawn back to front: pommel disc, guard bar, grip, blade tip.
    paint(px, w, h, |x, y| (x - cx).powi(2) + (y - 20.0).powi(2) <= 81.0, S_GOLD, S_INK);
    rect(px, w, h, 8, 14, 72, 25, S_GOLD, S_INK);
    seg(px, w, h, (12, 16), (68, 16), S_GOLD_H);
    rect(px, w, h, 35, 15, 45, 25, S_GRIP, S_INK);
    rect(px, w, h, 33, 17, 47, 23, S_STEEL, S_INK);
    seg(px, w, h, (39, 18), (39, 22), S_STEEL_H);
}

fn sword_sheet() -> (usize, usize, Vec<[u8; 4]>) {
    let h = S_L;
    let w = 3 * S_W + S_L + 3 * S_GAP;
    let mut px = blank(w, h, WHITE);
    let mid = (h - S_D) / 2;
    let panels = [
        Panel { x: 0, y: 0, w: S_W, h: S_L },
        Panel { x: S_W + S_GAP, y: mid, w: S_L, h: S_D },
        Panel { x: S_W + S_L + 2 * S_GAP, y: mid, w: S_W, h: S_D },
        Panel { x: 2 * S_W + S_L + 3 * S_GAP, y: mid, w: S_W, h: S_D },
    ];
    // The end-on cross-section is symmetric by design, so front and back share a
    // function and come out byte-identical (the engine's views[3] flip is a no-op).
    let draws: [fn(&mut [Rgb], usize, usize); 4] = [sword_face, sword_profile, sword_end, sword_end];
    for (panel, draw) in panels.into_iter().zip(draws) {
        draw_panel(&mut px, w, h, panel, draw);
    }
    (w, h, px)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apple_has_four_transparently_separated_views() {
        let (w, h, px) = sheet("apple").unwrap();
        assert_eq!((w, h), (304, 40));
        assert_eq!(px[40 * 20 + 40], A_BG);
        assert!(px.iter().any(|p| *p == A_TONES[3]));
    }

    #[test]
    fn banana_and_orange_keep_panel_geometry() {
        let (bw, bh, bp) = sheet("banana").unwrap();
        assert_eq!((bw, bh), (404, 120));
        assert_eq!(bp[24 * bw + 40], WHITE);
        assert!(bp.iter().any(|p| *p == LIGHT));
        let (ow, oh, op) = sheet("orange").unwrap();
        assert_eq!((ow, oh), (644, 128));
        assert_eq!(op[64 * ow + 64], [232, 123, 18, 255]);
        assert_eq!(op[64 * ow + 150], WHITE);
    }

    #[test]
    fn grape_keeps_four_analytic_views_with_stem_and_leaf() {
        let (w, h, px) = sheet("grape").unwrap();
        assert_eq!((w, h), (304, 40));
        assert_eq!(px[20 * w + 40], G_BG);
        assert!(grape_berry(20, 16, 20, 16, 6));
        assert!(!grape_berry(0, 0, 20, 16, 6));
        assert!(grape_stem(20, 5));
        assert!(grape_leaf(26, 7, true));
        assert_eq!(grape_tone(20, 5, true), G_STEM);
        assert_eq!(grape_tone(26, 7, true), G_LEAF);
        assert!(grape_draw_view("NOPE").is_err());
        for name in G_VIEWS {
            assert_eq!(grape_draw_view(name).unwrap().len(), G_W * G_H);
        }
        let mut body = [[false; G_W]; G_H];
        for y in 0..G_H as i32 {
            for x in 0..G_W as i32 {
                body[y as usize][x as usize] = grape_body(x, y, true);
            }
        }
        let cells = grape_outline_cells(&body);
        assert!(!cells.is_empty());
        assert!(cells.iter().all(|&(x, y)| !body[y][x]));
    }

    #[test]
    fn pear_silhouette_narrows_at_neck_and_widens_at_base() {
        assert!(pear_half_width(12) < 9.0);
        assert!(pear_half_width(30) > 14.0);
        assert!(pear_half_width(12) < pear_half_width(30));
        assert!(pear_flesh(20, 20));
        assert!(!pear_flesh(20, 9));
        assert!(pear_stem(20, 5));
        assert!(pear_leaf(26, 7, true));
        assert_eq!(pear_tone(20, 5, true), [96, 66, 30, 255]);
        assert_eq!(pear_tone(13, 5, false), [74, 138, 58, 255]);
        for name in P_VIEWS {
            assert_eq!(pear_draw_view(name).unwrap().len(), P_W * P_H);
        }
        let mut body = [[false; P_W]; P_H];
        for y in 0..P_H as i32 {
            for x in 0..P_W as i32 {
                body[y as usize][x as usize] = pear_body(x, y, true);
            }
        }
        let cells = pear_outline_cells(&body);
        assert!(!cells.is_empty());
        assert!(cells.iter().all(|&(x, y)| !body[y][x]));
    }

    #[test]
    fn furniture_presets_have_four_distinct_views() {
        for kind in ["koltuk", "sandalye"] {
            let sheet = sheet(kind).unwrap();
            assert_eq!(sheet.0, 4 * G_W + 3 * G_GAP);
            assert_eq!(sheet.1, G_H);
            for view in G_VIEWS {
                assert_eq!(furniture_draw_view(kind, view).unwrap().len(), G_W * G_H);
            }
            let side = furniture_draw_view(kind, "SIDE").unwrap();
            let front = furniture_draw_view(kind, "FRONT").unwrap();
            let back = furniture_draw_view(kind, "BACK").unwrap();
            assert_ne!(furniture_draw_view(kind, "TOP").unwrap(), side);
            assert_ne!(side, front);
            assert_ne!(front, back);
            assert_ne!(side, back);
        }
        assert!(furniture_draw_view("koltuk", "NOPE").is_err());
        assert!(furniture_draw_view("nope", "TOP").is_err());
    }

    #[test]
    fn presets_drive_carve_defaults() {
        assert_eq!(defaults("apple").unwrap().slices, 40);
        assert_eq!(defaults("banana").unwrap().slices, 14);
        assert_eq!(defaults("canta").unwrap().slices, 32);
        assert_eq!(defaults("fener").unwrap().slices, 44);
        assert_eq!(defaults("grape").unwrap().slices, 40);
        assert_eq!(defaults("koltuk").unwrap().slices, 40);
        assert_eq!(defaults("kule").unwrap().slices, 28);
        assert_eq!(defaults("orange").unwrap().slices, 64);
        assert_eq!(defaults("pear").unwrap().slices, 40);
        assert_eq!(defaults("sandalye").unwrap().slices, 32);
        assert_eq!(defaults("sword").unwrap().slices, 40);
        assert!(sheet("koltuk").is_ok());
        assert!(sheet("pear").is_ok());
        assert!(sheet("sandalye").is_ok());
        assert!(sheet("sword").is_ok());
        assert!(defaults("nope").is_none());
        assert!(sheet("nope").is_err());
    }

    #[test]
    fn presets_keep_full_carve_defaults() {
        assert_eq!(PRESETS.len(), 11);
        for name in PRESETS {
            let d = defaults(name).unwrap_or_else(|| panic!("missing defaults: {name}"));
            assert!(sheet(name).is_ok(), "missing sheet: {name}");
            assert!((1..=128).contains(&d.slices), "bad slices: {name}");
            assert_eq!(d.top_nose, "down");
            assert_eq!(d.side_nose, "left");
            assert_eq!(d.order, "reading");
            assert_eq!(d.colours, 24);
            assert_eq!(d.dark_thresh, 70);
            assert_eq!(d.bg_tol, 28);
            assert!((0.0..=1.0).contains(&d.shade), "bad shade: {name}");
        }
    }

    #[test]
    fn raster_primitives_clip_and_skip_degenerate_radii() {
        let mut px = vec![A_BG; 16];
        put(&mut px, 4, 4, -1, 0, A_STEM);
        put(&mut px, 4, 4, 4, 0, A_STEM);
        put(&mut px, 4, 4, 0, 4, A_STEM);
        ellipse(&mut px, 4, 4, 2.0, 2.0, 0.0, 2.0, A_STEM);
        capsule(&mut px, 4, 4, 0.0, 0.0, 1.0, 1.0, 0.0, A_STEM);
        assert!(px.iter().all(|p| *p == A_BG));
    }

    #[test]
    fn grape_berry_at_nudges_alternating_berries_in_side_views() {
        let (top_index, top_cx, _, _) = grape_berry_at(13, 21, true).unwrap();
        let (side_index, side_cx, _, _) = grape_berry_at(13, 21, false).unwrap();
        assert_eq!(top_index, 1);
        assert_eq!(side_index, top_index);
        assert_eq!(side_cx, top_cx + 1);
    }

    // Same row/column/pixel shape the CLI feeds engine:: via
    // rust/app/src/units/scripts.rs `sheet_value`; no pixel logic duplicated here.
    fn engine_sheet(w: usize, h: usize, pixels: &[[u8; 4]]) -> serde_json::Value {
        serde_json::Value::Array(
            (0..h)
                .map(|y| {
                    serde_json::Value::Array(
                        (0..w)
                            .map(|x| {
                                serde_json::Value::Array(
                                    pixels[y * w + x].iter().map(|v| (*v).into()).collect(),
                                )
                            })
                            .collect(),
                    )
                })
                .collect(),
        )
    }

    // (start_x, width) of each contiguous run of columns holding an opaque pixel.
    fn column_runs(sheet: &serde_json::Value) -> Vec<(usize, usize)> {
        let rows = sheet.as_array().expect("rows");
        let w = rows[0].as_array().expect("row").len();
        let mut occupied = vec![false; w];
        for row in rows {
            for (x, px) in row.as_array().expect("row").iter().enumerate() {
                occupied[x] |= px.as_array().expect("pixel")[3].as_u64().expect("alpha") >= 128;
            }
        }
        let mut runs = Vec::new();
        let mut x = 0;
        while x < w {
            if occupied[x] {
                let start = x;
                while x < w && occupied[x] {
                    x += 1;
                }
                runs.push((start, x - start));
            } else {
                x += 1;
            }
        }
        runs
    }

    fn view_width(view: &serde_json::Value) -> usize {
        view.as_array()
            .expect("rows")
            .first()
            .and_then(|row| row.as_array())
            .map_or(0, Vec::len)
    }

    #[test]
    fn sword_keeps_four_separated_views_in_engine_order() {
        let (w, h, px) = sheet("sword").unwrap();
        assert_eq!((w, h), (512, 128));
        let d = defaults("sword").unwrap();
        let sheet = engine_sheet(w, h, &px);

        // remove_background with the preset tolerance carves the white background away.
        let clean =
            crate::engine::remove_background(sheet.clone(), d.bg_tol).expect("background removal");

        // The engine's own reading order: opaque columns form four strictly increasing
        // runs, one per panel — not the front offsets this test used to hardcode.
        let runs = column_runs(&clean);
        assert_eq!(runs.len(), 4, "engine-cleaned sheet holds four panels: {runs:?}");
        assert!(
            runs.windows(2).all(|pair| pair[0].0 < pair[1].0),
            "panel x-ranges not strictly increasing: {runs:?}"
        );

        // The full CLI pipeline is Ok and reports four crops in that same order.
        let out = crate::engine::views_to_slices(
            sheet.clone(),
            Some(d.slices),
            d.top_nose.into(),
            d.side_nose.into(),
            d.order.into(),
            d.colours,
            d.shade,
            d.dark_thresh,
            d.bg_tol,
            d.rounded,
        )
        .expect("views_to_slices");
        assert_eq!(out[1].as_array().expect("display views").len(), 4);

        // Each engine crop is trimmed to its panel, so its width must match the run
        // width in order: a change to sheet_views' sort, the 14% component cut, or
        // background separation breaks the pairing.
        let crops = crate::engine::find_views(vec![clean], d.order).expect("find_views");
        assert_eq!(crops.len(), 4);
        let widths: Vec<usize> = crops.iter().map(view_width).collect();
        let run_widths: Vec<usize> = runs.iter().map(|&(_, run)| run).collect();
        assert_eq!(widths, run_widths, "crops not in engine reading order");

        // One body, three views. The face, profile and end panels must describe the
        // same solid: nothing invented (every voxel inside all three masks) and
        // nothing lost (every face cell carried by some slice). The pre-fix panels
        // disagreed — a 36-px guard wall in profile against a 12-px end bar, the end
        // blade in a different place — and this test stayed green, so the agreement
        // is measured here instead of trusted from the comments above.
        let volume = out[0].as_array().expect("volume");
        let shown = out[1].as_array().expect("display views");
        let opaque = |plane: &serde_json::Value, y: usize, x: usize| {
            plane[y][x][3].as_u64() == Some(255)
        };
        let (depth, length, width) = (
            volume.len(),
            shown[0].as_array().expect("face rows").len(),
            shown[0][0].as_array().expect("face cols").len(),
        );
        let (face, profile, end) = (&shown[0], &shown[1], &shown[2]);
        let mut carried = vec![0usize; length * width];
        let mut filled = vec![0usize; depth];
        for (z, plane) in volume.iter().enumerate() {
            // assemble maps slice z to side/front row depth-1-z.
            let row = depth - 1 - z;
            for (y, cells) in plane.as_array().expect("plane").iter().enumerate() {
                for (x, cell) in cells.as_array().expect("row").iter().enumerate() {
                    if cell[3].as_u64() != Some(255) {
                        continue;
                    }
                    assert!(opaque(face, y, x), "voxel ({z},{y},{x}) outside the face view");
                    // views_to_slices mirrors the side view for a left-facing preset and
                    // un-mirrors it for display, so the shown profile column is reversed.
                    assert!(
                        opaque(profile, row, length - 1 - y),
                        "voxel ({z},{y},{x}) outside the profile view"
                    );
                    assert!(opaque(end, row, x), "voxel ({z},{y},{x}) outside the end view");
                    carried[y * width + x] += 1;
                    filled[z] += 1;
                }
            }
        }
        for y in 0..length {
            for x in 0..width {
                assert!(
                    !opaque(face, y, x) || carried[y * width + x] > 0,
                    "face cell ({y},{x}) carved away"
                );
            }
        }
        assert!(
            filled.iter().all(|&n| n > 0),
            "slice came out empty: {filled:?}"
        );

        // Negative control: -1 cannot separate the white background, so the engine must
        // fail its own "expected 4" check instead of returning four crops.
        let err = crate::engine::views_to_slices(
            sheet,
            Some(d.slices),
            d.top_nose.into(),
            d.side_nose.into(),
            d.order.into(),
            d.colours,
            d.shade,
            d.dark_thresh,
            -1,
            d.rounded,
        )
        .expect_err("bad bg_tol must not carve four views");
        assert!(err.contains("expected 4"), "unexpected error: {err}");
    }

    #[test]
    fn shape_spec_carves_four_views_without_a_rasteriser() {
        // A new object is data, not code: four views, three primitives, one carve.
        let path = std::env::temp_dir().join(format!("walsy-shape-{}.shape", std::process::id()));
        std::fs::write(
            &path,
            concat!(
                "// double-headed sword: one grip, a point at each end\n",
                "view 40 120\n",
                "poly 16,8 24,8 21,116 20,118 19,116 fill=#92a0b2 edge=#18181e\n",
                "rect 17,52 23,70 fill=#7a4c2a edge=#18181e\n",
                "view 120 40\n",
                "poly 8,16 8,24 116,21 118,20 116,19 fill=#92a0b2 edge=#18181e\n",
                "rect 52,17 70,23 fill=#7a4c2a edge=#18181e\n",
                "view 40 40\n",
                "rect 14,12 26,28 fill=#92a0b2 edge=#18181e\n",
                "view 40 40\n",
                "rect 14,12 26,28 fill=#92a0b2 edge=#18181e\n",
            ),
        )
        .unwrap();
        let (w, h, px) = shape(path.to_str().unwrap()).unwrap();
        assert_eq!((w, h), (40 + 120 + 40 + 40 + 3 * 48, 120));
        assert_eq!(px[20 * w + 20], [146, 160, 178, 255], "top view blade fill");

        let sheet = engine_sheet(w, h, &px);
        let out = crate::engine::views_to_slices(
            sheet,
            None,
            "down".into(),
            "left".into(),
            "reading".into(),
            24,
            0.2,
            70,
            28,
            false,
        )
        .expect("a shape spec carves like a preset sheet");
        assert_eq!(out[1].as_array().expect("display views").len(), 4);

        std::fs::write(&path, "view 10 10\nview 10 10\nview 10 10\n").unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("three views are not a sheet");
        assert!(err.contains("need 4 view blocks"), "unexpected error: {err}");

        // A saturated cast used to walk 2^31 steps per axis; clamping keeps it finite.
        std::fs::write(&path, "view 10 10\nrect 0,0 1e300,1e300 fill=#ffffff\n").unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("still not four views");
        assert!(err.contains("need 4 view blocks"), "unexpected error: {err}");

        // `paint` costs one containment test per vertex per pixel, so vertices
        // are budgeted against the view's area instead of only per draw.
        let flood = |pts: usize| {
            format!(
                "view 4000 1000\npoly {} fill=#ffffff\nview 10 10\nrect 2,2 8,8 fill=#ffffff\nview 10 10\nrect 2,2 8,8 fill=#ffffff\nview 10 10\nrect 2,2 8,8 fill=#ffffff\n",
                "1,1 ".repeat(pts)
            )
        };
        std::fs::write(&path, flood(256)).unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("paint budget is bounded");
        assert!(
            err.contains("draws too much for its view size"),
            "unexpected error: {err}"
        );

        std::fs::write(&path, format!("//{}", "x".repeat(1 << 21))).unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("spec must stay small");
        assert!(err.contains("spec too large"), "unexpected error: {err}");

        // Points cost a per-pixel test each, so a forest of them is refused before it runs.
        let many = "1,1 ".repeat(300);
        std::fs::write(&path, format!("view 10 10\npoly {many} fill=#ffffff\n")).unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("point count is bounded");
        assert!(err.contains("points (max 256)"), "unexpected error: {err}");

        // A shape entirely off the canvas must paint nothing, not its nearest corner.
        std::fs::write(
            &path,
            "view 10 10\nrect 200,200 300,300 fill=#ff0000\nview 10 10\nrect 2,2 8,8 fill=#00ff00\nview 10 10\nrect 2,2 8,8 fill=#00ff00\nview 10 10\nrect 2,2 8,8 fill=#00ff00\n",
        )
        .unwrap();
        let (w, _, px) = shape(path.to_str().unwrap()).unwrap();
        assert_eq!(px[9 * w + 9], WHITE, "off-canvas rect must not touch the corner");

        // A rect that leaves the canvas keeps its outline on its own corners, so
        // no edge is painted along the canvas border it crosses.
        std::fs::write(
            &path,
            "view 10 10\nrect -5,-5 4,4 fill=#ff0000 edge=#0000ff\nview 10 10\nrect 2,2 8,8 fill=#00ff00\nview 10 10\nrect 2,2 8,8 fill=#00ff00\nview 10 10\nrect 2,2 8,8 fill=#00ff00\n",
        )
        .unwrap();
        let (_, _, px) = shape(path.to_str().unwrap()).unwrap();
        assert_eq!(px[0], [255, 0, 0, 255], "clipped rect draws no canvas-border edge");

        // A draw before the first `view` used to underflow the view index and panic.
        std::fs::write(&path, "rect 1,1 5,5 fill=#ffffff\n").unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("a draw has no block");
        assert!(
            err.contains("before any view block"),
            "unexpected error: {err}"
        );

        // Saturated casts put an end at i32::MIN/MAX; subtracting there used to panic.
        std::fs::write(
            &path,
            "view 10 10\nline -1e300,-1e300 1e300,1e300 stroke=#ff0000\nview 10 10\nrect 2,2 8,8 fill=#00ff00\nview 10 10\nrect 2,2 8,8 fill=#00ff00\nview 10 10\nrect 2,2 8,8 fill=#00ff00\n",
        )
        .unwrap();
        shape(path.to_str().unwrap()).expect("a far line clips instead of overflowing");
    }

    #[test]
    fn shape_spec_draws_circle_and_ellipse_with_fill_and_edge() {
        let path = std::env::temp_dir().join(format!("walsy-shape-round-{}.shape", std::process::id()));
        for spec in [
            "circle 6,6 4 fill=#ff0000 edge=#0000ff",
            "ellipse 6,6 5 3 fill=#ff0000 edge=#0000ff",
        ] {
            std::fs::write(
                &path,
                format!(
                    "view 12 12\n{spec}\nview 12 12\nrect 2,2 8,8 fill=#00ff00\nview 12 12\nrect 2,2 8,8 fill=#00ff00\nview 12 12\nrect 2,2 8,8 fill=#00ff00\n"
                ),
            )
            .unwrap();
            let (w, h, px) = shape(path.to_str().unwrap()).unwrap();
            assert_eq!((w, h), (192, 12));
            let view = &px[..12 * w];
            assert!(view.contains(&[255, 0, 0, 255]), "{spec}: no fill");
            assert!(view.contains(&[0, 0, 255, 255]), "{spec}: no edge");
            assert_eq!(px[0], WHITE, "{spec}: shape leaked into the corner");
        }
        let one = "view 12 12\n{body}\nview 12 12\nrect 2,2 8,8 fill=#00ff00\nview 12 12\nrect 2,2 8,8 fill=#00ff00\nview 12 12\nrect 2,2 8,8 fill=#00ff00\n";
        std::fs::write(&path, one.replace("{body}", "circle 6,6 fill=#ff0000")).unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("circle needs a radius");
        assert!(
            err.contains("circle needs a centre point plus 1 radius value"),
            "unexpected: {err}"
        );
        std::fs::write(&path, one.replace("{body}", "circle 6,6 0 fill=#ff0000")).unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("radius must be positive");
        assert!(err.contains("radius needs > 0"), "unexpected: {err}");
        std::fs::write(&path, one.replace("{body}", "ellipse 6,6 5 3")).unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("ellipse needs fill");
        assert!(
            err.contains("ellipse needs fill=#rrggbb"),
            "unexpected: {err}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn shape_parser_edge_cases_and_errors() {
        let path = std::env::temp_dir().join(format!("walsy-shape-edge-{}.shape", std::process::id()));
        // inline comments are stripped
        std::fs::write(
            &path,
            "view 10 10 // top\nrect 1,1 8,8 fill=#ff0000 // red\nview 10 10\nrect 2,2 7,7 fill=#00ff00\nview 10 10\nrect 2,2 7,7 fill=#0000ff\nview 10 10\nrect 2,2 7,7 fill=#ffff00\n",
        )
        .unwrap();
        let (w, _, _) = shape(path.to_str().unwrap()).unwrap();
        assert_eq!(w, 10 + 10 + 10 + 10 + 3 * 48);

        // bad point
        std::fs::write(&path, "view 10 10\npoly 1, 2,3 4,5 6,7 fill=#ffffff\n").unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("bad point");
        assert!(err.contains("bad point"), "unexpected: {err}");

        // bad colour
        std::fs::write(&path, "view 10 10\nrect 1,1 8,8 fill=#zzzzzz\n").unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("bad colour");
        assert!(err.contains("bad colour"), "unexpected: {err}");

        // unknown attribute
        std::fs::write(&path, "view 10 10\nrect 1,1 8,8 fill=#ff0000 foo=bar\n").unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("unknown attr");
        assert!(err.contains("unknown attribute 'foo'"), "unexpected: {err}");

        // poly too few points
        std::fs::write(&path, "view 10 10\npoly 1,1 2,2 fill=#ffffff\n").unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("few points");
        assert!(err.contains("poly needs at least 3 points"), "unexpected: {err}");

        // line missing stroke
        std::fs::write(&path, "view 10 10\nline 1,1 8,8\n").unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("no stroke");
        assert!(err.contains("line needs stroke=#rrggbb"), "unexpected: {err}");

        // rect missing fill
        std::fs::write(&path, "view 10 10\nrect 1,1 8,8 edge=#ff0000\n").unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("no fill");
        assert!(err.contains("rect needs fill=#rrggbb"), "unexpected: {err}");

        // view bounds
        std::fs::write(&path, "view 0 10\nview 10 10\nview 10 10\nview 10 10\n").unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("zero width");
        assert!(err.contains("view needs width 1..=4096"), "unexpected: {err}");

        // five views
        std::fs::write(&path, "view 10 10\nview 10 10\nview 10 10\nview 10 10\nview 10 10\n").unwrap();
        let err = shape(path.to_str().unwrap()).expect_err("five views");
        assert!(err.contains("more than 4 view blocks"), "unexpected: {err}");

        let _ = std::fs::remove_file(&path);
    }
}
