//! Seven-frame turntable sheet: one yaw step per frame, same baseline.

use serde_json::Value;

pub fn turntable(volume: &Value, out_path: &str) -> Result<(), String> {
    crate::engine::frames_sheet(volume, 7, &Value::String(out_path.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn width(path: &std::path::Path) -> u32 {
        let bytes = std::fs::read(path).unwrap();
        u32::from_be_bytes(bytes[16..20].try_into().unwrap())
    }

    #[test]
    fn turntable_lays_seven_cells_side_by_side() {
        let dir = std::env::temp_dir().join(format!("walsy-frames-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let volume = json!([
            [[[255, 0, 0, 255], [0, 255, 0, 255]]],
            [[[0, 0, 255, 255], [255, 255, 0, 255]]],
        ]);
        let seven = dir.join("seven.png");
        turntable(&volume, &seven.to_string_lossy()).unwrap();
        let single = dir.join("single.png");
        crate::engine::frames_sheet(&volume, 1, &json!(single.to_string_lossy())).unwrap();
        assert_eq!(width(&seven), width(&single) * 7);
        let _ = std::fs::remove_file(seven);
        let _ = std::fs::remove_file(single);
    }
}
