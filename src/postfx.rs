use crate::schema::{BloomCompositeMode, BloomSpec};
use tiny_skia::Pixmap;

/// Reusable per-worker scratch buffers for multi-pass HDR separable bloom & emissive accumulation.
/// Lazily allocated inside `WorkerScratch` only when a scene actually enables bloom or emissive layers.
pub struct PostFxScratch {
    w1: usize,
    h1: usize,
    w2: usize,
    h2: usize,
    w3: usize,
    h3: usize,
    emissive_f32: Vec<[f32; 3]>,
    emissive_item: Option<Pixmap>,
    emissive_dirty: bool,
    mip0: Vec<[f32; 3]>,
    mip1: Vec<[f32; 3]>,
    mip2: Vec<[f32; 3]>,
    tmp0: Vec<[f32; 3]>,
    tmp1: Vec<[f32; 3]>,
    tmp2: Vec<[f32; 3]>,
}

impl PostFxScratch {
    pub fn new(out_w: u32, out_h: u32) -> Self {
        let w1 = (out_w as usize).div_ceil(2).max(1);
        let h1 = (out_h as usize).div_ceil(2).max(1);
        let w2 = w1.div_ceil(2).max(1);
        let h2 = h1.div_ceil(2).max(1);
        let w3 = w2.div_ceil(2).max(1);
        let h3 = h2.div_ceil(2).max(1);
        Self {
            w1,
            h1,
            w2,
            h2,
            w3,
            h3,
            emissive_f32: vec![[0.0; 3]; w1 * h1],
            emissive_item: None,
            emissive_dirty: false,
            mip0: vec![[0.0; 3]; w1 * h1],
            mip1: vec![[0.0; 3]; w2 * h2],
            mip2: vec![[0.0; 3]; w3 * h3],
            tmp0: vec![[0.0; 3]; w1 * h1],
            tmp1: vec![[0.0; 3]; w2 * h2],
            tmp2: vec![[0.0; 3]; w3 * h3],
        }
    }

    pub fn matches_size(&self, out_w: u32, out_h: u32) -> bool {
        self.w1 == (out_w as usize).div_ceil(2).max(1)
            && self.h1 == (out_h as usize).div_ceil(2).max(1)
    }

    pub fn clear_emissive(&mut self) {
        if self.emissive_dirty {
            self.emissive_f32.fill([0.0; 3]);
            self.emissive_dirty = false;
        }
    }

    /// Returns a cleared reusable half-res `Pixmap` for rasterizing a single emissive layer.
    pub fn begin_emissive_item(&mut self) -> &mut Pixmap {
        let w = self.w1 as u32;
        let h = self.h1 as u32;
        let needs_alloc = !matches!(
            self.emissive_item.as_ref(),
            Some(p) if p.width() == w && p.height() == h
        );
        if needs_alloc {
            self.emissive_item = Pixmap::new(w, h);
        }
        let pm = self
            .emissive_item
            .as_mut()
            .expect("valid half-res emissive pixmap");
        pm.data_mut().fill(0);
        pm
    }

    /// Accumulates premultiplied RGBA pixels from `emissive_item` scaled by `weight` into `emissive_f32`.
    pub fn accumulate_emissive_item(&mut self, weight: f32) {
        if weight <= 1e-4 {
            return;
        }
        let Some(ref pm) = self.emissive_item else {
            return;
        };
        let scale = weight / 255.0;
        let bytes = pm.data();
        let mut any = false;
        for (dst, sp) in self.emissive_f32.iter_mut().zip(bytes.chunks_exact(4)) {
            if sp[3] == 0 {
                continue;
            }
            dst[0] += sp[0] as f32 * scale;
            dst[1] += sp[1] as f32 * scale;
            dst[2] += sp[2] as f32 * scale;
            any = true;
        }
        if any {
            self.emissive_dirty = true;
        }
    }

