//! Scene readout plus palette and posterise passes over a carved volume.

use crate::io::Mesh;
use serde_json::{Value, json};
use std::collections::HashSet;

pub fn inspect_volume(volume: &Value) -> Result<Value, String> {
    let (depth, rows, cols) = crate::io::volume_dims(volume)?;
    let mut solid = 0u64;
    let mut colours = HashSet::new();
    for z in 0..depth {
        for y in 0..rows {
            for x in 0..cols {
                let px = &volume[z][y][x];
                if px[3].as_f64().unwrap_or(0.0) <= 0.0 {
                    continue;
                }
                solid += 1;
                let key = (px[0].as_u64().unwrap_or(0) << 16)
                    | (px[1].as_u64().unwrap_or(0) << 8)
                    | px[2].as_u64().unwrap_or(0);
                colours.insert(key);
            }
        }
    }
    let cells = depth as u64 * rows as u64 * cols as u64;
    Ok(json!({
        "ok": true,
        "kind": "volume",
        "depth": depth,
        "rows": rows,
        "cols": cols,
        "cells": cells,
        "solid": solid,
        "solidRatio": if cells == 0 { 0.0 } else { solid as f64 / cells as f64 },
        "colours": colours.len(),
    }))
}

pub fn inspect_mesh(mesh: &Mesh) -> Value {
    let bounds = mesh.bounds();
    json!({
        "ok": true,
        "kind": "mesh",
        "vertices": mesh.positions.len(),
        "triangles": mesh.triangle_count(),
        "min": bounds.map(|b| b.0),
        "max": bounds.map(|b| b.1),
    })
}

/// Read an artifact and report what it contains. PNG gets a header readout;
/// OBJ, STL and GLB are parsed as meshes.
pub fn inspect(path: &str) -> Result<Value, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let suffix = crate::io::suffix(path);
    if suffix == "png" {
        if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
            return Err(format!("{path}: not a PNG"));
        }
        let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
        return Ok(json!({
            "ok": true,
            "kind": "png",
            "w": width,
            "h": height,
            "bytes": bytes.len(),
        }));
    }
    let mut report = inspect_mesh(&crate::io::read_mesh(path)?);
    report["kind"] = json!(suffix);
    report["bytes"] = json!(bytes.len());
    Ok(report)
}

/// Quantise RGB to `levels` evenly spaced steps per channel; alpha is untouched.
pub fn posterize(volume: &Value, levels: u8) -> Result<Value, String> {
    let (depth, rows, cols) = crate::io::volume_dims(volume)?;
    let steps = u32::from(levels.clamp(2, 255)) - 1;
    let bucket = |v: u32| (v * steps + 127) / 255;
    // Round to the bin centre so the snapped byte maps back to the same bin;
    // truncating the centre makes levels=255 drift (253 -> 252 -> 251).
    let snap = |v: u64| -> u8 {
        let slot = bucket(v.min(255) as u32);
        ((slot * 255 + steps / 2) / steps) as u8
    };
    let mut planes = Vec::with_capacity(depth);
    for z in 0..depth {
        let mut plane = Vec::with_capacity(rows);
        for y in 0..rows {
            let mut row = Vec::with_capacity(cols);
            for x in 0..cols {
                let px = &volume[z][y][x];
                let alpha = px[3].as_u64().unwrap_or(0).min(255);
                let rgb = if alpha == 0 {
                    [0u8; 3]
                } else {
                    [
                        snap(px[0].as_u64().unwrap_or(0)),
                        snap(px[1].as_u64().unwrap_or(0)),
                        snap(px[2].as_u64().unwrap_or(0)),
                    ]
                };
                row.push(json!([rgb[0], rgb[1], rgb[2], alpha]));
            }
            plane.push(Value::Array(row));
        }
        planes.push(Value::Array(plane));
    }
    Ok(Value::Array(planes))
}

/// Shared median-cut palette across every slice, so one volume keeps one palette.
pub fn quantize(volume: &Value, colours: i64) -> Result<Value, String> {
    crate::io::volume_dims(volume)?;
    crate::engine::one_palette(volume.clone(), colours)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn volume() -> Value {
        json!([
            [[[0, 0, 0, 0], [200, 10, 10, 255]]],
            [[[10, 10, 10, 255], [200, 11, 11, 255]]],
        ])
    }

    #[test]
    fn volume_readout_counts_solid_cells_and_colours() {
        let report = inspect_volume(&volume()).unwrap();
        assert_eq!(report["solid"], 3);
        assert_eq!(report["colours"], 3);
        assert!(inspect_volume(&json!([])).is_err());
    }

    #[test]
    fn posterize_snaps_channels_and_keeps_alpha() {
        let out = posterize(&volume(), 2).unwrap();
        assert_eq!(
            out[1][0][0].as_array().unwrap(),
            &vec![json!(0), json!(0), json!(0), json!(255)]
        );
        assert_eq!(
            out[0][0][0].as_array().unwrap(),
            &vec![json!(0), json!(0), json!(0), json!(0)]
        );
        assert_eq!(out[0][0][1][0], 255);
    }

    #[test]
    fn inspect_reads_a_written_glb_as_a_mesh() {
        let dir = std::env::temp_dir().join(format!("walsy-scene-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("inspect.glb");
        let path = path.to_string_lossy().into_owned();
        let mesh = crate::io::Mesh {
            positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            indices: vec![0, 1, 2],
        };
        crate::io::write_mesh(&path, &mesh).unwrap();
        let report = inspect(&path).unwrap();
        assert_eq!(report["kind"], "glb");
        assert_eq!(report["triangles"], 1);
        assert_eq!(report["vertices"], 3);
        assert_eq!(report["max"], json!([1.0, 1.0, 0.0]));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn quantize_returns_the_same_shape() {
        let out = quantize(&volume(), 2).unwrap();
        assert_eq!(out.as_array().unwrap().len(), 2);
        assert_eq!(out[1][0][0].as_array().unwrap().len(), 4);
    }
}
