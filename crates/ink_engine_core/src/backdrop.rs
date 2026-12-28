//! 2.5D multi-plane parallax backdrop cache (`0.35x` pre-rendered seamless far layer)
//! and zero-allocation analytical foreground depth plane (`1.25x` motes & far-edge silhouettes).

use crate::ink::{boil_hash, frame_margins, BackdropStyle, ThemeConfig};
use crate::noise;
use crate::physics::CameraState;
use crate::schema::{DepthPreset, Theme};
use std::f32::consts::PI;
use tiny_skia::{
    Color, FillRule, LineCap, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

/// Pre-rendered static backdrop cache reused across every frame so 2.07M-pixel
/// gradient/vignette/grain/grid generation and the `0.35x` far parallax layer run once per session.
pub struct BackdropCache {
    base: Pixmap,
    far_layer: Option<Pixmap>,
    preset: DepthPreset,
}

impl BackdropCache {
    /// Creates a flat backdrop cache with no parallax depth layer (backward-compatible helper).
    #[cfg(test)]
    pub fn new(w: u32, h: u32, cfg: &ThemeConfig) -> Self {
        Self::new_with_depth(w, h, cfg, DepthPreset::None)
    }

    /// Creates a backdrop cache with an optional pre-rendered horizontally seamless `0.35x` far layer.
    pub fn new_with_depth(w: u32, h: u32, cfg: &ThemeConfig, preset: DepthPreset) -> Self {
        let mut base = Pixmap::new(w, h).expect("valid backdrop resolution");
        let data = base.data_mut();
        let cx = w as f32 * 0.5;
        let cy = h as f32 * 0.5;
        let max_d = (cx * cx + cy * cy).sqrt().max(1.0);

        let top = [
            cfg.bg.red() * 255.0,
            cfg.bg.green() * 255.0,
            cfg.bg.blue() * 255.0,
        ];
        let bot = [
            cfg.bg_bottom.red() * 255.0,
            cfg.bg_bottom.green() * 255.0,
            cfg.bg_bottom.blue() * 255.0,
        ];

        match cfg.backdrop_style {
            BackdropStyle::ParchmentGrain | BackdropStyle::BlueprintGrid => {
                let grain_amp = match cfg.backdrop_style {
                    BackdropStyle::ParchmentGrain => 7.5f32,
                    _ => 3.5f32,
                };
                for y in 0..h {
                    let dy = y as f32 - cy;
                    for x in 0..w {
                        let dx = x as f32 - cx;
                        let vig = ((dx * dx + dy * dy).sqrt() / max_d).powf(2.1) * 0.16;
                        let n = boil_hash(x.wrapping_mul(73) ^ y.wrapping_mul(191), 9, 0) * grain_amp;
                        let idx = ((y * w + x) * 4) as usize;
                        for ch in 0..3 {
                            let v = top[ch] * (1.0 - vig) + n;
                            data[idx + ch] = v.clamp(0.0, 255.0) as u8;
                        }
                        data[idx + 3] = 255;
                    }
                }
            }
            BackdropStyle::VintageSlatePaper => {
                for y in 0..h {
                    let ty = y as f32 / (h.max(2) - 1) as f32;
                    let dy = y as f32 - cy;
                    for x in 0..w {
                        let dx = x as f32 - cx;
                        let vig = ((dx * dx + dy * dy).sqrt() / max_d).powf(2.0) * 0.18;
                        let n = boil_hash(x.wrapping_mul(79) ^ y.wrapping_mul(173), 11, 0) * 6.5;
                        let idx = ((y * w + x) * 4) as usize;
                        for ch in 0..3 {
                            let grad = top[ch] + (bot[ch] - top[ch]) * ty;
                            let v = grad * (1.0 - vig) + n;
                            data[idx + ch] = v.clamp(0.0, 255.0) as u8;
                        }
                        data[idx + 3] = 255;
                    }
                }
            }
            BackdropStyle::TwilightGradient => {
                for y in 0..h {
                    let ty = y as f32 / (h.max(2) - 1) as f32;
                    let dy = (y as f32 - cy * 0.85) / (h as f32 * 0.72);
                    for x in 0..w {
                        let dx = (x as f32 - cx) / (w as f32 * 0.58);
                        let radial = (1.0 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
                        let lift = radial * radial * 24.0;
                        let idx = ((y * w + x) * 4) as usize;
                        data[idx] =
                            (top[0] + (bot[0] - top[0]) * ty + lift * 0.85).clamp(0.0, 255.0) as u8;
                        data[idx + 1] =
                            (top[1] + (bot[1] - top[1]) * ty + lift * 0.55).clamp(0.0, 255.0) as u8;
                        data[idx + 2] =
                            (top[2] + (bot[2] - top[2]) * ty + lift * 1.4).clamp(0.0, 255.0) as u8;
                        data[idx + 3] = 255;
                    }
                }
            }
        }

        match cfg.backdrop_style {
            BackdropStyle::BlueprintGrid => {
                let mut minor_paint = Paint::default();
                minor_paint.set_color(cfg.grid);
                minor_paint.anti_alias = false;
                let mut major_paint = Paint::default();
                major_paint.set_color(Color::from_rgba8(96, 168, 224, 88));
                major_paint.anti_alias = false;

                let minor_stroke = Stroke {
                    width: 1.0,
                    ..Stroke::default()
                };
                let major_stroke = Stroke {
                    width: 1.6,
                    ..Stroke::default()
                };

                let step = (w / 32).max(24);
                let mut x = 0;
                let mut col = 0;
                while x < w {
                    let mut pb = PathBuilder::new();
                    pb.move_to(x as f32, 0.0);
                    pb.line_to(x as f32, h as f32);
                    if let Some(p) = pb.finish() {
                        let is_major = col % 4 == 0;
                        base.stroke_path(
                            &p,
                            if is_major { &major_paint } else { &minor_paint },
                            if is_major { &major_stroke } else { &minor_stroke },
                            Transform::identity(),
                            None,
                        );
                    }
                    x += step;
                    col += 1;
                }
                let mut y = 0;
                let mut row = 0;
                while y < h {
                    let mut pb = PathBuilder::new();
                    pb.move_to(0.0, y as f32);
                    pb.line_to(w as f32, y as f32);
                    if let Some(p) = pb.finish() {
                        let is_major = row % 4 == 0;
                        base.stroke_path(
                            &p,
                            if is_major { &major_paint } else { &minor_paint },
                            if is_major { &major_stroke } else { &minor_stroke },
                            Transform::identity(),
                            None,
                        );
                    }
                    y += step;
                    row += 1;
                }
            }
            BackdropStyle::VintageSlatePaper => {
                let (_, inner_m) = frame_margins(w, h);
                let mut paint = Paint::default();
                paint.set_color(cfg.grid);
                paint.anti_alias = true;
                let stroke = Stroke {
                    width: 1.0,
                    ..Stroke::default()
                };
                let mut y = inner_m + 14.0;
                let max_y = h as f32 * 0.40;
                while y < max_y {
                    let mut pb = PathBuilder::new();
                    pb.move_to(inner_m, y);
                    pb.line_to(w as f32 - inner_m, y);
                    if let Some(p) = pb.finish() {
                        base.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
                    }
                    y += 14.0;
                }
            }
            BackdropStyle::TwilightGradient => {
                let (_, inner_m) = frame_margins(w, h);
                let usable_w = (w as f32 - 2.0 * inner_m).max(1.0);
                let usable_h = (h as f32 * 0.72 - inner_m).max(1.0);
                for s in 0..46u32 {
                    let rx = boil_hash(701, s, 0) * 0.5 + 0.5;
                    let ry = boil_hash(709, s, 0) * 0.5 + 0.5;
                    let sr = 1.2 + (boil_hash(719, s, 0) * 0.5 + 0.5) * 2.4;
                    let sx = inner_m + rx * usable_w;
                    let sy = inner_m + ry * usable_h;
                    if let Some(dot) = PathBuilder::from_circle(sx, sy, sr) {
                        let mut p = Paint::default();
                        let alpha = if s % 5 == 0 { 0.55 } else { 0.28 };
                        let col = if s % 7 == 0 {
                            Color::from_rgba8(140, 238, 255, (alpha * 255.0) as u8)
                        } else if s % 11 == 0 {
                            Color::from_rgba8(255, 224, 148, (alpha * 255.0) as u8)
                        } else {
                            Color::from_rgba8(226, 222, 255, (alpha * 255.0) as u8)
                        };
                        p.set_color(col);
                        p.anti_alias = true;
                        base.fill_path(&dot, &p, FillRule::Winding, Transform::identity(), None);
                    }
                }
            }
            BackdropStyle::ParchmentGrain => {
                draw_engraving_sky_etching(&mut base, cfg, 0);
            }
        }

        let resolved = match preset {
            DepthPreset::None | DepthPreset::Auto => DepthPreset::None,
            other => other,
        };
        let far_layer = match resolved {
            DepthPreset::None | DepthPreset::Auto => None,
            p => Some(build_far_parallax_layer(w, h, cfg, p)),
        };

        Self {
            base,
            far_layer,
            preset: resolved,
        }
    }

    pub fn preset(&self) -> DepthPreset {
        self.preset
    }

    /// Blits cached static backdrop into `dst` (flat, zero boil, zero parallax).
    #[allow(dead_code)]
    pub fn apply_to(&self, dst: &mut Pixmap, _cfg: &ThemeConfig, _boil_step: u32) {
        dst.data_mut().copy_from_slice(self.base.data());
    }

    /// Blits cached static backdrop and composites the horizontally seamless `0.35x` far parallax layer.
    pub fn apply_to_with_camera(
        &self,
        dst: &mut Pixmap,
        cam: CameraState,
        scene_w: f32,
        scene_h: f32,
        res_scale: f32,
    ) {
        dst.data_mut().copy_from_slice(self.base.data());
        let Some(ref far) = self.far_layer else {
            return;
        };

        let w = dst.width() as i32;
        let h = dst.height() as i32;
        if w <= 0 || h <= 0 || far.width() != dst.width() || far.height() != dst.height() {
            return;
        }

        let shift_x = ((cam.target.x - scene_w * 0.5) * 0.35 * res_scale).round() as i32;
        let max_sy = (h as f32 * 0.16) as i32;
        let shift_y = ((cam.target.y - scene_h * 0.5) * 0.18 * res_scale)
            .round()
            .clamp(-max_sy as f32, max_sy as f32) as i32;

        let uw = w as usize;
        let row_bytes = uw * 4;
        let wrap_x = shift_x.rem_euclid(w) as usize;
        let src = far.data();
        let data = dst.data_mut();

        for y in 0..h {
            let sy = (y + shift_y).clamp(0, h - 1) as usize;
            let s_row = sy * row_bytes;
            let d_row = y as usize * row_bytes;

            // Split horizontally into two contiguous slices to eliminate per-pixel modulo.
            let first_len = uw - wrap_x;
            blend_premul_span(
                &mut data[d_row..d_row + first_len * 4],
                &src[s_row + wrap_x * 4..s_row + row_bytes],
            );
            if wrap_x > 0 {
                blend_premul_span(
                    &mut data[d_row + first_len * 4..d_row + row_bytes],
                    &src[s_row..s_row + wrap_x * 4],
                );
            }
        }
    }

    /// Restores the 4 outer margin strips from `self.base` (clipping all world/FX/glow cleanly
    /// inside the inner picture frame — fixes BUG-03) and draws the crisp double border on top.
    pub fn clip_and_draw_frame_border(&self, dst: &mut Pixmap, cfg: &ThemeConfig) {
        let w = dst.width();
        let h = dst.height();
        let (outer_m, inner_m) = frame_margins(w, h);
        let ix0 = (inner_m.ceil() as usize).min(w as usize);
        let iy0 = (inner_m.ceil() as usize).min(h as usize);
        let ix1 = ((w as f32 - inner_m).floor() as usize).clamp(ix0, w as usize);
        let iy1 = ((h as f32 - inner_m).floor() as usize).clamp(iy0, h as usize);

        let src = self.base.data();
        let data = dst.data_mut();
        let row_bytes = w as usize * 4;

        if iy0 > 0 {
            let top_end = iy0 * row_bytes;
            data[..top_end].copy_from_slice(&src[..top_end]);
        }
        if iy1 < h as usize {
            let bot_start = iy1 * row_bytes;
            data[bot_start..].copy_from_slice(&src[bot_start..]);
        }
        let left_bytes = ix0 * 4;
        let right_start = ix1 * 4;
        for y in iy0..iy1 {
            let r_off = y * row_bytes;
            if left_bytes > 0 {
                data[r_off..r_off + left_bytes].copy_from_slice(&src[r_off..r_off + left_bytes]);
            }
            if right_start < row_bytes {
                data[r_off + right_start..r_off + row_bytes]
                    .copy_from_slice(&src[r_off + right_start..r_off + row_bytes]);
            }
        }

        let border_ink = match cfg.theme {
            Theme::KurzgesagtVector => Color::from_rgba8(146, 138, 224, 210),
            _ => cfg.ink_soft,
        };
        if let Some(r1) = Rect::from_xywh(
            outer_m,
            outer_m,
            w as f32 - 2.0 * outer_m,
            h as f32 - 2.0 * outer_m,
        ) {
            let p = PathBuilder::from_rect(r1);
            let mut paint = Paint::default();
            paint.set_color(border_ink);
            paint.anti_alias = true;
            let stroke = Stroke {
                width: 2.2,
                ..Stroke::default()
            };
            dst.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
        }
        if let Some(r2) = Rect::from_xywh(
            inner_m,
            inner_m,
            w as f32 - 2.0 * inner_m,
            h as f32 - 2.0 * inner_m,
        ) {
            let p = PathBuilder::from_rect(r2);
            let mut paint = Paint::default();
            paint.set_color(cfg.grid);
            paint.anti_alias = true;
            let stroke = Stroke {
                width: 1.2,
                ..Stroke::default()
            };
            dst.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
        }
    }

    #[cfg(test)]
    pub fn base_data(&self) -> &[u8] {
        self.base.data()
    }
}

#[inline]
fn blend_premul_span(dst: &mut [u8], src: &[u8]) {
    for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        let sa = s[3] as u32;
        if sa == 0 {
            continue;
        }
        if sa == 255 {
            d.copy_from_slice(s);
        } else {
            let inv = 255 - sa;
            d[0] = (s[0] as u32 + ((d[0] as u32 * inv + 127) / 255)).min(255) as u8;
            d[1] = (s[1] as u32 + ((d[1] as u32 * inv + 127) / 255)).min(255) as u8;
            d[2] = (s[2] as u32 + ((d[2] as u32 * inv + 127) / 255)).min(255) as u8;
            d[3] = 255;
        }
    }
}

fn draw_engraving_sky_etching(pixmap: &mut Pixmap, cfg: &ThemeConfig, boil_step: u32) {
    let w = pixmap.width();
    let h = pixmap.height();
    let (_, inner_m) = frame_margins(w, h);
    let mut paint = Paint::default();
    paint.set_color(cfg.grid);
    paint.anti_alias = true;
    let stroke = Stroke {
        width: 1.0,
        ..Stroke::default()
    };
    let margin = inner_m + 2.0;
    let mut y = margin + 12.0;
    let max_y = h as f32 * 0.34;
    let mut i = 0u32;
    while y < max_y {
        let mut pb = PathBuilder::new();
        let jitter = boil_hash(808, i, boil_step) * 0.6;
        pb.move_to(margin, y + jitter);
        pb.line_to(w as f32 - margin, y - jitter);
        if let Some(p) = pb.finish() {
            pixmap.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
        }
        y += 10.0;
        i += 1;
    }
}

#[inline]
fn rgba_with_alpha(c: Color, alpha: f32) -> Color {
    Color::from_rgba(c.red(), c.green(), c.blue(), alpha.clamp(0.0, 1.0)).unwrap_or(c)
}

fn fill_rect_wrapped(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, color: Color) {
    let pw = pm.width() as f32;
    let mut p = Paint::default();
    p.set_color(color);
    p.anti_alias = true;
    for off in [-pw, 0.0, pw] {
        let rx = x + off;
        if rx + w < 0.0 || rx > pw {
            continue;
        }
        if let Some(r) = Rect::from_xywh(rx, y, w.max(0.5), h.max(0.5)) {
            pm.fill_path(&PathBuilder::from_rect(r), &p, FillRule::Winding, Transform::identity(), None);
        }
    }
}

fn fill_circle_wrapped(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, color: Color) {
    let pw = pm.width() as f32;
    let mut p = Paint::default();
    p.set_color(color);
    p.anti_alias = true;
    for off in [-pw, 0.0, pw] {
        let x = cx + off;
        if x + r < 0.0 || x - r > pw {
            continue;
        }
        if let Some(c) = PathBuilder::from_circle(x, cy, r.max(0.5)) {
            pm.fill_path(&c, &p, FillRule::Winding, Transform::identity(), None);
        }
    }
}

fn build_far_parallax_layer(w: u32, h: u32, cfg: &ThemeConfig, preset: DepthPreset) -> Pixmap {
    let mut pm = Pixmap::new(w, h).expect("valid far parallax pixmap");
    let wf = w as f32;
    let hf = h as f32;

    match preset {
        DepthPreset::Industrial => {
            let (col_tint, arch_tint, haze_tint) = match cfg.theme {
                Theme::KurzgesagtVector => (
                    Color::from_rgba8(116, 108, 198, 255),
                    Color::from_rgba8(82, 184, 214, 255),
                    Color::from_rgba8(74, 58, 146, 255),
                ),
                Theme::Blueprint => (
                    Color::from_rgba8(82, 152, 212, 255),
                    Color::from_rgba8(72, 224, 255, 255),
                    Color::from_rgba8(24, 62, 106, 255),
                ),
                Theme::TintedEngraving => (
                    Color::from_rgba8(82, 104, 110, 255),
                    Color::from_rgba8(102, 122, 124, 255),
                    Color::from_rgba8(198, 208, 204, 255),
                ),
                Theme::Engraving => (
                    Color::from_rgba8(96, 86, 72, 255),
                    Color::from_rgba8(112, 100, 82, 255),
                    Color::from_rgba8(228, 216, 192, 255),
                ),
                Theme::MangaBw => (
                    Color::from_rgba8(58, 58, 64, 255),
                    Color::from_rgba8(32, 32, 36, 255),
                    Color::from_rgba8(228, 226, 220, 255),
                ),
            };

            // Soft atmospheric horizon haze band
            let haze_top = hf * 0.56;
            let haze_h = hf * 0.30;
            for band in 0..6u32 {
                let u = band as f32 / 5.0;
                let y = haze_top + u * haze_h * 0.72;
                let bh = haze_h * 0.32;
                let a = (0.045 + u * 0.032) * (1.0 - (u - 0.65).max(0.0) * 1.4).max(0.2);
                fill_rect_wrapped(&mut pm, 0.0, y, wf, bh, rgba_with_alpha(haze_tint, a));
            }

            // Distant far horizontal conduits
            for &(cy, th, al) in &[(0.49, 14.0, 0.14), (0.61, 20.0, 0.12)] {
                fill_rect_wrapped(
                    &mut pm,
                    0.0,
                    hf * cy,
                    wf,
                    th * (hf / 1080.0),
                    rgba_with_alpha(col_tint, al),
                );
                fill_rect_wrapped(
                    &mut pm,
                    0.0,
                    hf * cy + 2.0,
                    wf,
                    2.5,
                    rgba_with_alpha(arch_tint, al * 0.85),
                );
            }

            // Upper distant gantry girder + diagonal truss struts
            let dim_scale = wf.min(hf) / 1080.0;
            let bays = ((wf / 320.0).round() as usize).clamp(3, 6);
            let girder_y = hf * 0.14;
            let girder_h = hf * 0.10;
            let rail_h = (6.0 * dim_scale).max(2.0);
            fill_rect_wrapped(&mut pm, 0.0, girder_y, wf, rail_h, rgba_with_alpha(col_tint, 0.17));
            fill_rect_wrapped(
                &mut pm,
                0.0,
                girder_y + girder_h,
                wf,
                rail_h,
                rgba_with_alpha(col_tint, 0.16),
            );
            let strut_n = bays * 2;
            let bay_w = wf / strut_n as f32;
            let mut sp = Paint::default();
            sp.set_color(rgba_with_alpha(col_tint, 0.12));
            sp.anti_alias = true;
            let st = Stroke {
                width: (3.2 * dim_scale).max(1.2),
                line_cap: LineCap::Round,
                ..Stroke::default()
            };
            let mut pb = PathBuilder::new();
            for i in 0..strut_n {
                let x0 = i as f32 * bay_w;
                let x1 = x0 + bay_w;
                pb.move_to(x0, girder_y + rail_h * 0.5);
                pb.line_to(x1, girder_y + girder_h);
                pb.move_to(x1, girder_y + rail_h * 0.5);
                pb.line_to(x0, girder_y + girder_h);
            }
            if let Some(p) = pb.finish() {
                pm.stroke_path(&p, &sp, &st, Transform::identity(), None);
            }

            // Seamless distant support columns + subtle recessed arches
            let col_step = wf / bays as f32;
            let col_w = (col_step * 0.16).max(16.0);
            let mut ap = Paint::default();
            ap.set_color(rgba_with_alpha(arch_tint, 0.10));
            ap.anti_alias = true;
            let ast = Stroke {
                width: (7.0 * dim_scale).max(2.0),
                ..Stroke::default()
            };
            for i in 0..bays {
                let cx = i as f32 * col_step;
                fill_rect_wrapped(
                    &mut pm,
                    cx - col_w * 0.5,
                    girder_y,
                    col_w,
                    hf * 0.88 - girder_y,
                    rgba_with_alpha(col_tint, 0.16),
                );
                // Side recessed edge strip for architectural depth
                fill_rect_wrapped(
                    &mut pm,
                    cx + col_w * 0.22,
                    girder_y,
                    col_w * 0.28,
                    hf * 0.88 - girder_y,
                    rgba_with_alpha(col_tint, 0.09),
                );
                // Faint semicircular arch spanning to next column
                let arch_cx = cx + col_step * 0.5;
                let arch_cy = hf * 0.44;
                let arch_r = col_step * 0.44;
                let mut apb = PathBuilder::new();
                for s in 0..=16 {
                    let a = PI + (s as f32 / 16.0) * PI;
                    let pt_x = arch_cx + a.cos() * arch_r;
                    let pt_y = arch_cy + a.sin() * (arch_r * 0.52);
                    if s == 0 {
                        apb.move_to(pt_x, pt_y);
                    } else {
                        apb.line_to(pt_x, pt_y);
                    }
                }
                if let Some(arch_path) = apb.finish() {
                    for off in [-wf, 0.0, wf] {
                        pm.stroke_path(
                            &arch_path,
                            &ap,
                            &ast,
                            Transform::from_translate(off, 0.0),
                            None,
                        );
                    }
                }
            }
        }
        DepthPreset::Microscopic => {
            let (c1, c2, c3) = match cfg.theme {
                Theme::KurzgesagtVector => (
                    Color::from_rgba8(64, 214, 232, 255),
                    Color::from_rgba8(152, 112, 242, 255),
                    Color::from_rgba8(232, 108, 152, 255),
                ),
                Theme::Blueprint => (
                    Color::from_rgba8(72, 214, 255, 255),
                    Color::from_rgba8(96, 152, 242, 255),
                    Color::from_rgba8(72, 238, 198, 255),
                ),
                _ => (
                    Color::from_rgba8(82, 148, 146, 255),
                    Color::from_rgba8(136, 118, 152, 255),
                    Color::from_rgba8(186, 122, 114, 255),
                ),
            };

            // 2 seamless undulating translucent distant stromal / vessel contours
            let min_scale = wf.min(hf) / 1080.0;
            for (li, &(base_y, amp, thick, col)) in [
                (0.28f32, 28.0f32, 46.0f32, c1),
                (0.74f32, 34.0f32, 54.0f32, c2),
            ]
            .iter()
            .enumerate()
            {
                let mut pb = PathBuilder::new();
                let segs = 48usize;
                for s in 0..=segs {
                    let u = s as f32 / segs as f32;
                    let ang = u * PI * 2.0;
                    let y = hf * base_y
                        + (ang * 2.0 + li as f32 * 1.4).sin() * amp * min_scale
                        + (ang * 4.0 - li as f32 * 0.8).cos() * amp * 0.32 * min_scale;
                    let x = u * wf;
                    if s == 0 {
                        pb.move_to(x, y);
                    } else {
                        pb.line_to(x, y);
                    }
                }
                if let Some(p) = pb.finish() {
                    let mut paint = Paint::default();
                    paint.set_color(rgba_with_alpha(col, 0.08));
                    paint.anti_alias = true;
                    let st = Stroke {
                        width: thick * min_scale,
                        line_cap: LineCap::Round,
                        ..Stroke::default()
                    };
                    pm.stroke_path(&p, &paint, &st, Transform::identity(), None);
                }
            }

            // 24 soft out-of-focus deep plasma bokeh orbs (wrapped across 0..w)
            let palette = [c1, c2, c3];
            for i in 0..24u32 {
                let cx = (boil_hash(3011, i, 0) * 0.5 + 0.5) * wf;
                let cy = (0.12 + (boil_hash(3023, i, 0) * 0.5 + 0.5) * 0.76) * hf;
                let r = (24.0 + (boil_hash(3037, i, 0) * 0.5 + 0.5) * 62.0) * min_scale;
                let col = palette[(i % 3) as usize];
                let a = 0.055 + (boil_hash(3049, i, 0) * 0.5 + 0.5) * 0.075;
                fill_circle_wrapped(&mut pm, cx, cy, r, rgba_with_alpha(col, a * 0.55));
                fill_circle_wrapped(&mut pm, cx, cy, r * 0.62, rgba_with_alpha(col, a));
            }
        }
        DepthPreset::BlueprintCad => {
            let line_col = cfg.cyan;
            let soft_col = cfg.ink_soft;

            // Secondary horizontal elevation datum lines + vertical tick marks
            for &(yf, al) in &[(0.24f32, 0.14), (0.52, 0.11), (0.76, 0.14)] {
                fill_rect_wrapped(
                    &mut pm,
                    0.0,
                    hf * yf,
                    wf,
                    1.2,
                    rgba_with_alpha(line_col, al),
                );
                let ticks = 24usize;
                for t in 0..ticks {
                    let tx = (t as f32 / ticks as f32) * wf;
                    let th = if t % 4 == 0 { 14.0 } else { 7.0 };
                    fill_rect_wrapped(
                        &mut pm,
                        tx,
                        hf * yf - th * 0.5,
                        1.2,
                        th,
                        rgba_with_alpha(line_col, al * 1.1),
                    );
                }
            }

            // Seamless structural grid crosshairs (+)
            let min_dim = wf.min(hf);
            let cols = ((wf / 320.0).round() as usize).clamp(3, 6);
            let rows = ((hf / 360.0).round() as usize).clamp(3, 6);
            let mut pb = PathBuilder::new();
            for r in 0..rows {
                let cy = hf * ((r as f32 + 0.5) / rows as f32);
                for c in 0..cols {
                    let cx = (c as f32 + 0.5) * (wf / cols as f32);
                    let arm = 12.0 * (min_dim / 1080.0).max(0.5);
                    pb.move_to(cx - arm, cy);
                    pb.line_to(cx + arm, cy);
                    pb.move_to(cx, cy - arm);
                    pb.line_to(cx, cy + arm);
                }
            }
            if let Some(p) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(rgba_with_alpha(soft_col, 0.20));
                paint.anti_alias = true;
                pm.stroke_path(
                    &p,
                    &paint,
                    &Stroke {
                        width: 1.4,
                        ..Stroke::default()
                    },
                    Transform::identity(),
                    None,
                );
            }

            // Subtle faint circular drafting compass arcs
            for &(cx_f, cy_f, r_f) in &[(0.28f32, 0.44f32, 0.22f32), (0.76, 0.50, 0.26)] {
                let cx = cx_f * wf;
                let cy = cy_f * hf;
                let r = r_f * min_dim;
                for off in [-wf, 0.0, wf] {
                    if let Some(c) = PathBuilder::from_circle(cx + off, cy, r) {
                        let mut cp = Paint::default();
                        cp.set_color(rgba_with_alpha(line_col, 0.11));
                        cp.anti_alias = true;
                        pm.stroke_path(
                            &c,
                            &cp,
                            &Stroke {
                                width: 1.6,
                                ..Stroke::default()
                            },
                            Transform::identity(),
                            None,
                        );
                    }
                }
            }
        }
        DepthPreset::None | DepthPreset::Auto => {}
    }

    pm
}