    /// Directly 2x2 box-downsamples a full-res premultiplied `Pixmap` (e.g. `layer_scratch`)
    /// into the half-res `emissive_f32` buffer, avoiding a duplicate rasterization pass.
    pub fn accumulate_emissive_from_fullres(&mut self, full_pix: &Pixmap, weight: f32) {
        if weight <= 1e-4 {
            return;
        }
        let fw = full_pix.width() as usize;
        let fh = full_pix.height() as usize;
        if fw == 0 || fh == 0 {
            return;
        }
        let data = full_pix.data();
        let scale = weight * (0.25 / 255.0);
        let mut any = false;
        for y in 0..self.h1 {
            let y0 = (y * 2).min(fh - 1);
            let y1 = (y0 + 1).min(fh - 1);
            let row0 = y0 * fw;
            let row1 = y1 * fw;
            let dst_row = y * self.w1;
            for x in 0..self.w1 {
                let x0 = (x * 2).min(fw - 1);
                let x1 = (x0 + 1).min(fw - 1);
                let i00 = (row0 + x0) * 4;
                let i10 = (row0 + x1) * 4;
                let i01 = (row1 + x0) * 4;
                let i11 = (row1 + x1) * 4;
                if (data[i00 + 3] | data[i10 + 3] | data[i01 + 3] | data[i11 + 3]) == 0 {
                    continue;
                }
                let dst = &mut self.emissive_f32[dst_row + x];
                dst[0] += (data[i00] as f32 + data[i10] as f32 + data[i01] as f32 + data[i11] as f32) * scale;
                dst[1] += (data[i00 + 1] as f32 + data[i10 + 1] as f32 + data[i01 + 1] as f32 + data[i11 + 1] as f32) * scale;
                dst[2] += (data[i00 + 2] as f32 + data[i10 + 2] as f32 + data[i01 + 2] as f32 + data[i11 + 2] as f32) * scale;
                any = true;
            }
        }
        if any {
            self.emissive_dirty = true;
        }
    }

    /// Adds a half-resolution linear RGB slice (e.g. rim-light emissive mask) into `emissive_f32`.
    pub fn add_halfres_rgb(&mut self, buf: &[[f32; 3]], bw: usize, bh: usize, weight: f32) {
        if weight <= 1e-4 {
            return;
        }
        let copy_w = bw.min(self.w1);
        let copy_h = bh.min(self.h1);
        let mut any = false;
        for y in 0..copy_h {
            let drow = y * self.w1;
            let srow = y * bw;
            for x in 0..copy_w {
                let s = buf[srow + x];
                if s[0] > 1e-5 || s[1] > 1e-5 || s[2] > 1e-5 {
                    let dst = &mut self.emissive_f32[drow + x];
                    dst[0] += s[0] * weight;
                    dst[1] += s[1] * weight;
                    dst[2] += s[2] * weight;
                    any = true;
                }
            }
        }
        if any {
            self.emissive_dirty = true;
        }
    }

