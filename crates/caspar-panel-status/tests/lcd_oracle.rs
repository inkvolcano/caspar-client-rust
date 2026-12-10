//! `lcd::qt_number` against real `QLCDNumber` pictures (work item 429).
//!
//! `oracle/lcd/build.sh` draws every case of `golden/lcd/cases.txt` with Qt's
//! own `QLCDNumber` (Flat, no frame, as the Clock and Duration panels set it
//! up) and keeps its coverage as a grey PNG. This test draws the same case
//! with the port, fills egui's triangles on the CPU at the case's scale, and
//! compares the coverage pixel by pixel.
//!
//! Qt and egui anti-alias edges differently (Qt's rasteriser computes exact
//! coverage; egui feathers a one-pixel band), so slanted segment ends differ
//! by a little in many pixels. What must not happen is a pixel that is clearly
//! lit in one and clearly dark in the other: a segment in the wrong place, of
//! the wrong length or thickness, or a digit in the wrong cell.

use std::path::PathBuf;

use caspar_panel_status::lcd;
use egui::{epaint, pos2, vec2, Color32, Rect};

fn golden() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/lcd")
}

struct Case {
    width: f32,
    height: f32,
    digits: usize,
    scale: f32,
    text: String,
}

fn cases() -> Vec<Case> {
    let text = std::fs::read_to_string(golden().join("cases.txt")).expect("cases.txt");
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|line| {
            let mut parts = line.splitn(5, ' ');
            let mut next = || parts.next().unwrap_or("").to_string();
            Case {
                width: next().parse().unwrap(),
                height: next().parse().unwrap(),
                digits: next().parse().unwrap(),
                scale: next().parse().unwrap(),
                text: next(),
            }
        })
        .collect()
}

/// The port's coverage for `case`: 0-255 per physical pixel.
fn render(case: &Case, size: (u32, u32)) -> Vec<u8> {
    let ctx = egui::Context::default();
    ctx.set_pixels_per_point(case.scale);
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            pos2(0.0, 0.0),
            vec2(case.width + 10.0, case.height + 10.0),
        )),
        ..Default::default()
    };
    // The first frame takes the scale; the second is drawn at it.
    let mut output = ctx.run_ui(input.clone(), |_| {});
    output.textures_delta.clear();
    let mut output = ctx.run_ui(input, |ui| {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(case.width, case.height));
        let painter = ui.painter_at(rect);
        lcd::qt_number(&painter, rect, &case.text, case.digits, Color32::WHITE);
    });
    assert_eq!(ctx.pixels_per_point(), case.scale);
    output.textures_delta.clear();
    let primitives = ctx.tessellate(output.shapes, case.scale);
    let (w, h) = size;
    let mut alpha = vec![0f32; (w * h) as usize];
    for primitive in primitives {
        let epaint::Primitive::Mesh(mesh) = primitive.primitive else {
            continue;
        };
        for tri in mesh.indices.as_chunks::<3>().0 {
            let v = [
                mesh.vertices[tri[0] as usize],
                mesh.vertices[tri[1] as usize],
                mesh.vertices[tri[2] as usize],
            ];
            fill_triangle(&mut alpha, w, h, case.scale, v);
        }
    }
    alpha
        .into_iter()
        .map(|a| (a.clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect()
}

/// Fills one triangle at pixel centres, interpolating the vertices' alpha
/// (the colour is white, premultiplied), blended "over" what is there.
fn fill_triangle(alpha: &mut [f32], w: u32, h: u32, scale: f32, v: [epaint::Vertex; 3]) {
    let p: Vec<(f32, f32)> = v
        .iter()
        .map(|v| (v.pos.x * scale, v.pos.y * scale))
        .collect();
    let a: Vec<f32> = v.iter().map(|v| f32::from(v.color.a()) / 255.0).collect();
    let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
    if area.abs() < 1e-6 {
        return;
    }
    let min_x = p
        .iter()
        .map(|p| p.0)
        .fold(f32::MAX, f32::min)
        .floor()
        .max(0.0) as u32;
    let max_x = (p.iter().map(|p| p.0).fold(f32::MIN, f32::max).ceil() as u32).min(w);
    let min_y = p
        .iter()
        .map(|p| p.1)
        .fold(f32::MAX, f32::min)
        .floor()
        .max(0.0) as u32;
    let max_y = (p.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil() as u32).min(h);
    let edge = |a: (f32, f32), b: (f32, f32), x: f32, y: f32| {
        (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0)
    };
    for y in min_y..max_y {
        for x in min_x..max_x {
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            let w0 = edge(p[1], p[2], cx, cy) / area;
            let w1 = edge(p[2], p[0], cx, cy) / area;
            let w2 = edge(p[0], p[1], cx, cy) / area;
            // Half-open on one side so shared edges are filled once.
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 || (w0 == 0.0 && w1 == 0.0) {
                continue;
            }
            let src = (w0 * a[0] + w1 * a[1] + w2 * a[2]).clamp(0.0, 1.0);
            let dst = &mut alpha[(y * w + x) as usize];
            *dst = src + *dst * (1.0 - src);
        }
    }
}

#[test]
fn digits_are_drawn_where_and_as_qlcdnumber_draws_them() {
    let mut failures = Vec::new();
    let mut report = Vec::new();
    for (index, case) in cases().iter().enumerate() {
        let qt = image::open(golden().join(format!("{index:03}.png")))
            .expect("golden picture")
            .to_luma8();
        let size = qt.dimensions();
        let ours = render(case, size);
        let mut far = 0;
        let mut total = 0u64;
        for (q, r) in qt.as_raw().iter().zip(&ours) {
            let d = (i32::from(*q) - i32::from(*r)).unsigned_abs();
            total += u64::from(d);
            // Lit in one, dark in the other (an acute corner's feathering
            // reaches about 170).
            if d > 192 {
                far += 1;
            }
        }
        let lit = qt.as_raw().iter().filter(|a| **a > 0).count().max(1);
        let line = format!(
            "{index:03} {}x{} {} @{} {:?}: {far} far, mean diff over lit {:.1}",
            case.width,
            case.height,
            case.digits,
            case.scale,
            case.text,
            total as f64 / lit as f64
        );
        report.push(line.clone());
        // The edges' anti-aliasing differs a little along every segment.
        if far > 0 || total as f64 / lit as f64 > 8.0 {
            failures.push(line);
        }
        if std::env::var_os("LCD_ORACLE_DUMP").is_some() {
            let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("lcd");
            std::fs::create_dir_all(&dir).unwrap();
            image::GrayImage::from_raw(size.0, size.1, ours)
                .unwrap()
                .save(dir.join(format!("{index:03}.png")))
                .unwrap();
        }
    }
    if std::env::var_os("LCD_ORACLE_REPORT").is_some() {
        println!("{}", report.join("\n"));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
