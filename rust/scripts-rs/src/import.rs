//! Triangle mesh readers: OBJ, STL and GLB.

use crate::io::Mesh;
use serde_json::Value;

const MAX_VERTICES: usize = 20_000_000;

pub fn read_obj(bytes: &[u8]) -> Result<Mesh, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "OBJ is not UTF-8 text")?;
    let mut mesh = Mesh::default();
    for (line_no, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut fields = line.split_whitespace();
        match fields.next() {
            Some("v") => {
                let p: Vec<f32> = fields
                    .take(3)
                    .map(|f| {
                        f.parse::<f32>()
                            .map_err(|_| format!("OBJ line {}: bad vertex", line_no + 1))
                    })
                    .collect::<Result<_, _>>()?;
                if p.len() != 3 {
                    return Err(format!(
                        "OBJ line {}: vertex needs three numbers",
                        line_no + 1
                    ));
                }
                mesh.positions.push([p[0], p[1], p[2]]);
            }
            Some("f") => {
                let mut face = Vec::new();
                for token in fields {
                    face.push(
                        obj_index(token, mesh.positions.len())
                            .map_err(|e| format!("OBJ line {}: {e}", line_no + 1))?,
                    );
                }
                if face.len() < 3 {
                    return Err(format!(
                        "OBJ line {}: face needs three vertices",
                        line_no + 1
                    ));
                }
                for i in 1..face.len() - 1 {
                    mesh.indices
                        .extend_from_slice(&[face[0], face[i], face[i + 1]]);
                }
            }
            _ => {}
        }
        if mesh.positions.len() > MAX_VERTICES {
            return Err("OBJ too large".into());
        }
    }
    if mesh.positions.is_empty() || mesh.indices.is_empty() {
        return Err("OBJ has no triangles".into());
    }
    Ok(mesh)
}

fn obj_index(token: &str, len: usize) -> Result<u32, String> {
    let raw = token.split('/').next().unwrap_or("");
    let value: i64 = raw.parse().map_err(|_| format!("bad index {token:?}"))?;
    let resolved = if value > 0 {
        value - 1
    } else {
        len as i64 + value
    };
    if resolved < 0 || resolved >= len as i64 {
        return Err(format!("index {value} out of range"));
    }
    Ok(resolved as u32)
}

pub fn read_stl(bytes: &[u8]) -> Result<Mesh, String> {
    if bytes.len() >= 84 {
        let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
        if 84 + count * 50 == bytes.len() {
            return stl_binary(bytes, count);
        }
    }
    stl_ascii(bytes)
}

fn stl_binary(bytes: &[u8], count: usize) -> Result<Mesh, String> {
    let mut mesh = Mesh::default();
    mesh.positions.reserve(count * 3);
    for i in 0..count {
        let base = 84 + i * 50 + 12;
        for corner in 0..3 {
            let at = base + corner * 12;
            let mut p = [0f32; 3];
            for (ch, slot) in p.iter_mut().enumerate() {
                let start = at + ch * 4;
                *slot = f32::from_le_bytes(bytes[start..start + 4].try_into().unwrap());
            }
            mesh.indices.push(mesh.positions.len() as u32);
            mesh.positions.push(p);
        }
    }
    Ok(mesh)
}

fn stl_ascii(bytes: &[u8]) -> Result<Mesh, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "STL is not UTF-8 text")?;
    let mut mesh = Mesh::default();
    for line in text.lines() {
        let mut fields = line.split_whitespace();
        if fields.next() != Some("vertex") {
            continue;
        }
        let p: Vec<f32> = fields
            .take(3)
            .map(|f| {
                f.parse::<f32>()
                    .map_err(|_| "STL vertex is not a number".to_string())
            })
            .collect::<Result<_, _>>()?;
        if p.len() != 3 {
            return Err("STL vertex needs three numbers".into());
        }
        mesh.indices.push(mesh.positions.len() as u32);
        mesh.positions.push([p[0], p[1], p[2]]);
    }
    if mesh.positions.is_empty() || mesh.indices.len() % 3 != 0 {
        return Err("STL has no whole triangles".into());
    }
    Ok(mesh)
}