    fn extract_and_combine_half_res(
        &mut self,
        pixmap: &Pixmap,
        spec: &BloomSpec,
        extract_highlights: bool,
    ) {
        let full_w = pixmap.width() as usize;
        let full_h = pixmap.height() as usize;
        let data = pixmap.data();
        let threshold = spec.threshold.clamp(0.0, 1.0);
        let knee = threshold * spec.soft_knee.clamp(0.0, 1.0) + 1e-5;
        let inv_255 = 1.0 / 255.0;

        for y in 0..self.h1 {
            let y0 = (y * 2).min(full_h.saturating_sub(1));
            let y1 = (y0 + 1).min(full_h.saturating_sub(1));
            let row_dst = y * self.w1;
            for x in 0..self.w1 {
                let x0 = (x * 2).min(full_w.saturating_sub(1));
                let x1 = (x0 + 1).min(full_w.saturating_sub(1));
                let idx = row_dst + x;
                let mut acc = self.emissive_f32[idx];

                if extract_highlights {
                    let i00 = (y0 * full_w + x0) * 4;
                    let i10 = (y0 * full_w + x1) * 4;
                    let i01 = (y1 * full_w + x0) * 4;
                    let i11 = (y1 * full_w + x1) * 4;
                    let r = (data[i00] as f32 + data[i10] as f32 + data[i01] as f32 + data[i11] as f32) * (0.25 * inv_255);
                    let g = (data[i00 + 1] as f32 + data[i10 + 1] as f32 + data[i01 + 1] as f32 + data[i11 + 1] as f32) * (0.25 * inv_255);
                    let b = (data[i00 + 2] as f32 + data[i10 + 2] as f32 + data[i01 + 2] as f32 + data[i11 + 2] as f32) * (0.25 * inv_255);
                    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    let soft = (lum - threshold + knee).clamp(0.0, 2.0 * knee);
                    let contrib = ((soft * soft) / (4.0 * knee)).max(lum - threshold).max(0.0);
                    let s = if lum > 1e-5 { contrib / lum } else { 0.0 };
                    acc[0] += r * s;
                    acc[1] += g * s;
                    acc[2] += b * s;
                }

                self.mip0[idx] = acc;
            }
        }
    }

    /// Runs 3-level dual-pyramid (1/2 -> 1/4 -> 1/8) 3-pass separable box blur and composites
    /// the smooth HDR bloom halo onto `pixmap` via bilinear upsampling.
    pub fn apply_bloom(
        &mut self,
        pixmap: &mut Pixmap,
        spec: &BloomSpec,
        intensity: f32,
        extract_highlights: bool,
    ) {
        if intensity <= 1e-4 || !intensity.is_finite() {
            return;
        }
        if !extract_highlights && !self.emissive_dirty {
            return;
        }

        self.extract_and_combine_half_res(pixmap, spec, extract_highlights);
        downsample_2x(&self.mip0, self.w1, self.h1, &mut self.mip1, self.w2, self.h2);
        downsample_2x(&self.mip1, self.w2, self.h2, &mut self.mip2, self.w3, self.h3);

        let full_w = pixmap.width();
        let full_h = pixmap.height();
        let res_s = (full_w.min(full_h) as f32 / 1080.0).max(0.25);
        let rad = spec.radius.clamp(0.1, 4.0);
        let r0 = (3.0 * rad * res_s).round().clamp(1.0, 12.0) as usize;
        let r1 = (5.0 * rad * res_s).round().clamp(2.0, 18.0) as usize;
        let r2 = (8.0 * rad * res_s).round().clamp(2.0, 24.0) as usize;

        box_blur_separable_3pass(&mut self.mip0, &mut self.tmp0, self.w1, self.h1, r0);
        box_blur_separable_3pass(&mut self.mip1, &mut self.tmp1, self.w2, self.h2, r1);
        box_blur_separable_3pass(&mut self.mip2, &mut self.tmp2, self.w3, self.h3, r2);

        let fw = full_w as usize;
        let fh = full_h as usize;
        let w1_f = self.w1.saturating_sub(1) as f32;
        let h1_f = self.h1.saturating_sub(1) as f32;
        let w2_f = self.w2.saturating_sub(1) as f32;
        let h2_f = self.h2.saturating_sub(1) as f32;
        let w3_f = self.w3.saturating_sub(1) as f32;
        let h3_f = self.h3.saturating_sub(1) as f32;
        let inv_fw = 1.0 / (fw.max(1) as f32);
        let inv_fh = 1.0 / (fh.max(1) as f32);
        let inv_255 = 1.0 / 255.0;
        let mode = spec.mode;

        let data = pixmap.data_mut();
        for y in 0..fh {
            let ny = (y as f32 + 0.5) * inv_fh;
            let v1 = ny * h1_f;
            let v2 = ny * h2_f;
            let v3 = ny * h3_f;
            let row_off = y * fw * 4;
            for x in 0..fw {
                let nx = (x as f32 + 0.5) * inv_fw;
                let u1 = nx * w1_f;
                let u2 = nx * w2_f;
                let u3 = nx * w3_f;

                let m0 = sample_bilinear(&self.mip0, self.w1, self.h1, u1, v1);
                let m1 = sample_bilinear(&self.mip1, self.w2, self.h2, u2, v2);
                let m2 = sample_bilinear(&self.mip2, self.w3, self.h3, u3, v3);

                let br = (0.45 * m0[0] + 0.35 * m1[0] + 0.25 * m2[0]) * intensity;
                let bg = (0.45 * m0[1] + 0.35 * m1[1] + 0.25 * m2[1]) * intensity;
                let bb = (0.45 * m0[2] + 0.35 * m1[2] + 0.25 * m2[2]) * intensity;
                if br <= 1e-4 && bg <= 1e-4 && bb <= 1e-4 {
                    continue;
                }

                let idx = row_off + x * 4;
                let sr = data[idx] as f32 * inv_255;
                let sg = data[idx + 1] as f32 * inv_255;
                let sb = data[idx + 2] as f32 * inv_255;

                let (or, og, ob) = match mode {
                    BloomCompositeMode::Add => {
                        soft_hdr_rolloff(sr + br, sg + bg, sb + bb)
                    }
                    BloomCompositeMode::Screen => {
                        let sr_b = br / (1.0 + 0.45 * br);
                        let sg_b = bg / (1.0 + 0.45 * bg);
                        let sb_b = bb / (1.0 + 0.45 * bb);
                        let rr = 1.0 - (1.0 - sr) * (1.0 - sr_b.min(1.0)) + (br - 1.0).max(0.0) * 0.12;
                        let rg = 1.0 - (1.0 - sg) * (1.0 - sg_b.min(1.0)) + (bg - 1.0).max(0.0) * 0.12;
                        let rb = 1.0 - (1.0 - sb) * (1.0 - sb_b.min(1.0)) + (bb - 1.0).max(0.0) * 0.12;
                        soft_hdr_rolloff(rr, rg, rb)
                    }
                };

                data[idx] = (or * 255.0).round() as u8;
                data[idx + 1] = (og * 255.0).round() as u8;
                data[idx + 2] = (ob * 255.0).round() as u8;
            }
        }
    }
}