/// Zero-allocation analytical `1.25x` foreground depth pass:
/// soft drifting dust motes / plasma spores plus subtle far-edge framing silhouettes.
#[allow(clippy::too_many_arguments)]
pub fn draw_foreground_depth_plane(
    pixmap: &mut Pixmap,
    preset: DepthPreset,
    cfg: &ThemeConfig,
    cam: CameraState,
    real_time: f32,
    scene_w: f32,
    scene_h: f32,
    res_scale: f32,
) {
    if matches!(preset, DepthPreset::None | DepthPreset::Auto) {
        return;
    }

    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;
    let fg_shift_x = (cam.target.x - scene_w * 0.5) * 1.25 * res_scale;
    let fg_shift_y = (cam.target.y - scene_h * 0.5) * 0.32 * res_scale;

    // 1. 20 soft drifting dust motes / plasma spores scrolling at 1.25x parallax
    let mote_color = match preset {
        DepthPreset::Microscopic => match cfg.theme {
            Theme::KurzgesagtVector => Color::from_rgba8(148, 244, 255, 255),
            _ => cfg.cyan,
        },
        DepthPreset::BlueprintCad => cfg.cyan,
        DepthPreset::Industrial | DepthPreset::Auto | DepthPreset::None => match cfg.theme {
            Theme::KurzgesagtVector => Color::from_rgba8(232, 224, 255, 255),
            Theme::Blueprint => cfg.cyan,
            _ => cfg.ink_soft,
        },
    };
    let span_x = w + 160.0 * res_scale;
    let span_y = h + 80.0 * res_scale;
    for i in 0..20u32 {
        let base_x = (boil_hash(9101, i, 0) * 0.5 + 0.5) * span_x;
        let base_y = (boil_hash(9109, i, 0) * 0.5 + 0.5) * span_y;
        let seed = 9200u64 + i as u64 * 37;
        let drift_x = noise::fbm_1d(real_time * 0.32 + i as f32 * 0.9, 2, seed) * 26.0 * res_scale;
        let drift_y = noise::fbm_1d(real_time * 0.28 + i as f32 * 1.7, 2, seed ^ 0x55AA) * 18.0 * res_scale;
        let sx = (base_x - fg_shift_x + drift_x).rem_euclid(span_x) - 80.0 * res_scale;
        let sy = (base_y - fg_shift_y + drift_y).rem_euclid(span_y) - 40.0 * res_scale;
        let r = (2.0 + (boil_hash(9127, i, 0) * 0.5 + 0.5) * 3.5) * res_scale;
        let a = 0.10 + (boil_hash(9133, i, 0) * 0.5 + 0.5) * 0.12;
        if let Some(c) = PathBuilder::from_circle(sx, sy, r.max(1.0)) {
            let mut p = Paint::default();
            p.set_color(rgba_with_alpha(mote_color, a));
            p.anti_alias = true;
            pixmap.fill_path(&c, &p, FillRule::Winding, Transform::identity(), None);
        }
    }

    // 2. Subtle far-edge foreground framing silhouettes scrolling at 1.25x
    match preset {
        DepthPreset::Industrial => {
            let post_period = w.max(h * 0.72) * 1.15;
            let post_w = (28.0 * res_scale).max(8.0);
            let sil_col = match cfg.theme {
                Theme::KurzgesagtVector => Color::from_rgba8(14, 12, 34, 255),
                Theme::Blueprint => Color::from_rgba8(8, 22, 42, 255),
                _ => cfg.ink,
            };
            let px = ((w * 0.12) - fg_shift_x).rem_euclid(post_period) - post_w;
            if let Some(r) = Rect::from_xywh(px, 0.0, post_w, h) {
                let mut p = Paint::default();
                p.set_color(rgba_with_alpha(sil_col, 0.12));
                p.anti_alias = true;
                pixmap.fill_path(
                    &PathBuilder::from_rect(r),
                    &p,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
            // Subtle bottom/top corner bracket edge along scrolling post
            let br_w = post_w * 2.8;
            let br_h = (16.0 * res_scale).max(4.0);
            for by in [0.0, h - br_h] {
                if let Some(r) = Rect::from_xywh(px - (br_w - post_w) * 0.5, by, br_w, br_h) {
                    let mut p = Paint::default();
                    p.set_color(rgba_with_alpha(sil_col, 0.14));
                    p.anti_alias = true;
                    pixmap.fill_path(
                        &PathBuilder::from_rect(r),
                        &p,
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            }
        }
        DepthPreset::Microscopic => {
            let wisp_col = match cfg.theme {
                Theme::KurzgesagtVector => Color::from_rgba8(116, 232, 255, 255),
                _ => cfg.cyan,
            };
            let period = w * 1.15;
            for i in 0..4u32 {
                let edge_y = if i % 2 == 0 {
                    h * 0.04
                } else {
                    h * 0.96
                };
                let wx = ((i as f32 * period * 0.27) - fg_shift_x).rem_euclid(period) - 120.0 * res_scale;
                let rx = (110.0 + (i % 2) as f32 * 45.0) * res_scale;
                let ry = (34.0 + (i % 3) as f32 * 10.0) * res_scale;
                if let Some(ov) = Rect::from_xywh(wx - rx, edge_y - ry, rx * 2.0, ry * 2.0) {
                    if let Some(path) = PathBuilder::from_oval(ov) {
                        let mut p = Paint::default();
                        p.set_color(rgba_with_alpha(wisp_col, 0.09));
                        p.anti_alias = true;
                        pixmap.fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
                    }
                }
            }
        }
        DepthPreset::BlueprintCad => {
            let (_, inner_m) = frame_margins(pixmap.width(), pixmap.height());
            let tick_spacing = (90.0 * res_scale).max(16.0);
            let offset = (-fg_shift_x).rem_euclid(tick_spacing);
            let mut pb = PathBuilder::new();
            let mut x = offset;
            while x < w {
                pb.move_to(x, inner_m);
                pb.line_to(x, inner_m + 10.0 * res_scale);
                pb.move_to(x, h - inner_m - 10.0 * res_scale);
                pb.line_to(x, h - inner_m);
                x += tick_spacing;
            }
            if let Some(p) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(rgba_with_alpha(cfg.cyan, 0.16));
                paint.anti_alias = true;
                pixmap.stroke_path(
                    &p,
                    &paint,
                    &Stroke {
                        width: 1.4,
                        ..Stroke::default()
                    },
                    Transform::identity(),
                    None,
                );
            }
        }
        DepthPreset::None | DepthPreset::Auto => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::Vec2;

    #[test]
    fn parallax_panning_extreme_coords_never_panics_or_leaves_blanks() {
        let presets = [
            (DepthPreset::Industrial, Theme::KurzgesagtVector),
            (DepthPreset::Microscopic, Theme::KurzgesagtVector),
            (DepthPreset::BlueprintCad, Theme::Blueprint),
        ];
        for (preset, theme) in presets {
            let cfg = ThemeConfig::for_theme(theme);
            let cache = BackdropCache::new_with_depth(320, 180, &cfg, preset);
            let mut pm = Pixmap::new(320, 180).unwrap();
            for tx in [-2000.0f32, -450.0, 960.0, 2400.0, 4000.0] {
                for ty in [-800.0f32, 540.0, 2000.0] {
                    let cam = CameraState {
                        target: Vec2::new(tx, ty),
                        zoom: 1.0,
                        shake_offset: Vec2::default(),
                        roll_rad: 0.0,
                        fov_deg: 0.0,
                        cam_z: 0.0,
                        tilt_deg: 0.0,
                        focus_z: 0.0,
                        aperture: 0.0,
                        d_ref: 0.0,
                    };
                    cache.apply_to_with_camera(&mut pm, cam, 1920.0, 1080.0, 320.0 / 1920.0);
                    draw_foreground_depth_plane(
                        &mut pm,
                        cache.preset(),
                        &cfg,
                        cam,
                        1.25,
                        1920.0,
                        1080.0,
                        320.0 / 1920.0,
                    );
                    // Every pixel must remain fully opaque (zero blank alpha holes).
                    assert!(
                        pm.data().chunks_exact(4).all(|px| px[3] == 255),
                        "transparent hole in {:?} at ({}, {})",
                        preset,
                        tx,
                        ty
                    );
                }
            }
        }
    }

    #[test]
    fn parallax_false_matches_flat_backdrop() {
        let cfg = ThemeConfig::for_theme(Theme::Engraving);
        let flat = BackdropCache::new(160, 90, &cfg);
        let none = BackdropCache::new_with_depth(160, 90, &cfg, DepthPreset::None);
        let mut a = Pixmap::new(160, 90).unwrap();
        let mut b = Pixmap::new(160, 90).unwrap();
        flat.apply_to(&mut a, &cfg, 0);
        let cam = CameraState {
            target: Vec2::new(1420.0, 320.0),
            zoom: 1.2,
            shake_offset: Vec2::default(),
            roll_rad: 0.0,
            fov_deg: 0.0,
            cam_z: 0.0,
            tilt_deg: 0.0,
            focus_z: 0.0,
            aperture: 0.0,
            d_ref: 0.0,
        };
        none.apply_to_with_camera(&mut b, cam, 1920.0, 1080.0, 160.0 / 1920.0);
        assert_eq!(a.data(), b.data());
    }
}
