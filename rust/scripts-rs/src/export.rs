//! Triangle mesh writers: OBJ, binary STL, GLB, 3MF and STEP.

use crate::io::Mesh;
use serde_json::json;
use std::fmt::Write as _;

pub fn write_obj(path: &str, mesh: &Mesh) -> Result<(), String> {
    let mut text = String::from("# walsy-3d mesh\n");
    for p in &mesh.positions {
        let _ = writeln!(text, "v {} {} {}", p[0], p[1], p[2]);
    }
    for tri in mesh.indices.chunks_exact(3) {
        let _ = writeln!(text, "f {} {} {}", tri[0] + 1, tri[1] + 1, tri[2] + 1);
    }
    std::fs::write(path, text).map_err(|e| format!("{path}: {e}"))
}

pub fn write_stl(path: &str, mesh: &Mesh) -> Result<(), String> {
    let mut out = Vec::with_capacity(84 + mesh.triangle_count() * 50);
    let mut header = [0u8; 80];
    let label = b"walsy-3d binary STL";
    header[..label.len()].copy_from_slice(label);
    out.extend_from_slice(&header);
    out.extend_from_slice(&(mesh.triangle_count() as u32).to_le_bytes());
    for tri in mesh.indices.chunks_exact(3) {
        let a = mesh.positions[tri[0] as usize];
        let b = mesh.positions[tri[1] as usize];
        let c = mesh.positions[tri[2] as usize];
        let n = normal(a, b, c);
        for v in [n, a, b, c] {
            for ch in v {
                out.extend_from_slice(&ch.to_le_bytes());
            }
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    std::fs::write(path, out).map_err(|e| format!("{path}: {e}"))
}

fn normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len > 0.0 {
        [n[0] / len, n[1] / len, n[2] / len]
    } else {
        [0.0; 3]
    }
}

pub fn write_glb(path: &str, mesh: &Mesh) -> Result<(), String> {
    std::fs::write(path, glb_bytes(mesh)?).map_err(|e| format!("{path}: {e}"))
}

pub fn glb_bytes(mesh: &Mesh) -> Result<Vec<u8>, String> {
    let vertex_count = mesh.positions.len();
    let index_count = mesh.indices.len();
    if vertex_count == 0 || index_count == 0 {
        return Err("cannot write an empty mesh".into());
    }
    let mut bin = Vec::with_capacity(vertex_count * 12 + index_count * 4);
    for p in &mesh.positions {
        for ch in p {
            bin.extend_from_slice(&ch.to_le_bytes());
        }
    }
    let index_offset = bin.len();
    for &i in &mesh.indices {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let (mut low, mut high) = mesh.bounds().ok_or("cannot write an empty mesh")?;
    if low == high {
        low[0] -= 0.5;
        high[0] += 0.5;
    }
    let low = json!([low[0], low[1], low[2]]);
    let high = json!([high[0], high[1], high[2]]);
    let doc = json!({
        "asset": {"version": "2.0", "generator": "walsy-3d"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "mode": 4}]}],
        "buffers": [{"byteLength": bin.len()}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": vertex_count * 12, "target": 34962},
            {"buffer": 0, "byteOffset": index_offset, "byteLength": index_count * 4, "target": 34963}
        ],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": vertex_count, "type": "VEC3", "min": low, "max": high},
            {"bufferView": 1, "componentType": 5125, "count": index_count, "type": "SCALAR"}
        ]
    });
    let mut text = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
    while text.len() % 4 != 0 {
        text.push(b' ');
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let total = 12 + 8 + text.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    Ok(out)
}

pub fn write_3mf(path: &str, mesh: &Mesh) -> Result<(), String> {
    if mesh.positions.is_empty() || mesh.indices.is_empty() {
        return Err("cannot write an empty mesh".into());
    }
    let mut vertices = String::new();
    for p in &mesh.positions {
        let _ = writeln!(
            vertices,
            "        <vertex x=\"{:.6}\" y=\"{:.6}\" z=\"{:.6}\"/>",
            p[0], p[1], p[2]
        );
    }
    let mut triangles = String::new();
    for tri in mesh.indices.chunks_exact(3) {
        let _ = writeln!(
            triangles,
            "        <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
            tri[0], tri[1], tri[2]
        );
    }
    let model = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <model unit=\"millimeter\" xml:lang=\"en-US\" \
         xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n\
         <resources><object id=\"1\" type=\"model\"><mesh>\n\
         <vertices>\n{vertices}</vertices>\n\
         <triangles>\n{triangles}</triangles>\n\
         </mesh></object></resources>\n\
         <build><item objectid=\"1\"/></build>\n\
         </model>\n"
    );
    let types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
        <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
        <Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/>\
        </Types>\n";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" \
        Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/>\
        </Relationships>\n";
    let files: [(&str, &[u8]); 3] = [
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        ("3D/3dmodel.model", model.as_bytes()),
    ];
    std::fs::write(path, zip_store(&files)).map_err(|e| format!("{path}: {e}"))
}

