//! Variable-width Mangaka G-Pen, Maru-Pen, Brush-Ink, and Dry-Brush rasterizer (Step 4.1).
//!
//! Converts any polyline `[(x, y, pressure)]` into closed miter-clamped variable-width
//! ribbon polygons with deterministic bristle splitting and auto-pressure derivation
//! from segment normal vs scene light direction.

use crate::noise::{fbm_1d, hash_2d};
use crate::schema::NibPreset;
use tiny_skia::{FillRule, Mask, Paint, Path, PathBuilder, Pixmap, Transform};

const MITER_CLAMP: f32 = 2.5;
const MIN_SEG_LEN: f32 = 1e-3;

#[inline]
fn hash_u01(a: u32, b: u32, seed: u64) -> f32 {
    let h = hash_2d(a as i32, b as i32, seed);
    ((h >> 40) as u32) as f32 / ((1u32 << 24) as f32)
}

#[inline]
fn clean_polyline(pts: &[[f32; 3]], closed: bool) -> Vec<[f32; 3]> {
    let mut out: Vec<[f32; 3]> = Vec::with_capacity(pts.len());
    for &p in pts {
        if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
            continue;
        }
        if let Some(&prev) = out.last() {
            if (p[0] - prev[0]).hypot(p[1] - prev[1]) < MIN_SEG_LEN {
                continue;
            }
        }
        out.push(p);
    }
    if closed && out.len() >= 2 {
        let first = out[0];
        let last = out[out.len() - 1];
        if (first[0] - last[0]).hypot(first[1] - last[1]) < MIN_SEG_LEN {
            out.pop();
        }
    }
    out
}

/// Derives classic manga auto-pressure along a polyline: shadow-facing segments thicken
/// (`tangent normal dot light_dir`), acute corners swell subtly, and open ends taper.
pub fn derive_auto_pressure(
    pts: &[[f32; 2]],
    closed: bool,
    light_dir: [f32; 2],
) -> Vec<[f32; 3]> {
    let n = pts.len();
    if n == 0 {
        return Vec::new();
    }
    let l_len = light_dir[0].hypot(light_dir[1]).max(1e-4);
    let lx = light_dir[0] / l_len;
    let ly = light_dir[1] / l_len;

    let mut cum = vec![0.0f32; n];
    for i in 1..n {
        cum[i] = cum[i - 1] + (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1]);
    }
    let total = cum[n - 1].max(1e-4);

    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let prev = if i > 0 {
            pts[i - 1]
        } else if closed {
            pts[n - 1]
        } else {
            pts[i]
        };
        let next = if i + 1 < n {
            pts[i + 1]
        } else if closed {
            pts[0]
        } else {
            pts[i]
        };
        let tx = next[0] - prev[0];
        let ty = next[1] - prev[1];
        let tlen = tx.hypot(ty).max(1e-4);
        let nx = -ty / tlen;
        let ny = tx / tlen;
        // Shadow side (facing away from light) gets heavier line weight.
        let shadow_factor = (-(nx * lx + ny * ly) * 0.5 + 0.5).clamp(0.0, 1.0);
        let mut p = 0.62 + shadow_factor * 0.58;

        // Curvature / acute-corner ink pooling flare (+12% on sharp bends)
        if (i > 0 && i + 1 < n) || closed {
            let v1x = pts[i][0] - prev[0];
            let v1y = pts[i][1] - prev[1];
            let v2x = next[0] - pts[i][0];
            let v2y = next[1] - pts[i][1];
            let l1 = v1x.hypot(v1y);
            let l2 = v2x.hypot(v2y);
            if l1 > 1e-4 && l2 > 1e-4 {
                let cos_t = ((v1x * v2x + v1y * v2y) / (l1 * l2)).clamp(-1.0, 1.0);
                if cos_t < 0.25 {
                    p *= 1.12;
                }
            }
        }

        // Open stroke entry/exit taper
        if !closed {
            let u = (cum[i] / total).clamp(0.0, 1.0);
            let end_taper = (u / 0.14).min((1.0 - u) / 0.14).clamp(0.0, 1.0);
            let smooth = end_taper * end_taper * (3.0 - 2.0 * end_taper);
            p *= 0.22 + smooth * 0.78;
        }
        out.push([pts[i][0], pts[i][1], p.clamp(0.08, 1.8)]);
    }
    out
}

