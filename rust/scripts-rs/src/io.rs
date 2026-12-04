//! Voxel volume to triangle mesh, and the neutral mesh both directions share.

use serde_json::Value;
use std::collections::HashMap;

/// Mirrors the carve cap in `engine`, so a crafted volume cannot allocate past it.
pub(crate) const MAX_CELLS: u64 = 1 << 24;
const MAX_TRIANGLES: usize = 6_000_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl Mesh {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let first = *self.positions.first()?;
        let mut low = first;
        let mut high = first;
        for p in &self.positions[1..] {
            for ch in 0..3 {
                low[ch] = low[ch].min(p[ch]);
                high[ch] = high[ch].max(p[ch]);
            }
        }
        Some((low, high))
    }
}

/// Read a `[depth][rows][cols][4]` RGBA volume. Every voxel with alpha > 0 is
/// solid; only faces that touch open air become triangles.
pub fn volume_to_mesh(volume: &Value, mm_per_px: f64) -> Result<Mesh, String> {
    let (depth, rows, cols) = volume_dims(volume)?;
    let scale = if mm_per_px.is_finite() && mm_per_px > 0.0 {
        mm_per_px
    } else {
        1.0
    };
    let solid =
        |z: usize, y: usize, x: usize| -> bool { volume[z][y][x][3].as_f64().unwrap_or(0.0) > 0.0 };
    let mut mesh = Mesh::default();
    let mut corners: HashMap<[i32; 3], u32> = HashMap::new();
    for z in 0..depth {
        for y in 0..rows {
            for x in 0..cols {
                if !solid(z, y, x) {
                    continue;
                }
                let (x0, y0, z0) = (x as i32, y as i32, z as i32);
                let (x1, y1, z1) = (x0 + 1, y0 + 1, z0 + 1);
                if x == 0 || !solid(z, y, x - 1) {
                    quad(
                        &mut mesh,
                        &mut corners,
                        [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
                        scale,
                    )?;
                }
                if x + 1 >= cols || !solid(z, y, x + 1) {
                    quad(
                        &mut mesh,
                        &mut corners,
                        [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
                        scale,
                    )?;
                }
                if y == 0 || !solid(z, y - 1, x) {
                    quad(
                        &mut mesh,
                        &mut corners,
                        [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
                        scale,
                    )?;
                }
                if y + 1 >= rows || !solid(z, y + 1, x) {
                    quad(
                        &mut mesh,
                        &mut corners,
                        [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
                        scale,
                    )?;
                }
                if z == 0 || !solid(z - 1, y, x) {
                    quad(
                        &mut mesh,
                        &mut corners,
                        [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
                        scale,
                    )?;
                }
                if z + 1 >= depth || !solid(z + 1, y, x) {
                    quad(
                        &mut mesh,
                        &mut corners,
                        [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
                        scale,
                    )?;
                }
            }
        }
    }
    Ok(mesh)
}

fn quad(
    mesh: &mut Mesh,
    corners: &mut HashMap<[i32; 3], u32>,
    points: [[i32; 3]; 4],
    scale: f64,
) -> Result<(), String> {
    let mut ids = [0u32; 4];
    for (i, key) in points.iter().enumerate() {
        let next = corners.len() as u32;
        let id = *corners.entry(*key).or_insert(next);
        if id == next {
            mesh.positions.push([
                (key[0] as f64 * scale) as f32,
                (key[1] as f64 * scale) as f32,
                (key[2] as f64 * scale) as f32,
            ]);
        }
        ids[i] = id;
    }
    mesh.indices
        .extend_from_slice(&[ids[0], ids[1], ids[2], ids[0], ids[2], ids[3]]);
    if mesh.triangle_count() > MAX_TRIANGLES {
        return Err("mesh too large: more than 6000000 triangles".into());
    }
    Ok(())
}

pub(crate) fn volume_dims(v: &Value) -> Result<(usize, usize, usize), String> {
    let planes = v
        .as_array()
        .ok_or("volume must be [depth][rows][cols][4]")?;
    let depth = planes.len();
    let rows = planes
        .first()
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let cols = planes
        .first()
        .and_then(|p| p.get(0))
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    if depth == 0 || rows == 0 || cols < 1 {
        return Err("volume must be [depth][rows][cols][4]".into());
    }
    let cells = depth as u64 * rows as u64 * cols as u64;
    if cells > MAX_CELLS {
        return Err("volume too large".into());
    }
    for plane in planes {
        let rows_here = plane
            .as_array()
            .ok_or("volume must be [depth][rows][cols][4]")?;
        if rows_here.len() != rows {
            return Err("volume rows differ between planes".into());
        }
        for row in rows_here {
            let row = row
                .as_array()
                .ok_or("volume must be [depth][rows][cols][4]")?;
            if row.len() != cols {
                return Err("volume columns differ between rows".into());
            }
            for px in row {
                let px = px
                    .as_array()
                    .ok_or("volume must be [depth][rows][cols][4]")?;
                if px.len() < 4 {
                    return Err("volume pixel must have four channels".into());
                }
            }
        }
    }
    Ok((depth, rows, cols))
}

/// Write a mesh, choosing the format from the path suffix.
pub fn write_mesh(path: &str, mesh: &Mesh) -> Result<(), String> {
    match suffix(path).as_str() {
        "obj" => crate::export::write_obj(path, mesh),
        "stl" => crate::export::write_stl(path, mesh),
        "glb" => crate::export::write_glb(path, mesh),
        "3mf" => crate::export::write_3mf(path, mesh),
        "step" | "stp" => crate::export::write_step(path, mesh),
        "blend" => Err(
            ".blend export is blocked: the binary DNA table is Blender-version specific; \
             write .obj, .glb, .stl or .3mf instead"
                .into(),
        ),
        other => Err(format!(
            "unknown mesh suffix .{other}; use obj, stl, glb, 3mf or step"
        )),
    }
}

/// Read a triangle mesh, choosing the parser from the path suffix.
pub fn read_mesh(path: &str) -> Result<Mesh, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    match suffix(path).as_str() {
        "obj" => crate::import::read_obj(&bytes),
        "stl" => crate::import::read_stl(&bytes),
        "glb" => crate::import::read_glb(&bytes),
        other => Err(format!("unknown mesh suffix .{other}; use obj, stl or glb")),
    }
}

pub(crate) fn suffix(path: &str) -> String {
    path.rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn voxel(alpha: u8) -> Value {
        json!([[[[10, 20, 30, alpha]]]])
    }

    #[test]
    fn one_solid_voxel_becomes_six_shared_corner_quads() {
        let mesh = volume_to_mesh(&voxel(255), 2.0).unwrap();
        assert_eq!(mesh.positions.len(), 8, "shared corners");
        assert_eq!(mesh.triangle_count(), 12, "six faces as two triangles each");
        assert_eq!(mesh.bounds(), Some(([0.0; 3], [2.0; 3])));
    }

    #[test]
    fn empty_voxel_and_bad_shape_are_rejected() {
        assert!(volume_to_mesh(&voxel(0), 1.0).unwrap().positions.is_empty());
        assert!(volume_to_mesh(&json!({}), 1.0).is_err());
        assert!(volume_to_mesh(&json!([[[[1, 2, 3]]]]), 1.0).is_err());
    }
}