/// AP203 faceted boundary representation; each triangle is a planar face.
pub fn write_step(path: &str, mesh: &Mesh) -> Result<(), String> {
    if mesh.positions.is_empty() || mesh.indices.is_empty() {
        return Err("cannot write an empty mesh".into());
    }
    if mesh.triangle_count() > 250_000 {
        return Err("STEP export cap: 250000 triangles".into());
    }
    let mut body = String::new();
    let mut next = 1usize;
    let mut alloc = || {
        let id = next;
        next += 1;
        id
    };
    let app = alloc();
    let product_context = alloc();
    let product = alloc();
    let formation = alloc();
    let definition_context = alloc();
    let definition = alloc();
    let definition_shape = alloc();
    let origin = alloc();
    let z_dir = alloc();
    let x_dir = alloc();
    let axis = alloc();
    let mut point_ids = Vec::with_capacity(mesh.positions.len());
    for p in &mesh.positions {
        let id = alloc();
        point_ids.push(id);
        let _ = writeln!(
            body,
            "#{id}=CARTESIAN_POINT('',({:.6},{:.6},{:.6}));",
            p[0], p[1], p[2]
        );
    }
    let mut faces = Vec::new();
    for tri in mesh.indices.chunks_exact(3) {
        let [a, b, c] = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        let normal = normal(mesh.positions[a], mesh.positions[b], mesh.positions[c]);
        if normal == [0.0; 3] {
            continue;
        }
        let refd = reference_dir(normal);
        let plane_point = alloc();
        let plane_normal = alloc();
        let plane_ref = alloc();
        let placement = alloc();
        let plane = alloc();
        let r#loop = alloc();
        let bound = alloc();
        let face = alloc();
        let p = mesh.positions[a];
        let _ = writeln!(
            body,
            "#{plane_point}=CARTESIAN_POINT('',({:.6},{:.6},{:.6}));",
            p[0], p[1], p[2]
        );
        let _ = writeln!(
            body,
            "#{plane_normal}=DIRECTION('',({:.6},{:.6},{:.6}));",
            normal[0], normal[1], normal[2]
        );
        let _ = writeln!(
            body,
            "#{plane_ref}=DIRECTION('',({:.6},{:.6},{:.6}));",
            refd[0], refd[1], refd[2]
        );
        let _ = writeln!(
            body,
            "#{placement}=AXIS2_PLACEMENT_3D('',#{plane_point},#{plane_normal},#{plane_ref});"
        );
        let _ = writeln!(body, "#{plane}=PLANE('',#{placement});");
        let _ = writeln!(
            body,
            "#{loop}=POLY_LOOP('',(#{},#{},#{}));",
            point_ids[a], point_ids[b], point_ids[c]
        );
        let _ = writeln!(body, "#{bound}=FACE_OUTER_BOUND('',#{loop},.T.);");
        let _ = writeln!(body, "#{face}=FACE_SURFACE('',(#{bound}),#{plane},.T.);");
        faces.push(face);
    }
    if faces.is_empty() {
        return Err("cannot write an empty mesh".into());
    }
    let shell = alloc();
    let brep = alloc();
    let representation = alloc();
    let shape_definition = alloc();
    let face_ids: Vec<String> = faces.iter().map(|id| format!("#{id}")).collect();
    let _ = writeln!(body, "#{shell}=CLOSED_SHELL('',({}));", face_ids.join(","));
    let _ = writeln!(body, "#{brep}=FACETED_BREP('',#{shell});");
    let _ = writeln!(
        body,
        "#{representation}=SHAPE_REPRESENTATION('',(#{brep}),#{axis});"
    );
    let _ = writeln!(
        body,
        "#{shape_definition}=SHAPE_DEFINITION_REPRESENTATION(#{definition_shape},#{representation});"
    );
    let head = format!(
        "ISO-10303-21;\nHEADER;\n\
         FILE_DESCRIPTION(('walsy-3d faceted mesh'),'2;1');\n\
         FILE_NAME('','',(''),(''),'walsy-3d','walsy-3d','');\n\
         FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\nDATA;\n\
         #{app}=APPLICATION_CONTEXT('automotive design');\n\
         #{product_context}=PRODUCT_CONTEXT('',#{app},'mechanical');\n\
         #{product}=PRODUCT('walsy-3d','walsy-3d','',(#{product_context}));\n\
         #{formation}=PRODUCT_DEFINITION_FORMATION('','',#{product});\n\
         #{definition_context}=PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design');\n\
         #{definition}=PRODUCT_DEFINITION('design','',#{formation},#{definition_context});\n\
         #{definition_shape}=PRODUCT_DEFINITION_SHAPE('','',#{definition});\n\
         #{origin}=CARTESIAN_POINT('',(0.,0.,0.));\n\
         #{z_dir}=DIRECTION('',(0.,0.,1.));\n\
         #{x_dir}=DIRECTION('',(1.,0.,0.));\n\
         #{axis}=AXIS2_PLACEMENT_3D('',#{origin},#{z_dir},#{x_dir});\n"
    );
    let text = format!("{head}{body}ENDSEC;\nEND-ISO-10303-21;\n");
    std::fs::write(path, text).map_err(|e| format!("{path}: {e}"))
}

