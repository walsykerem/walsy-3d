//! Regression: relayout (new stack) keeps the zoom anchor, and the shipped viewer keeps
//! its pointer-local wheel-zoom wiring. Behavioural zoom-anchor coverage lives in
//! rust/app/tests/global_t05_zoom_anchor.rs, which drives the shipped handler in Chrome.

use std::fs;
use std::path::Path;

fn html() -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/dancing-dog/dancing-dog.html");
    fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()))
}

#[test]
fn relayout_keeps_anchor_after_moving_stack() {
    // layout() rebuilds art but must preserve art-space cx/cy.
    let s = html();
    let layout = s
        .split("function layout(){")
        .nth(1)
        .expect("layout()")
        .split("\nfunction ")
        .next()
        .unwrap();
    assert!(
        !layout.contains("state.cx =") && !layout.contains("state.cy ="),
        "layout recentred the zoom anchor"
    );
}

#[test]
fn html_wires_anchor_and_keeps_exact_links() {
    let s = html();
    assert!(s.contains("state.cx = ax + (view.width / 2 - px) / k1;"));
    assert!(s.contains("state.cy = ay + (view.height / 2 - py) / k1;"));
    assert!(s.contains("state.zoom = clampN(state.zoom * Math.exp(-e.deltaY * 0.0015), 0.5, 8);"));
    assert_eq!(s.matches("state.cx = artW / 2;").count(), 2, "centre only in boot/restart");
    assert_eq!(s.matches("state.cy = artH / 2;").count(), 2, "centre only in boot/restart");
    assert!(!s.contains("state.cx = artW / 2;\n  state.cy = artH / 2;\n  resize();"), "layout must not recentre");
    assert!(s.contains("https://www.linkedin.com/in/kerem-urhan-225870436/"));
    assert!(s.contains("https://github.com/walsykerem/walsy-3d"));
}
