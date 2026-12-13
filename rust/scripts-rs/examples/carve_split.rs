//! Split a warm `--walsy-compose <preset>` carve into stages.
//! `cargo run --release --example carve_split -- apple 200`
//! The digest covers the carved JSON, so a change that alters output shows up.

use std::time::{Duration, Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let preset = args.next().unwrap_or_else(|| "apple".to_owned());
    let runs: u32 = args.next().and_then(|n| n.parse().ok()).unwrap_or(200);
    let mut compose = Duration::MAX;
    let mut carve = Duration::MAX;
    let mut digest = 0u64;
    for _ in 0..runs {
        let started = Instant::now();
        let (w, h, pixels) = scripts_rs::compose::sheet(&preset).expect("preset");
        compose = compose.min(started.elapsed());
        let started = Instant::now();
        let pair = scripts_rs::engine::views_to_slices(
            sheet_value(w, h, &pixels),
            Some(0),
            "auto".into(),
            "left".into(),
            "auto".into(),
            24,
            0.2,
            70,
            28,
            false,
        )
        .expect("carve");
        carve = carve.min(started.elapsed());
        digest = pair.to_string().bytes().fold(0u64, |acc, b| {
            acc.wrapping_mul(31).wrapping_add(u64::from(b))
        });
    }
    println!("{preset} runs={runs} compose={compose:?} carve={carve:?} digest={digest:016x}");
}

fn sheet_value(w: usize, h: usize, pixels: &[[u8; 4]]) -> serde_json::Value {
    serde_json::Value::Array(
        (0..h)
            .map(|y| {
                serde_json::Value::Array(
                    (0..w)
                        .map(|x| serde_json::json!(pixels[y * w + x].to_vec()))
                        .collect(),
                )
            })
            .collect(),
    )
}
