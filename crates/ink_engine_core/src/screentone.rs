//! Manga halftone screentones, gradient tone fades, procedural cross-hatching,
//! sand-noise stipple grain, and analog paper-tooth overlay (Step 4.2).
//!
//! All patterns are 100% pure-CPU deterministic functions clipped strictly inside
//! the target path's `tiny_skia::Mask`.

use crate::noise::{fbm_1d, hash_2d};
use crate::schema::{ScreentoneKind, Theme};
use std::f32::consts::PI;
use tiny_skia::{Color, Mask, Paint, PathBuilder, Pixmap, Stroke, Transform};

#[inline]
fn hash_u01(x: i32, y: i32, seed: u64) -> f32 {
    let h = hash_2d(x, y, seed);
    ((h >> 40) as u32) as f32 / ((1u32 << 24) as f32)
}

#[inline]
fn premul_blend_px(dst: &mut [u8], col: Color, cov: f32) {
    let sa = (col.alpha() * cov).clamp(0.0, 1.0);
    if sa <= 1e-4 {
        return;
    }
    let inv = 1.0 - sa;
    let sr = col.red() * sa;
    let sg = col.green() * sa;
    let sb = col.blue() * sa;
    let dr = dst[0] as f32 / 255.0;
    let dg = dst[1] as f32 / 255.0;
    let db = dst[2] as f32 / 255.0;
    let da = dst[3] as f32 / 255.0;
    dst[0] = ((sr + dr * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
    dst[1] = ((sg + dg * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
    dst[2] = ((sb + db * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
    dst[3] = ((sa + da * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
}

/// Converts LPI (lines per inch at a 1080p-equivalent manga page) into pixel lattice pitch.
#[inline]
pub fn lpi_to_pitch_px(lpi: f32, canvas_min_dim: f32) -> f32 {
    let scale = (canvas_min_dim / 1080.0).max(0.25);
    (680.0 / lpi.clamp(10.0, 180.0) * scale).clamp(4.0, 48.0)
}

/// Evaluates anti-aliased halftone dot coverage in `[0.0, 1.0]` at canvas pixel `(x, y)`.
#[inline]
pub fn halftone_dot_coverage(
    x: f32,
    y: f32,
    pitch: f32,
    angle_deg: f32,
    density: f32,
) -> f32 {
    let d = density.clamp(0.0, 1.0);
    if d <= 1e-4 {
        return 0.0;
    }
    if d >= 0.995 {
        return 1.0;
    }
    let (sn, cs) = angle_deg.to_radians().sin_cos();
    let u = (x * cs + y * sn) / pitch;
    let v = (-x * sn + y * cs) / pitch;
    let fu = u - u.floor() - 0.5;
    let fv = v - v.floor() - 0.5;
    let dist = (fu * fu + fv * fv).sqrt() * pitch;
    let radius = pitch * (d / PI).sqrt();
    // 1.15px smooth anti-aliased dot edge
    ((radius + 0.65 - dist) / 1.30).clamp(0.0, 1.0)
}

/// Renders a clipped `ScreentoneKind` inside `mask` onto `pixmap`.
pub fn draw_screentone_masked(
    pixmap: &mut Pixmap,
    mask: &Mask,
    kind: &ScreentoneKind,
    draw_xf: Transform,
) {
    let w = pixmap.width();
    let h = pixmap.height();
    let wf = w as usize;
    let mdata = mask.data();
    let min_dim = w.min(h) as f32;

    match kind {
        ScreentoneKind::HalftoneDot {
            lpi,
            angle_deg,
            density,
            color,
        } => {
            let col = crate::vector::resolve_paint_color(color)
                .unwrap_or_else(|_| Color::from_rgba8(10, 10, 13, 255));
            let pitch = lpi_to_pitch_px(*lpi, min_dim);
            let dst = pixmap.data_mut();
            for y in 0..h {
                let yf = y as f32;
                let row = y as usize * wf;
                for x in 0..w {
                    let ma = mdata[row + x as usize] as f32 / 255.0;
                    if ma <= 1e-3 {
                        continue;
                    }
                    let cov = halftone_dot_coverage(x as f32, yf, pitch, *angle_deg, *density);
                    if cov > 1e-3 {
                        let idx = (row + x as usize) * 4;
                        premul_blend_px(&mut dst[idx..idx + 4], col, cov * ma);
                    }
                }
            }
        }
        ScreentoneKind::GradientTone {
            from,
            to,
            start_density,
            end_density,
            lpi,
            angle_deg,
            color,
        } => {
            let col = crate::vector::resolve_paint_color(color)
                .unwrap_or_else(|_| Color::from_rgba8(10, 10, 13, 255));
            let mut p0 = tiny_skia::Point::from_xy(from[0], from[1]);
            let mut p1 = tiny_skia::Point::from_xy(to[0], to[1]);
            draw_xf.map_point(&mut p0);
            draw_xf.map_point(&mut p1);
            let dx = p1.x - p0.x;
            let dy = p1.y - p0.y;
            let inv_len2 = 1.0 / (dx * dx + dy * dy).max(1.0);
            let pitch = lpi_to_pitch_px(*lpi, min_dim);
            let dst = pixmap.data_mut();
            for y in 0..h {
                let yf = y as f32;
                let row = y as usize * wf;
                for x in 0..w {
                    let ma = mdata[row + x as usize] as f32 / 255.0;
                    if ma <= 1e-3 {
                        continue;
                    }
                    let xf = x as f32;
                    let u = (((xf - p0.x) * dx + (yf - p0.y) * dy) * inv_len2).clamp(0.0, 1.0);
                    let d = start_density + (end_density - start_density) * u;
                    let cov = halftone_dot_coverage(xf, yf, pitch, *angle_deg, d);
                    if cov > 1e-3 {
                        let idx = (row + x as usize) * 4;
                        premul_blend_px(&mut dst[idx..idx + 4], col, cov * ma);
                    }
                }
            }
        }
        ScreentoneKind::CrossHatch {
            angle_a,
            angle_b,
            spacing,
            wobble,
            color,
        } => {
            let col = crate::vector::resolve_paint_color(color)
                .unwrap_or_else(|_| Color::from_rgba8(10, 10, 13, 255));
            let sp = spacing.clamp(3.0, 64.0);
            let mut paint = Paint::default();
            paint.set_color(col);
            paint.anti_alias = true;
            let stroke = Stroke {
                width: (sp * 0.17).clamp(0.9, 3.0),
                ..Stroke::default()
            };
            let diag = (w as f32).hypot(h as f32);
            let cx = w as f32 * 0.5;
            let cy = h as f32 * 0.5;
            let draw_set = |pm: &mut Pixmap, ang_deg: f32, seed: u64| {
                let (sn, cs) = ang_deg.to_radians().sin_cos();
                let nx = -sn;
                let ny = cs;
                let count = (diag / sp).ceil() as i32;
                let mut pb = PathBuilder::new();
                for k in -count..=count {
                    let off = k as f32 * sp;
                    let segs = 10usize;
                    let mut drawing = false;
                    for si in 0..=segs {
                        let t_s = (si as f32 / segs as f32 - 0.5) * diag * 1.1;
                        let wob = fbm_1d(t_s * 0.015 + k as f32 * 3.1, 2, seed) * sp * wobble;
                        // Slight organic ink breaks on high wobble
                        let break_skip = *wobble > 0.2
                            && hash_u01(k + 500, si as i32 + 100, seed ^ 0xBEEF) < 0.08 * wobble.min(1.0);
                        let px = cx + cs * t_s + nx * (off + wob);
                        let py = cy + sn * t_s + ny * (off + wob);
                        if break_skip {
                            drawing = false;
                        } else if !drawing {
                            pb.move_to(px, py);
                            drawing = true;
                        } else {
                            pb.line_to(px, py);
                        }
                    }
                }
                if let Some(p) = pb.finish() {
                    pm.stroke_path(&p, &paint, &stroke, Transform::identity(), Some(mask));
                }
            };
            draw_set(pixmap, *angle_a, 0x41C7);
            if let Some(ab) = angle_b {
                draw_set(pixmap, *ab, 0x9E21);
            }
        }
        ScreentoneKind::SandNoiseTone {
            density,
            grain_size,
            color,
            seed,
        } => {
            let col = crate::vector::resolve_paint_color(color)
                .unwrap_or_else(|_| Color::from_rgba8(10, 10, 13, 255));
            let d = density.clamp(0.0, 1.0);
            if d <= 1e-4 {
                return;
            }
            let gs = grain_size.round().clamp(1.0, 8.0) as i32;
            let dst = pixmap.data_mut();
            for y in 0..h {
                let gy = y as i32 / gs;
                let row = y as usize * wf;
                for x in 0..w {
                    let ma = mdata[row + x as usize] as f32 / 255.0;
                    if ma <= 1e-3 {
                        continue;
                    }
                    let gx = x as i32 / gs;
                    if hash_u01(gx, gy, *seed ^ 0xD15EA5E) < d {
                        let idx = (row + x as usize) * 4;
                        premul_blend_px(&mut dst[idx..idx + 4], col, ma * 0.92);
                    }
                }
            }
        }
    }
}

/// Applies subtle deterministic warm monochrome analog fiber tooth (`Multiply` ~5% in `MangaBw`).
pub fn apply_paper_tooth(pixmap: &mut Pixmap, theme: Theme) {
    let strength = match theme {
        Theme::MangaBw => 0.055f32,
        _ => return,
    };
    let w = pixmap.width();
    let h = pixmap.height();
    let data = pixmap.data_mut();
    for y in 0..h {
        let row = (y * w * 4) as usize;
        let fy = (y as i32) & 255;
        for x in 0..w {
            let fx = (x as i32) & 255;
            let n = hash_u01(fx, fy, 0xCAFE_BABE) - 0.5;
            let fiber = hash_u01(fx / 4, fy, 0x7711_3344) - 0.5;
            let mul = (1.0 + (n * 0.7 + fiber * 0.3) * strength * 2.0).clamp(0.85, 1.05);
            let idx = row + (x * 4) as usize;
            data[idx] = ((data[idx] as f32 * mul).clamp(0.0, 255.0)).round() as u8;
            data[idx + 1] = ((data[idx + 1] as f32 * mul).clamp(0.0, 255.0)).round() as u8;
            data[idx + 2] = ((data[idx + 2] as f32 * mul).clamp(0.0, 255.0)).round() as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halftone_density_zero_is_empty_and_one_is_full() {
        assert_eq!(halftone_dot_coverage(13.0, 17.0, 10.0, 45.0, 0.0), 0.0);
        assert_eq!(halftone_dot_coverage(13.0, 17.0, 10.0, 45.0, 1.0), 1.0);
        let mid = halftone_dot_coverage(10.0, 10.0, 10.0, 0.0, 0.45);
        assert!(mid >= 0.0 && mid <= 1.0);
    }

    #[test]
    fn halftone_lattice_is_periodic() {
        let pitch = 12.0;
        let a = halftone_dot_coverage(3.2, 5.7, pitch, 0.0, 0.35);
        let b = halftone_dot_coverage(3.2 + pitch * 4.0, 5.7 + pitch * 3.0, pitch, 0.0, 0.35);
        assert!((a - b).abs() < 1e-4, "expected periodic lattice: {} vs {}", a, b);
    }
}
