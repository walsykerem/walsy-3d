//! The rasteriser must paint every pixel a voxel projects to. Inverse canvas->slice
//! sampling dropped voxels once |cos| or |sin| shrank, which turned slices into thin
//! slabs with holes near edge-on angles. The layout maths is mirrored from
//! `paint_stack` on purpose: if that layout moves, this guard must be updated too.

use scripts_rs::engine::render_stack_image;
use serde_json::Value;

fn solid_box(n: usize, h: usize, w: usize) -> Value {
    let px = serde_json::json!([200, 60, 60, 255]);
    Value::Array(
        (0..n)
            .map(|_| {
                Value::Array(
                    (0..h)
                        .map(|_| Value::Array(vec![px.clone(); w]))
                        .collect(),
                )
            })
            .collect(),
    )
}

#[test]
fn every_projected_voxel_pixel_is_painted_at_any_angle() {
    let (n, h, w) = (6usize, 8usize, 12usize);
    let (squash, spacing) = (0.75f64, 1.5f64);
    let vol = solid_box(n, h, w);

    let diag = (w as f64).hypot(h as f64).ceil() + 8.0;
    let lift = ((n - 1) as f64 * spacing).ceil().max(0.0);
    let canvas_h = (diag * squash).ceil() + lift + 16.0;
    let canvas_w = diag + 12.0;
    let centre_x = (canvas_w as i64 / 2) as f64;
    let base_y = canvas_h - (diag * squash / 2.0).ceil() - 6.0;
    let eps = 1e-6;

    for angle in [
        0.0, 15.0, 30.0, 45.0, 60.0, 75.0, 85.0, 89.0, 90.0, 91.0, 105.0, 135.0, 180.0, 225.0,
        270.0, 315.0,
    ] {
        let img = render_stack_image(vol.clone(), angle, squash, spacing, false, false)
            .unwrap_or_else(|e| panic!("angle {angle}: {e}"));
        let rows = img.as_array().expect("rows");
        assert_eq!(rows.len() as f64, canvas_h, "angle {angle}: canvas height");
        assert_eq!(
            rows[0].as_array().expect("cells").len() as f64,
            canvas_w,
            "angle {angle}: canvas width"
        );

        let (cosine, sine) = (angle.to_radians().cos(), angle.to_radians().sin());
        let ex = (cosine.abs() + sine.abs()) * 0.5;
        let ey = (cosine.abs() + sine.abs()) * squash * 0.5;
        let (mut expected, mut missed) = (0usize, 0usize);
        for z in 0..n {
            for sy in 0..h {
                for sx in 0..w {
                    let u = sx as f64 + 0.5 - w as f64 / 2.0;
                    let v = sy as f64 + 0.5 - h as f64 / 2.0;
                    let cx = centre_x + u * cosine - v * sine;
                    let cy = base_y + (u * sine + v * cosine) * squash - z as f64 * spacing;
                    let mut x0 = (cx - ex - eps).ceil().max(0.0) as i64;
                    let mut x1 = ((cx + ex - eps).ceil() as i64 - 1).min(canvas_w as i64 - 1);
                    let mut y0 = (cy - ey - eps).ceil().max(0.0) as i64;
                    let mut y1 = ((cy + ey - eps).ceil() as i64 - 1).min(canvas_h as i64 - 1);
                    if x1 < x0 {
                        x0 = (cx.floor() as i64).clamp(0, canvas_w as i64 - 1);
                        x1 = x0;
                    }
                    if y1 < y0 {
                        y0 = (cy.floor() as i64).clamp(0, canvas_h as i64 - 1);
                        y1 = y0;
                    }
                    for py in y0..=y1 {
                        for px in x0..=x1 {
                            expected += 1;
                            let cell = &rows[py as usize][px as usize];
                            if cell[3].as_u64().unwrap_or(0) == 0 {
                                missed += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(expected > 0, "angle {angle}: nothing projected");
        assert_eq!(
            missed, 0,
            "angle {angle}: {missed} of {expected} projected voxel pixels were left unpainted"
        );
    }
}
