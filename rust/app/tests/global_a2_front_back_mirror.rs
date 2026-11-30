use serde_json::{json, Value};
use std::fs;
use std::path::Path;

const SHEET: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/apple-sheet.png");

fn sheet_value(mutate_back: bool) -> Value {
    let bytes = fs::read(Path::new(SHEET)).unwrap();
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().unwrap();
    let (w, h) = {
        let info = reader.info();
        (info.width as usize, info.height as usize)
    };
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut buf).unwrap();
    let samples = reader.info().color_type.samples();
    let mut rows = Vec::with_capacity(h);
    for y in 0..h {
        let mut row = Vec::with_capacity(w);
        for x in 0..w {
            let at = (y * w + x) * samples;
            let rgba = if mutate_back && (x, y) == (284, 20) {
                [255, 0, 255, 255]
            } else {
                [buf[at], buf[at + 1], buf[at + 2], buf[at + 3]]
            };
            row.push(json!(rgba));
        }
        rows.push(Value::Array(row));
    }
    Value::Array(rows)
}

fn display_views(mutate_back: bool) -> Vec<Value> {
    let out = scripts_rs::engine::views_to_slices(
        sheet_value(mutate_back),
        Some(0),
        "down".into(),
        "left".into(),
        "reading".into(),
        24,
        0.0,
        70,
        28,
        false,
    )
    .expect("apple sheet carves");
    let views = out[1].as_array().unwrap().clone();
    assert_eq!(views.len(), 4);
    views
}

const PANEL: usize = 10;
const SYNTHETIC_W: usize = 58;
const SYNTHETIC_H: usize = 10;

fn draw_panel(
    grid: &mut [Vec<[u8; 4]>],
    x0: usize,
    colour: [u8; 4],
    hole: Option<(usize, usize)>,
) {
    for y in 0..PANEL {
        for x in 0..PANEL {
            if hole == Some((x, y)) {
                continue;
            }
            grid[y][x0 + x] = colour;
        }
    }
}

fn synthetic_sheet(front_hole: Option<(usize, usize)>, back_hole: Option<(usize, usize)>) -> Value {
    let mut grid = vec![vec![[0u8, 0, 0, 0]; SYNTHETIC_W]; SYNTHETIC_H];
    draw_panel(&mut grid, 0, [0, 200, 0, 255], None);
    draw_panel(&mut grid, 16, [0, 0, 200, 255], None);
    draw_panel(&mut grid, 32, [200, 0, 0, 255], front_hole);
    draw_panel(&mut grid, 48, [200, 0, 200, 255], back_hole);
    Value::Array(
        grid.into_iter()
            .map(|row| Value::Array(row.into_iter().map(|pixel| json!(pixel)).collect()))
            .collect(),
    )
}

fn synthetic_carve(sheet: Value) -> Value {
    scripts_rs::engine::views_to_slices(
        sheet,
        Some(PANEL as i64),
        "down".into(),
        "left".into(),
        "reading".into(),
        24,
        0.0,
        70,
        28,
        false,
    )
    .expect("synthetic sheet carves")
}

fn alpha_holes(view: &Value) -> Vec<(usize, usize)> {
    let mut holes = Vec::new();
    for (y, row) in view.as_array().unwrap().iter().enumerate() {
        for (x, pixel) in row.as_array().unwrap().iter().enumerate() {
            if pixel[3].as_u64().unwrap() == 0 {
                holes.push((x, y));
            }
        }
    }
    holes
}

fn empty_voxels(volume: &Value) -> Vec<(usize, usize, usize)> {
    let mut empty = Vec::new();
    for (plane, section) in volume.as_array().unwrap().iter().enumerate() {
        for (row, line) in section.as_array().unwrap().iter().enumerate() {
            for (column, pixel) in line.as_array().unwrap().iter().enumerate() {
                if pixel[3].as_u64().unwrap() == 0 {
                    empty.push((row, plane, column));
                }
            }
        }
    }
    empty
}

#[test]
fn global_a2_back_flip_aligns_with_front_in_assembly() {
    // Asymmetric FRONT/BACK panels: FRONT hole at x=2, BACK hole at x=7 (its mirror).
    // Only a flipped BACK can put both holes under each other in the assembled volume.
    let out = synthetic_carve(synthetic_sheet(Some((2, 3)), Some((7, 3))));
    let display = out[1].as_array().unwrap();
    assert_eq!(
        alpha_holes(&display[2]),
        vec![(2, 3)],
        "FRONT display keeps the front hole"
    );
    assert_eq!(
        alpha_holes(&display[3]),
        vec![(7, 3)],
        "BACK display keeps the source back orientation"
    );
    let empty = empty_voxels(&out[0]);
    assert_eq!(
        empty.len(),
        PANEL,
        "aligned holes must carve one full-depth column"
    );
    assert!(
        empty.iter().all(|(_, _, column)| *column == 2),
        "BACK must be flipped onto the FRONT hole at x=2, not left at x=7: {empty:?}"
    );

    let same_x = synthetic_carve(synthetic_sheet(Some((2, 3)), Some((2, 3))));
    assert_eq!(
        empty_voxels(&same_x[0]).len(),
        0,
        "a back hole at the same x must not align unless the back is flipped away"
    );
}

#[test]
fn global_a2_front_and_back_restore_to_the_same_plane() {
    let views = display_views(false);
    assert_eq!(views[2], views[3], "identical FRONT/BACK panels must display identically");
}

#[test]
fn global_a2_front_back_difference_is_visible_after_restore() {
    let plain = display_views(false);
    let changed = display_views(true);
    assert_ne!(plain[3], changed[3], "BACK pixel change must survive palette and flip");
    assert_eq!(plain[2], changed[2], "FRONT panel must not change");
    assert_ne!(changed[2], changed[3], "restored BACK must differ from FRONT");
}