pub fn read_glb(bytes: &[u8]) -> Result<Mesh, String> {
    if bytes.len() < 20 || &bytes[..4] != b"glTF" {
        return Err("GLB magic missing".into());
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if version != 2 {
        return Err(format!("GLB version {version} is not 2"));
    }
    let total = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    if total > bytes.len() {
        return Err("GLB length runs past the file".into());
    }
    let mut at = 12;
    let mut json = None;
    let mut bin: &[u8] = &[];
    while at + 8 <= total {
        let len = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let kind = &bytes[at + 4..at + 8];
        let start = at + 8;
        let end = start.checked_add(len).ok_or("GLB chunk overflow")?;
        if end > total {
            return Err("GLB chunk runs past the file".into());
        }
        match kind {
            b"JSON" => json = Some(&bytes[start..end]),
            b"BIN\0" => bin = &bytes[start..end],
            _ => {}
        }
        at = end + (4 - len % 4) % 4;
    }
    let json = json.ok_or("GLB has no JSON chunk")?;
    let doc: Value = serde_json::from_slice(json).map_err(|e| format!("GLB JSON: {e}"))?;
    let empty = Vec::new();
    let views = doc["bufferViews"].as_array().unwrap_or(&empty);
    let accessors = doc["accessors"].as_array().unwrap_or(&empty);
    let meshes = doc["meshes"].as_array().unwrap_or(&empty);
    let mut mesh = Mesh::default();
    for entry in meshes {
        let primitives = entry["primitives"].as_array().unwrap_or(&empty);
        for prim in primitives {
            if prim["mode"].as_u64().unwrap_or(4) != 4 {
                continue;
            }
            let Some(position) = prim["attributes"]["POSITION"].as_u64() else {
                continue;
            };
            let points = glb_positions(accessors, views, bin, position as usize)?;
            let base = mesh.positions.len() as u32;
            mesh.positions.extend(points);
            match prim["indices"].as_u64() {
                Some(index) => mesh.indices.extend(
                    glb_indices(accessors, views, bin, index as usize)?
                        .into_iter()
                        .map(|i| i + base),
                ),
                None => {
                    let count = mesh.positions.len() as u32 - base;
                    mesh.indices.extend((0..count).map(|i| base + i));
                }
            }
            if mesh.positions.len() > MAX_VERTICES {
                return Err("GLB too large".into());
            }
        }
    }
    if mesh.positions.is_empty() || mesh.indices.is_empty() {
        return Err("GLB has no triangle mesh".into());
    }
    if mesh
        .indices
        .iter()
        .any(|&i| i as usize >= mesh.positions.len())
    {
        return Err("GLB index runs past the vertex list".into());
    }
    Ok(mesh)
}

fn accessor_span(
    accessors: &[Value],
    views: &[Value],
    bin: &[u8],
    index: usize,
    component_size: usize,
    components: usize,
    max_count: usize,
) -> Result<(usize, usize, usize), String> {
    let acc = accessors.get(index).ok_or("GLB accessor missing")?;
    let count = acc["count"].as_u64().ok_or("GLB accessor count missing")?;
    let count = usize::try_from(count).map_err(|_| "GLB accessor count too large")?;
    if count > max_count {
        return Err("GLB accessor count too large".into());
    }
    let view = acc["bufferView"]
        .as_u64()
        .ok_or("GLB accessor has no bufferView")? as usize;
    let view = views.get(view).ok_or("GLB bufferView missing")?;
    let elem = component_size * components;
    let stride = match view["byteStride"].as_u64() {
        None | Some(0) => elem,
        Some(s) => usize::try_from(s).map_err(|_| "GLB byteStride invalid")?,
    };
    if stride < elem || stride > 252 {
        return Err("GLB byteStride invalid".into());
    }
    let view_start = usize::try_from(view["byteOffset"].as_u64().unwrap_or(0))
        .map_err(|_| "GLB bufferView offset overflow")?;
    let acc_offset = usize::try_from(acc["byteOffset"].as_u64().unwrap_or(0))
        .map_err(|_| "GLB accessor offset overflow")?;
    let start = view_start
        .checked_add(acc_offset)
        .ok_or("GLB accessor overflow")?;
    let end = if count == 0 {
        start
    } else {
        (count - 1)
            .checked_mul(stride)
            .and_then(|span| span.checked_add(elem))
            .and_then(|span| start.checked_add(span))
            .ok_or("GLB accessor overflow")?
    };
    if let Some(len) = view["byteLength"].as_u64() {
        let view_end = usize::try_from(len)
            .ok()
            .and_then(|len| view_start.checked_add(len))
            .ok_or("GLB bufferView overflow")?;
        if end > view_end {
            return Err("GLB accessor runs past its bufferView".into());
        }
    }
    if end > bin.len() {
        return Err("GLB accessor runs past BIN".into());
    }
    Ok((count, stride, start))
}

fn glb_positions(
    accessors: &[Value],
    views: &[Value],
    bin: &[u8],
    index: usize,
) -> Result<Vec<[f32; 3]>, String> {
    let acc = accessors.get(index).ok_or("GLB accessor missing")?;
    if acc["componentType"].as_u64() != Some(5126) || acc["type"].as_str() != Some("VEC3") {
        return Err("GLB POSITION must be float VEC3".into());
    }
    let (count, stride, start) =
        accessor_span(accessors, views, bin, index, 4, 3, MAX_VERTICES)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let at = start + i * stride;
        let mut p = [0f32; 3];
        for (ch, slot) in p.iter_mut().enumerate() {
            let o = at + ch * 4;
            *slot = f32::from_le_bytes(bin[o..o + 4].try_into().unwrap());
        }
        out.push(p);
    }
    Ok(out)
}

