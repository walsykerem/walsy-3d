use scripts_rs::compose::{defaults, sheet, PRESETS};

const REAL: [&str; 8] = [
    "apple", "banana", "grape", "koltuk", "orange", "pear", "sandalye", "sword",
];
const RETIRED: [&str; 3] = ["canta", "fener", "kule"];

#[test]
fn preset_list_names_only_rendered_objects() {
    assert_eq!(PRESETS, &REAL[..]);
    for name in RETIRED {
        assert!(!PRESETS.contains(&name), "retired preset still listed: {name}");
    }
}

#[test]
fn every_listed_preset_has_defaults_and_a_sheet() {
    for name in PRESETS {
        assert!(defaults(name).is_some(), "missing defaults: {name}");
        let (w, h, pixels) = sheet(name).unwrap_or_else(|e| panic!("missing sheet: {name}: {e}"));
        assert_eq!(pixels.len(), w * h, "bad sheet size: {name}");
        let again = sheet(name).unwrap_or_else(|e| panic!("sheet failed on retry: {name}: {e}"));
        assert_eq!((again.0, again.1, again.2), (w, h, pixels), "sheet changed: {name}");
    }
}

#[test]
fn retired_names_are_rejected_by_both_lookup_paths() {
    for name in RETIRED {
        assert!(defaults(name).is_none(), "retired defaults still accepted: {name}");
        let err = sheet(name).expect_err("retired sheet still accepted");
        assert!(
            err.contains(&format!("unknown sheet preset '{name}'")),
            "unexpected error: {err}"
        );
        for real in REAL {
            assert!(err.contains(real), "error omits {real}: {err}");
        }
        for other in RETIRED {
            if other == name {
                continue;
            }
            assert!(!err.contains(other), "error still names {other}: {err}");
        }
    }
}
