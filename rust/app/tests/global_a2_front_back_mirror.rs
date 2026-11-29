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