#[inline]
fn soft_hdr_rolloff(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max_c = r.max(g).max(b);
    if max_c <= 0.82 {
        return (r.max(0.0), g.max(0.0), b.max(0.0));
    }
    let excess = max_c - 0.82;
    let mapped_max = 0.82 + 0.18 * (excess / (excess + 0.32));
    let scale = mapped_max / max_c;
    let mut nr = (r * scale).clamp(0.0, 1.0);
    let mut ng = (g * scale).clamp(0.0, 1.0);
    let mut nb = (b * scale).clamp(0.0, 1.0);
    if max_c > 1.35 {
        let desat = ((max_c - 1.35) * 0.18).clamp(0.0, 0.35);
        nr += (mapped_max - nr) * desat;
        ng += (mapped_max - ng) * desat;
        nb += (mapped_max - nb) * desat;
    }
    (nr.clamp(0.0, 1.0), ng.clamp(0.0, 1.0), nb.clamp(0.0, 1.0))
}

fn downsample_2x(
    src: &[[f32; 3]],
    sw: usize,
    sh: usize,
    dst: &mut [[f32; 3]],
    dw: usize,
    dh: usize,
) {
    for y in 0..dh {
        let y0 = (y * 2).min(sh.saturating_sub(1));
        let y1 = (y0 + 1).min(sh.saturating_sub(1));
        let row_dst = y * dw;
        for x in 0..dw {
            let x0 = (x * 2).min(sw.saturating_sub(1));
            let x1 = (x0 + 1).min(sw.saturating_sub(1));
            let a = src[y0 * sw + x0];
            let b = src[y0 * sw + x1];
            let c = src[y1 * sw + x0];
            let d = src[y1 * sw + x1];
            dst[row_dst + x] = [
                (a[0] + b[0] + c[0] + d[0]) * 0.25,
                (a[1] + b[1] + c[1] + d[1]) * 0.25,
                (a[2] + b[2] + c[2] + d[2]) * 0.25,
            ];
        }
    }
}

