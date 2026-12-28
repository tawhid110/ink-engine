//! Multi-scene transition compositors (Step 1.3).
//!
//! All 8 transitions (`HardCut`, `Crossfade`, `FlashWhite`, `FlashBlack`,
//! `WhipPan`, `IrisWipe`, `DiagonalSlashWipe`, `ZoomThrough`) are pure
//! deterministic pixel functions of `(a, b, progress, spec)` with strict
//! byte-identity at `progress == 0.0` (Shot A) and `progress == 1.0` (Shot B).

use crate::schema::TransitionSpec;
use crate::subtitles::parse_subtitle_color;
use std::f32::consts::PI;
use tiny_skia::Pixmap;

#[inline]
fn smoothstep(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[inline]
fn resolve_point(pt: [f32; 2], w: f32, h: f32) -> (f32, f32) {
    if (0.0..=1.0).contains(&pt[0]) && (0.0..=1.0).contains(&pt[1]) {
        (pt[0] * w, pt[1] * h)
    } else {
        (pt[0], pt[1])
    }
}

/// Bilinear premultiplied RGBA sample with edge clamping.
#[inline]
fn sample_bilinear(src: &[u8], w: i32, h: i32, x: f32, y: f32) -> [f32; 4] {
    let cx = x.clamp(0.0, (w - 1) as f32);
    let cy = y.clamp(0.0, (h - 1) as f32);
    let x0 = cx.floor() as i32;
    let y0 = cy.floor() as i32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = cx - x0 as f32;
    let fy = cy - y0 as f32;

    let idx00 = ((y0 * w + x0) * 4) as usize;
    let idx10 = ((y0 * w + x1) * 4) as usize;
    let idx01 = ((y1 * w + x0) * 4) as usize;
    let idx11 = ((y1 * w + x1) * 4) as usize;

    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;

    [
        src[idx00] as f32 * w00
            + src[idx10] as f32 * w10
            + src[idx01] as f32 * w01
            + src[idx11] as f32 * w11,
        src[idx00 + 1] as f32 * w00
            + src[idx10 + 1] as f32 * w10
            + src[idx01 + 1] as f32 * w01
            + src[idx11 + 1] as f32 * w11,
        src[idx00 + 2] as f32 * w00
            + src[idx10 + 2] as f32 * w10
            + src[idx01 + 2] as f32 * w01
            + src[idx11 + 2] as f32 * w11,
        src[idx00 + 3] as f32 * w00
            + src[idx10 + 3] as f32 * w10
            + src[idx01 + 3] as f32 * w01
            + src[idx11 + 3] as f32 * w11,
    ]
}

#[inline]
fn sample_nearest_clamped(src: &[u8], w: i32, h: i32, x: f32, y: f32) -> [f32; 4] {
    let xi = x.round().clamp(0.0, (w - 1) as f32) as i32;
    let yi = y.round().clamp(0.0, (h - 1) as f32) as i32;
    let idx = ((yi * w + xi) * 4) as usize;
    [
        src[idx] as f32,
        src[idx + 1] as f32,
        src[idx + 2] as f32,
        src[idx + 3] as f32,
    ]
}

#[inline]
fn sample_whip_blur(src: &[u8], w: i32, h: i32, x: f32, y: f32, dx: f32, dy: f32, blur_r: f32) -> [f32; 4] {
    if blur_r < 0.75 {
        return sample_nearest_clamped(src, w, h, x, y);
    }
    const OFFSETS: [f32; 11] = [-1.0, -0.8, -0.6, -0.4, -0.2, 0.0, 0.2, 0.4, 0.6, 0.8, 1.0];
    const WEIGHTS: [f32; 11] = [0.03, 0.05, 0.08, 0.11, 0.15, 0.16, 0.15, 0.11, 0.08, 0.05, 0.03];
    let mut acc = [0.0f32; 4];
    for i in 0..11 {
        let sx = x + dx * blur_r * OFFSETS[i];
        let sy = y + dy * blur_r * OFFSETS[i];
        let c = sample_nearest_clamped(src, w, h, sx, sy);
        let wt = WEIGHTS[i];
        acc[0] += c[0] * wt;
        acc[1] += c[1] * wt;
        acc[2] += c[2] * wt;
        acc[3] += c[3] * wt;
    }
    acc
}

#[inline]
fn write_px(dst: &mut [u8], r: f32, g: f32, b: f32, a: f32) {
    dst[0] = r.round().clamp(0.0, 255.0) as u8;
    dst[1] = g.round().clamp(0.0, 255.0) as u8;
    dst[2] = b.round().clamp(0.0, 255.0) as u8;
    dst[3] = a.round().clamp(0.0, 255.0) as u8;
}

/// Composites Shot `a` into Shot `b` at normalized `progress` in `[0.0, 1.0]` into `out`.
///
/// Guarantees exact byte-identity with `a` at `progress <= 0.0` and with `b` at `progress >= 1.0`.
pub fn composite(a: &Pixmap, b: &Pixmap, out: &mut Pixmap, progress: f32, spec: &TransitionSpec) {
    let w = out.width();
    let h = out.height();
    debug_assert_eq!(a.width(), w);
    debug_assert_eq!(a.height(), h);
    debug_assert_eq!(b.width(), w);
    debug_assert_eq!(b.height(), h);

    if progress <= 0.0 {
        out.data_mut().copy_from_slice(a.data());
        return;
    }
    if progress >= 1.0 {
        out.data_mut().copy_from_slice(b.data());
        return;
    }

    let p = progress.clamp(0.0, 1.0);
    let s = smoothstep(p);
    let da = a.data();
    let db = b.data();
    let dst = out.data_mut();
    let wf = w as f32;
    let hf = h as f32;
    let wi = w as i32;
    let hi = h as i32;

    match spec {
        TransitionSpec::HardCut => {
            if p < 0.5 {
                dst.copy_from_slice(da);
            } else {
                dst.copy_from_slice(db);
            }
        }
        TransitionSpec::Crossfade { .. } => {
            let inv = 1.0 - s;
            for ((pa, pb), pd) in da
                .chunks_exact(4)
                .zip(db.chunks_exact(4))
                .zip(dst.chunks_exact_mut(4))
            {
                write_px(
                    pd,
                    pa[0] as f32 * inv + pb[0] as f32 * s,
                    pa[1] as f32 * inv + pb[1] as f32 * s,
                    pa[2] as f32 * inv + pb[2] as f32 * s,
                    pa[3] as f32 * inv + pb[3] as f32 * s,
                );
            }
        }
        TransitionSpec::FlashWhite { .. } => {
            if p < 0.5 {
                let u = smoothstep(p * 2.0);
                let inv = 1.0 - u;
                for (pa, pd) in da.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
                    write_px(
                        pd,
                        pa[0] as f32 * inv + 255.0 * u,
                        pa[1] as f32 * inv + 255.0 * u,
                        pa[2] as f32 * inv + 255.0 * u,
                        pa[3] as f32 * inv + 255.0 * u,
                    );
                }
            } else {
                let u = smoothstep((p - 0.5) * 2.0);
                let inv = 1.0 - u;
                for (pb, pd) in db.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
                    write_px(
                        pd,
                        255.0 * inv + pb[0] as f32 * u,
                        255.0 * inv + pb[1] as f32 * u,
                        255.0 * inv + pb[2] as f32 * u,
                        255.0 * inv + pb[3] as f32 * u,
                    );
                }
            }
        }
        TransitionSpec::FlashBlack { .. } => {
            if p < 0.5 {
                let u = smoothstep(p * 2.0);
                let inv = 1.0 - u;
                for (pa, pd) in da.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
                    write_px(
                        pd,
                        pa[0] as f32 * inv,
                        pa[1] as f32 * inv,
                        pa[2] as f32 * inv,
                        pa[3] as f32 * inv + 255.0 * u,
                    );
                }
            } else {
                let u = smoothstep((p - 0.5) * 2.0);
                let inv = 1.0 - u;
                for (pb, pd) in db.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
                    write_px(
                        pd,
                        pb[0] as f32 * u,
                        pb[1] as f32 * u,
                        pb[2] as f32 * u,
                        255.0 * inv + pb[3] as f32 * u,
                    );
                }
            }
        }
        TransitionSpec::WhipPan { dir, .. } => {
            let len = dir[0].hypot(dir[1]);
            let (dx, dy) = if len > 1e-4 {
                (dir[0] / len, dir[1] / len)
            } else {
                (1.0, 0.0)
            };
            let travel = dx.abs() * wf + dy.abs() * hf;
            let shift_a = s * travel;
            let shift_b = (s - 1.0) * travel;
            let blur_r = (p * PI).sin() * 0.028 * wf.max(hf);

            // Partition plane along `dir` where A exits and B enters seamlessly
            let corners = [
                0.0f32,
                dx * wf,
                dy * hf,
                dx * wf + dy * hf,
            ];
            let min_c = corners.iter().copied().fold(f32::INFINITY, f32::min);
            let max_c = corners.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let split = max_c - s * (max_c - min_c);

            for y in 0..h {
                let yf = y as f32;
                let row = (y * w * 4) as usize;
                for x in 0..w {
                    let xf = x as f32;
                    let proj = xf * dx + yf * dy;
                    let c = if proj < split {
                        sample_whip_blur(da, wi, hi, xf + dx * shift_a, yf + dy * shift_a, dx, dy, blur_r)
                    } else {
                        sample_whip_blur(db, wi, hi, xf + dx * shift_b, yf + dy * shift_b, dx, dy, blur_r)
                    };
                    let idx = row + (x * 4) as usize;
                    write_px(&mut dst[idx..idx + 4], c[0], c[1], c[2], c[3]);
                }
            }
        }
        TransitionSpec::IrisWipe { center, .. } => {
            let (cx, cy) = resolve_point(*center, wf, hf);
            let max_r = [
                (0.0 - cx).hypot(0.0 - cy),
                (wf - cx).hypot(0.0 - cy),
                (0.0 - cx).hypot(hf - cy),
                (wf - cx).hypot(hf - cy),
            ]
            .into_iter()
            .fold(1.0f32, f32::max);
            let r = s * max_r;
            let feather = 3.0f32;
            let inv_f = 1.0 / (feather * 2.0);

            for y in 0..h {
                let dy = y as f32 - cy;
                let dy2 = dy * dy;
                let row = (y * w * 4) as usize;
                for x in 0..w {
                    let dx = x as f32 - cx;
                    let dist = (dx * dx + dy2).sqrt();
                    let idx = row + (x * 4) as usize;
                    if dist <= r - feather {
                        dst[idx..idx + 4].copy_from_slice(&db[idx..idx + 4]);
                    } else if dist >= r + feather {
                        dst[idx..idx + 4].copy_from_slice(&da[idx..idx + 4]);
                    } else {
                        // dist inside [r - feather, r + feather]: blend B (0) -> A (1)
                        let t_a = smoothstep((dist - (r - feather)) * inv_f);
                        let t_b = 1.0 - t_a;
                        write_px(
                            &mut dst[idx..idx + 4],
                            da[idx] as f32 * t_a + db[idx] as f32 * t_b,
                            da[idx + 1] as f32 * t_a + db[idx + 1] as f32 * t_b,
                            da[idx + 2] as f32 * t_a + db[idx + 2] as f32 * t_b,
                            da[idx + 3] as f32 * t_a + db[idx + 3] as f32 * t_b,
                        );
                    }
                }
            }
        }
        TransitionSpec::DiagonalSlashWipe {
            angle_deg,
            edge_color,
            ..
        } => {
            let rad = (angle_deg + 90.0).to_radians();
            let nx = rad.cos();
            let ny = rad.sin();
            let c0 = 0.0f32;
            let c1 = nx * wf;
            let c2 = ny * hf;
            let c3 = nx * wf + ny * hf;
            let min_d = c0.min(c1).min(c2).min(c3);
            let max_d = c0.max(c1).max(c2).max(c3);
            let cut = min_d + s * (max_d - min_d);

            let scale_k = (wf.min(hf) / 1080.0).max(1.0);
            let edge_w = 10.0 * scale_k;
            let glow_w = 24.0 * scale_k;
            let edge_fade = (p * PI).sin().max(0.0).powf(0.35);
            let ec = parse_subtitle_color(edge_color)
                .unwrap_or_else(|_| tiny_skia::Color::from_rgba8(56, 232, 255, 255));
            let er = ec.red() * 255.0;
            let eg = ec.green() * 255.0;
            let eb = ec.blue() * 255.0;

            for y in 0..h {
                let yny = y as f32 * ny;
                let row = (y * w * 4) as usize;
                for x in 0..w {
                    let proj = x as f32 * nx + yny;
                    let delta = proj - cut; // <0 => B, >0 => A
                    let idx = row + (x * 4) as usize;

                    let (mut r, mut g, mut b_ch, mut al) = if delta <= -1.5 {
                        (
                            db[idx] as f32,
                            db[idx + 1] as f32,
                            db[idx + 2] as f32,
                            db[idx + 3] as f32,
                        )
                    } else if delta >= 1.5 {
                        (
                            da[idx] as f32,
                            da[idx + 1] as f32,
                            da[idx + 2] as f32,
                            da[idx + 3] as f32,
                        )
                    } else {
                        let t_a = smoothstep((delta + 1.5) / 3.0);
                        let t_b = 1.0 - t_a;
                        (
                            da[idx] as f32 * t_a + db[idx] as f32 * t_b,
                            da[idx + 1] as f32 * t_a + db[idx + 1] as f32 * t_b,
                            da[idx + 2] as f32 * t_a + db[idx + 2] as f32 * t_b,
                            da[idx + 3] as f32 * t_a + db[idx + 3] as f32 * t_b,
                        )
                    };

                    let ad = delta.abs();
                    if ad < glow_w && edge_fade > 1e-3 {
                        let halo = (1.0 - ad / glow_w).powi(2) * 0.55 * edge_fade;
                        r += er * halo;
                        g += eg * halo;
                        b_ch += eb * halo;
                        al = al.max(255.0 * halo);

                        if ad < edge_w {
                            let band = (1.0 - ad / edge_w) * edge_fade;
                            let core = (1.0 - ad / (edge_w * 0.36)).max(0.0) * edge_fade;
                            let col_r = er * (1.0 - core) + 255.0 * core;
                            let col_g = eg * (1.0 - core) + 255.0 * core;
                            let col_b = eb * (1.0 - core) + 255.0 * core;
                            let inv_b = 1.0 - band;
                            r = r * inv_b + col_r * band;
                            g = g * inv_b + col_g * band;
                            b_ch = b_ch * inv_b + col_b * band;
                            al = al * inv_b + 255.0 * band;
                        }
                    }

                    write_px(&mut dst[idx..idx + 4], r, g, b_ch, al);
                }
            }
        }
        TransitionSpec::ZoomThrough { focal, .. } => {
            let (fx, fy) = resolve_point(*focal, wf, hf);
            let scale_a = 1.0 + s * 1.35;
            let scale_b = 0.68 + 0.32 * s;
            let inv_sa = 1.0 / scale_a;
            let inv_sb = 1.0 / scale_b;
            let wa = 1.0 - s;
            let wb = s;

            for y in 0..h {
                let yf = y as f32;
                let ay = fy + (yf - fy) * inv_sa;
                let by = fy + (yf - fy) * inv_sb;
                let row = (y * w * 4) as usize;
                for x in 0..w {
                    let xf = x as f32;
                    let ax = fx + (xf - fx) * inv_sa;
                    let bx = fx + (xf - fx) * inv_sb;
                    let ca = sample_bilinear(da, wi, hi, ax, ay);
                    let cb = sample_bilinear(db, wi, hi, bx, by);
                    let idx = row + (x * 4) as usize;
                    write_px(
                        &mut dst[idx..idx + 4],
                        ca[0] * wa + cb[0] * wb,
                        ca[1] * wa + cb[1] * wb,
                        ca[2] * wa + cb[2] * wb,
                        ca[3] * wa + cb[3] * wb,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Color;

    fn all_variants() -> Vec<TransitionSpec> {
        vec![
            TransitionSpec::HardCut,
            TransitionSpec::Crossfade { duration: 0.4 },
            TransitionSpec::FlashWhite { duration: 0.4 },
            TransitionSpec::FlashBlack { duration: 0.4 },
            TransitionSpec::WhipPan {
                duration: 0.35,
                dir: [1.0, 0.25],
            },
            TransitionSpec::IrisWipe {
                duration: 0.4,
                center: [0.5, 0.5],
            },
            TransitionSpec::DiagonalSlashWipe {
                duration: 0.35,
                angle_deg: -28.0,
                edge_color: "#38E8FF".to_string(),
            },
            TransitionSpec::ZoomThrough {
                duration: 0.4,
                focal: [0.4, 0.6],
            },
        ]
    }

    fn make_solid(w: u32, h: u32, r: u8, g: u8, b: u8) -> Pixmap {
        let mut p = Pixmap::new(w, h).unwrap();
        p.fill(Color::from_rgba8(r, g, b, 255));
        p
    }

    #[test]
    fn all_eight_transitions_boundary_byte_identical_and_panic_free() {
        let a = make_solid(128, 72, 220, 40, 60);
        let b = make_solid(128, 72, 30, 140, 235);
        let mut out = Pixmap::new(128, 72).unwrap();

        for spec in all_variants() {
            composite(&a, &b, &mut out, 0.0, &spec);
            assert_eq!(out.data(), a.data(), "p=0.0 must match Shot A for {:?}", spec);

            composite(&a, &b, &mut out, 1.0, &spec);
            assert_eq!(out.data(), b.data(), "p=1.0 must match Shot B for {:?}", spec);

            for p in [0.25, 0.5, 0.75] {
                composite(&a, &b, &mut out, p, &spec);
                assert_eq!(out.data().len(), a.data().len());
            }
        }
    }

    #[test]
    fn midpoint_blends_show_expected_color_direction() {
        let a = make_solid(64, 64, 255, 0, 0);
        let b = make_solid(64, 64, 0, 0, 255);
        let mut out = Pixmap::new(64, 64).unwrap();

        composite(&a, &b, &mut out, 0.5, &TransitionSpec::Crossfade { duration: 0.4 });
        assert!(out.data()[0] > 110 && out.data()[2] > 110);

        composite(&a, &b, &mut out, 0.49, &TransitionSpec::FlashWhite { duration: 0.4 });
        assert!(out.data()[1] > 240, "flash white peak should hit bright green channel");

        composite(&a, &b, &mut out, 0.5, &TransitionSpec::FlashBlack { duration: 0.4 });
        assert!(out.data()[0] < 10 && out.data()[2] < 10, "flash black peak should be near zero");
    }
}
