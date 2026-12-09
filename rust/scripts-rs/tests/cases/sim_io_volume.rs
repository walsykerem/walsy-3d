//! Deterministic property checks for mesh IO round-trips, palette passes and turntable sheets.

use scripts_rs::engine;
use scripts_rs::frames;
use scripts_rs::io::{self, Mesh};
use scripts_rs::scene;
use serde_json::{Value, json};
use std::path::Path;

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn usize(&mut self, lo: usize, hi: usize) -> usize {
        lo + (self.next_u64() % ((hi - lo + 1) as u64)) as usize
    }

    fn i32(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.next_u64() % ((hi - lo + 1) as u64)) as i32
    }

    fn u8(&mut self) -> u8 {
        (self.next_u64() & 0xff) as u8
    }
}

fn random_mesh(rng: &mut Rng) -> Mesh {
    let nverts = rng.usize(4, 12);
    let mut positions = Vec::with_capacity(nverts);
    for _ in 0..nverts {
        positions.push([
            rng.i32(-64, 64) as f32 / 8.0,
            rng.i32(-64, 64) as f32 / 8.0,
            rng.i32(-64, 64) as f32 / 8.0,
        ]);
    }
    let ntri = rng.usize(1, 8);
    let mut indices = Vec::with_capacity(ntri * 3);
    for _ in 0..ntri {
        indices.extend_from_slice(&[
            rng.usize(0, nverts - 1) as u32,
            rng.usize(0, nverts - 1) as u32,
            rng.usize(0, nverts - 1) as u32,
        ]);
    }
    Mesh { positions, indices }
}