fn box_blur_separable_3pass(
    buf: &mut [[f32; 3]],
    tmp: &mut [[f32; 3]],
    w: usize,
    h: usize,
    radius: usize,
) {
    if radius == 0 || w <= 1 || h <= 1 {
        return;
    }
    let inv_k = 1.0 / ((radius * 2 + 1) as f32);
    let r_i = radius as isize;
    let w_max = (w - 1) as isize;
    let h_max = (h - 1) as isize;

    for _ in 0..3 {
        // Horizontal running-sum pass (buf -> tmp)
        for y in 0..h {
            let row = y * w;
            let mut sum = [0.0f32; 3];
            for k in -r_i..=r_i {
                let cx = k.clamp(0, w_max) as usize;
                let p = buf[row + cx];
                sum[0] += p[0];
                sum[1] += p[1];
                sum[2] += p[2];
            }
            for x in 0..w {
                tmp[row + x] = [sum[0] * inv_k, sum[1] * inv_k, sum[2] * inv_k];
                let old_x = (x as isize - r_i).clamp(0, w_max) as usize;
                let new_x = (x as isize + r_i + 1).clamp(0, w_max) as usize;
                let po = buf[row + old_x];
                let pn = buf[row + new_x];
                sum[0] += pn[0] - po[0];
                sum[1] += pn[1] - po[1];
                sum[2] += pn[2] - po[2];
            }
        }

        // Vertical running-sum pass (tmp -> buf)
        for x in 0..w {
            let mut sum = [0.0f32; 3];
            for k in -r_i..=r_i {
                let cy = k.clamp(0, h_max) as usize;
                let p = tmp[cy * w + x];
                sum[0] += p[0];
                sum[1] += p[1];
                sum[2] += p[2];
            }
            for y in 0..h {
                buf[y * w + x] = [sum[0] * inv_k, sum[1] * inv_k, sum[2] * inv_k];
                let old_y = (y as isize - r_i).clamp(0, h_max) as usize;
                let new_y = (y as isize + r_i + 1).clamp(0, h_max) as usize;
                let po = tmp[old_y * w + x];
                let pn = tmp[new_y * w + x];
                sum[0] += pn[0] - po[0];
                sum[1] += pn[1] - po[1];
                sum[2] += pn[2] - po[2];
            }
        }
    }
}

