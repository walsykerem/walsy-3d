//! A crafted GLB must be rejected, not panic or read past its BIN chunk.

use scripts_rs::import::read_glb;
use serde_json::json;

fn glb(json: &str, bin: &[u8]) -> Vec<u8> {
    let mut padded_json = json.as_bytes().to_vec();
    while padded_json.len() % 4 != 0 {
        padded_json.push(b' ');
    }
    let mut padded_bin = bin.to_vec();
    while padded_bin.len() % 4 != 0 {
        padded_bin.push(0);
    }
    let total = 12 + 8 + padded_json.len() + 8 + padded_bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(padded_json.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&padded_json);
    out.extend_from_slice(&(padded_bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&padded_bin);
    out
}

fn spec(view_offset: u64, acc_offset: u64, stride: Option<u64>) -> String {
    let mut view = json!({"buffer": 0, "byteOffset": view_offset, "byteLength": 16});
    if let Some(stride) = stride {
        view["byteStride"] = json!(stride);
    }
    json!({
        "asset": {"version": "2.0"},
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "mode": 4}]}],
        "bufferViews": [view],
        "accessors": [{"bufferView": 0, "componentType": 5126, "count": 1,
                       "type": "VEC3", "byteOffset": acc_offset}],
    })
    .to_string()
}

#[test]
fn glb_rejects_short_stride_and_overflowing_offsets() {
    // byteStride=4 fits the span check but each VEC3 read needs 12 bytes.
    let short = glb(&spec(0, 0, Some(4)), &[0; 4]);
    assert!(read_glb(&short).is_err(), "short byteStride must be rejected");

    // Offsets wrapping in usize must not turn into a plausible in-bounds span.
    let wrap = glb(&spec(u64::MAX, 5, None), &[0; 16]);
    assert!(read_glb(&wrap).is_err(), "overflowing offsets must be rejected");
}