#[inline]
fn nib_width_scale(nib: NibPreset, u: f32, pressure: f32, closed: bool, seed: u64, idx: usize) -> f32 {
    let p = pressure.max(0.0);
    match nib {
        NibPreset::GPen => {
            let end_mul = if closed {
                1.0
            } else {
                let t = (u / 0.12).min((1.0 - u) / 0.12).clamp(0.0, 1.0);
                0.18 + t * t * (3.0 - 2.0 * t) * 0.82
            };
            (p * 1.12 * end_mul).clamp(0.10, 1.85)
        }
        NibPreset::MaruPen => {
            let end_mul = if closed {
                1.0
            } else {
                let t = (u / 0.18).min((1.0 - u) / 0.18).clamp(0.0, 1.0);
                0.08 + t * t * (3.0 - 2.0 * t) * 0.92
            };
            (p * 0.62 * end_mul).clamp(0.06, 0.95)
        }
        NibPreset::BrushInk => {
            let swell = 0.68 + 0.55 * (u * std::f32::consts::PI).sin().powf(0.8);
            let wobble = 1.0 + fbm_1d(idx as f32 * 0.27, 2, seed ^ 0x51A7) * 0.22;
            (p * swell * wobble * 1.35).clamp(0.18, 2.25)
        }
        NibPreset::DryBrush => {
            let end_mul = if closed {
                1.0
            } else {
                let t = (u / 0.14).min((1.0 - u) / 0.14).clamp(0.0, 1.0);
                0.24 + t * 0.76
            };
            (p * end_mul * 1.08).clamp(0.16, 1.85)
        }
    }
}

fn ribbon_from_samples(
    pts: &[[f32; 3]],
    half_widths: &[f32],
    closed: bool,
    normal_offset: f32,
) -> Option<Path> {
    let n = pts.len();
    if n < 2 {
        return None;
    }
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);

    for i in 0..n {
        let p = pts[i];
        let prev = if i > 0 {
            Some(pts[i - 1])
        } else if closed {
            Some(pts[n - 1])
        } else {
            None
        };
        let next = if i + 1 < n {
            Some(pts[i + 1])
        } else if closed {
            Some(pts[0])
        } else {
            None
        };

        let n0 = prev.map(|a| {
            let dx = p[0] - a[0];
            let dy = p[1] - a[1];
            let l = dx.hypot(dy).max(MIN_SEG_LEN);
            [-dy / l, dx / l]
        });
        let n1 = next.map(|b| {
            let dx = b[0] - p[0];
            let dy = b[1] - p[1];
            let l = dx.hypot(dy).max(MIN_SEG_LEN);
            [-dy / l, dx / l]
        });

        let (mut mx, mut my, mut miter_len) = match (n0, n1) {
            (Some(a), Some(b)) => {
                let sx = a[0] + b[0];
                let sy = a[1] + b[1];
                let sl = sx.hypot(sy);
                if sl < 1e-3 {
                    // 180-deg hairpin turn: fall back cleanly to segment normal clamped to MITER_CLAMP
                    (a[0], a[1], 1.0)
                } else {
                    let ux = sx / sl;
                    let uy = sy / sl;
                    let cos_half = (ux * a[0] + uy * a[1]).abs().max(0.1);
                    let ml = (1.0 / cos_half).min(MITER_CLAMP);
                    (ux, uy, ml)
                }
            }
            (Some(a), None) => (a[0], a[1], 1.0),
            (None, Some(b)) => (b[0], b[1], 1.0),
            (None, None) => (0.0, 1.0, 1.0),
        };
        if !mx.is_finite() || !my.is_finite() || !miter_len.is_finite() {
            mx = 0.0;
            my = 1.0;
            miter_len = 1.0;
        }

        let hw = half_widths[i].max(0.05) * miter_len;
        let off = normal_offset * miter_len;
        left.push([p[0] + mx * (off + hw), p[1] + my * (off + hw)]);
        right.push([p[0] + mx * (off - hw), p[1] + my * (off - hw)]);
    }

    let mut pb = PathBuilder::new();
    pb.move_to(left[0][0], left[0][1]);
    for pt in &left[1..] {
        pb.line_to(pt[0], pt[1]);
    }
    if closed {
        pb.close();
        pb.move_to(right[n - 1][0], right[n - 1][1]);
        for pt in right.iter().rev().skip(1) {
            pb.line_to(pt[0], pt[1]);
        }
        pb.close();
    } else {
        for pt in right.iter().rev() {
            pb.line_to(pt[0], pt[1]);
        }
        pb.close();
    }
    pb.finish()
}

