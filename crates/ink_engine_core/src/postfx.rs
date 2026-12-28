use crate::schema::{BloomCompositeMode, BloomSpec, ColorGradePreset, ColorGradeSpec};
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
    rgba_scratch: Vec<u8>,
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
            rgba_scratch: Vec::new(),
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

    fn ensure_rgba_scratch(&mut self, pixmap: &Pixmap) -> &[u8] {
        let src = pixmap.data();
        if self.rgba_scratch.len() != src.len() {
            self.rgba_scratch.resize(src.len(), 0);
        }
        self.rgba_scratch.copy_from_slice(src);
        &self.rgba_scratch
    }

    /// Radial zoom blur pulling 12 weighted samples toward normalized `focal_norm`.
    /// Exact no-op when `amount <= 1e-4`.
    pub fn apply_zoom_blur(&mut self, pixmap: &mut Pixmap, amount: f32, focal_norm: [f32; 2]) {
        if amount <= 1e-4 || !amount.is_finite() {
            return;
        }
        let w = pixmap.width() as usize;
        let h = pixmap.height() as usize;
        if w <= 1 || h <= 1 {
            return;
        }
        let fx = focal_norm[0] * w as f32;
        let fy = focal_norm[1] * h as f32;
        let strength = amount.clamp(0.0, 1.0) * 0.16;
        let src_len = w * h * 4;
        if self.rgba_scratch.len() != src_len {
            self.rgba_scratch.resize(src_len, 0);
        }
        self.rgba_scratch.copy_from_slice(pixmap.data());
        let src = &self.rgba_scratch;
        let dst = pixmap.data_mut();
        const SAMPLES: usize = 12;
        let w_max = (w - 1) as f32;
        let h_max = (h - 1) as f32;
        for y in 0..h {
            let dy = fy - (y as f32 + 0.5);
            let row = y * w;
            for x in 0..w {
                let dx = fx - (x as f32 + 0.5);
                let mut acc_r = 0.0f32;
                let mut acc_g = 0.0f32;
                let mut acc_b = 0.0f32;
                let mut acc_a = 0.0f32;
                let mut wsum = 0.0f32;
                for s in 0..SAMPLES {
                    let frac = s as f32 / (SAMPLES - 1) as f32;
                    let wt = 1.0 - frac * 0.6;
                    let sx = (x as f32 + dx * frac * strength).clamp(0.0, w_max);
                    let sy = (y as f32 + dy * frac * strength).clamp(0.0, h_max);
                    let p = sample_rgba_bilinear(src, w, h, sx, sy);
                    acc_r += p[0] * wt;
                    acc_g += p[1] * wt;
                    acc_b += p[2] * wt;
                    acc_a += p[3] * wt;
                    wsum += wt;
                }
                let inv = 1.0 / wsum;
                let i = (row + x) * 4;
                dst[i] = (acc_r * inv).round().clamp(0.0, 255.0) as u8;
                dst[i + 1] = (acc_g * inv).round().clamp(0.0, 255.0) as u8;
                dst[i + 2] = (acc_b * inv).round().clamp(0.0, 255.0) as u8;
                dst[i + 3] = (acc_a * inv).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    /// Radial chromatic aberration (RGB split) shifting R outward and B inward with clamped
    /// bilinear sampling. Exact byte-identical no-op when `amount_px <= 1e-4`.
    pub fn apply_chromatic_aberration(&mut self, pixmap: &mut Pixmap, amount_px: f32) {
        if amount_px <= 1e-4 || !amount_px.is_finite() {
            return;
        }
        let w = pixmap.width() as usize;
        let h = pixmap.height() as usize;
        if w <= 1 || h <= 1 {
            return;
        }
        let cx = w as f32 * 0.5;
        let cy = h as f32 * 0.5;
        let inv_diag = 1.0 / (cx * cx + cy * cy).sqrt().max(1.0);
        let shift_max = amount_px.clamp(0.0, 40.0);
        self.ensure_rgba_scratch(pixmap);
        let src = &self.rgba_scratch;
        let dst = pixmap.data_mut();
        let w_max = (w - 1) as f32;
        let h_max = (h - 1) as f32;
        for y in 0..h {
            let dy = y as f32 - cy;
            let row = y * w;
            for x in 0..w {
                let dx = x as f32 - cx;
                let dist = (dx * dx + dy * dy).sqrt();
                let scale = dist * inv_diag;
                let (ox, oy) = if dist > 1e-4 {
                    (dx / dist * shift_max * (0.25 + 0.75 * scale), dy / dist * shift_max * (0.25 + 0.75 * scale))
                } else {
                    (shift_max * 0.25, 0.0)
                };
                let pr = sample_rgba_bilinear(src, w, h, (x as f32 + ox).clamp(0.0, w_max), (y as f32 + oy).clamp(0.0, h_max));
                let pb = sample_rgba_bilinear(src, w, h, (x as f32 - ox).clamp(0.0, w_max), (y as f32 - oy).clamp(0.0, h_max));
                let i = (row + x) * 4;
                dst[i] = pr[0].round().clamp(0.0, 255.0) as u8;
                dst[i + 2] = pb[2].round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    /// Anamorphic horizontal lens flare streak + subtle ghost rings.
    /// Uses explicit `anchor` if provided, otherwise automatically detects the brightest peak.
    pub fn apply_anamorphic_flare(
        &self,
        pixmap: &mut Pixmap,
        intensity: f32,
        anchor: Option<[f32; 2]>,
        color_opt: Option<&str>,
    ) {
        if intensity <= 1e-4 || !intensity.is_finite() {
            return;
        }
        let w = pixmap.width() as usize;
        let h = pixmap.height() as usize;
        if w == 0 || h == 0 {
            return;
        }
        let (fx, fy) = match anchor {
            Some(a) => (
                if a[0].abs() <= 1.5 { a[0] * w as f32 } else { a[0] },
                if a[1].abs() <= 1.5 { a[1] * h as f32 } else { a[1] },
            ),
            None => {
                // Find brightest peak from stride-4 luminance scan.
                let d = pixmap.data();
                let mut best_lum = -1i32;
                let mut bx = w / 2;
                let mut by = h / 2;
                for y in (0..h).step_by(4) {
                    for x in (0..w).step_by(4) {
                        let i = (y * w + x) * 4;
                        let lum = d[i] as i32 * 3 + d[i + 1] as i32 * 6 + d[i + 2] as i32;
                        if lum > best_lum {
                            best_lum = lum;
                            bx = x;
                            by = y;
                        }
                    }
                }
                (bx as f32, by as f32)
            }
        };
        let col = color_opt
            .and_then(|s| crate::vector::resolve_paint_color(s).ok())
            .map(|c| [c.red(), c.green(), c.blue()])
            .unwrap_or([0.48, 0.94, 1.0]);
        let strength = intensity.clamp(0.0, 2.5);
        let sigma_x = (w as f32 * 0.28).max(40.0);
        let sigma_y = (h as f32 * 0.012).max(2.5);
        let inv_sx = 1.0 / sigma_x;
        let inv_sy = 1.0 / sigma_y;
        let cx = w as f32 * 0.5;
        let cy = h as f32 * 0.5;
        let g1x = cx + (cx - fx) * 0.55;
        let g1y = cy + (cy - fy) * 0.55;
        let g2x = cx + (cx - fx) * 1.05;
        let g2y = cy + (cy - fy) * 1.05;
        let r1 = (w.min(h) as f32 * 0.055).max(12.0);
        let r2 = (w.min(h) as f32 * 0.095).max(20.0);

        let data = pixmap.data_mut();
        for y in 0..h {
            let dy = (y as f32 - fy).abs();
            let vy = (-dy * inv_sy * 1.6).exp();
            let dy1 = y as f32 - g1y;
            let dy2 = y as f32 - g2y;
            let row = y * w;
            for x in 0..w {
                let mut f = 0.0f32;
                if vy > 0.002 {
                    let dx = (x as f32 - fx).abs();
                    let hx = (-dx * inv_sx * 1.8).exp();
                    let core = (-(dx * dx + dy * dy) / (sigma_y * sigma_y * 28.0)).exp();
                    f += (hx * vy * 0.85 + core * 0.9) * strength;
                }
                let d1 = ((x as f32 - g1x).powi(2) + dy1 * dy1).sqrt();
                if d1 < r1 {
                    let u = d1 / r1;
                    f += (1.0 - u * u) * 0.16 * strength;
                }
                let d2 = ((x as f32 - g2x).powi(2) + dy2 * dy2).sqrt();
                if d2 < r2 {
                    let ring = (1.0 - ((d2 - r2 * 0.78).abs() / (r2 * 0.22))).max(0.0);
                    f += ring * 0.12 * strength;
                }
                if f > 0.002 {
                    let i = (row + x) * 4;
                    let sr = data[i] as f32 / 255.0;
                    let sg = data[i + 1] as f32 / 255.0;
                    let sb = data[i + 2] as f32 / 255.0;
                    let (or, og, ob) = soft_hdr_rolloff(
                        sr + col[0] * f,
                        sg + col[1] * f,
                        sb + col[2] * f,
                    );
                    data[i] = (or * 255.0).round() as u8;
                    data[i + 1] = (og * 255.0).round() as u8;
                    data[i + 2] = (ob * 255.0).round() as u8;
                }
            }
        }
    }

    /// Fused color grade (presets + lift/gamma/gain/sat/contrast/temp/tint), smooth vignette,
    /// and deterministic `(frame_idx, x, y)` film grain. Exact byte-identity at default/zero.
    pub fn apply_color_grade_vignette_grain(
        pixmap: &mut Pixmap,
        grade: &ColorGradeSpec,
        vignette: f32,
        grain: f32,
        frame_idx: u32,
    ) {
        let do_grade = !grade.is_identity();
        let do_vig = vignette > 1e-4 && vignette.is_finite();
        let do_grain = grain > 1e-4 && grain.is_finite();
        if !do_grade && !do_vig && !do_grain {
            return;
        }

        let (p_lift, p_gamma, p_gain, p_sat, p_con, p_temp, p_tint) = match grade.preset {
            ColorGradePreset::None => ([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 1.0, 1.0], 1.0, 1.0, 0.0, 0.0),
            ColorGradePreset::TealOrange => ([-0.03, 0.01, 0.05], [0.98, 1.0, 1.02], [1.14, 1.01, 0.88], 1.15, 1.10, 0.14, -0.02),
            ColorGradePreset::ColdStorm => ([-0.04, 0.0, 0.06], [0.96, 1.0, 1.08], [0.84, 0.96, 1.14], 0.82, 1.12, -0.22, 0.03),
            ColorGradePreset::SepiaFlashback => ([0.04, 0.02, -0.02], [1.04, 1.0, 0.90], [1.12, 0.98, 0.78], 0.35, 0.96, 0.25, 0.04),
            ColorGradePreset::CyberNeon => ([-0.03, -0.02, 0.06], [1.02, 0.96, 1.08], [1.12, 0.96, 1.22], 1.28, 1.16, -0.08, 0.14),
        };
        let lift = [
            p_lift[0] + grade.lift[0],
            p_lift[1] + grade.lift[1],
            p_lift[2] + grade.lift[2],
        ];
        let inv_gamma = [
            1.0 / (p_gamma[0] * grade.gamma[0]).max(0.05),
            1.0 / (p_gamma[1] * grade.gamma[1]).max(0.05),
            1.0 / (p_gamma[2] * grade.gamma[2]).max(0.05),
        ];
        let gain = [
            p_gain[0] * grade.gain[0],
            p_gain[1] * grade.gain[1],
            p_gain[2] * grade.gain[2],
        ];
        let sat = (p_sat * grade.saturation).max(0.0);
        let con = (p_con * grade.contrast).max(0.0);
        let temp = p_temp + grade.temperature;
        let tint = p_tint + grade.tint;

        let w = pixmap.width() as usize;
        let h = pixmap.height() as usize;
        let inv_w = 1.0 / w.max(1) as f32;
        let inv_h = 1.0 / h.max(1) as f32;
        let data = pixmap.data_mut();
        let inv_255 = 1.0 / 255.0;

        for y in 0..h {
            let ny = (y as f32 + 0.5) * inv_h - 0.5;
            let row = y * w;
            for x in 0..w {
                let i = (row + x) * 4;
                let mut r = data[i] as f32 * inv_255;
                let mut g = data[i + 1] as f32 * inv_255;
                let mut b = data[i + 2] as f32 * inv_255;

                if do_grade {
                    r = ((r + lift[0]).clamp(0.0, 1.0)).powf(inv_gamma[0]) * gain[0];
                    g = ((g + lift[1]).clamp(0.0, 1.0)).powf(inv_gamma[1]) * gain[1];
                    b = ((b + lift[2]).clamp(0.0, 1.0)).powf(inv_gamma[2]) * gain[2];
                    r += temp * 0.14;
                    b -= temp * 0.14;
                    g += tint * 0.10;
                    r = (r - 0.5) * con + 0.5;
                    g = (g - 0.5) * con + 0.5;
                    b = (b - 0.5) * con + 0.5;
                    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    r = lum + (r - lum) * sat;
                    g = lum + (g - lum) * sat;
                    b = lum + (b - lum) * sat;
                }

                if do_vig {
                    let nx = (x as f32 + 0.5) * inv_w - 0.5;
                    let dist2 = (nx * nx + ny * ny) * 2.6;
                    let vig = (1.0 - dist2 * vignette * 0.45).clamp(0.08, 1.0);
                    r *= vig;
                    g *= vig;
                    b *= vig;
                }

                if do_grain {
                    let n = grain_hash(frame_idx, x as u32, y as u32) * grain;
                    r += n;
                    g += n;
                    b += n;
                }

                data[i] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
                data[i + 1] = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
                data[i + 2] = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
}

#[inline]
fn grain_hash(frame_idx: u32, x: u32, y: u32) -> f32 {
    let mut h = frame_idx.wrapping_mul(0x9E37_79B9)
        ^ x.wrapping_mul(0x85EB_CA6B)
        ^ y.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h as f32 / u32::MAX as f32) * 2.0 - 1.0
}

#[inline]
fn sample_rgba_bilinear(src: &[u8], w: usize, h: usize, u: f32, v: f32) -> [f32; 4] {
    let x0 = u.floor().clamp(0.0, (w - 1) as f32) as usize;
    let y0 = v.floor().clamp(0.0, (h - 1) as f32) as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = (u - x0 as f32).clamp(0.0, 1.0);
    let fy = (v - y0 as f32).clamp(0.0, 1.0);
    let i00 = (y0 * w + x0) * 4;
    let i10 = (y0 * w + x1) * 4;
    let i01 = (y1 * w + x0) * 4;
    let i11 = (y1 * w + x1) * 4;
    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;
    [
        src[i00] as f32 * w00 + src[i10] as f32 * w10 + src[i01] as f32 * w01 + src[i11] as f32 * w11,
        src[i00 + 1] as f32 * w00 + src[i10 + 1] as f32 * w10 + src[i01 + 1] as f32 * w01 + src[i11 + 1] as f32 * w11,
        src[i00 + 2] as f32 * w00 + src[i10 + 2] as f32 * w10 + src[i01 + 2] as f32 * w01 + src[i11 + 2] as f32 * w11,
        src[i00 + 3] as f32 * w00 + src[i10 + 3] as f32 * w10 + src[i01 + 3] as f32 * w01 + src[i11 + 3] as f32 * w11,
    ]
}

/// Computes symmetric Circle-of-Confusion blur radius (px) from layer depth relative to `focus_z`.
#[inline]
pub fn compute_coc_blur_px(layer_z: f32, focus_z: f32, aperture: f32, max_blur_px: f32) -> f32 {
    if !aperture.is_finite() || aperture <= 1e-4 || !max_blur_px.is_finite() || max_blur_px <= 0.0 {
        return 0.0;
    }
    ((layer_z - focus_z).abs() * aperture * 0.04).clamp(0.0, max_blur_px)
}

/// Premultiplied-safe separable 3-pass box blur across all 4 RGBA channels identically
/// (prevents dark fringing on transparent silhouettes). Uses 2x downsample for `blur_px > 6.0`.
pub fn blur_premul_pixmap(pm: &mut Pixmap, blur_px: f32) {
    if blur_px < 0.75 || !blur_px.is_finite() {
        return;
    }
    let w = pm.width() as usize;
    let h = pm.height() as usize;
    if w <= 1 || h <= 1 {
        return;
    }
    let data = pm.data_mut();
    let inv_255 = 1.0 / 255.0;

    if blur_px > 6.0 {
        let hw = w.div_ceil(2).max(1);
        let hh = h.div_ceil(2).max(1);
        let mut buf = vec![[0.0f32; 4]; hw * hh];
        for y in 0..hh {
            let y0 = (y * 2).min(h - 1);
            let y1 = (y0 + 1).min(h - 1);
            for x in 0..hw {
                let x0 = (x * 2).min(w - 1);
                let x1 = (x0 + 1).min(w - 1);
                let i00 = (y0 * w + x0) * 4;
                let i10 = (y0 * w + x1) * 4;
                let i01 = (y1 * w + x0) * 4;
                let i11 = (y1 * w + x1) * 4;
                let s = 0.25 * inv_255;
                buf[y * hw + x] = [
                    (data[i00] as f32 + data[i10] as f32 + data[i01] as f32 + data[i11] as f32) * s,
                    (data[i00 + 1] as f32 + data[i10 + 1] as f32 + data[i01 + 1] as f32 + data[i11 + 1] as f32) * s,
                    (data[i00 + 2] as f32 + data[i10 + 2] as f32 + data[i01 + 2] as f32 + data[i11 + 2] as f32) * s,
                    (data[i00 + 3] as f32 + data[i10 + 3] as f32 + data[i01 + 3] as f32 + data[i11 + 3] as f32) * s,
                ];
            }
        }
        let mut tmp = vec![[0.0f32; 4]; hw * hh];
        let r = ((blur_px * 0.35).round() as usize).clamp(1, 20);
        box_blur_rgba_3pass(&mut buf, &mut tmp, hw, hh, r);

        let hw_f = hw.saturating_sub(1) as f32;
        let hh_f = hh.saturating_sub(1) as f32;
        let inv_w = 1.0 / w.max(1) as f32;
        let inv_h = 1.0 / h.max(1) as f32;
        for y in 0..h {
            let v = ((y as f32 + 0.5) * inv_h) * hh_f;
            let row = y * w;
            for x in 0..w {
                let u = ((x as f32 + 0.5) * inv_w) * hw_f;
                let p = sample_rgba_f32_bilinear(&buf, hw, hh, u, v);
                let a = p[3].clamp(0.0, 1.0);
                let i = (row + x) * 4;
                data[i] = (p[0].clamp(0.0, a) * 255.0).round() as u8;
                data[i + 1] = (p[1].clamp(0.0, a) * 255.0).round() as u8;
                data[i + 2] = (p[2].clamp(0.0, a) * 255.0).round() as u8;
                data[i + 3] = (a * 255.0).round() as u8;
            }
        }
    } else {
        let mut buf = vec![[0.0f32; 4]; w * h];
        for (dst, sp) in buf.iter_mut().zip(data.chunks_exact(4)) {
            *dst = [
                sp[0] as f32 * inv_255,
                sp[1] as f32 * inv_255,
                sp[2] as f32 * inv_255,
                sp[3] as f32 * inv_255,
            ];
        }
        let mut tmp = vec![[0.0f32; 4]; w * h];
        let r = ((blur_px * 0.65).round() as usize).clamp(1, 6);
        box_blur_rgba_3pass(&mut buf, &mut tmp, w, h, r);
        for (dst, p) in data.chunks_exact_mut(4).zip(buf.iter()) {
            let a = p[3].clamp(0.0, 1.0);
            dst[0] = (p[0].clamp(0.0, a) * 255.0).round() as u8;
            dst[1] = (p[1].clamp(0.0, a) * 255.0).round() as u8;
            dst[2] = (p[2].clamp(0.0, a) * 255.0).round() as u8;
            dst[3] = (a * 255.0).round() as u8;
        }
    }
}

fn box_blur_rgba_3pass(
    buf: &mut [[f32; 4]],
    tmp: &mut [[f32; 4]],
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
        for y in 0..h {
            let row = y * w;
            let mut sum = [0.0f32; 4];
            for k in -r_i..=r_i {
                let p = buf[row + k.clamp(0, w_max) as usize];
                sum[0] += p[0];
                sum[1] += p[1];
                sum[2] += p[2];
                sum[3] += p[3];
            }
            for x in 0..w {
                tmp[row + x] = [sum[0] * inv_k, sum[1] * inv_k, sum[2] * inv_k, sum[3] * inv_k];
                let po = buf[row + (x as isize - r_i).clamp(0, w_max) as usize];
                let pn = buf[row + (x as isize + r_i + 1).clamp(0, w_max) as usize];
                sum[0] += pn[0] - po[0];
                sum[1] += pn[1] - po[1];
                sum[2] += pn[2] - po[2];
                sum[3] += pn[3] - po[3];
            }
        }
        for x in 0..w {
            let mut sum = [0.0f32; 4];
            for k in -r_i..=r_i {
                let p = tmp[k.clamp(0, h_max) as usize * w + x];
                sum[0] += p[0];
                sum[1] += p[1];
                sum[2] += p[2];
                sum[3] += p[3];
            }
            for y in 0..h {
                buf[y * w + x] = [sum[0] * inv_k, sum[1] * inv_k, sum[2] * inv_k, sum[3] * inv_k];
                let po = tmp[(y as isize - r_i).clamp(0, h_max) as usize * w + x];
                let pn = tmp[(y as isize + r_i + 1).clamp(0, h_max) as usize * w + x];
                sum[0] += pn[0] - po[0];
                sum[1] += pn[1] - po[1];
                sum[2] += pn[2] - po[2];
                sum[3] += pn[3] - po[3];
            }
        }
    }
}

#[inline]
fn sample_rgba_f32_bilinear(buf: &[[f32; 4]], w: usize, h: usize, u: f32, v: f32) -> [f32; 4] {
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
        p00[3] * w00 + p10[3] * w10 + p01[3] * w01 + p11[3] * w11,
    ]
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

    #[test]
    fn cinema_passes_zero_amount_are_byte_identical_and_grain_deterministic() {
        let mut pm = Pixmap::new(96, 64).unwrap();
        pm.fill(Color::from_rgba8(64, 128, 200, 255));
        let orig = pm.data().to_vec();
        let mut pf = PostFxScratch::new(96, 64);

        pf.apply_zoom_blur(&mut pm, 0.0, [0.5, 0.5]);
        assert_eq!(pm.data(), orig.as_slice());

        pf.apply_chromatic_aberration(&mut pm, 0.0);
        assert_eq!(pm.data(), orig.as_slice());

        pf.apply_anamorphic_flare(&mut pm, 0.0, None, None);
        assert_eq!(pm.data(), orig.as_slice());

        PostFxScratch::apply_color_grade_vignette_grain(&mut pm, &ColorGradeSpec::default(), 0.0, 0.0, 5);
        assert_eq!(pm.data(), orig.as_slice());

        // Edge-clamping safety on extreme CA split
        pf.apply_chromatic_aberration(&mut pm, 12.0);
        assert_eq!(pm.data().len(), orig.len());

        // Deterministic grain per frame_idx
        let mut g1 = Pixmap::new(64, 64).unwrap();
        let mut g2 = Pixmap::new(64, 64).unwrap();
        let mut g3 = Pixmap::new(64, 64).unwrap();
        g1.fill(Color::from_rgba8(120, 120, 120, 255));
        g2.fill(Color::from_rgba8(120, 120, 120, 255));
        g3.fill(Color::from_rgba8(120, 120, 120, 255));
        PostFxScratch::apply_color_grade_vignette_grain(&mut g1, &ColorGradeSpec::default(), 0.0, 0.05, 7);
        PostFxScratch::apply_color_grade_vignette_grain(&mut g2, &ColorGradeSpec::default(), 0.0, 0.05, 7);
        PostFxScratch::apply_color_grade_vignette_grain(&mut g3, &ColorGradeSpec::default(), 0.0, 0.05, 8);
        assert_eq!(g1.data(), g2.data());
        assert_ne!(g1.data(), g3.data());
    }

    #[test]
    fn dof_coc_symmetric_and_premul_blur_has_zero_dark_fringe() {
        assert_eq!(compute_coc_blur_px(200.0, 200.0, 1.5, 18.0), 0.0);
        assert_eq!(compute_coc_blur_px(200.0, 0.0, 0.0, 18.0), 0.0);
        let front = compute_coc_blur_px(-150.0, 50.0, 1.0, 18.0);
        let back = compute_coc_blur_px(250.0, 50.0, 1.0, 18.0);
        assert!((front - back).abs() < 1e-4 && front > 1.0);

        // Pure white disc on transparent canvas -> blurred edge MUST stay pure white (r==g==b==a, zero dark fringe!)
        let mut pm = Pixmap::new(128, 128).unwrap();
        let c = PathBuilder::from_circle(64.0, 64.0, 24.0).unwrap();
        let mut p = Paint::default();
        p.set_color(Color::from_rgba8(255, 255, 255, 255));
        pm.fill_path(&c, &p, FillRule::Winding, Transform::identity(), None);
        blur_premul_pixmap(&mut pm, 10.0);
        let mut semi_checked = 0usize;
        for px in pm.data().chunks_exact(4) {
            let a = px[3];
            if a > 10 && a < 245 {
                assert!((px[0] as i32 - a as i32).abs() <= 2, "dark fringe detected: {:?}", px);
                assert!((px[1] as i32 - a as i32).abs() <= 2, "dark fringe detected: {:?}", px);
                assert!((px[2] as i32 - a as i32).abs() <= 2, "dark fringe detected: {:?}", px);
                semi_checked += 1;
            }
        }
        assert!(semi_checked > 50, "expected semi-transparent blurred edge pixels");
    }
}