#[inline]
fn sample_bilinear(buf: &[[f32; 3]], w: usize, h: usize, u: f32, v: f32) -> [f32; 3] {
    let x0 = u.floor().clamp(0.0, (w - 1) as f32) as usize;
    let y0 = v.floor().clamp(0.0, (h - 1) as f32) as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = (u - x0 as f32).clamp(0.0, 1.0);
    let fy = (v - y0 as f32).clamp(0.0, 1.0);
    let p00 = buf[y0 * w + x0];
    let p10 = buf[y0 * w + x1];
    let p01 = buf[y1 * w + x0];
    let p11 = buf[y1 * w + x1];
    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;
    [
        p00[0] * w00 + p10[0] * w10 + p01[0] * w01 + p11[0] * w11,
        p00[1] * w00 + p10[1] * w10 + p01[1] * w01 + p11[1] * w11,
        p00[2] * w00 + p10[2] * w10 + p01[2] * w01 + p11[2] * w11,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::{Color, FillRule, Paint, PathBuilder, Transform};

    #[test]
    fn bloom_zero_intensity_is_byte_identical() {
        let mut pm = Pixmap::new(128, 96).unwrap();
        pm.fill(Color::from_rgba8(32, 96, 180, 255));
        let before = pm.data().to_vec();
        let mut pf = PostFxScratch::new(128, 96);
        let spec = BloomSpec {
            enabled: true,
            intensity: 0.0,
            ..BloomSpec::default()
        };
        pf.apply_bloom(&mut pm, &spec, 0.0, true);
        assert_eq!(pm.data(), before.as_slice());
    }

    #[test]
    fn bloom_black_canvas_stays_pure_black() {
        let mut pm = Pixmap::new(128, 96).unwrap();
        pm.fill(Color::from_rgba8(0, 0, 0, 255));
        let before = pm.data().to_vec();
        let mut pf = PostFxScratch::new(128, 96);
        let spec = BloomSpec {
            enabled: true,
            intensity: 1.5,
            ..BloomSpec::default()
        };
        pf.apply_bloom(&mut pm, &spec, 1.5, true);
        assert_eq!(pm.data(), before.as_slice());
    }

    #[test]
    fn bloom_centered_white_dot_has_monotonic_radial_falloff() {
        let mut pm = Pixmap::new(160, 160).unwrap();
        pm.fill(Color::from_rgba8(0, 0, 0, 255));
        let dot = PathBuilder::from_circle(80.0, 80.0, 4.0).unwrap();
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(255, 255, 255, 255));
        pm.fill_path(&dot, &paint, FillRule::Winding, Transform::identity(), None);

        let mut pf = PostFxScratch::new(160, 160);
        let spec = BloomSpec {
            enabled: true,
            threshold: 0.5,
            soft_knee: 0.25,
            intensity: 1.6,
            radius: 1.8,
            mode: BloomCompositeMode::Add,
            intensity_track: Default::default(),
        };
        pf.apply_bloom(&mut pm, &spec, 1.6, true);

        let lum_at = |x: u32, y: u32| -> u32 {
            let p = pm.pixel(x, y).unwrap();
            p.red() as u32 + p.green() as u32 + p.blue() as u32
        };
        let radii = [0u32, 6, 14, 24, 40];
        let vals: Vec<u32> = radii.iter().map(|&r| lum_at(80 + r, 80)).collect();
        assert!(vals[0] > 700, "center core must remain bright: {:?}", vals);
        assert!(vals[1] > 0, "halo outside dot radius must be non-zero: {:?}", vals);
        for w in vals.windows(2) {
            assert!(
                w[0] >= w[1],
                "expected monotonic radial bloom falloff, got {:?}",
                vals
            );
        }
    }

    #[test]
    fn bloom_emissive_buffer_works_even_below_threshold() {
        let mut pm = Pixmap::new(128, 128).unwrap();
        pm.fill(Color::from_rgba8(8, 10, 20, 255));
        let before = pm.data().to_vec();

        let mut pf = PostFxScratch::new(128, 128);
        pf.clear_emissive();
        {
            let e_pm = pf.begin_emissive_item();
            let circle = PathBuilder::from_circle(32.0, 32.0, 6.0).unwrap();
            let mut p = Paint::default();
            p.set_color(Color::from_rgba8(0, 120, 180, 255)); // below typical highlight threshold!
            e_pm.fill_path(&circle, &p, FillRule::Winding, Transform::identity(), None);
        }
        pf.accumulate_emissive_item(1.2);
        let spec = BloomSpec {
            enabled: false,
            intensity: 1.0,
            radius: 1.2,
            ..BloomSpec::default()
        };
        pf.apply_bloom(&mut pm, &spec, 1.0, false);

        assert_ne!(pm.data(), before.as_slice());
        // Far corner (x=120, y=120) stays completely untouched.
        let corner = pm.pixel(120, 120).unwrap();
        assert_eq!((corner.red(), corner.green(), corner.blue()), (8, 10, 20));
    }
}