fn glb_indices(
    accessors: &[Value],
    views: &[Value],
    bin: &[u8],
    index: usize,
) -> Result<Vec<u32>, String> {
    let acc = accessors.get(index).ok_or("GLB index accessor missing")?;
    let component = acc["componentType"]
        .as_u64()
        .ok_or("GLB index type missing")?;
    let size = match component {
        5121 => 1,
        5123 => 2,
        5125 => 4,
        other => return Err(format!("GLB index component {other} unsupported")),
    };
    let (count, stride, start) =
        accessor_span(accessors, views, bin, index, size, 1, 3 * MAX_VERTICES)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let at = start + i * stride;
        out.push(match size {
            1 => u32::from(bin[at]),
            2 => u32::from(u16::from_le_bytes(bin[at..at + 2].try_into().unwrap())),
            _ => u32::from_le_bytes(bin[at..at + 4].try_into().unwrap()),
        });
    }
    if out.len() % 3 != 0 {
        return Err("GLB index count is not a triangle list".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obj_faces_accept_slashes_and_negative_indices() {
        let text = b"v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1/1/1 2/2/2 3/3/3 4/4/4\n";
        let mesh = read_obj(text).unwrap();
        assert_eq!(mesh.positions.len(), 4);
        assert_eq!(mesh.triangle_count(), 2, "quad fan");
        let flipped = b"v 0 0 0\nv 1 0 0\nv 1 1 0\nf -3 -2 -1\n";
        assert_eq!(read_obj(flipped).unwrap().triangle_count(), 1);
    }

    #[test]
    fn glb_accessor_rejects_malformed_strides_and_overruns() {
        let bin = vec![0u8; 64];
        let accessor = |count: u64| serde_json::json!({"count": count, "bufferView": 0});
        let view = |stride: u64| serde_json::json!({"byteOffset": 0, "byteStride": stride});
        // Stride smaller than one VEC3 element (12 bytes).
        let views = [view(4)];
        let accs = [accessor(2)];
        assert!(accessor_span(&accs, &views, &bin, 0, 4, 3, 100).is_err());
        // Zero stride with a huge count must be refused before any allocation.
        let views = [view(0)];
        let accs = [accessor(u64::MAX)];
        assert!(accessor_span(&accs, &views, &bin, 0, 4, 3, 100).is_err());
        // Last element runs past the BIN chunk.
        let views = [view(12)];
        let accs = [accessor(10)];
        assert!(accessor_span(&accs, &views, &bin, 0, 4, 3, 100).is_err());
        // Valid tightly packed case.
        let accs = [accessor(4)];
        assert_eq!(accessor_span(&accs, &views, &bin, 0, 4, 3, 100).unwrap().0, 4);
    }

    #[test]
    fn ascii_stl_reads_vertices_and_refuses_half_a_triangle() {
        let ok = b"solid x\nfacet normal 0 0 1\nouter loop\n\
            vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid\n";
        assert_eq!(read_stl(ok).unwrap().triangle_count(), 1);
        assert!(read_stl(b"solid x\nvertex 0 0 0\nendsolid\n").is_err());
    }
}