/// Converts a polyline `[(x, y, pressure)]` into one or more closed variable-width ribbon `Path`s.
pub fn build_variable_ribbon(
    raw_pts: &[[f32; 3]],
    base_width: f32,
    nib: NibPreset,
    closed: bool,
    seed: u64,
) -> Vec<Path> {
    let pts = clean_polyline(raw_pts, closed);
    let n = pts.len();
    if n < 2 || !base_width.is_finite() || base_width <= 0.0 {
        return Vec::new();
    }

    let mut cum = vec![0.0f32; n];
    for i in 1..n {
        cum[i] = cum[i - 1] + (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1]);
    }
    let total = cum[n - 1].max(1e-4);

    let half_widths: Vec<f32> = pts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let u = (cum[i] / total).clamp(0.0, 1.0);
            base_width * 0.5 * nib_width_scale(nib, u, p[2], closed, seed, i)
        })
        .collect();

    if nib != NibPreset::DryBrush {
        return ribbon_from_samples(&pts, &half_widths, closed, 0.0)
            .into_iter()
            .collect();
    }

    // DryBrush: central tapered core + 4 deterministic split bristle sub-ribbons with gaps
    let mut paths = Vec::new();
    let core_hw: Vec<f32> = half_widths.iter().map(|hw| hw * 0.56).collect();
    if let Some(core) = ribbon_from_samples(&pts, &core_hw, closed, 0.0) {
        paths.push(core);
    }
    let offsets = [-0.72f32, -0.34, 0.36, 0.74];
    for (bi, &off_mul) in offsets.iter().enumerate() {
        let mut run_pts: Vec<[f32; 3]> = Vec::new();
        let mut run_hw: Vec<f32> = Vec::new();
        let mut flush = |rp: &mut Vec<[f32; 3]>, rh: &mut Vec<f32>| {
            if rp.len() >= 2 {
                let avg_off = base_width * 0.5 * off_mul;
                if let Some(p) = ribbon_from_samples(rp, rh, false, avg_off) {
                    paths.push(p);
                }
            }
            rp.clear();
            rh.clear();
        };
        for i in 0..n {
            let keep = hash_u01(i as u32, bi as u32 + 11, seed) > 0.24 || (i % 5 == 0);
            if keep {
                run_pts.push(pts[i]);
                run_hw.push((half_widths[i] * 0.22).max(0.35));
            } else {
                flush(&mut run_pts, &mut run_hw);
            }
        }
        flush(&mut run_pts, &mut run_hw);
    }
    paths
}

/// Strokes a `tiny_skia::Path` using a variable-width Mangaka `NibPreset`.
#[allow(clippy::too_many_arguments)]
pub fn draw_nib_stroke(
    pixmap: &mut Pixmap,
    path: &Path,
    paint: &Paint<'_>,
    base_width: f32,
    nib: NibPreset,
    seed: u64,
    draw_xf: Transform,
    mask: Option<&Mask>,
) {
    const LIGHT_DIR: [f32; 2] = [-0.65, -0.76];
    let polys = crate::vector::flatten_path_to_polylines(path);
    for (pi, (pts, closed)) in polys.into_iter().enumerate() {
        let pressurized = derive_auto_pressure(&pts, closed, LIGHT_DIR);
        let ribbons = build_variable_ribbon(
            &pressurized,
            base_width,
            nib,
            closed,
            seed.wrapping_add(pi as u64 * 97),
        );
        for rb in &ribbons {
            pixmap.fill_path(rb, paint, FillRule::Winding, draw_xf, mask);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variable_ribbon_handles_zero_length_segments_and_hairpin_miter_clamp() {
        // Includes duplicate zero-length vertices and a sharp 179-degree hairpin turn
        let pts = vec![
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [100.0, 0.0, 1.2],
            [100.0, 0.0, 1.2],
            [0.0, 1.0, 0.8],
        ];
        for nib in [
            NibPreset::GPen,
            NibPreset::MaruPen,
            NibPreset::BrushInk,
            NibPreset::DryBrush,
        ] {
            let paths = build_variable_ribbon(&pts, 12.0, nib, false, 42);
            assert!(!paths.is_empty(), "expected ribbon path for {:?}", nib);
            for p in &paths {
                let b = p.bounds();
                assert!(b.left().is_finite() && b.right().is_finite());
                assert!(b.top().is_finite() && b.bottom().is_finite());
                assert!(
                    b.width() < 160.0 && b.height() < 80.0,
                    "miter clamp failed for {:?}: {:?}",
                    nib,
                    b
                );
            }
        }
    }

    #[test]
    fn dry_brush_gaps_are_deterministic_across_calls() {
        let pts: Vec<[f32; 3]> = (0..24)
            .map(|i| [i as f32 * 14.0, (i as f32 * 0.35).sin() * 25.0, 1.0])
            .collect();
        let a = build_variable_ribbon(&pts, 10.0, NibPreset::DryBrush, false, 99);
        let b = build_variable_ribbon(&pts, 10.0, NibPreset::DryBrush, false, 99);
        assert_eq!(a.len(), b.len());
        assert!(a.len() > 1, "DryBrush should split into multiple bristle sub-ribbons");
        for (pa, pb) in a.iter().zip(b.iter()) {
            assert_eq!(pa.points().len(), pb.points().len());
        }
    }
}