fn reference_dir(n: [f32; 3]) -> [f32; 3] {
    let helper = if n[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let r = [
        n[1] * helper[2] - n[2] * helper[1],
        n[2] * helper[0] - n[0] * helper[2],
        n[0] * helper[1] - n[1] * helper[0],
    ];
    let len = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
    [r[0] / len, r[1] / len, r[2] / len]
}

fn zip_store(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for (name, data) in files {
        let offset = out.len() as u32;
        let crc = crc32(data);
        let name = name.as_bytes();
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(data);

        directory.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        directory.extend_from_slice(&20u16.to_le_bytes());
        directory.extend_from_slice(&20u16.to_le_bytes());
        directory.extend_from_slice(&0u16.to_le_bytes());
        directory.extend_from_slice(&0u16.to_le_bytes());
        directory.extend_from_slice(&0u16.to_le_bytes());
        directory.extend_from_slice(&0u16.to_le_bytes());
        directory.extend_from_slice(&crc.to_le_bytes());
        directory.extend_from_slice(&(data.len() as u32).to_le_bytes());
        directory.extend_from_slice(&(data.len() as u32).to_le_bytes());
        directory.extend_from_slice(&(name.len() as u16).to_le_bytes());
        directory.extend_from_slice(&0u16.to_le_bytes());
        directory.extend_from_slice(&0u16.to_le_bytes());
        directory.extend_from_slice(&0u16.to_le_bytes());
        directory.extend_from_slice(&0u16.to_le_bytes());
        directory.extend_from_slice(&0u32.to_le_bytes());
        directory.extend_from_slice(&offset.to_le_bytes());
        directory.extend_from_slice(name);
    }
    let start = out.len() as u32;
    let size = directory.len() as u32;
    out.extend_from_slice(&directory);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = if crc & 1 != 0 { 0xedb8_8320 } else { 0 };
            crc = (crc >> 1) ^ mask;
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import;

    fn two_triangles() -> Mesh {
        Mesh {
            positions: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
        }
    }

    fn temp(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("walsy-io-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name).to_string_lossy().into_owned()
    }

    #[test]
    fn obj_round_trips_positions_and_triangles() {
        let path = temp("quad.obj");
        write_obj(&path, &two_triangles()).unwrap();
        let back = import::read_obj(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(back.positions.len(), 4);
        assert_eq!(back.indices, two_triangles().indices);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn binary_stl_round_trips_two_triangles() {
        let path = temp("quad.stl");
        write_stl(&path, &two_triangles()).unwrap();
        let back = import::read_stl(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(back.triangle_count(), 2);
        assert_eq!(back.positions.len(), 6, "STL stores loose corners");
    }

    #[test]
    fn glb_round_trips_indices() {
        let path = temp("quad.glb");
        write_glb(&path, &two_triangles()).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..4], b"glTF");
        let back = import::read_glb(&bytes).unwrap();
        assert_eq!(back.triangle_count(), 2);
        assert_eq!(back.positions.len(), 4);
    }

    #[test]
    fn writers_emit_their_format_signatures() {
        let mesh = two_triangles();
        let zip = {
            let path = temp("quad.3mf");
            write_3mf(&path, &mesh).unwrap();
            std::fs::read(&path).unwrap()
        };
        assert_eq!(&zip[..2], b"PK");
        assert!(zip.windows(16).any(|w| w == b"3D/3dmodel.model"));
        let step = {
            let path = temp("quad.step");
            write_step(&path, &mesh).unwrap();
            std::fs::read_to_string(&path).unwrap()
        };
        assert!(step.starts_with("ISO-10303-21;"));
        assert!(step.contains("FACETED_BREP"));
        assert!(step.trim_end().ends_with("END-ISO-10303-21;"));
    }

    #[test]
    fn blend_is_refused_with_a_usable_alternative() {
        let err = crate::io::write_mesh("part.blend", &two_triangles()).unwrap_err();
        assert!(err.contains(".blend export is blocked"), "{err}");
        assert!(err.contains(".glb"), "{err}");
    }
}