fn random_volume(rng: &mut Rng, depth: usize, rows: usize, cols: usize, solid: bool) -> Value {
    let mut planes = Vec::with_capacity(depth);
    for _ in 0..depth {
        let mut plane = Vec::with_capacity(rows);
        for _ in 0..rows {
            let mut row = Vec::with_capacity(cols);
            for _ in 0..cols {
                let alpha = if solid { 255 } else { rng.u8() };
                row.push(json!([rng.u8(), rng.u8(), rng.u8(), alpha]));
            }
            plane.push(Value::Array(row));
        }
        planes.push(Value::Array(plane));
    }
    Value::Array(planes)
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("walsy-sim-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn random_meshes_round_trip_obj_stl_and_glb_exactly() {
    let dir = temp_dir("roundtrip");
    let seeds = [
        0x0FED_CBA9_8765_4321,
        0x2468_ACE0_1357_9BDF,
        0xFEED_FACE_CAFE_BEEF,
        0x3141_5926_5358_9793,
    ];
    for seed in seeds {
        let mut rng = Rng::new(seed);
        let mesh = random_mesh(&mut rng);
        let base = dir.join(format!("mesh-{seed:x}"));

        for suffix in ["obj", "glb"] {
            let path = base.with_extension(suffix);
            let text = path.to_string_lossy().into_owned();
            io::write_mesh(&text, &mesh).unwrap();
            let back = io::read_mesh(&text).unwrap();
            assert_eq!(back.positions, mesh.positions, "{suffix} positions seed {seed:#x}");
            assert_eq!(back.indices, mesh.indices, "{suffix} indices seed {seed:#x}");
        }

        let path = base.with_extension("stl");
        let text = path.to_string_lossy().into_owned();
        io::write_mesh(&text, &mesh).unwrap();
        let back = io::read_mesh(&text).unwrap();
        assert_eq!(back.triangle_count(), mesh.triangle_count(), "stl count seed {seed:#x}");
        let mut corners = Vec::with_capacity(mesh.indices.len());
        for tri in mesh.indices.chunks_exact(3) {
            for &i in tri {
                corners.push(mesh.positions[i as usize]);
            }
        }
        assert_eq!(back.positions, corners, "stl positions seed {seed:#x}");
        assert_eq!(
            back.indices,
            (0..corners.len() as u32).collect::<Vec<_>>(),
            "stl indices seed {seed:#x}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn posterize_is_idempotent_and_keeps_alpha_on_random_volumes() {
    let mut rng = Rng::new(0xABCD_1234_5678_9EF0);
    for case in 0..4 {
        let (depth, rows, cols) = (rng.usize(1, 3), rng.usize(1, 4), rng.usize(1, 4));
        let volume = random_volume(&mut rng, depth, rows, cols, false);
        let mut previous: Option<Value> = None;
        let mut first: Option<Value> = None;
        for levels in [2u8, 3, 5, 9, 127, 128] {
            let once = scene::posterize(&volume, levels).unwrap();
            let twice = scene::posterize(&once, levels).unwrap();
            assert_eq!(once, twice, "posterize not idempotent case {case} levels {levels}");
            let depth = volume.as_array().unwrap().len();
            for z in 0..depth {
                let rows = volume[z].as_array().unwrap().len();
                for y in 0..rows {
                    let cols = volume[z][y].as_array().unwrap().len();
                    for x in 0..cols {
                        assert_eq!(
                            volume[z][y][x][3], once[z][y][x][3],
                            "alpha changed case {case} levels {levels}"
                        );
                    }
                }
            }
            if levels == 2 {
                first = Some(once);
            }
            previous = Some(twice);
        }
        assert!(first.is_some() && previous.is_some());
    }
}

#[test]
fn posterize_255_is_a_fixed_point() {
    let volume = json!([[[[253, 254, 252, 255]]]]);
    let once = scene::posterize(&volume, 255).unwrap();
    let twice = scene::posterize(&once, 255).unwrap();
    assert_eq!(once, twice, "posterize 255 not idempotent");
}

#[test]
fn quantize_is_idempotent_once_palette_covers_distinct_colours() {
    let mut rng = Rng::new(0x5EED_0F1E_2D3C_4B5A);
    for case in 0..4 {
        let (depth, rows, cols) = (rng.usize(1, 3), rng.usize(1, 4), rng.usize(1, 4));
        let volume = random_volume(&mut rng, depth, rows, cols, true);
        let cells = volume
            .as_array()
            .unwrap()
            .iter()
            .map(|plane| {
                let rows = plane.as_array().unwrap();
                rows.iter()
                    .map(|row| row.as_array().unwrap().len())
                    .sum::<usize>()
            })
            .sum::<usize>();
        // `colours` above the distinct-colour count makes median-cut keep every
        // key-snapped colour, so one pass is a fixed point.
        let once = scene::quantize(&volume, (cells as i64) + 8).unwrap();
        let twice = scene::quantize(&once, (cells as i64) + 8).unwrap();
        assert_eq!(once, twice, "quantize not idempotent case {case}");

        // Fewer palette entries snap colours into shared bins; the second
        // pass is the fixed point because every channel is then a multiple
        // of six offset by three.
        for colours in [1i64, 2, 3, 5] {
            let q1 = scene::quantize(&volume, colours).unwrap();
            let q2 = scene::quantize(&q1, colours).unwrap();
            let q3 = scene::quantize(&q2, colours).unwrap();
            assert_eq!(q2, q3, "quantize not stable case {case} colours {colours}");
        }
    }

    let snapped = json!([
        [[[9, 15, 21, 255], [27, 33, 39, 255]]],
        [[[45, 51, 57, 255], [63, 69, 75, 255]]],
    ]);
    let once = scene::quantize(&snapped, 4).unwrap();
    assert_eq!(once, snapped);
    assert_eq!(scene::quantize(&once, 4).unwrap(), once);
}

fn png_size(path: &Path) -> (u32, u32) {
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "png magic {}", path.display());
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    (width, height)
}

#[test]
fn turntable_is_seven_cells_wide_and_keeps_frame_height() {
    let dir = temp_dir("turntable");
    let mut rng = Rng::new(0x7777_8888_9999_AAAA);
    let (depth, rows, cols) = (rng.usize(1, 4), rng.usize(1, 4), rng.usize(1, 4));
    let volume = random_volume(&mut rng, depth, rows, cols, true);

    let single = dir.join("single.png");
    engine::frames_sheet(&volume, 1, &json!(single.to_string_lossy())).unwrap();
    let (w1, h1) = png_size(&single);

    let seven = dir.join("seven.png");
    frames::turntable(&volume, &seven.to_string_lossy()).unwrap();
    let (w7, h7) = png_size(&seven);
    assert_eq!(w7, w1 * 7, "turntable width");
    assert_eq!(h7, h1, "turntable height");

    let four = dir.join("four.png");
    engine::frames_sheet(&volume, 4, &json!(four.to_string_lossy())).unwrap();
    let (w4, h4) = png_size(&four);
    assert_eq!(w4, w1 * 4, "four-frame width");
    assert_eq!(h4, h1, "four-frame height");

    let _ = std::fs::remove_dir_all(&dir);
}
