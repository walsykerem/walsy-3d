#![forbid(unsafe_code)]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::needless_range_loop,
    clippy::similar_names,
    clippy::too_many_arguments
)]

use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_i64() || n.is_u64() => "int",
        Value::Number(_) => "float",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

fn scalar(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::Bool(true) => 1.0,
        Value::Bool(false) => 0.0,
        _ => 0.0,
    }
}

/// Shape equality against known dims: one walk, no per-sibling Vec.
fn matches_dims(v: &Value, dims: &[usize]) -> bool {
    match (v, dims) {
        (Value::Array(a), [len, rest @ ..]) => {
            a.len() == *len && a.iter().all(|x| matches_dims(x, rest))
        }
        (Value::Number(_), []) => true,
        _ => false,
    }
}

fn dims_of(v: &Value) -> Option<Vec<usize>> {
    match v {
        Value::Number(_) => Some(Vec::new()),
        Value::Array(a) => {
            let inner = dims_of(a.first()?)?;
            if a.iter().skip(1).all(|x| matches_dims(x, &inner)) {
                let mut d = Vec::with_capacity(inner.len() + 1);
                d.push(a.len());
                d.extend(inner);
                Some(d)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn shape_error(v: &Value) -> String {
    format!(
        "AttributeError: '{}' object has no attribute 'shape'",
        type_name(v)
    )
}

fn interface_error(v: &Value) -> String {
    format!(
        "AttributeError: '{}' object has no attribute '__array_interface__'",
        type_name(v)
    )
}

fn index_error(v: &Value, at: &str) -> String {
    match v {
        Value::Object(_) => format!("KeyError: ({at}, 3)"),
        Value::Array(_) => "list indices must be integers or slices, not tuple".into(),
        Value::String(_) => "string indices must be integers, not 'tuple'".into(),
        _ => format!("'{}' object is not subscriptable", type_name(v)),
    }
}

fn not_iterable(v: &Value) -> String {
    format!("'{}' object is not iterable", type_name(v))
}

fn view_list(views: &Value) -> Result<&[Value], String> {
    views
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| not_iterable(views))
}

fn round_even(x: f64) -> i64 {
    x.round_ties_even() as i64
}

// Mirror the CLI caps in rust/app/src/units/scripts.rs (MAX_DIM / MAX_SLICES).
const MAX_DIM: usize = 10_000;
const MAX_SLICES: usize = 128;
// Total carved cells (depth*length*width). 16 Mi cells is ~64 MiB of RGBA
// voxels. That admits every documented preset at MAX_SLICES (worst is ~11 Mi),
// while staying far below the 128 * 10_000 * 10_000 the per-axis caps alone
// admit, so a crafted sheet cannot exhaust memory.
const MAX_CELLS: u64 = 1 << 24;

// One cell budget for every carved or canvas allocation, so the paths cannot
// drift apart.
fn check_cells(cells: u64, error: &str) -> Result<(), String> {
    if cells > MAX_CELLS {
        return Err(error.into());
    }
    Ok(())
}

// Single bound for both the explicit and the derived slice branches, so their
// caps cannot drift apart. u64 keeps the product check itself overflow-free.
fn check_carve_bounds(depth: usize, length: usize, width: usize) -> Result<(), String> {
    if depth > MAX_SLICES || length > MAX_DIM || width > MAX_DIM {
        return Err("derived slices too large".into());
    }
    check_cells(
        depth as u64 * length as u64 * width as u64,
        "derived slices too large",
    )
}

fn ratio_round(numerator: usize, denominator: usize) -> usize {
    let d = denominator.max(1);
    let q = numerator / d;
    let twice = 2 * (numerator % d);
    if twice > d || (twice == d && q % 2 == 1) {
        q + 1
    } else {
        q
    }
}

fn clamp_to(value: i64, low: usize, high: usize) -> usize {
    if low > high {
        return low;
    }
    if value < low as i64 {
        low
    } else if value > high as i64 {
        high
    } else {
        value as usize
    }
}

fn source_index(i: usize, source: usize, target: usize) -> usize {
    let source = source.max(1);
    let target = target.max(1);
    i.saturating_mul(source)
        .saturating_add(source / 2)
        .div_euclid(target)
        .min(source - 1)
}

#[derive(Clone)]
struct Plane {
    rows: usize,
    cols: usize,
    bands: usize,
    data: Vec<u8>,
}

impl Plane {
    fn new(rows: usize, cols: usize, bands: usize) -> Self {
        Self {
            rows,
            cols,
            bands,
            data: vec![0; rows * cols * bands],
        }
    }

    fn offset(&self, y: usize, x: usize, ch: usize) -> usize {
        (y * self.cols + x) * self.bands + ch
    }

    fn get(&self, y: usize, x: usize, ch: usize) -> u8 {
        self.data[self.offset(y, x, ch)]
    }

    fn set(&mut self, y: usize, x: usize, ch: usize, value: u8) {
        let at = self.offset(y, x, ch);
        self.data[at] = value;
    }

    fn alpha(&self, y: usize, x: usize) -> u8 {
        if self.bands > 3 { self.get(y, x, 3) } else { 255 }
    }

    fn rgba(&self, y: usize, x: usize) -> [u8; 4] {
        let mut p = [255; 4];
        for ch in 0..self.bands.min(4) {
            p[ch] = self.get(y, x, ch);
        }
        p
    }

    fn paint(&mut self, y: usize, x: usize, p: [u8; 4]) {
        for ch in 0..self.bands.min(4) {
            self.set(y, x, ch, p[ch]);
        }
    }

    fn json(&self) -> Value {
        let mut rows = Vec::with_capacity(self.rows);
        for y in 0..self.rows {
            let mut cols = Vec::with_capacity(self.cols);
            for x in 0..self.cols {
                let p: Vec<Value> = (0..self.bands)
                    .map(|ch| Value::from(self.get(y, x, ch)))
                    .collect();
                cols.push(Value::Array(p));
            }
            rows.push(Value::Array(cols));
        }
        Value::Array(rows)
    }

    fn flip_columns(&self) -> Self {
        let mut out = self.clone();
        for y in 0..self.rows {
            for x in 0..self.cols {
                for ch in 0..self.bands {
                    out.set(y, x, ch, self.get(y, self.cols - 1 - x, ch));
                }
            }
        }
        out
    }

    fn flip_rows(&self) -> Self {
        let mut out = self.clone();
        for y in 0..self.rows {
            for x in 0..self.cols {
                for ch in 0..self.bands {
                    out.set(y, x, ch, self.get(self.rows - 1 - y, x, ch));
                }
            }
        }
        out
    }

    fn crop(&self, y0: usize, x0: usize, y1: usize, x1: usize) -> Self {
        let rows = y1.saturating_sub(y0);
        let cols = x1.saturating_sub(x0);
        let mut out = Self::new(rows, cols, self.bands);
        for y in 0..rows {
            for x in 0..cols {
                for ch in 0..self.bands {
                    out.set(y, x, ch, self.get(y0 + y, x0 + x, ch));
                }
            }
        }
        out
    }
}

/// Cap the shape before `Plane::new` allocates: four legal-looking 10000x10000
/// views would still reserve ~1.2 GB, and each view feeds a resize or a copy, so
/// the per-dimension cap alone does not bound the memory.
fn check_view_dims(d: &[usize]) -> Result<(), String> {
    let (rows, cols, bands) = match d {
        [r, c, b, ..] => (*r, *c, *b),
        _ => return Err("view must be rows x cols x channels".into()),
    };
    if rows > MAX_DIM || cols > MAX_DIM {
        return Err("view dimensions too large".into());
    }
    if bands > 4 {
        return Err("view channels too large".into());
    }
    check_cells(rows as u64 * cols as u64 * bands as u64, "view too large")
}

fn capped_plane(v: &Value) -> Result<Plane, String> {
    let d = dims_of(v).ok_or_else(|| shape_error(v))?;
    if d.len() != 3 || d[2] < 3 || d[0] == 0 || d[1] == 0 {
        return Err(shape_error(v));
    }
    check_view_dims(&d)?;
    plane_from(v)
}

fn plane_from(v: &Value) -> Result<Plane, String> {
    let d = dims_of(v).ok_or_else(|| shape_error(v))?;
    if d.len() != 3 || d[2] < 3 || d[0] == 0 || d[1] == 0 {
        return Err(shape_error(v));
    }
    let mut im = Plane::new(d[0], d[1], d[2]);
    for y in 0..d[0] {
        let row = v[y].as_array().ok_or_else(|| shape_error(v))?;
        for x in 0..d[1] {
            let px = row[x].as_array().ok_or_else(|| shape_error(v))?;
            for ch in 0..d[2] {
                im.set(y, x, ch, scalar(&px[ch]) as u8);
            }
        }
    }
    Ok(im)
}

fn resize(im: &Plane, cols: i64, rows: i64) -> Plane {
    let cols = cols.max(1) as usize;
    let rows = rows.max(1) as usize;
    let mut out = Plane::new(rows, cols, im.bands);
    for y in 0..rows {
        let sy = source_index(y, im.rows, rows);
        for x in 0..cols {
            let sx = source_index(x, im.cols, cols);
            for ch in 0..im.bands {
                out.set(y, x, ch, im.get(sy, sx, ch));
            }
        }
    }
    out
}

#[derive(Clone)]
struct Block {
    depth: usize,
    rows: usize,
    cols: usize,
    cells: Vec<[u8; 4]>,
}

impl Block {
    fn new(depth: usize, rows: usize, cols: usize) -> Self {
        Self {
            depth,
            rows,
            cols,
            cells: vec![[0; 4]; depth * rows * cols],
        }
    }

    fn offset(&self, z: usize, y: usize, x: usize) -> usize {
        (z * self.rows + y) * self.cols + x
    }

    fn at(&self, z: usize, y: usize, x: usize) -> [u8; 4] {
        self.cells[self.offset(z, y, x)]
    }

    fn put(&mut self, z: usize, y: usize, x: usize, p: [u8; 4]) {
        let at = self.offset(z, y, x);
        self.cells[at] = p;
    }

    fn json(&self) -> Value {
        let mut planes = Vec::with_capacity(self.depth);
        for z in 0..self.depth {
            let mut rows = Vec::with_capacity(self.rows);
            for y in 0..self.rows {
                let mut cols = Vec::with_capacity(self.cols);
                for x in 0..self.cols {
                    let p = self.at(z, y, x);
                    cols.push(Value::Array(p.iter().map(|v| Value::from(*v)).collect()));
                }
                rows.push(Value::Array(cols));
            }
            planes.push(Value::Array(rows));
        }
        Value::Array(planes)
    }
}

fn block_from(v: &Value) -> Result<Block, String> {
    let d = dims_of(v).ok_or_else(|| shape_error(v))?;
    if d.len() != 4 || d[3] < 4 {
        return Err(shape_error(v));
    }
    let mut out = Block::new(d[0], d[1], d[2]);
    for z in 0..d[0] {
        let plane = v[z].as_array().ok_or_else(|| shape_error(v))?;
        for y in 0..d[1] {
            let row = plane[y].as_array().ok_or_else(|| shape_error(v))?;
            for x in 0..d[2] {
                let p = row[x].as_array().ok_or_else(|| shape_error(v))?;
                let mut cell = [0; 4];
                for ch in 0..4 {
                    cell[ch] = scalar(&p[ch]) as u8;
                }
                out.put(z, y, x, cell);
            }
        }
    }
    Ok(out)
}

pub fn remove_background(rgba: serde_json::Value, tol: i64) -> Result<serde_json::Value, String> {
    let mut im = plane_from(&rgba)?;
    let total = (im.rows * im.cols) as f64;
    let mut transparent_count = 0usize;
    for y in 0..im.rows {
        for x in 0..im.cols {
            if im.alpha(y, x) < 128 {
                transparent_count += 1;
            }
        }
    }
    let transparent = transparent_count as f64 / total > 0.05;
    if transparent {
        for y in 0..im.rows {
            for x in 0..im.cols {
                if im.bands > 3 {
                    im.set(y, x, 3, if im.alpha(y, x) >= 128 { 255 } else { 0 });
                }
            }
        }
        return Ok(im.json());
    }

    let corners = [
        (0, 0),
        (0, im.cols - 1),
        (im.rows - 1, 0),
        (im.rows - 1, im.cols - 1),
    ];
    let mut background = [0.0; 3];
    for ch in 0..3 {
        let mut values: Vec<f64> = corners
            .iter()
            .map(|&(y, x)| f64::from(im.get(y, x, ch)))
            .collect();
        values.sort_by(f64::total_cmp);
        background[ch] = (values[1] + values[2]) / 2.0;
    }

    let mut near = vec![false; im.rows * im.cols];
    for y in 0..im.rows {
        for x in 0..im.cols {
            let d = (0..3)
                .map(|ch| (f64::from(im.get(y, x, ch)) - background[ch]).abs())
                .fold(0.0_f64, f64::max);
            near[y * im.cols + x] = d <= tol as f64;
        }
    }

    let mut reached = vec![false; im.rows * im.cols];
    let mut queue = VecDeque::new();
    let mut seed = |y: usize, x: usize| {
        let at = y * im.cols + x;
        if near[at] && !reached[at] {
            reached[at] = true;
            queue.push_back((y, x));
        }
    };
    for x in 0..im.cols {
        seed(0, x);
        seed(im.rows - 1, x);
    }
    for y in 0..im.rows {
        seed(y, 0);
        seed(y, im.cols - 1);
    }
    while let Some((y, x)) = queue.pop_front() {
        let neighbours = [
            (y + 1 < im.rows).then_some((y + 1, x)),
            y.checked_sub(1).map(|n| (n, x)),
            (x + 1 < im.cols).then_some((y, x + 1)),
            x.checked_sub(1).map(|n| (y, n)),
        ];
        for (ny, nx) in neighbours.into_iter().flatten() {
            let at = ny * im.cols + nx;
            if near[at] && !reached[at] {
                reached[at] = true;
                queue.push_back((ny, nx));
            }
        }
    }
    for y in 0..im.rows {
        for x in 0..im.cols {
            if im.bands > 3 {
                // Keep a caller's own transparent pixels cut out; the colour flood
                // may only add transparency, never paint a hole back in as opaque.
                let cut = reached[y * im.cols + x] || im.alpha(y, x) < 128;
                im.set(y, x, 3, if cut { 0 } else { 255 });
            }
        }
    }
    Ok(im.json())
}

fn trim_view(im: &Plane) -> Plane {
    let mut top = im.rows;
    let mut bottom = 0;
    let mut left = im.cols;
    let mut right = 0;
    for y in 0..im.rows {
        for x in 0..im.cols {
            if im.alpha(y, x) >= 128 {
                top = top.min(y);
                bottom = bottom.max(y);
                left = left.min(x);
                right = right.max(x);
            }
        }
    }
    if bottom < top || right < left {
        let mut empty = Plane::new(im.rows, im.cols, im.bands);
        if empty.bands > 3 {
            empty.data.fill(0);
        }
        return empty;
    }
    let mut cut = im.crop(top, left, bottom + 1, right + 1);
    for y in 0..cut.rows {
        for x in 0..cut.cols {
            if cut.bands > 3 {
                cut.set(y, x, 3, if cut.alpha(y, x) >= 128 { 255 } else { 0 });
            }
        }
    }
    cut
}

fn sheet_views(sheet: &Value, order: &str) -> Result<Vec<Value>, String> {
    let im = plane_from(sheet).map_err(|_| index_error(sheet, "Ellipsis"))?;
    let (h, w) = (im.rows, im.cols);
    let grow_steps = round_even((h.min(w) as f64 / 260.0).clamp(2.0, 6.0)).max(1) as usize;
    let mut grown = vec![false; h * w];
    for y in 0..h {
        for x in 0..w {
            grown[y * w + x] = im.alpha(y, x) >= 128;
        }
    }
    for _ in 0..grow_steps {
        let previous = grown.clone();
        for y in 0..h {
            for x in 0..w {
                let at = y * w + x;
                grown[at] = previous[at]
                    || (y + 1 < h && previous[at + w])
                    || (y > 0 && previous[at - w])
                    || (x + 1 < w && previous[at + 1])
                    || (x > 0 && previous[at - 1]);
            }
        }
    }

    let mut visited = vec![false; h * w];
    let mut boxes: Vec<(usize, usize, usize, usize)> = Vec::new();
    for y0 in 0..h {
        for x0 in 0..w {
            let root = y0 * w + x0;
            if !grown[root] || visited[root] {
                continue;
            }
            visited[root] = true;
            let mut stack = vec![(y0, x0)];
            let (mut min_x, mut max_x, mut min_y, mut max_y, mut count) = (x0, x0, y0, y0, 0);
            while let Some((y, x)) = stack.pop() {
                count += 1;
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
                for (ny, nx) in [
                    (y + 1 < h).then_some((y + 1, x)),
                    y.checked_sub(1).map(|n| (n, x)),
                    (x + 1 < w).then_some((y, x + 1)),
                    x.checked_sub(1).map(|n| (y, n)),
                ]
                .into_iter()
                .flatten()
                {
                    if ny >= h || nx >= w {
                        continue;
                    }
                    let at = ny * w + nx;
                    if grown[at] && !visited[at] {
                        visited[at] = true;
                        stack.push((ny, nx));
                    }
                }
            }
            if count > 40 {
                boxes.push((min_x, min_y, max_x + 1, max_y + 1));
            }
        }
    }
    if boxes.is_empty() {
        return Err(
            "No foreground drawings found. Check --bg-tol or image alpha.".into(),
        );
    }
    let largest = boxes
        .iter()
        .map(|b| (b.2 - b.0) * (b.3 - b.1))
        .max()
        .unwrap_or(0);
    boxes.retain(|b| (b.2 - b.0) * (b.3 - b.1) >= (0.14 * largest as f64) as usize);
    let band = (h as f64 / 2.2).max(1.0);
    boxes.sort_by_key(|b| (round_even((b.1 + b.3) as f64 / 2.0 / band), b.0));
    if boxes.len() != 4 {
        let list: Vec<String> = boxes
            .iter()
            .map(|b| format!("({}, {}, {}, {})", b.0, b.1, b.2 - b.0, b.3 - b.1))
            .collect();
        return Err(format!(
            "Found {} drawings [{}], expected 4 (top, side, front, back). Check spacing between views or adjust --bg-tol.",
            boxes.len(),
            list.join(", ")
        ));
    }
    let mut views: Vec<Plane> = boxes
        .iter()
        .map(|&(x0, y0, x1, y1)| trim_view(&im.crop(y0, x0, y1, x1)))
        .collect();
    // A drawn sheet is a 2×2 grid read top-left, top-right, bottom-left,
    // bottom-right. Ratio matching is ambiguous when the four views are similar
    // sizes, so only a layout outside that grid may be reordered.
    let mut columns: Vec<usize> = boxes.iter().map(|b| b.0).collect();
    let mut rows: Vec<usize> = boxes.iter().map(|b| b.1).collect();
    columns.sort_unstable();
    columns.dedup();
    rows.sort_unstable();
    rows.dedup();
    if order != "reading" && !(columns.len() == 2 && rows.len() == 2) {
        reorder_views(&mut views);
    }
    Ok(views.iter().map(Plane::json).collect())
}

// Pick TOP/SIDE by shape ratios; keep the first pairing within 10% of the best.
fn reorder_views(views: &mut Vec<Plane>) {
    if views.len() != 4 {
        return;
    }
    let mismatch = |a: &Plane, b: &Plane, others: &[Plane]| -> f64 {
        let mut value = (a.rows as f64 / b.cols as f64).abs().ln().abs();
        for other in others {
            value += ((a.cols as f64 / other.cols as f64).ln().abs()
                + (b.rows as f64 / other.rows as f64).ln().abs())
                / 2.0;
        }
        value
    };
    let mut pairs = Vec::new();
    for top in 0..4 {
        for side in 0..4 {
            if top == side {
                continue;
            }
            let others: Vec<Plane> = views
                .iter()
                .enumerate()
                .filter(|&(i, _)| i != top && i != side)
                .map(|(_, v)| v.clone())
                .collect();
            let score = mismatch(&views[top], &views[side], &others);
            pairs.push((score, top, side));
        }
    }
    let best = pairs
        .iter()
        .map(|p| p.0)
        .fold(f64::INFINITY, f64::min);
    let (_, t, s) = pairs
        .into_iter()
        .find(|p| p.0 <= best + 0.1)
        .unwrap_or((0.0, 0, 1));
    let mut ordered = vec![views[t].clone(), views[s].clone()];
    for (i, v) in views.iter().enumerate() {
        if i != t && i != s {
            ordered.push(v.clone());
        }
    }
    *views = ordered;
}

pub fn find_views(
    views: Vec<serde_json::Value>,
    order: &str,
) -> Result<Vec<serde_json::Value>, String> {
    if views.len() == 1 {
        return sheet_views(&views[0], order);
    }
    let mut cells: Vec<(f64, usize, Plane)> = Vec::new();
    for (i, v) in views.iter().enumerate() {
        let im = plane_from(v).map_err(|_| index_error(v, "Ellipsis"))?;
        let band = (im.rows as f64 / 2.2).max(1.0);
        let centre = im.rows as f64 / 2.0 / band;
        cells.push((centre, i, trim_view(&im)));
    }
    cells.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut ordered: Vec<Plane> = cells.into_iter().map(|(_, _, p)| p).collect();
    if order != "reading" {
        reorder_views(&mut ordered);
    }
    Ok(ordered.iter().map(Plane::json).collect())
}

pub fn strip_outline(v: serde_json::Value, dark: i64) -> Result<serde_json::Value, String> {
    if dark <= 0 {
        return Ok(v);
    }
    let mut im = plane_from(&v).map_err(|_| index_error(&v, "Ellipsis"))?;
    let (h, w) = (im.rows, im.cols);
    let filled = |im: &Plane, y: usize, x: usize| im.alpha(y, x) > 0;
    let mut outline = vec![false; h * w];
    for y in 0..h {
        for x in 0..w {
            if !filled(&im, y, x) {
                continue;
            }
            let mut edge = false;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let ny = y as isize + dy;
                    let nx = x as isize + dx;
                    if ny < 0 || nx < 0 || ny >= h as isize || nx >= w as isize {
                        edge = true;
                    } else if !filled(&im, ny as usize, nx as usize) {
                        edge = true;
                    }
                }
            }
            if !edge {
                continue;
            }
            let luma = (0..3).map(|ch| f64::from(im.get(y, x, ch))).sum::<f64>() / 3.0;
            outline[y * w + x] = luma < dark as f64;
        }
    }
    const NEIGHBOURS: [(isize, isize); 8] = [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (1, -1),
        (-1, 1),
        (-1, -1),
    ];
    for y in 0..h {
        for x in 0..w {
            if !outline[y * w + x] {
                continue;
            }
            for &(dy, dx) in &NEIGHBOURS {
                let ny = y as isize + dy;
                let nx = x as isize + dx;
                if ny < 0 || nx < 0 || ny >= h as isize || nx >= w as isize {
                    continue;
                }
                let (ny, nx) = (ny as usize, nx as usize);
                if filled(&im, ny, nx) && !outline[ny * w + nx] {
                    for ch in 0..3 {
                        im.set(y, x, ch, im.get(ny, nx, ch));
                    }
                    break;
                }
            }
        }
    }
    Ok(im.json())
}

#[derive(Clone, Default)]
struct CutBox {
    colors: Vec<[u8; 3]>,
}

fn box_volume(cbox: &CutBox) -> (usize, usize, u32) {
    let mut low = [255u8; 3];
    let mut high = [0u8; 3];
    for p in &cbox.colors {
        for ch in 0..3 {
            low[ch] = low[ch].min(p[ch]);
            high[ch] = high[ch].max(p[ch]);
        }
    }
    let spans = [0usize, 1, 2].map(|ch| usize::from(high[ch]) - usize::from(low[ch]) + 1);
    (
        spans[0] * spans[1] * spans[2],
        cbox.colors.len(),
        (spans[0] as u32) * 256 + (spans[1] as u32) * 16 + (spans[2] as u32),
    )
}

// Weighted channel spans and a count-weighted median follow the upstream reference's cuts.
fn median_cut(colors: &[[u8; 3]], wanted: usize) -> Vec<[u8; 3]> {
    if colors.is_empty() {
        return Vec::new();
    }
    let mut groups = vec![CutBox { colors: colors.to_vec() }];
    while groups.len() < wanted {
        let mut pick = None;
        for (i, group) in groups.iter().enumerate() {
            if group.colors.len() < 2 {
                continue;
            }
            let (volume, count, span_key) = box_volume(group);
            if volume == 1 {
                continue;
            }
            let key = (count, volume, span_key);
            if pick.is_none_or(|(_, _, old): (usize, usize, (usize, usize, u32))| key > old) {
                pick = Some((i, key.0, key));
            }
        }
        let Some((index, _, _)) = pick else { break };
        let mut group = std::mem::take(&mut groups[index]).colors;
        let weights = [77i32, 150, 29];
        let widest = [0usize, 1, 2]
            .into_iter()
            .max_by_key(|&ch| {
                let low = group.iter().map(|p| p[ch] as i32).min().unwrap_or(0);
                let high = group.iter().map(|p| p[ch] as i32).max().unwrap_or(0);
                (high - low) * weights[ch]
            })
            .unwrap_or(0);
        group.sort_by_key(|p| p[widest]);
        let half = group.len() / 2;
        let right = group.split_off(half);
        groups[index] = CutBox { colors: group };
        groups.push(CutBox { colors: right });
    }
    groups
        .into_iter()
        .filter(|g| !g.colors.is_empty())
        .map(|g| {
            let count = g.colors.len() as u32;
            std::array::from_fn(|ch| {
                let sum = g.colors.iter().map(|p| u32::from(p[ch])).sum::<u32>();
                ((sum + count / 2) / count).min(255) as u8
            })
        })
        .collect()
}

pub fn one_palette(views: serde_json::Value, n: i64) -> Result<serde_json::Value, String> {
    if n <= 0 {
        return Ok(views);
    }
    let list = views.as_array().ok_or_else(|| not_iterable(&views))?;
    let mut images = Vec::with_capacity(list.len());
    for v in list {
        images.push(plane_from(v).map_err(|_| index_error(v, "Ellipsis"))?);
    }
    if images.is_empty() {
        return Err("need at least one array to concatenate".into());
    }
    let mut colours: Vec<[u8; 3]> = Vec::new();
    let mut seen = HashSet::new();
    for im in &images {
        for y in 0..im.rows {
            for x in 0..im.cols {
                if im.bands > 3 && im.alpha(y, x) == 0 {
                    continue;
                }
                let key = std::array::from_fn(|ch| (im.get(y, x, ch) / 6) * 6 + 3);
                if seen.insert(key) {
                    colours.push(key);
                }
            }
        }
    }
    if colours.is_empty() {
        return Err("need at least one array to concatenate".into());
    }
    colours.sort();
    let chosen = median_cut(&colours, (n as usize).min(colours.len()));
    // Memoize the nearest palette entry per distinct source colour: images
    // reuse the same handful of colours thousands of times, and the search is
    // otherwise O(pixels * palette).
    let mut nearest = HashMap::<[u8; 3], [u8; 3]>::new();
    let mut out = Vec::with_capacity(images.len());
    for im in &mut images {
        for y in 0..im.rows {
            for x in 0..im.cols {
                let source = [im.get(y, x, 0), im.get(y, x, 1), im.get(y, x, 2)];
                let closest = *nearest.entry(source).or_insert_with(|| {
                    let mut closest = chosen[0];
                    let mut shortest = u64::MAX;
                    for &candidate in &chosen {
                        let distance: u64 = (0..3)
                            .map(|ch| {
                                let delta = i32::from(source[ch]) - i32::from(candidate[ch]);
                                (delta * delta) as u64
                            })
                            .sum();
                        if distance < shortest {
                            shortest = distance;
                            closest = candidate;
                        }
                    }
                    closest
                });
                for ch in 0..3 {
                    im.set(y, x, ch, closest[ch]);
                }
            }
        }
        out.push(im.json());
    }
    Ok(Value::Array(out))
}

pub fn match_top(top: serde_json::Value, side: serde_json::Value) -> Result<String, String> {
    let sv = plane_from(&side).map_err(|_| index_error(&side, "Ellipsis"))?;
    let tv = plane_from(&top).map_err(|_| index_error(&top, "Ellipsis"))?;
    let mut heights = vec![0.0; sv.cols];
    for y in 0..sv.rows {
        for x in 0..sv.cols {
            if sv.alpha(y, x) > 0 {
                heights[x] += 1.0;
            }
        }
    }
    let peak = heights.iter().copied().fold(0.0, f64::max);
    let height_at = |pos: f64| -> f64 {
        let p = pos.clamp(0.0, (heights.len() - 1) as f64);
        let low = p.floor() as usize;
        let high = (low + 1).min(heights.len() - 1);
        let fraction = p - low as f64;
        heights[low] * (1.0 - fraction) + heights[high] * fraction
    };
    let mut tall = vec![false; tv.rows];
    for i in 0..tv.rows {
        let pos = if tv.rows > 1 {
            i as f64 * (heights.len() - 1) as f64 / (tv.rows - 1) as f64
        } else {
            0.0
        };
        tall[i] = height_at(pos) >= 0.8 * peak;
    }
    let mut dark = vec![0.0; tv.rows];
    for y in 0..tv.rows {
        let mut count = 0.0;
        for x in 0..tv.cols {
            let rgb: i32 = (0..3).map(|ch| i32::from(tv.get(y, x, ch))).sum();
            if rgb < 240 && (tv.bands <= 3 || tv.alpha(y, x) > 0) {
                count += 1.0;
            }
        }
        dark[y] = count / tv.cols as f64;
    }
    let (mut forward, mut backward) = (0.0, 0.0);
    for i in 0..tv.rows {
        if tall[i] {
            forward += dark[i];
            backward += dark[tv.rows - 1 - i];
        }
    }
    Ok(if forward >= backward { "down" } else { "up" }.into())
}

fn edge_row(im: &Plane, row: i64, length: usize) -> Option<Vec<[u8; 3]>> {
    if row < 0 || row as usize >= im.rows {
        return None;
    }
    let y = row as usize;
    let edges: Vec<usize> = (0..im.cols).filter(|&x| im.alpha(y, x) > 0).collect();
    if edges.is_empty() {
        return None;
    }
    let first = edges[0];
    let last = *edges.last().unwrap();
    Some(
        (0..length)
            .map(|i| {
                let x = clamp_to(i as i64, first, last);
                [im.get(y, x, 0), im.get(y, x, 1), im.get(y, x, 2)]
            })
            .collect(),
    )
}

/// Opaque test that tolerates short views: a face shorter than the carve depth
/// (native slices, mismatched crops) reads as empty instead of panicking.
fn solid(im: &Plane, y: usize, x: usize) -> bool {
    if y >= im.rows {
        return false;
    }
    im.alpha(y, x.min(im.cols.saturating_sub(1))) > 0
}

fn assemble(views: &[Plane; 4], shade: f64, round: bool) -> Block {
    let (top, side, front, back) = (&views[0], &views[1], &views[2], &views[3]);
    let (length, width, depth) = (top.rows, top.cols, side.rows);
    let mut occupied = vec![false; depth * length * width];
    // Reused per slice: these buffers were reallocated on every layer, which
    // dominated the assembly of a deep carve.
    let mut along = vec![false; length];
    let mut across = vec![false; width];
    let mut ys: Vec<usize> = Vec::with_capacity(length);
    let mut xs: Vec<usize> = Vec::with_capacity(width);
    let mut nearest: [Vec<usize>; 4] =
        std::array::from_fn(|_| vec![0usize; length * width]);
    let mut above = vec![false; length * width];
    let mut close_above = vec![false; length * width];
    let mut spread = vec![false; length * width];
    for z in 0..depth {
        let row = depth - 1 - z;
        let base = z * length * width;
        for y in 0..length {
            along[y] = solid(side, row, y);
        }
        for x in 0..width {
            across[x] = solid(front, row, x) || solid(back, row, x);
        }
        for y in 0..length {
            for x in 0..width {
                occupied[base + y * width + x] = solid(top, y, x) && along[y] && across[x];
            }
        }
        if round {
            ys.clear();
            ys.extend(along.iter().enumerate().filter(|(_, v)| **v).map(|(i, _)| i));
            xs.clear();
            xs.extend(across.iter().enumerate().filter(|(_, v)| **v).map(|(i, _)| i));
            if !ys.is_empty() && !xs.is_empty() {
                let (y0, y1) = (ys[0], *ys.last().unwrap());
                let (x0, x1) = (xs[0], *xs.last().unwrap());
                let continuous = along[y0..=y1].iter().all(|v| *v)
                    && across[x0..=x1].iter().all(|v| *v);
                if continuous {
                    let (cy, cx) = ((y0 + y1) as f64 / 2.0, (x0 + x1) as f64 / 2.0);
                    let (ry, rx) = ((y1 - y0) as f64 / 2.0 + 0.5, (x1 - x0) as f64 / 2.0 + 0.5);
                    for y in 0..length {
                        for x in 0..width {
                            let dy = (y as f64 - cy) / ry;
                            let dx = (x as f64 - cx) / rx;
                            if dy * dy + dx * dx >= 1.0 {
                                occupied[base + y * width + x] = false;
                            }
                        }
                    }
                }
            }
        }
    }

    let mut volume = Block::new(depth, length, width);
    for z in (0..depth).rev() {
        let row = depth - 1 - z;
        let base = z * length * width;
        let slice = &occupied[base..base + length * width];
        if !slice.iter().any(|v| *v) {
            // An empty layer changes nothing for the layers below it.
            continue;
        }
        for y in 0..length {
            let mut empty_left = -1i64;
            let mut empty_right = width as i64;
            for x in 0..width {
                let i = y * width + x;
                if !slice[i] {
                    empty_left = x as i64;
                }
                nearest[0][i] = (x as i64 - empty_left) as usize;
            }
            for x in (0..width).rev() {
                let i = y * width + x;
                if !slice[i] {
                    empty_right = x as i64;
                }
                nearest[1][i] = (empty_right - x as i64) as usize;
            }
        }
        for x in 0..width {
            let mut empty_up = -1i64;
            let mut empty_down = length as i64;
            for y in 0..length {
                let i = y * width + x;
                if !slice[i] {
                    empty_up = y as i64;
                }
                nearest[2][i] = (y as i64 - empty_up) as usize;
            }
            for y in (0..length).rev() {
                let i = y * width + x;
                if !slice[i] {
                    empty_down = y as i64;
                }
                nearest[3][i] = (empty_down - y as i64) as usize;
            }
        }

        // The 5x5 dilation is a box OR, so a horizontal then a vertical pass
        // gives the same mask in ten visits per pixel instead of twenty-five.
        for y in 0..length {
            let line = y * width;
            for x in 0..width {
                let lo = x.saturating_sub(2);
                let hi = (x + 2).min(width - 1);
                spread[line + x] = above[line + lo..=line + hi].iter().any(|v| *v);
            }
        }
        for x in 0..width {
            for y in 0..length {
                let lo = y.saturating_sub(2);
                let hi = (y + 2).min(length - 1);
                close_above[y * width + x] = spread[lo * width + x..=hi * width + x]
                    .iter()
                    .step_by(width)
                    .any(|v| *v);
            }
        }

        let side_row = edge_row(side, row as i64, length);
        let back_row = edge_row(back, row as i64, width);
        let front_row = edge_row(front, row as i64, width);
        for y in 0..length {
            for x in 0..width {
                let i = y * width + x;
                if !slice[i] {
                    continue;
                }
                let mut face = 0;
                let mut depth_to_edge = usize::MAX;
                for f in 1..4 {
                    if nearest[f][i] < depth_to_edge {
                        depth_to_edge = nearest[f][i];
                        face = f;
                    }
                }
                if nearest[0][i] <= depth_to_edge {
                    depth_to_edge = nearest[0][i];
                    face = 0;
                }
                let steep = !above[i] && depth_to_edge <= 2 && close_above[i];
                let use_top = !above[i] && !steep;
                let use_above = above[i] && depth_to_edge > 2 && z + 1 < depth
                    && volume.at(z + 1, y, x)[3] > 0;
                let mut rgb = [top.get(y, x, 0), top.get(y, x, 1), top.get(y, x, 2)];
                if !use_top && !use_above {
                    let row_colour = match face {
                        0 | 1 => side_row.as_ref().map(|r| r[y]),
                        2 => back_row.as_ref().map(|r| r[x]),
                        _ => front_row.as_ref().map(|r| r[x]),
                    };
                    if let Some(c) = row_colour {
                        rgb = c;
                    }
                }
                if use_above {
                    let c = volume.at(z + 1, y, x);
                    rgb = [c[0], c[1], c[2]];
                }
                if shade != 0.0 && (above[i] || steep) && depth_to_edge <= 2 {
                    let factor = 1.0
                        - shade * (1.0 - z as f64 / (depth - 1).max(1) as f64)
                        - shade * 0.4;
                    for ch in 0..3 {
                        rgb[ch] = (f64::from(rgb[ch]) * factor).clamp(0.0, 255.0) as u8;
                    }
                }
                volume.put(z, y, x, [rgb[0], rgb[1], rgb[2], 255]);
            }
        }
        for i in 0..above.len() {
            above[i] |= slice[i];
        }
    }
    volume
}

pub fn carve(
    top: serde_json::Value,
    side: serde_json::Value,
    front: serde_json::Value,
    back: serde_json::Value,
    slices: i64,
    round: bool,
) -> Result<serde_json::Value, String> {
    let mut views = [
        capped_plane(&top)?,
        capped_plane(&side)?,
        capped_plane(&front)?,
        capped_plane(&back)?,
    ];
    // Same caps views_to_slices enforces, checked before the resizes and the
    // depth*length*width grid so a crafted sheet cannot exhaust memory.
    let depth = if slices > 0 {
        slices as usize
    } else {
        views[1].rows
    };
    check_carve_bounds(depth, views[0].rows, views[0].cols)?;
    if slices > 0 {
        let depth = slices as usize;
        views[1] = resize(&views[1], views[1].cols as i64, depth as i64);
        views[2] = resize(&views[2], views[2].cols as i64, depth as i64);
        views[3] = resize(&views[3], views[3].cols as i64, depth as i64);
    } else if views[2].rows < depth || views[3].rows < depth {
        // The native depth comes from the side view, so a shorter front or back
        // face cannot be indexed: report it instead of reading past its rows.
        return Err("front/back face shorter than the side depth".into());
    }
    Ok(assemble(&views, 0.0, round).json())
}

pub fn views_to_slices(
    sheet: serde_json::Value,
    slices: Option<i64>,
    top_nose: String,
    side_nose: String,
    order: String,
    colours: i64,
    shade: f64,
    dark_thresh: i64,
    bg_tol: i64,
    round: bool,
) -> Result<serde_json::Value, String> {
    let clean = remove_background(sheet, bg_tol)?;
    let raw = sheet_views(&clean, &order)?;
    if raw.len() != 4 {
        return Err("expected 4 views".into());
    }
    let mut views: Vec<Plane> = raw
        .iter()
        .map(|v| plane_from(v).map_err(|_| index_error(v, "Ellipsis")))
        .collect::<Result<_, _>>()?;
    let facing = side_nose.clone();
    let mut side = if facing == "left" {
        views[1].flip_columns()
    } else {
        views[1].clone()
    };
    let raw_height = side.rows;
    let wanted = match slices {
        None => {
            if raw_height > 64 { 36 } else { raw_height }
        }
        Some(0) => raw_height,
        Some(n) => n.max(1) as usize,
    };
    let (length, width, depth);
    if wanted != raw_height || slices.is_some_and(|n| n > 0) {
        // An explicit N must always carve N slices; the native branch below
        // rescales depth to the top view's rows, which differs from N whenever
        // the trimmed faces disagree by a pixel. saturating_mul cannot overflow
        // for a crafted huge N; check_carve_bounds then rejects it.
        depth = wanted;
        length = ratio_round(wanted.saturating_mul(side.cols), side.rows).max(4);
        width = ratio_round(length.saturating_mul(views[0].cols), views[0].rows).max(4);
        // A small N on a tall view silently produced unreadable 4 px blobs, so
        // rejecting it with the derived-count hint is cheaper than a retry loop.
        if wanted > 1 && (width < 6 || length < 6) {
            return Err(format!(
                "--walsy-slices {wanted} carves {width} x {length} px slices, too small to read; \
                 omit --walsy-slices to derive the count from the sheet"
            ));
        }
        check_carve_bounds(depth, length, width)?;
        views[0] = resize(&views[0], width as i64, length as i64);
        side = resize(&side, length as i64, depth as i64);
        views[2] = resize(&views[2], width as i64, depth as i64);
        views[3] = resize(&views[3], width as i64, depth as i64);
    } else {
        length = views[0].rows;
        width = views[0].cols;
        depth = ratio_round(raw_height.saturating_mul(length), side.cols).max(2);
        check_carve_bounds(depth, length, width)?;
        side = resize(&side, length as i64, depth as i64);
        views[2] = resize(&views[2], width as i64, depth as i64);
        views[3] = resize(&views[3], width as i64, depth as i64);
    }
    views[1] = side;
    views[3] = views[3].flip_columns();

    let prepared: Vec<Value> = views
        .iter()
        .map(|v| strip_outline(v.json(), dark_thresh))
        .collect::<Result<_, _>>()?;
    let paletted = one_palette(Value::Array(prepared), colours)?;
    views = paletted
        .as_array()
        .ok_or_else(|| "bad palette".to_string())?
        .iter()
        .map(|v| plane_from(v).map_err(|_| index_error(v, "Ellipsis")))
        .collect::<Result<_, _>>()?;

    let mut nose = top_nose;
    if nose == "auto" {
        nose = match_top(views[0].json(), views[1].json())?;
    }
    if nose == "up" {
        views[0] = views[0].flip_rows();
    }

    let display = vec![
        views[0].json(),
        if facing == "left" {
            views[1].flip_columns().json()
        } else {
            views[1].json()
        },
        views[2].json(),
        views[3].flip_columns().json(),
    ];
    let carved: [Plane; 4] = std::array::from_fn(|i| views[i].clone());
    Ok(Value::Array(vec![assemble(&carved, shade, round).json(), Value::Array(display)]))
}

/// Orthographic camera: `squash` foreshortens the slice planes, `spacing`
/// separates consecutive layers. Both come from the same elevation.
pub fn elevation_projection(elevation_deg: f64) -> (f64, f64) {
    let elev = elevation_deg.clamp(0.0, 90.0).to_radians();
    (elev.sin().max(0.0), elev.cos().max(0.0))
}

// A caller's spacing and squash scale straight into canvas size, so the canvas
// is bounded before either RGBA plane allocates (two RGBA planes = 8 bytes/px).
fn stack_diag(w: usize, h: usize) -> usize {
    (w as f64).hypot(h as f64).ceil() as usize + 8
}

fn stack_canvas(
    diag: usize,
    n: usize,
    squash: f64,
    spacing: f64,
) -> Result<(usize, usize), String> {
    let lift = ((n.saturating_sub(1)) as f64 * spacing).ceil().max(0.0);
    let rows = (diag as f64 * squash).ceil() + lift + 16.0;
    let cols = diag as f64 + 12.0;
    if !rows.is_finite() || !cols.is_finite() || rows < 0.0 || cols < 0.0 {
        return Err("stack canvas too large".into());
    }
    // Two RGBA planes share the budget, so a canvas pixel costs two cells.
    check_cells((rows * cols * 2.0) as u64, "stack canvas too large")?;
    Ok((rows as usize, cols as usize))
}

fn paint_stack(
    vol: &Block,
    angle_deg: f64,
    squash: f64,
    spacing: f64,
    shadow: bool,
    outline: bool,
) -> Result<Plane, String> {
    let (n, h, w) = (vol.depth, vol.rows, vol.cols);
    let diag = stack_diag(w, h);
    let (canvas_h, canvas_w) = stack_canvas(diag, n, squash, spacing)?;
    let centre_x = (canvas_w / 2) as i64;
    let base_y = canvas_h as i64 - (diag as f64 * squash / 2.0).ceil() as i64 - 6;
    let radians = angle_deg.to_radians();
    let (cosine, sine) = (radians.cos(), radians.sin());
    let mut canvas = Plane::new(canvas_h, canvas_w, 4);

    let eps = 1e-6;
    let half_w = w as f64 / 2.0;
    let half_h = h as f64 / 2.0;
    let ex = (cosine.abs() + sine.abs()) * 0.5;
    // Half-open pixel boxes: neighbouring voxels tile the plane, so this paints every
    // projected pixel once without fattening an axis-aligned slice. A box too thin to
    // hold a pixel centre still paints the pixel under its centre, else edge-on slices
    // would vanish.
    let rect = |cx: f64, cy: f64, ey: f64| {
        let x0 = (cx - ex - eps).ceil().max(0.0) as i64;
        let x1 = ((cx + ex - eps).ceil() as i64 - 1).min(canvas_w as i64 - 1);
        let y0 = (cy - ey - eps).ceil().max(0.0) as i64;
        let y1 = ((cy + ey - eps).ceil() as i64 - 1).min(canvas_h as i64 - 1);
        let mut out = (x0, x1, y0, y1);
        if out.1 < out.0 {
            out.0 = (cx.floor() as i64).clamp(0, canvas_w as i64 - 1);
            out.1 = out.0;
        }
        if out.3 < out.2 {
            out.2 = (cy.floor() as i64).clamp(0, canvas_h as i64 - 1);
            out.3 = out.2;
        }
        out
    };

    if shadow && squash != 0.0 {
        let mut footprint = vec![false; h * w];
        for z in 0..n {
            for y in 0..h {
                for x in 0..w {
                    if vol.at(z, y, x)[3] > 0 {
                        footprint[y * w + x] = true;
                    }
                }
            }
        }
        let ey = (cosine.abs() + sine.abs()) * squash * 0.5;
        for sy in 0..h {
            for sx in 0..w {
                if !footprint[sy * w + sx] {
                    continue;
                }
                let u = sx as f64 + 0.5 - half_w;
                let v = sy as f64 + 0.5 - half_h;
                let (x0, x1, y0, y1) = rect(
                    centre_x as f64 + 2.0 + u * cosine - v * sine,
                    base_y as f64 + 3.0 + (u * sine + v * cosine) * squash,
                    ey,
                );
                for py in y0..=y1 {
                    for px in x0..=x1 {
                        canvas.paint(py as usize, px as usize, [186, 198, 212, 255]);
                    }
                }
            }
        }
    }

    let mut body = Plane::new(canvas_h, canvas_w, 4);
    // Forward splat: every occupied voxel paints the pixel box it projects to. Inverse
    // canvas->slice sampling skipped voxels once |cos| or |sin| shrank, which left holes
    // and thin slabs near edge-on angles.
    let ey = (cosine.abs() + sine.abs()) * squash.abs() * 0.5;
    let mut best = vec![f64::NEG_INFINITY; canvas_h * canvas_w];
    for z in 0..n {
        // Project the layer offset continuously; round only at the final pixel.
        let rise = z as f64 * spacing;
        for sy in 0..h {
            for sx in 0..w {
                let p = vol.at(z, sy, sx);
                if p[3] == 0 {
                    continue;
                }
                let u = sx as f64 + 0.5 - half_w;
                let v = sy as f64 + 0.5 - half_h;
                let (x0, x1, y0, y1) = rect(
                    centre_x as f64 + u * cosine - v * sine,
                    base_y as f64 + (u * sine + v * cosine) * squash - rise,
                    ey,
                );
                // Later layers are nearer (painter order); inside one layer camera depth
                // u*sine+v*cosine decides, so an edge-on slice keeps its front row.
                let score = z as f64 * 1.0e6 + u * sine + v * cosine;
                for py in y0..=y1 {
                    for px in x0..=x1 {
                        let k = py as usize * canvas_w + px as usize;
                        if score > best[k] {
                            best[k] = score;
                            body.paint(py as usize, px as usize, p);
                        }
                    }
                }
            }
        }
    }

    if outline {
        for py in 0..canvas_h {
            for px in 0..canvas_w {
                if body.alpha(py, px) > 0 {
                    continue;
                }
                let adjacent = [
                    py.checked_sub(1).map(|y| (y, px)),
                    (py + 1 < canvas_h).then_some((py + 1, px)),
                    px.checked_sub(1).map(|x| (py, x)),
                    (px + 1 < canvas_w).then_some((py, px + 1)),
                ];
                if adjacent.into_iter().flatten().any(|(y, x)| body.alpha(y, x) > 0) {
                    canvas.paint(py, px, [24, 28, 36, 255]);
                }
            }
        }
    }
    for py in 0..canvas_h {
        for px in 0..canvas_w {
            if body.alpha(py, px) > 0 {
                canvas.paint(py, px, body.rgba(py, px));
            }
        }
    }
    Ok(canvas)
}

pub fn render_stack_image(
    vol: serde_json::Value,
    angle: f64,
    squash: f64,
    spacing: f64,
    shadow: bool,
    outline: bool,
) -> Result<serde_json::Value, String> {
    let block = block_from(&vol)?;
    Ok(paint_stack(&block, angle, squash, spacing, shadow, outline)?.json())
}

/// Render a turntable frame from a camera elevation in degrees.
pub fn render_stack_at_elevation(
    vol: serde_json::Value,
    angle: f64,
    elevation: f64,
    shadow: bool,
    outline: bool,
) -> Result<serde_json::Value, String> {
    let (squash, spacing) = elevation_projection(elevation);
    render_stack_image(vol, angle, squash, spacing, shadow, outline)
}

pub fn thin_runs(vol: &serde_json::Value, min_run: i64) -> Result<Vec<serde_json::Value>, String> {
    let block = block_from(vol).map_err(|_| index_error(vol, "Ellipsis"))?;
    let mut thin = Vec::with_capacity(block.depth);
    for z in 0..block.depth {
        let mut solid = vec![false; block.rows * block.cols];
        let mut sturdy = vec![false; solid.len()];
        for y in 0..block.rows {
            for x in 0..block.cols {
                solid[y * block.cols + x] = block.at(z, y, x)[3] > 0;
            }
        }
        for y in 0..block.rows.saturating_sub(1) {
            for x in 0..block.cols.saturating_sub(1) {
                let at = y * block.cols + x;
                if solid[at] && solid[at + block.cols] && solid[at + 1]
                    && solid[at + block.cols + 1]
                {
                    sturdy[at] = true;
                    sturdy[at + 1] = true;
                    sturdy[at + block.cols] = true;
                    sturdy[at + block.cols + 1] = true;
                }
            }
        }
        let mut seen = vec![false; solid.len()];
        let mut fragile = false;
        for y in 0..block.rows {
            for x in 0..block.cols {
                let at = y * block.cols + x;
                if !solid[at] || seen[at] || fragile {
                    continue;
                }
                seen[at] = true;
                let mut stack = vec![(y, x)];
                let mut has_block = false;
                while let Some((cy, cx)) = stack.pop() {
                    has_block |= sturdy[cy * block.cols + cx];
                    for (ny, nx) in [
                        (cy + 1 < block.rows).then_some((cy + 1, cx)),
                        cy.checked_sub(1).map(|n| (n, cx)),
                        (cx + 1 < block.cols).then_some((cy, cx + 1)),
                        cx.checked_sub(1).map(|n| (cy, n)),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        if ny >= block.rows || nx >= block.cols {
                            continue;
                        }
                        let next = ny * block.cols + nx;
                        if solid[next] && !seen[next] {
                            seen[next] = true;
                            stack.push((ny, nx));
                        }
                    }
                }
                fragile = !has_block;
            }
        }
        thin.push(fragile);
    }
    let mut runs = Vec::new();
    let mut start: Option<usize> = None;
    for z in 0..=thin.len() {
        let fragile = z < thin.len() && thin[z];
        if fragile {
            if start.is_none() {
                start = Some(z);
            }
        } else if let Some(first) = start.take() {
            if (z - first) as i64 >= min_run {
                runs.push(Value::Array(vec![
                    Value::from(first as i64),
                    Value::from((z - 1) as i64),
                ]));
            }
        }
    }
    Ok(runs)
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut check = Vec::with_capacity(4 + data.len());
    check.extend_from_slice(kind);
    check.extend_from_slice(data);
    out.extend_from_slice(&crc32(&check).to_be_bytes());
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (a, b, c) = (i32::from(a), i32::from(b), i32::from(c));
    let guess = a + b - c;
    let (da, db, dc) = ((guess - a).abs(), (guess - b).abs(), (guess - c).abs());
    if da <= db && da <= dc {
        a as u8
    } else if db <= dc {
        b as u8
    } else {
        c as u8
    }
}

fn encode_png(im: &Plane) -> Vec<u8> {
    let stride = im.cols * im.bands;
    let mut raw = Vec::with_capacity(im.rows * (stride + 1));
    let mut previous = vec![0u8; stride];
    // One row buffer and two filter buffers, reused across rows and filters: the
    // chosen bytes are `best`, so no per-row or per-filter allocation is needed.
    let mut line = vec![0u8; stride];
    let mut cur = vec![0u8; stride];
    let mut best = vec![0u8; stride];
    for y in 0..im.rows {
        for x in 0..im.cols {
            for ch in 0..im.bands {
                line[x * im.bands + ch] = im.get(y, x, ch);
            }
        }
        let mut best_filter = 0u8;
        let mut best_score = u64::MAX;
        for filter in [0u8, 1, 2, 4] {
            let mut score = 0u64;
            for i in 0..stride {
                let (a, c) = if i >= im.bands {
                    (line[i - im.bands], previous[i - im.bands])
                } else {
                    (0, 0)
                };
                let predictor = match filter {
                    0 => 0,
                    1 => a,
                    2 => previous[i],
                    _ => paeth(a, previous[i], c),
                };
                let v = line[i].wrapping_sub(predictor);
                cur[i] = v;
                score += u64::from(u32::from(v).min(256 - u32::from(v)));
            }
            if score < best_score {
                best_score = score;
                best_filter = filter;
                std::mem::swap(&mut cur, &mut best);
            }
        }
        raw.push(best_filter);
        raw.extend_from_slice(&best);
        std::mem::swap(&mut line, &mut previous);
    }

    let config = zlib_rs::DeflateConfig {
        level: -1,
        mem_level: 8,
        strategy: zlib_rs::Strategy::Filtered,
        ..Default::default()
    };
    let mut buffer = vec![0u8; zlib_rs::compress_bound(raw.len())];
    let (compressed, _) = zlib_rs::compress_slice(&mut buffer, &raw, config);
    let idat = compressed.to_vec();

    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend_from_slice(&(im.cols as u32).to_be_bytes());
    header.extend_from_slice(&(im.rows as u32).to_be_bytes());
    header.extend_from_slice(&[8, if im.bands == 3 { 2 } else { 6 }, 0, 0, 0]);
    png_chunk(&mut out, b"IHDR", &header);
    png_chunk(&mut out, b"IDAT", &idat);
    png_chunk(&mut out, b"IEND", &[]);
    out
}

fn from_pixels<const N: usize>(cols: usize, pixels: &[[u8; N]]) -> Plane {
    if cols == 0 {
        return Plane::new(0, 0, N);
    }
    let rows = pixels.len() / cols;
    let mut im = Plane::new(rows, cols, N);
    for (i, pixel) in pixels.iter().enumerate().take(rows * cols) {
        for ch in 0..N {
            im.data[i * N + ch] = pixel[ch];
        }
    }
    im
}

pub fn png_bytes(w: usize, h: usize, pixels: &[[u8; 4]]) -> Vec<u8> {
    let mut im = from_pixels(w, pixels);
    if im.rows > h {
        im = im.crop(0, 0, h, im.cols);
    }
    encode_png(&im)
}

pub fn png_bytes_rgb(w: usize, h: usize, pixels: &[[u8; 3]]) -> Vec<u8> {
    let mut im = from_pixels(w, pixels);
    if im.rows > h {
        im = im.crop(0, 0, h, im.cols);
    }
    encode_png(&im)
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for triple in bytes.chunks(3) {
        let b = [
            triple[0],
            triple.get(1).copied().unwrap_or(0),
            triple.get(2).copied().unwrap_or(0),
        ];
        let bits = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(ALPHABET[(bits >> 18) as usize] as char);
        out.push(ALPHABET[((bits >> 12) & 63) as usize] as char);
        out.push(if triple.len() > 1 {
            ALPHABET[((bits >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if triple.len() > 2 {
            ALPHABET[(bits & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub fn to_data_uri(arr: serde_json::Value) -> Result<String, String> {
    let im = plane_from(&arr).map_err(|_| interface_error(&arr))?;
    Ok(format!("data:image/png;base64,{}", base64(&encode_png(&im))))
}

fn draw_label(im: &mut Plane, x0: usize, y0: usize, text: &str, color: [u8; 4]) {
    let mut pen = 0i32;
    for ch in text.chars() {
        let Some(glyph) = crate::glyphs::glyph(ch as usize - 32) else {
            continue;
        };
        for row in 0..glyph.h {
            for col in 0..glyph.w {
                let mask = u16::from(glyph.bits[row * glyph.w + col]);
                if mask == 0 {
                    continue;
                }
                let px = x0 as i32 + pen + glyph.dx + col as i32;
                let py = y0 as i32 + glyph.dy + row as i32;
                if px < 0 || py < 0 || px as usize >= im.cols || py as usize >= im.rows {
                    continue;
                }
                let (px, py) = (px as usize, py as usize);
                let under = im.rgba(py, px);
                let blend = |base: u8, ink: u8| {
                    ((u16::from(base) * (255 - mask) + u16::from(ink) * mask + 127) / 255) as u8
                };
                im.paint(
                    py,
                    px,
                    [
                        blend(under[0], color[0]),
                        blend(under[1], color[1]),
                        blend(under[2], color[2]),
                        255,
                    ],
                );
            }
        }
        pen += glyph.advance;
    }
}

pub fn build_preview(
    vol: &serde_json::Value,
    views: &serde_json::Value,
    out_path: &serde_json::Value,
) -> Result<(), String> {
    let block = block_from(vol)?;
    let mut renders = Vec::new();
    let (squash, spacing) = elevation_projection(49.0);
    for (angle, gap) in [(35.0, 1.0), (135.0, 1.0), (225.0, 1.0), (315.0, 1.0), (35.0, 2.4)] {
        renders.push(paint_stack(&block, angle, squash, spacing * gap, true, true)?.json());
    }
    let pictures: Vec<Plane> = renders
        .iter()
        .map(|r| plane_from(r).map_err(|_| shape_error(r)))
        .collect::<Result<_, _>>()?;
    let extracted: Vec<Plane> = view_list(views)?
        .iter()
        .map(|v| plane_from(v).map_err(|_| index_error(v, "Ellipsis")))
        .collect::<Result<_, _>>()?;

    let scale = round_even(180.0 / pictures[0].cols.max(1) as f64).clamp(2, 6) as usize;
    let pad = 16usize;
    let cell_w = pictures.iter().map(|im| im.cols * scale).max().unwrap_or(0) + pad;
    let cell_h = pictures.iter().map(|im| im.rows * scale).max().unwrap_or(0) + pad + 20;
    let top_h = extracted.iter().map(|im| im.rows * scale).max().unwrap_or(0) + 36;
    let total_w = (cell_w * 5 + pad).max(
        extracted
            .iter()
            .map(|im| im.cols * scale + pad * 2)
            .sum::<usize>(),
    );
    let total_h = top_h + cell_h + pad * 2;
    let mut sheet = Plane::new(total_h, total_w, 4);
    for y in 0..total_h {
        for x in 0..total_w {
            sheet.paint(y, x, [242, 245, 249, 255]);
        }
    }

    let mut x = pad;
    for (i, im) in extracted.iter().enumerate() {
        let label = ["TOP", "SIDE", "FRONT", "BACK"].get(i).copied().unwrap_or("");
        draw_label(
            &mut sheet,
            x,
            pad,
            &format!("{label} ({}x{})", im.cols, im.rows),
            [70, 80, 95, 255],
        );
        let enlarged = resize(im, (im.cols * scale) as i64, (im.rows * scale) as i64);
        for y in 0..enlarged.rows {
            for xx in 0..enlarged.cols {
                let py = pad + 18 + y;
                let px = x + xx;
                if enlarged.alpha(y, xx) > 0 && py < sheet.rows && px < sheet.cols {
                    sheet.paint(py, px, enlarged.rgba(y, xx));
                }
            }
        }
        x += enlarged.cols + pad * 2;
    }

    let row_top = top_h + pad;
    for (i, im) in pictures.iter().enumerate() {
        let label = ["35 deg", "135 deg", "225 deg", "315 deg", "exploded"]
            .get(i)
            .copied()
            .unwrap_or("");
        draw_label(
            &mut sheet,
            pad + i * cell_w + 4,
            row_top,
            label,
            [70, 80, 95, 255],
        );
        let enlarged = resize(im, (im.cols * scale) as i64, (im.rows * scale) as i64);
        let px = pad + i * cell_w + (cell_w - enlarged.cols) / 2;
        let py = row_top + 18 + (cell_h - 20 - enlarged.rows) / 2;
        for y in 0..enlarged.rows {
            for xx in 0..enlarged.cols {
                if enlarged.alpha(y, xx) > 0
                    && py + y < sheet.rows
                    && px + xx < sheet.cols
                {
                    sheet.paint(py + y, px + xx, enlarged.rgba(y, xx));
                }
            }
        }
    }

    let path = out_path
        .as_str()
        .ok_or_else(|| format!("expected str, got {}", type_name(out_path)))?;
    let mut rgb = Vec::with_capacity(sheet.rows * sheet.cols);
    for y in 0..sheet.rows {
        for x in 0..sheet.cols {
            let p = sheet.rgba(y, x);
            rgb.push([p[0], p[1], p[2]]);
        }
    }
    std::fs::write(path, png_bytes_rgb(sheet.cols, sheet.rows, &rgb))
        .map_err(|e| format!("{e}"))
}

/// A frames sheet: `count` views of the same stack, one yaw step apart, laid
/// left to right on a shared baseline for motion work.
pub fn frames_sheet(vol: &Value, count: usize, out_path: &Value) -> Result<(), String> {
    let block = block_from(vol).map_err(|_| index_error(vol, "Ellipsis"))?;
    let count = count.max(1);
    let (squash, spacing) = elevation_projection(30.0);
    // A cell canvas depends only on the block and projection, never on the angle,
    // so bound the whole sheet before one plane allocates: a big `count` on a wide
    // block must fail cheap instead of building ~900 MB first.
    let diag = (block.cols as f64).hypot(block.rows as f64).ceil() as usize + 8;
    let (rows, cols) = stack_canvas(diag, block.depth, squash, spacing)?;
    let width = cols.checked_mul(count).ok_or("frames sheet too large")?;
    let cells = (rows as u64)
        .checked_mul(width as u64)
        .ok_or("frames sheet too large")?;
    check_cells(cells, "frames sheet too large")?;
    let mut sheet = Plane::new(rows, width, 4);
    for i in 0..count {
        let angle = 360.0 * i as f64 / count as f64;
        let cell = paint_stack(&block, angle, squash, spacing, false, true)?;
        let (x0, y0) = (i * cols, rows - cell.rows);
        for y in 0..cell.rows {
            for x in 0..cell.cols {
                let p = cell.rgba(y, x);
                if p[3] > 0 {
                    sheet.paint(y0 + y, x0 + x, p);
                }
            }
        }
    }
    let path = out_path.as_str().ok_or_else(|| interface_error(out_path))?;
    std::fs::write(path, encode_png(&sheet)).map_err(|e| format!("{path}: {e}"))
}

pub fn compute_normals(vol: &serde_json::Value) -> Result<serde_json::Value, String> {
    let v = block_from(vol).map_err(|_| index_error(vol, "Ellipsis"))?;
    let (d, h, w) = (v.depth, v.rows, v.cols);
    let pw = w + 2;
    let ph = h + 2;
    let mut padded = vec![0.0f64; (d + 2) * ph * pw];
    for z in 0..d {
        for y in 0..h {
            for x in 0..w {
                if v.at(z, y, x)[3] > 0 {
                    padded[((z + 1) * ph + y + 1) * pw + x + 1] = 1.0;
                }
            }
        }
    }
    let at = |buf: &[f64], z: usize, y: usize, x: usize| buf[(z * ph + y) * pw + x];
    let triple = |a: f64, b: f64, c: f64| a + 2.0 * b + c;

    // Separable [1,2,1] smoothing along y then x, as in the upstream reference.
    let mut diff_z = vec![0.0f64; d * ph * pw];
    for z in 0..d {
        for y in 0..ph {
            for x in 0..pw {
                diff_z[(z * ph + y) * pw + x] =
                    at(&padded, z, y, x) - at(&padded, z + 2, y, x);
            }
        }
    }
    let mut nz = vec![0.0f64; d * h * w];
    for z in 0..d {
        for y in 0..h {
            for x in 0..w {
                nz[(z * h + y) * w + x] = triple(
                    triple(
                        diff_z[(z * ph + y) * pw + x],
                        diff_z[(z * ph + y + 1) * pw + x],
                        diff_z[(z * ph + y + 2) * pw + x],
                    ),
                    triple(
                        diff_z[(z * ph + y) * pw + x + 1],
                        diff_z[(z * ph + y + 1) * pw + x + 1],
                        diff_z[(z * ph + y + 2) * pw + x + 1],
                    ),
                    triple(
                        diff_z[(z * ph + y) * pw + x + 2],
                        diff_z[(z * ph + y + 1) * pw + x + 2],
                        diff_z[(z * ph + y + 2) * pw + x + 2],
                    ),
                );
            }
        }
    }

    // Separable [1,2,1] smoothing along z then x.
    let mut diff_y = vec![0.0f64; (d + 2) * h * pw];
    for z in 0..(d + 2) {
        for y in 0..h {
            for x in 0..pw {
                diff_y[(z * h + y) * pw + x] =
                    at(&padded, z, y, x) - at(&padded, z, y + 2, x);
            }
        }
    }
    let mut ny = vec![0.0f64; d * h * w];
    for z in 0..d {
        for y in 0..h {
            for x in 0..w {
                let smooth_z = |x: usize| {
                    triple(
                        diff_y[(z * h + y) * pw + x],
                        diff_y[((z + 1) * h + y) * pw + x],
                        diff_y[((z + 2) * h + y) * pw + x],
                    )
                };
                ny[(z * h + y) * w + x] =
                    triple(smooth_z(x), smooth_z(x + 1), smooth_z(x + 2));
            }
        }
    }

    // Separable [1,2,1] smoothing along z then y.
    let mut diff_x = vec![0.0f64; (d + 2) * ph * w];
    for z in 0..(d + 2) {
        for y in 0..ph {
            for x in 0..w {
                diff_x[(z * ph + y) * w + x] =
                    at(&padded, z, y, x) - at(&padded, z, y, x + 2);
            }
        }
    }
    let mut nx = vec![0.0f64; d * h * w];
    for z in 0..d {
        for y in 0..h {
            for x in 0..w {
                let smooth_z = |y: usize| {
                    triple(
                        diff_x[(z * ph + y) * w + x],
                        diff_x[((z + 1) * ph + y) * w + x],
                        diff_x[((z + 2) * ph + y) * w + x],
                    )
                };
                nx[(z * h + y) * w + x] =
                    triple(smooth_z(y), smooth_z(y + 1), smooth_z(y + 2));
            }
        }
    }

    let mut out = Block::new(d, h, w);
    for z in 0..d {
        for y in 0..h {
            for x in 0..w {
                if v.at(z, y, x)[3] == 0 {
                    continue;
                }
                let at3 = |buf: &[f64]| buf[(z * h + y) * w + x];
                let (gx, gy, mut gz) = (at3(&nx), at3(&ny), at3(&nz));
                let mut mag = (gx * gx + gy * gy + gz * gz).sqrt();
                if mag < 1e-5 {
                    gz = 1.0;
                    mag = 1.0;
                }
                let encode = |n: f64| {
                    ((n / mag * 0.5 + 0.5) * 255.0)
                        .round_ties_even()
                        .clamp(0.0, 255.0) as u8
                };
                out.put(z, y, x, [encode(gx), encode(gy), encode(gz), 255]);
            }
        }
    }
    Ok(out.json())
}

pub fn detect_emissive(vol: &serde_json::Value) -> Result<serde_json::Value, String> {
    let v = block_from(vol).map_err(|_| index_error(vol, "Ellipsis"))?;
    let mut out = Block::new(v.depth, v.rows, v.cols);
    let solid = |z: i64, y: i64, x: i64| -> bool {
        if z < 0 || y < 0 || x < 0 || z >= v.depth as i64 || y >= v.rows as i64
            || x >= v.cols as i64
        {
            return false;
        }
        v.at(z as usize, y as usize, x as usize)[3] > 0
    };
    let mut surface = 0usize;
    let mut counts: HashMap<u32, usize> = HashMap::new();
    let mut candidates = Vec::new();
    for z in 0..v.depth {
        for y in 0..v.rows {
            for x in 0..v.cols {
                let p = v.at(z, y, x);
                if p[3] == 0 {
                    continue;
                }
                let zz = z as i64;
                let yy = y as i64;
                let xx = x as i64;
                let buried = solid(zz - 1, yy, xx)
                    && solid(zz + 1, yy, xx)
                    && solid(zz, yy - 1, xx)
                    && solid(zz, yy + 1, xx)
                    && solid(zz, yy, xx - 1)
                    && solid(zz, yy, xx + 1);
                if buried {
                    continue;
                }
                surface += 1;
                let (r, g, b) = (f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
                let luma = 0.299 * r + 0.587 * g + 0.114 * b;
                let high = r.max(g).max(b);
                let low = r.min(g).min(b);
                let saturation = (high - low) / high.max(1.0);
                let bright = (luma >= 180.0 && (saturation >= 0.30 || luma >= 232.0))
                    || (high >= 215.0 && saturation >= 0.62 && luma >= 110.0);
                let key = (u32::from(p[0]) << 16) | (u32::from(p[1]) << 8) | u32::from(p[2]);
                *counts.entry(key).or_insert(0) += 1;
                if bright {
                    candidates.push((z, y, x, key));
                }
            }
        }
    }
    if surface == 0 {
        return Ok(out.json());
    }
    for (z, y, x, key) in candidates {
        let share = counts.get(&key).copied().unwrap_or(0) as f64 / surface as f64;
        if share <= 0.14 {
            out.put(z, y, x, v.at(z, y, x));
        }
    }
    Ok(out.json())
}

pub fn build_html_viewer(
    vol: &serde_json::Value,
    views: &serde_json::Value,
    out_path: &serde_json::Value,
    title: String,
) -> Result<(), String> {
    let v = block_from(&vol).map_err(|_| "invalid volume".to_string())?;
    let mut sheet = Plane::new(v.rows, v.cols * v.depth, 4);
    for z in 0..v.depth {
        for y in 0..v.rows {
            for x in 0..v.cols {
                sheet.paint(y, z * v.cols + x, v.at(z, y, x));
            }
        }
    }
    let html = include_str!("viewer.html");
    let marker = "/*__EMBEDDED_STACK__*/null";
    if !html.contains(marker) {
        return Err("viewer template marker not found".into());
    }
    let supplied = view_list(views)?;
    let view = |i: usize| -> Result<Value, String> {
        supplied
            .get(i)
            .cloned()
            .ok_or_else(|| format!("missing view {i}"))
    };
    let payload = serde_json::json!({
        "title": title,
        "slices": v.depth,
        "sliceWidth": v.cols,
        "sliceHeight": v.rows,
        "sheet": to_data_uri(sheet.json())?,
        "top": to_data_uri(view(0)?)?,
        "side": to_data_uri(view(1)?)?,
        "front": to_data_uri(view(2)?)?,
        "back": to_data_uri(view(3)?)?,
    });
    let path = out_path
        .as_str()
        .ok_or_else(|| format!("expected str, got {}", type_name(out_path)))?;
    let embedded = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
    // The payload is injected inside an inline <script>; keep user text from closing it.
    let embedded = embedded.replace('<', "\\u003c").replace('>', "\\u003e").replace('&', "\\u0026");
    std::fs::write(path, html.replacen(marker, &embedded, 1))
        .map_err(|e| format!("{e}"))
}

/// The four views as a 2x2 check sheet, each fitted into a `size` box, for
/// `--walsy-view`/`--walsy-size`.
pub fn build_four_up(
    vol: &serde_json::Value,
    views: &serde_json::Value,
    out_path: &serde_json::Value,
    size: usize,
) -> Result<(), String> {
    block_from(vol)?;
    let extracted: Vec<Plane> = view_list(views)?
        .iter()
        .map(|v| plane_from(v).map_err(|_| index_error(v, "Ellipsis")))
        .collect::<Result<_, _>>()?;
    if extracted.len() < 4 {
        return Err(format!("need four views, got {}", extracted.len()));
    }
    let size = size.clamp(64, 2048);
    let cells = (size as u64) * (size as u64) * 4;
    check_cells(cells, "four-up sheet too large")?;
    let mut sheet = Plane::new(size * 2, size * 2, 4);
    for y in 0..size * 2 {
        for x in 0..size * 2 {
            sheet.paint(y, x, [242, 245, 249, 255]);
        }
    }
    for (i, im) in extracted.iter().take(4).enumerate() {
        let scale = (size as f64 / im.cols.max(1) as f64)
            .min(size as f64 / im.rows.max(1) as f64)
            .max(1.0 / 64.0);
        let w = ((im.cols as f64 * scale).round() as usize).clamp(1, size);
        let h = ((im.rows as f64 * scale).round() as usize).clamp(1, size);
        let fit = resize(im, w as i64, h as i64);
        let (x0, y0) = ((i % 2) * size, (i / 2) * size);
        let ox = x0 + (size - w) / 2;
        let oy = y0 + (size - h) / 2;
        for y in 0..fit.rows {
            for x in 0..fit.cols {
                if fit.alpha(y, x) > 0 {
                    sheet.paint(oy + y, ox + x, fit.rgba(y, x));
                }
            }
        }
    }
    let path = out_path
        .as_str()
        .ok_or_else(|| format!("expected str, got {}", type_name(out_path)))?;
    let mut rgb = Vec::with_capacity(sheet.rows * sheet.cols);
    for y in 0..sheet.rows {
        for x in 0..sheet.cols {
            let p = sheet.rgba(y, x);
            rgb.push([p[0], p[1], p[2]]);
        }
    }
    std::fs::write(path, png_bytes_rgb(sheet.cols, sheet.rows, &rgb))
        .map_err(|e| format!("{e}"))
}

// Cap on the vector output: 200k one-pixel-tall runs keeps a big stack legible
// while bounding the file.
const MAX_SVG_RECTS: usize = 200_000;

/// The four views side by side as one hand-built SVG: every opaque pixel run is
/// a rect, so the file scales without soft edges.
pub fn build_svg(
    views: &serde_json::Value,
    out_path: &serde_json::Value,
) -> Result<(), String> {
    let extracted: Vec<Plane> = view_list(views)?
        .iter()
        .map(|v| plane_from(v).map_err(|_| index_error(v, "Ellipsis")))
        .collect::<Result<_, _>>()?;
    let gap = 8usize;
    let total_w: usize = extracted.iter().map(|im| im.cols).sum::<usize>()
        + gap * extracted.len().saturating_sub(1);
    let total_h = extracted.iter().map(|im| im.rows).max().unwrap_or(0);
    if total_w == 0 || total_h == 0 {
        return Err("empty views".into());
    }
    let mut rects = String::new();
    let mut count = 0usize;
    let mut x0 = 0usize;
    for im in &extracted {
        for y in 0..im.rows {
            let mut x = 0;
            while x < im.cols {
                let p = im.rgba(y, x);
                if im.alpha(y, x) == 0 {
                    x += 1;
                    continue;
                }
                let mut end = x + 1;
                while end < im.cols && im.alpha(y, end) > 0 && im.rgba(y, end) == p {
                    end += 1;
                }
                count += 1;
                if count > MAX_SVG_RECTS {
                    return Err(format!("SVG needs more than {MAX_SVG_RECTS} rects"));
                }
                rects.push_str(&format!(
                    "<rect x=\"{}\" y=\"{y}\" width=\"{}\" height=\"1\" fill=\"#{:02x}{:02x}{:02x}\"/>",
                    x0 + x,
                    end - x,
                    p[0],
                    p[1],
                    p[2]
                ));
                x = end;
            }
        }
        x0 += im.cols + gap;
    }
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{total_w}\" height=\"{total_h}\" viewBox=\"0 0 {total_w} {total_h}\"><desc>walsy-3d four orthographic views. https://github.com/walsykerem/walsy-3d https://www.linkedin.com/in/kerem-urhan-225870436/</desc>{rects}</svg>"
    );
    let path = out_path
        .as_str()
        .ok_or_else(|| format!("expected str, got {}", type_name(out_path)))?;
    std::fs::write(path, svg).map_err(|e| format!("{e}"))
}

#[cfg(test)]
mod tests {
    const TEMPLATE: &str = include_str!("viewer.html");

    #[test]
    fn viewer_template_keeps_contract_strings() {
        assert_eq!(TEMPLATE.matches("/*__EMBEDDED_STACK__*/null").count(), 1);
        assert!(TEMPLATE.contains("https://www.linkedin.com/in/kerem-urhan-225870436/"));
        assert!(TEMPLATE.contains("https://github.com/walsykerem/walsy-3d"));
        for needle in [
            "const STYLES = {",
            "const STYLE_ID = styleId(Q.get('style'));",
            "if (!st.nearest) applyScreenStyle(st);",
            "els.style.value = state.style;",
            "ctx.imageSmoothingEnabled = st.smoothing;",
        ] {
            assert!(TEMPLATE.contains(needle), "missing style wiring: {needle}");
        }
        assert!(!TEMPLATE.contains("\"style\":"));
        assert!(!TEMPLATE.contains("artData = applyScreenStyle"));
        assert!(!TEMPLATE.contains("exportStrip(style"));
    }

    #[test]
    fn viewer_input_wiring_present() {
        for needle in [
            "const DEFAULTS = {",
            "Object.assign(state, DEFAULTS",
            "els.stage.addEventListener('wheel'",
            "els.stage.addEventListener('pointerdown'",
            "els.restart.addEventListener('click', restart)",
            "state.angle = ((drag.angle + dx * 0.7) % 360 + 360) % 360",
        ] {
            assert!(TEMPLATE.contains(needle), "missing viewer wiring: {needle}");
        }
    }

    #[test]
    fn edge_on_occlusion_uses_camera_depth() {
        // h=3, w=1, one column: row 0 red (near at 180°), row 2 blue (near at 0°).
        let red = serde_json::json!([220, 40, 40, 255]);
        let blue = serde_json::json!([40, 40, 220, 255]);
        let clear = serde_json::json!([0, 0, 0, 0]);
        let vol = serde_json::json!([[
            [red.clone()],
            [clear.clone()],
            [blue.clone()],
        ]]);
        let pixel = |angle: f64, y: usize, x: usize| -> serde_json::Value {
            let rendered =
                super::render_stack_at_elevation(vol.clone(), angle, 0.0, false, false)
                    .expect("edge-on render");
            rendered[y][x].clone()
        };
        // cos(180°)=-1, so the nearest row is min sy: row 0 (red) must win the
        // shared column and the farther blue must not overwrite it.
        assert_eq!(pixel(180.0, 10, 12), red, "180°: nearest red overwritten");
        assert_ne!(pixel(180.0, 10, 12), blue, "180°: far blue leaked over red");
        // cos(0°)=1, so the nearest row is max sy: row 2 (blue) wins.
        assert_eq!(pixel(0.0, 10, 12), blue, "0°: nearest blue overwritten");
        // Harden: two opaque rows that DO share one screen column at 180° (the
        // spec volume above splits them across px 11/12 because sin(π)≈1.2e-16).
        // Row 0 red is nearer (depth +1) than row 1 blue (depth 0); the old
        // last-writer-wins loop painted blue here.
        let stacked = serde_json::json!([[
            [red.clone()],
            [blue.clone()],
            [clear.clone()],
        ]]);
        let rendered = super::render_stack_at_elevation(stacked, 180.0, 0.0, false, false)
            .expect("stacked edge-on render");
        assert_eq!(rendered[10][12], red, "180°: far row overwrote the near row");
    }

    #[test]
    fn oversized_derived_slices_are_rejected() {
        // Four reading-order strips: top 90x5, side 200 tall, front/back fillers.
        let clear = serde_json::json!([0, 0, 0, 0]);
        let ink = serde_json::json!([128, 128, 128, 255]);
        let rects = [
            (10usize, 10usize, 5usize, 90usize),
            (70, 10, 6, 200),
            (10, 230, 30, 30),
            (50, 230, 30, 30),
        ];
        let mut rows = Vec::new();
        for y in 0..300usize {
            let mut row = Vec::new();
            for x in 0..130usize {
                let filled = rects
                    .iter()
                    .any(|&(rx, ry, rw, rh)| x >= rx && x < rx + rw && y >= ry && y < ry + rh);
                row.push(if filled { ink.clone() } else { clear.clone() });
            }
            rows.push(serde_json::Value::Array(row));
        }
        let sheet = serde_json::Value::Array(rows);
        let carve = |slices: Option<i64>| {
            super::views_to_slices(
                sheet.clone(),
                slices,
                "down".into(),
                "left".into(),
                "reading".into(),
                24,
                0.2,
                70,
                28,
                false,
            )
        };
        // Some(0) is the derived/native path: side view 200 tall, 6 wide, top 90
        // rows derives depth 3000 — 23x over MAX_SLICES. It must be rejected.
        assert!(
            carve(Some(0)).is_err(),
            "derived depth 3000 must be rejected"
        );
        // The explicit path is rejected too.
        assert!(carve(Some(200)).is_err(), "200 slices must be rejected");

        // Extreme crafted sheet: a 1 px wide, 3000 tall side view derives depth
        // 3000 * top_rows (180 000 here) before the shared bound rejects it.
        let tall_rects = [
            (10usize, 10usize, 60usize, 60usize),
            (70, 10, 1, 3000),
            (10, 3200, 50, 50),
            (70, 3200, 50, 50),
        ];
        let mut tall_rows = Vec::new();
        for y in 0..4000usize {
            let mut row = Vec::new();
            for x in 0..130usize {
                let filled = tall_rects
                    .iter()
                    .any(|&(rx, ry, rw, rh)| x >= rx && x < rx + rw && y >= ry && y < ry + rh);
                row.push(if filled { ink.clone() } else { clear.clone() });
            }
            tall_rows.push(serde_json::Value::Array(row));
        }
        let tallsheet = serde_json::Value::Array(tall_rows);
        assert!(
            super::views_to_slices(
                tallsheet,
                Some(0),
                "down".into(),
                "left".into(),
                "reading".into(),
                24,
                0.2,
                70,
                28,
                false,
            )
            .is_err(),
            "1 px wide tall side view must be rejected"
        );
    }

    #[test]
    fn viewer_payload_cannot_close_the_inline_script() {
        let pixel = serde_json::json!([255, 0, 0, 255]);
        let vol = serde_json::json!([[[pixel.clone()]]]);
        let view = serde_json::json!([[pixel]]);
        let views = serde_json::json!([view.clone(), view.clone(), view.clone(), view]);
        let path = std::env::temp_dir().join(format!("walsy-payload-escape-{}.html", std::process::id()));
        let out = serde_json::Value::String(path.to_string_lossy().into_owned());
        super::build_html_viewer(&vol, &views, &out, "</script><script>alert(1)</script>".into())
            .expect("viewer builds");
        let html = std::fs::read_to_string(&path).expect("viewer written");
        std::fs::remove_file(&path).expect("cleanup");
        assert!(!html.contains("</script><script>"));
        assert!(html.contains("\\u003c/script\\u003e"));
    }

    #[test]
    fn explicit_slice_count_is_honoured_at_native_height() {
        let bg = serde_json::json!([255, 255, 255, 255]);
        let ink = serde_json::json!([128, 128, 128, 255]);
        // Reading order: top 30x28, side 26x30 (native height 30), front/back 30x30.
        let rects = [
            (10usize, 10usize, 30usize, 28usize),
            (70, 10, 26, 30),
            (10, 80, 30, 30),
            (70, 80, 30, 30),
        ];
        let mut rows = Vec::new();
        for y in 0..128usize {
            let mut row = Vec::new();
            for x in 0..128usize {
                let filled = rects
                    .iter()
                    .any(|r| x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3);
                row.push(if filled { ink.clone() } else { bg.clone() });
            }
            rows.push(serde_json::Value::Array(row));
        }
        let out = super::views_to_slices(
            serde_json::Value::Array(rows),
            Some(30),
            "down".into(),
            "left".into(),
            "reading".into(),
            24,
            0.2,
            70,
            28,
            false,
        )
        .expect("carve four views");
        let carved = out[0].as_array().expect("volume").len();
        assert_eq!(carved, 30, "requested 30 slices, carved {carved}");
    }

    fn sheet_of(
        views: &[(usize, usize, usize, usize, [u8; 4])],
        w: usize,
        h: usize,
    ) -> serde_json::Value {
        let mut rows = Vec::new();
        for y in 0..h {
            let mut row = Vec::new();
            for x in 0..w {
                let px = views
                    .iter()
                    .find(|v| x >= v.0 && x < v.0 + v.2 && y >= v.1 && y < v.1 + v.3)
                    .map_or([255, 255, 255, 255], |v| v.4);
                row.push(serde_json::json!(px));
            }
            rows.push(serde_json::Value::Array(row));
        }
        serde_json::Value::Array(rows)
    }

    fn first_px(views: &[serde_json::Value]) -> [u64; 4] {
        let px = views[0][0][0].as_array().expect("pixel");
        [px[0].as_u64().unwrap(), px[1].as_u64().unwrap(), px[2].as_u64().unwrap(), px[3].as_u64().unwrap()]
    }

    #[test]
    fn two_by_two_grid_keeps_reading_order() {
        // The ratio matcher prefers SIDE over TOP for these sizes, but a drawn
        // 2x2 sheet is always read in grid order.
        let sheet = sheet_of(
            &[
                (10, 10, 40, 20, [200, 0, 0, 255]),
                (70, 10, 20, 60, [0, 200, 0, 255]),
                (10, 80, 40, 60, [0, 0, 200, 255]),
                (70, 80, 40, 60, [200, 200, 0, 255]),
            ],
            160,
            160,
        );
        let sheet = super::remove_background(sheet, 28).expect("clean sheet");
        let out = super::sheet_views(&sheet, "auto").expect("four views");
        assert_eq!(first_px(&out), [200, 0, 0, 255], "TOP must stay first");
    }

    #[test]
    fn non_grid_layout_still_uses_the_ratio_matcher() {
        // Same sizes in one row: outside the 2x2 grid, ratio evidence wins, so
        // the 30x30 FRONT becomes TOP.
        let sheet = sheet_of(
            &[
                (10, 10, 20, 60, [0, 200, 0, 255]),
                (70, 10, 40, 20, [200, 0, 0, 255]),
                (130, 10, 40, 60, [0, 0, 200, 255]),
                (190, 10, 40, 60, [200, 200, 0, 255]),
            ],
            240,
            80,
        );
        let sheet = super::remove_background(sheet, 28).expect("clean sheet");
        let out = super::sheet_views(&sheet, "auto").expect("four views");
        assert_eq!(first_px(&out), [200, 0, 0, 255], "matcher must move TOP first");
    }

    #[test]
    fn tiny_slices_are_rejected_with_a_hint() {
        // 8 slices on a 40 x 120 side view is a 3 x 3 px blade: refuse it and point
        // at the derived default instead of shipping a blob.
        let sheet = sheet_of(
            &[
                (10, 10, 100, 100, [200, 0, 0, 255]),
                (160, 10, 40, 120, [0, 200, 0, 255]),
                (10, 180, 100, 100, [0, 0, 200, 255]),
                (160, 180, 100, 100, [200, 200, 0, 255]),
            ],
            400,
            320,
        );
        let err = super::views_to_slices(
            sheet, Some(8), "down".into(), "left".into(), "reading".into(), 24, 0.2, 70, 28, false,
        )
        .expect_err("slice under 6 px");
        assert!(err.contains("too small to read"), "{err}");
    }

    fn solid_view(rows: usize, cols: usize) -> serde_json::Value {
        let px = serde_json::json!([180, 60, 60, 255]);
        let mut out = Vec::new();
        for _ in 0..rows {
            let mut row = Vec::new();
            for _ in 0..cols {
                row.push(px.clone());
            }
            out.push(serde_json::Value::Array(row));
        }
        serde_json::Value::Array(out)
    }

    #[test]
    fn caller_transparent_hole_stays_transparent() {
        // A flat background sheet with an object and one transparent hole inside
        // it. The hole is well under the 5% threshold, so the colour flood runs
        // and must leave the caller's transparent pixel transparent.
        let bg = serde_json::json!([0, 0, 0, 255]);
        let body = serde_json::json!([200, 200, 200, 255]);
        let hole = serde_json::json!([200, 200, 200, 0]);
        let mut rows = Vec::new();
        for y in 0..20usize {
            let mut row = Vec::new();
            for x in 0..20usize {
                let inside = x >= 5 && x < 15 && y >= 5 && y < 15;
                let px = match (inside, x == 7 && y == 7) {
                    (true, true) => hole.clone(),
                    (true, false) => body.clone(),
                    (false, _) => bg.clone(),
                };
                row.push(px);
            }
            rows.push(serde_json::Value::Array(row));
        }
        let out = super::remove_background(serde_json::Value::Array(rows), 12)
            .expect("background removed");
        assert_eq!(out[7][7][3].as_u64(), Some(0), "hole must stay transparent");
        assert_eq!(out[8][8][3].as_u64(), Some(255), "body must stay opaque");
        assert_eq!(out[0][0][3].as_u64(), Some(0), "flat background cut");
    }

    #[test]
    fn carve_rejects_native_faces_shorter_than_the_depth() {
        // The side view sets the native depth (6 rows), so a 3-row front face
        // cannot be indexed: a typed error, never a panic.
        let err = super::carve(
            solid_view(4, 4),
            solid_view(6, 4),
            solid_view(3, 4),
            solid_view(3, 4),
            0,
            false,
        )
        .expect_err("short front face must be rejected");
        assert!(err.contains("side depth"), "unexpected error: {err}");
        // Matching heights still carve at the native depth.
        let ok = super::carve(
            solid_view(4, 4),
            solid_view(6, 4),
            solid_view(6, 4),
            solid_view(6, 4),
            0,
            false,
        )
        .expect("native carve");
        assert_eq!(ok.as_array().map(|v| v.len()), Some(6), "native depth");
    }

    #[test]
    fn carve_rejects_oversized_slice_counts() {
        let top = solid_view(4, 4);
        let side = solid_view(4, 4);
        let front = solid_view(4, 4);
        let back = solid_view(4, 4);
        assert!(
            super::carve(
                top.clone(),
                side.clone(),
                front.clone(),
                back.clone(),
                10_000,
                false
            )
            .is_err(),
            "slice count above the cap must be rejected"
        );
        assert!(
            super::carve(top, side, front, back, i64::MAX, false).is_err(),
            "huge slice count must be rejected"
        );
    }

    #[test]
    fn stack_render_rejects_unbounded_spacing() {
        let px = serde_json::json!([200, 60, 60, 255]);
        let vol = serde_json::json!([[[px.clone()]], [[px.clone()]]]);
        let err = super::render_stack_image(vol.clone(), 35.0, 1.0, 1.0e9, false, false)
            .expect_err("huge spacing must be rejected");
        assert!(err.contains("too large"), "unexpected error: {err}");
        super::render_stack_image(vol, 35.0, 1.0, 1.0, false, false).expect("normal render");
    }

    #[test]
    fn cell_budget_caps_carved_and_canvas_sizes() {
        // 128 slices of a 1000x1000 face is 128 Mi cells, past the shared budget.
        assert!(
            super::check_carve_bounds(128, 1000, 1000).is_err(),
            "cell budget must reject the oversized carve"
        );
        assert!(
            super::check_carve_bounds(128, 119, 119).is_ok(),
            "a normal sheet must pass"
        );
        // sword at MAX_SLICES: 128 x 394 x 216 aspect-scaled cells (~10.9 Mi).
        assert!(
            super::check_carve_bounds(128, 394, 216).is_ok(),
            "every documented preset at MAX_SLICES must pass"
        );
        assert!(super::check_cells(super::MAX_CELLS + 1, "too large").is_err());
        assert!(super::check_cells(super::MAX_CELLS, "too large").is_ok());
    }

    #[test]
    fn one_palette_memoizes_without_changing_output() {
        let px = serde_json::json!([10, 20, 30, 255]);
        let view = serde_json::json!([[px.clone(), px.clone()], [px.clone(), px.clone()]]);
        let views = serde_json::json!([view.clone(), view]);
        let out = super::one_palette(views, 4).expect("palette");
        assert_eq!(out.as_array().map(|v| v.len()), Some(2));
    }
}

#[cfg(test)]
mod png_encode {
    use super::*;

    #[test]
    fn reusing_filter_buffers_keeps_png_bytes_identical() {
        // Golden bytes produced by the previous encoder for this exact plane.
        let golden: [u8; 76] = [
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 3, 0, 0, 0,
            2, 8, 2, 0, 0, 0, 18, 22, 241, 77, 0, 0, 0, 19, 73, 68, 65, 84, 120, 156, 99, 228,
            18, 145, 131, 0, 150, 168, 168, 40, 8, 11, 0, 24, 216, 2, 184, 57, 208, 212, 160,
            0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ];
        let mut im = Plane::new(2, 3, 3);
        let data = [
            [[10u8, 20, 30], [40, 50, 60], [70, 80, 90]],
            [[100, 110, 120], [130, 140, 150], [160, 170, 180]],
        ];
        for y in 0..2 {
            for x in 0..3 {
                for c in 0..3 {
                    im.set(y, x, c, data[y][x][c]);
                }
            }
        }
        assert_eq!(encode_png(&im), golden);
    }
}
