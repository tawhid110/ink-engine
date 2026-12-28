use crate::physics::Vec2;
use crate::schema::{AccentColor, Theme};
use std::f32::consts::PI;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, Stroke, Transform,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackdropStyle {
    ParchmentGrain,
    BlueprintGrid,
    VintageSlatePaper,
    TwilightGradient,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HatchMode {
    Full,
    ShadowOnly,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineStyle {
    HandDrawnBoil,
    CleanVector,
}

/// Unified 4-theme palette & style configuration.
#[derive(Debug, Clone, Copy)]
pub struct ThemeConfig {
    pub theme: Theme,
    pub bg: Color,
    pub bg_bottom: Color,
    pub ink: Color,
    pub ink_soft: Color,
    pub grid: Color,
    pub pipe_fill: Color,
    pub pipe_shadow: Color,
    pub chamber_fill: Color,
    pub chamber_shadow: Color,
    pub panel_fill: Color,
    pub panel_shadow: Color,
    pub actor_fill: Color,
    pub actor_shadow: Color,
    pub ground_cap: Color,
    pub ground_base: Color,
    pub ground_shadow: Color,
    pub cyan: Color,
    pub amber: Color,
    pub crimson: Color,
    pub backdrop_style: BackdropStyle,
    pub hatch_mode: HatchMode,
    pub line_style: LineStyle,
    pub boil_scale: f32,
    pub glow_gain: Option<f32>,
}

impl ThemeConfig {
    pub fn for_theme(theme: Theme) -> Self {
        match theme {
            Theme::Engraving => Self {
                theme,
                bg: Color::from_rgba8(242, 234, 215, 255),
                bg_bottom: Color::from_rgba8(230, 219, 194, 255),
                ink: Color::from_rgba8(24, 21, 18, 255),
                ink_soft: Color::from_rgba8(58, 51, 44, 210),
                grid: Color::from_rgba8(140, 128, 108, 65),
                pipe_fill: Color::from_rgba8(229, 220, 198, 255),
                pipe_shadow: Color::from_rgba8(204, 190, 162, 255),
                chamber_fill: Color::from_rgba8(232, 223, 203, 255),
                chamber_shadow: Color::from_rgba8(205, 191, 160, 255),
                panel_fill: Color::from_rgba8(238, 231, 212, 255),
                panel_shadow: Color::from_rgba8(216, 204, 178, 255),
                actor_fill: Color::from_rgba8(236, 228, 210, 255),
                actor_shadow: Color::from_rgba8(206, 192, 166, 255),
                ground_cap: Color::from_rgba8(239, 232, 214, 255),
                ground_base: Color::from_rgba8(216, 204, 178, 255),
                ground_shadow: Color::from_rgba8(189, 174, 144, 255),
                cyan: Color::from_rgba8(42, 110, 122, 230),
                amber: Color::from_rgba8(168, 102, 34, 230),
                crimson: Color::from_rgba8(162, 36, 32, 240),
                backdrop_style: BackdropStyle::ParchmentGrain,
                hatch_mode: HatchMode::Full,
                line_style: LineStyle::HandDrawnBoil,
                boil_scale: 1.0,
                glow_gain: None,
            },
            Theme::Blueprint => Self {
                theme,
                bg: Color::from_rgba8(11, 25, 44, 255),
                bg_bottom: Color::from_rgba8(7, 16, 30, 255),
                ink: Color::from_rgba8(226, 241, 255, 255),
                ink_soft: Color::from_rgba8(142, 194, 235, 205),
                grid: Color::from_rgba8(68, 132, 188, 52),
                pipe_fill: Color::from_rgba8(20, 48, 82, 255),
                pipe_shadow: Color::from_rgba8(10, 27, 49, 255),
                chamber_fill: Color::from_rgba8(24, 58, 98, 255),
                chamber_shadow: Color::from_rgba8(12, 32, 58, 255),
                panel_fill: Color::from_rgba8(18, 44, 76, 255),
                panel_shadow: Color::from_rgba8(9, 24, 46, 255),
                actor_fill: Color::from_rgba8(28, 66, 112, 255),
                actor_shadow: Color::from_rgba8(13, 35, 64, 255),
                ground_cap: Color::from_rgba8(38, 82, 132, 255),
                ground_base: Color::from_rgba8(18, 45, 79, 255),
                ground_shadow: Color::from_rgba8(9, 24, 45, 255),
                cyan: Color::from_rgba8(72, 232, 255, 255),
                amber: Color::from_rgba8(255, 196, 78, 255),
                crimson: Color::from_rgba8(255, 92, 112, 255),
                backdrop_style: BackdropStyle::BlueprintGrid,
                hatch_mode: HatchMode::Full,
                line_style: LineStyle::HandDrawnBoil,
                boil_scale: 1.0,
                glow_gain: Some(1.35),
            },
            Theme::TintedEngraving => Self {
                theme,
                bg: Color::from_rgba8(220, 227, 223, 255),
                bg_bottom: Color::from_rgba8(194, 208, 204, 255),
                ink: Color::from_rgba8(28, 34, 36, 255),
                ink_soft: Color::from_rgba8(62, 74, 77, 210),
                grid: Color::from_rgba8(92, 114, 116, 62),
                pipe_fill: Color::from_rgba8(112, 136, 144, 255),
                pipe_shadow: Color::from_rgba8(73, 94, 102, 255),
                chamber_fill: Color::from_rgba8(217, 182, 117, 255),
                chamber_shadow: Color::from_rgba8(176, 136, 70, 255),
                panel_fill: Color::from_rgba8(232, 226, 208, 255),
                panel_shadow: Color::from_rgba8(204, 194, 168, 255),
                actor_fill: Color::from_rgba8(239, 232, 216, 255),
                actor_shadow: Color::from_rgba8(198, 186, 160, 255),
                ground_cap: Color::from_rgba8(146, 162, 158, 255),
                ground_base: Color::from_rgba8(92, 111, 114, 255),
                ground_shadow: Color::from_rgba8(58, 74, 78, 255),
                cyan: Color::from_rgba8(44, 128, 138, 245),
                amber: Color::from_rgba8(202, 128, 38, 245),
                crimson: Color::from_rgba8(162, 42, 44, 250),
                backdrop_style: BackdropStyle::VintageSlatePaper,
                hatch_mode: HatchMode::ShadowOnly,
                line_style: LineStyle::HandDrawnBoil,
                boil_scale: 0.72,
                glow_gain: None,
            },
            Theme::KurzgesagtVector => Self {
                theme,
                bg: Color::from_rgba8(23, 22, 54, 255),
                bg_bottom: Color::from_rgba8(48, 37, 98, 255),
                ink: Color::from_rgba8(14, 13, 36, 255),
                ink_soft: Color::from_rgba8(120, 116, 186, 220),
                grid: Color::from_rgba8(124, 118, 214, 48),
                pipe_fill: Color::from_rgba8(44, 200, 216, 255),
                pipe_shadow: Color::from_rgba8(24, 138, 162, 255),
                chamber_fill: Color::from_rgba8(255, 186, 52, 255),
                chamber_shadow: Color::from_rgba8(216, 128, 22, 255),
                panel_fill: Color::from_rgba8(44, 40, 92, 255),
                panel_shadow: Color::from_rgba8(28, 25, 62, 255),
                actor_fill: Color::from_rgba8(245, 248, 255, 255),
                actor_shadow: Color::from_rgba8(184, 196, 232, 255),
                ground_cap: Color::from_rgba8(110, 96, 196, 255),
                ground_base: Color::from_rgba8(58, 49, 122, 255),
                ground_shadow: Color::from_rgba8(34, 28, 78, 255),
                cyan: Color::from_rgba8(56, 242, 255, 255),
                amber: Color::from_rgba8(255, 212, 74, 255),
                crimson: Color::from_rgba8(255, 76, 114, 255),
                backdrop_style: BackdropStyle::TwilightGradient,
                hatch_mode: HatchMode::None,
                line_style: LineStyle::CleanVector,
                boil_scale: 0.0,
                glow_gain: Some(0.82),
            },
            Theme::MangaBw => Self {
                theme,
                bg: Color::from_rgba8(247, 244, 236, 255),
                bg_bottom: Color::from_rgba8(236, 232, 222, 255),
                ink: Color::from_rgba8(10, 10, 13, 255),
                ink_soft: Color::from_rgba8(34, 34, 40, 225),
                grid: Color::from_rgba8(140, 136, 128, 36),
                pipe_fill: Color::from_rgba8(242, 239, 232, 255),
                pipe_shadow: Color::from_rgba8(190, 186, 178, 255),
                chamber_fill: Color::from_rgba8(247, 244, 236, 255),
                chamber_shadow: Color::from_rgba8(178, 174, 166, 255),
                panel_fill: Color::from_rgba8(247, 244, 236, 255),
                panel_shadow: Color::from_rgba8(206, 202, 194, 255),
                actor_fill: Color::from_rgba8(247, 244, 236, 255),
                actor_shadow: Color::from_rgba8(24, 24, 30, 255),
                ground_cap: Color::from_rgba8(247, 244, 236, 255),
                ground_base: Color::from_rgba8(18, 18, 22, 255),
                ground_shadow: Color::from_rgba8(10, 10, 13, 255),
                cyan: Color::from_rgba8(24, 24, 30, 255),
                amber: Color::from_rgba8(120, 118, 114, 255),
                crimson: Color::from_rgba8(230, 57, 70, 255),
                backdrop_style: BackdropStyle::ParchmentGrain,
                hatch_mode: HatchMode::ShadowOnly,
                line_style: LineStyle::HandDrawnBoil,
                boil_scale: 0.45,
                glow_gain: None,
            },
        }
    }

    pub fn accent(&self, c: AccentColor) -> Color {
        match c {
            AccentColor::Primary => match self.theme {
                Theme::KurzgesagtVector => Color::from_rgba8(242, 246, 255, 255),
                _ => self.ink,
            },
            AccentColor::Cyan => self.cyan,
            AccentColor::Amber => self.amber,
            AccentColor::Crimson => self.crimson,
        }
    }
}

pub use crate::backdrop::BackdropCache;

/// Returns `(outer_border_margin, inner_frame_margin)` for the picture-frame border.
pub fn frame_margins(w: u32, _h: u32) -> (f32, f32) {
    let outer_m = (w as f32 * 0.022).max(14.0);
    (outer_m, outer_m + 6.0)
}

/// Deterministic fast hash returning -1.0..1.0 for 6-8 FPS hand-drawn line boil.
pub fn boil_hash(seed: u32, idx: u32, boil_step: u32) -> f32 {
    let mut x = seed
        .wrapping_mul(0x9E3779B9)
        ^ idx.wrapping_mul(0x85EBCA6B)
        ^ boil_step.wrapping_mul(0xC2B2AE35);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB352D);
    x ^= x >> 15;
    ((x & 0xFFFF) as f32 / 32767.5) - 1.0
}

/// Draws a calligraphic tapered pen stroke as a filled polygon with 6-8 FPS line boil.
pub fn draw_tapered_stroke(
    pixmap: &mut Pixmap,
    pts: &[Vec2],
    base_width: f32,
    taper_start: f32,
    taper_end: f32,
    boil_seed: u32,
    boil_step: u32,
    boil_amp: f32,
    color: Color,
    transform: Transform,
    mask: Option<&Mask>,
) {
    if pts.len() < 2 {
        return;
    }

    // Subdivide long segments so hand-drawn boil looks organic
    let mut dense = Vec::with_capacity(pts.len() * 3);
    for seg in pts.windows(2) {
        let a = seg[0];
        let b = seg[1];
        let dist = b.sub(a).len();
        let steps = (dist / 28.0).ceil().clamp(1.0, 12.0) as usize;
        for s in 0..steps {
            let u = s as f32 / steps as f32;
            dense.push(a.lerp(b, u));
        }
    }
    if let Some(&last) = pts.last() {
        dense.push(last);
    }

    let n = dense.len();
    let mut left_side = Vec::with_capacity(n);
    let mut right_side = Vec::with_capacity(n);

    for i in 0..n {
        let u = i as f32 / (n - 1).max(1) as f32;
        let tang = if i == 0 {
            dense[1].sub(dense[0]).norm()
        } else if i == n - 1 {
            dense[n - 1].sub(dense[n - 2]).norm()
        } else {
            dense[i + 1].sub(dense[i - 1]).norm()
        };
        let normal = tang.perp();

        // Smooth calligraphic pressure envelope (thin ends, thicker body)
        let start_env = if taper_start > 0.001 {
            (u / taper_start).clamp(0.0, 1.0).powf(0.65)
        } else {
            1.0
        };
        let end_env = if taper_end > 0.001 {
            ((1.0 - u) / taper_end).clamp(0.0, 1.0).powf(0.65)
        } else {
            1.0
        };
        let jitter_w = 1.0 + boil_hash(boil_seed, i as u32, boil_step) * 0.12;
        let half_w = (base_width * 0.5 * start_env.min(end_env) * jitter_w).max(0.35);

        let center = if boil_amp > 1e-4 {
            let capped = boil_amp.min(0.6);
            let t12 = boil_step as f32 / 12.0;
            let [bx, by] = crate::noise::boil_offset(i as u32, t12, capped, boil_seed as u64 ^ 0x55AA);
            Vec2::new(dense[i].x + bx, dense[i].y + by)
        } else {
            dense[i]
        };

        left_side.push(center.add(normal.scale(half_w)));
        right_side.push(center.sub(normal.scale(half_w)));
    }

    let mut pb = PathBuilder::new();
    pb.move_to(left_side[0].x, left_side[0].y);
    for p in &left_side[1..] {
        pb.line_to(p.x, p.y);
    }
    for p in right_side.iter().rev() {
        pb.line_to(p.x, p.y);
    }
    pb.close();

    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        pixmap.fill_path(&path, &paint, FillRule::Winding, transform, mask);
    }
}

/// Theme-aware stroke: calligraphic tapered pen boil for hand-drawn styles,
/// crisp round-cap vector stroke for `KurzgesagtVector`.
#[allow(clippy::too_many_arguments)]
pub fn draw_theme_stroke(
    pixmap: &mut Pixmap,
    pts: &[Vec2],
    base_width: f32,
    taper_start: f32,
    taper_end: f32,
    boil_seed: u32,
    boil_step: u32,
    boil_amp: f32,
    color: Color,
    cfg: &ThemeConfig,
    transform: Transform,
) {
    if pts.len() < 2 {
        return;
    }
    match cfg.line_style {
        LineStyle::HandDrawnBoil => draw_tapered_stroke(
            pixmap,
            pts,
            base_width,
            taper_start,
            taper_end,
            boil_seed,
            boil_step,
            boil_amp * cfg.boil_scale,
            color,
            transform,
            None,
        ),
        LineStyle::CleanVector => {
            let mut pb = PathBuilder::new();
            pb.move_to(pts[0].x, pts[0].y);
            for p in &pts[1..] {
                pb.line_to(p.x, p.y);
            }
            if let Some(path) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(color);
                paint.anti_alias = true;
                let stroke = Stroke {
                    width: base_width.max(1.2),
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                };
                pixmap.stroke_path(&path, &paint, &stroke, transform, None);
            }
        }
    }
}

/// Builds a 6-point clockwise L-shaped rim shadow band covering only the right and bottom
/// edges of a bounding box, keeping the interior center clean for gears, cores, and typography.
pub fn build_rim_shadow_poly(
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
    right_inset: f32,
    bottom_inset: f32,
) -> [Vec2; 6] {
    let sx = (max_x - right_inset.max(1.0)).max(min_x);
    let sy = (max_y - bottom_inset.max(1.0)).max(min_y);
    let m = 4.0;
    [
        Vec2::new(sx, min_y - m),
        Vec2::new(max_x + m, min_y - m),
        Vec2::new(max_x + m, max_y + m),
        Vec2::new(min_x - m, max_y + m),
        Vec2::new(min_x - m, sy),
        Vec2::new(sx, sy),
    ]
}

/// Fills a shape with 2-tone cel shading (base + directional shadow fill), applies
/// theme-selective hatching using a reusable scratch `Mask` (dirty-bbox cleared),
/// and strokes the outer outline according to `cfg.line_style`.
#[allow(clippy::too_many_arguments)]
pub fn draw_shaded_polygon(
    pixmap: &mut Pixmap,
    scratch_mask: &mut Mask,
    poly: &[Vec2],
    base_fill: Color,
    shadow_fill: Option<Color>,
    shadow_poly: Option<&[Vec2]>,
    ink_color: Color,
    hatch_spacing: f32,
    cross_hatch: bool,
    outline_width: f32,
    boil_seed: u32,
    boil_step: u32,
    cfg: &ThemeConfig,
    transform: Transform,
) {
    if poly.len() < 3 {
        return;
    }

    let mut min_x = poly[0].x;
    let mut max_x = poly[0].x;
    let mut min_y = poly[0].y;
    let mut max_y = poly[0].y;
    for p in &poly[1..] {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }

    let want_shadow = shadow_fill.is_some();
    let want_hatch = hatch_spacing > 2.0 && cfg.hatch_mode != HatchMode::None;
    let built_shadow = if want_shadow || (want_hatch && cfg.hatch_mode == HatchMode::ShadowOnly) {
        if let Some(sp) = shadow_poly {
            if sp.len() >= 3 {
                let mut spb = PathBuilder::new();
                spb.move_to(sp[0].x, sp[0].y);
                for p in &sp[1..] {
                    spb.line_to(p.x, p.y);
                }
                spb.close();
                spb.finish()
            } else {
                None
            }
        } else {
            // Directional L-shaped cel shadow (light from top-left -> shadow on right & bottom)
            let bw = (max_x - min_x).max(1.0);
            let bh = (max_y - min_y).max(1.0);
            let rim = build_rim_shadow_poly(min_x, min_y, max_x, max_y, bw * 0.44, bh * 0.40);
            let mut spb = PathBuilder::new();
            spb.move_to(rim[0].x, rim[0].y);
            for p in &rim[1..] {
                spb.line_to(p.x, p.y);
            }
            spb.close();
            spb.finish()
        }
    } else {
        None
    };

    draw_shaded_polygon_with_path(
        pixmap,
        scratch_mask,
        poly,
        base_fill,
        shadow_fill,
        built_shadow.as_ref(),
        ink_color,
        hatch_spacing,
        cross_hatch,
        outline_width,
        boil_seed,
        boil_step,
        cfg,
        transform,
    );
}

/// Same as `draw_shaded_polygon`, accepting a pre-built multi-subpath `tiny_skia::Path`
/// for shadow & `ShadowOnly` hatching (e.g. unified screen-space pipe shadow quads).
#[allow(clippy::too_many_arguments)]
pub fn draw_shaded_polygon_with_path(
    pixmap: &mut Pixmap,
    scratch_mask: &mut Mask,
    poly: &[Vec2],
    base_fill: Color,
    shadow_fill: Option<Color>,
    shadow_path: Option<&tiny_skia::Path>,
    ink_color: Color,
    hatch_spacing: f32,
    cross_hatch: bool,
    outline_width: f32,
    boil_seed: u32,
    boil_step: u32,
    cfg: &ThemeConfig,
    transform: Transform,
) {
    if poly.len() < 3 {
        return;
    }

    let mut pb = PathBuilder::new();
    pb.move_to(poly[0].x, poly[0].y);
    let mut min_x = poly[0].x;
    let mut max_x = poly[0].x;
    let mut min_y = poly[0].y;
    let mut max_y = poly[0].y;
    for p in &poly[1..] {
        pb.line_to(p.x, p.y);
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    pb.close();

    let Some(path) = pb.finish() else {
        return;
    };

    // 1. Base solid fill
    let mut fill_paint = Paint::default();
    fill_paint.set_color(base_fill);
    fill_paint.anti_alias = true;
    pixmap.fill_path(&path, &fill_paint, FillRule::Winding, transform, None);

    let want_hatch = hatch_spacing > 2.0 && cfg.hatch_mode != HatchMode::None;
    let want_shadow = shadow_fill.is_some();

    // 2. Clipped 2-tone shadow + selective hatching inside reusable scratch mask
    if want_shadow || want_hatch {
        let mw = scratch_mask.width() as usize;
        let mh = scratch_mask.height() as usize;

        let mut s_min_x = f32::INFINITY;
        let mut s_max_x = f32::NEG_INFINITY;
        let mut s_min_y = f32::INFINITY;
        let mut s_max_y = f32::NEG_INFINITY;
        for p in poly {
            let sx = transform.sx * p.x + transform.kx * p.y + transform.tx;
            let sy = transform.ky * p.x + transform.sy * p.y + transform.ty;
            s_min_x = s_min_x.min(sx);
            s_max_x = s_max_x.max(sx);
            s_min_y = s_min_y.min(sy);
            s_max_y = s_max_y.max(sy);
        }

        let pad = 4i32;
        let x0 = (s_min_x.floor() as i32 - pad).clamp(0, mw as i32) as usize;
        let x1 = (s_max_x.ceil() as i32 + pad).clamp(0, mw as i32) as usize;
        let y0 = (s_min_y.floor() as i32 - pad).clamp(0, mh as i32) as usize;
        let y1 = (s_max_y.ceil() as i32 + pad).clamp(0, mh as i32) as usize;

        if x0 < x1 && y0 < y1 {
            scratch_mask.fill_path(&path, FillRule::Winding, true, transform);

            // 2a. 2-tone directional shadow fill clipped strictly inside polygon silhouette
            if let (Some(sc), Some(sp)) = (shadow_fill, shadow_path) {
                let mut spaint = Paint::default();
                spaint.set_color(sc);
                spaint.anti_alias = true;
                pixmap.fill_path(sp, &spaint, FillRule::Winding, transform, Some(scratch_mask));
            }

            // 2b. Selective hatching
            if want_hatch {
                let mut h_paint = Paint::default();
                let mut hc = ink_color;
                let alpha_scale = match cfg.hatch_mode {
                    HatchMode::Full => 0.50,
                    HatchMode::ShadowOnly => 0.48,
                    HatchMode::None => 0.0,
                };
                hc.set_alpha(hc.alpha() * alpha_scale);
                h_paint.set_color(hc);
                h_paint.anti_alias = true;
                let h_stroke = Stroke {
                    width: 1.3,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                };

                // For ShadowOnly mode, narrow the reusable mask to shadow ∩ polygon (zero extra allocs!)
                if cfg.hatch_mode == HatchMode::ShadowOnly {
                    if let Some(sp) = shadow_path {
                        scratch_mask.intersect_path(sp, FillRule::Winding, true, transform);
                    }
                }

                let diag = ((max_x - min_x).powi(2) + (max_y - min_y).powi(2)).sqrt();
                let center = Vec2::new((min_x + max_x) * 0.5, (min_y + max_y) * 0.5);

                draw_hatch_pass(
                    pixmap,
                    center,
                    diag * 0.65,
                    PI * 0.25,
                    hatch_spacing,
                    boil_seed,
                    boil_step,
                    &h_paint,
                    &h_stroke,
                    transform,
                    scratch_mask,
                );

                if cross_hatch && cfg.hatch_mode == HatchMode::Full {
                    let shadow_center = Vec2::new(
                        min_x + (max_x - min_x) * 0.65,
                        min_y + (max_y - min_y) * 0.65,
                    );
                    draw_hatch_pass(
                        pixmap,
                        shadow_center,
                        diag * 0.42,
                        -PI * 0.20,
                        hatch_spacing * 1.15,
                        boil_seed ^ 0xBEEF,
                        boil_step,
                        &h_paint,
                        &h_stroke,
                        transform,
                        scratch_mask,
                    );
                }
            }

            // Clear only the dirty bounding box so next polygon starts with a clean zero mask
            let mdata = scratch_mask.data_mut();
            let span = x1 - x0;
            for row in y0..y1 {
                let start = row * mw + x0;
                mdata[start..start + span].fill(0);
            }
        }
    }

    // 3. Outer outline (hand-drawn calligraphic vs clean round-join flat vector)
    match cfg.line_style {
        LineStyle::HandDrawnBoil => {
            let mut closed = poly.to_vec();
            closed.push(poly[0]);
            draw_tapered_stroke(
                pixmap,
                &closed,
                outline_width,
                0.04,
                0.04,
                boil_seed,
                boil_step,
                (0.55 * cfg.boil_scale).min(0.6),
                ink_color,
                transform,
                None,
            );
            let mut ghost = ink_color;
            ghost.set_alpha(ghost.alpha() * 0.35);
            draw_tapered_stroke(
                pixmap,
                &closed,
                outline_width * 0.5,
                0.08,
                0.08,
                boil_seed ^ 0x3333,
                boil_step,
                (0.60 * cfg.boil_scale).min(0.6),
                ghost,
                transform,
                None,
            );
        }
        LineStyle::CleanVector => {
            let mut paint = Paint::default();
            paint.set_color(ink_color);
            paint.anti_alias = true;
            let stroke = Stroke {
                width: (outline_width * 0.85).max(1.8),
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&path, &paint, &stroke, transform, None);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_hatch_pass(
    pixmap: &mut Pixmap,
    center: Vec2,
    half_span: f32,
    angle: f32,
    spacing: f32,
    seed: u32,
    boil_step: u32,
    paint: &Paint,
    stroke: &Stroke,
    transform: Transform,
    mask: &Mask,
) {
    let dir = Vec2::from_angle(angle);
    let perp = dir.perp();
    let count = ((half_span * 2.0) / spacing).ceil().min(90.0) as i32;
    let mut pb = PathBuilder::new();
    for i in -count / 2..=count / 2 {
        let offset = i as f32 * spacing;
        let j = boil_hash(seed, (i + 200) as u32, boil_step) * 1.1;
        let mid = center.add(perp.scale(offset + j));
        let a = mid.sub(dir.scale(half_span));
        let b = mid.add(dir.scale(half_span));
        pb.move_to(a.x, a.y);
        pb.line_to(b.x, b.y);
    }
    if let Some(p) = pb.finish() {
        pixmap.stroke_path(&p, paint, stroke, transform, Some(mask));
    }
}

/// Manga-style radial speed lines radiating inward toward focal point.
pub fn draw_speed_lines(
    pixmap: &mut Pixmap,
    focus_screen: Vec2,
    intensity: f32,
    color: Color,
    frame: u32,
) {
    if intensity <= 0.05 {
        return;
    }
    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;
    let max_r = (w * w + h * h).sqrt() * 0.85;
    let inner_clear = w.min(h) * (0.28 + (1.0 - intensity) * 0.12);
    let count = (56.0 * intensity).round().max(16.0) as u32;

    let mut paint = Paint::default();
    let mut c = color;
    c.set_alpha(c.alpha() * (0.45 + 0.45 * intensity));
    paint.set_color(c);
    paint.anti_alias = true;

    for i in 0..count {
        let base_a = (i as f32 / count as f32) * PI * 2.0;
        let jitter = boil_hash(404, i, frame / 2) * 0.04;
        let ang = base_a + jitter;
        let dir = Vec2::from_angle(ang);
        let perp = dir.perp();

        let r_in = inner_clear + (boil_hash(505, i, frame / 2) * 0.5 + 0.5) * w * 0.16;
        let p_tip = focus_screen.add(dir.scale(r_in));
        let p_out = focus_screen.add(dir.scale(max_r));
        let half_w = 1.8 + (boil_hash(606, i, frame / 2) * 0.5 + 0.5) * 4.5 * intensity;

        let mut pb = PathBuilder::new();
        pb.move_to(p_tip.x, p_tip.y);
        pb.line_to(p_out.x + perp.x * half_w, p_out.y + perp.y * half_w);
        pb.line_to(p_out.x - perp.x * half_w, p_out.y - perp.y * half_w);
        pb.close();

        if let Some(path) = pb.finish() {
            pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
}

const GLOW_RING_ROWS: usize = 10;

/// Persistent half-res streaming glow buffers (`~2.1 MB` at 1080p vs `~6.2 MB` previously)
/// reused across frames to minimize 8-thread Peak RAM while staying bit-identical.
pub struct GlowScratch {
    pub glow_buf: Pixmap,
    ring: Vec<u8>,
    brow: Vec<u8>,
    col_sum: Vec<[u32; 3]>,
}

impl GlowScratch {
    pub fn new(half_w: u32, half_h: u32) -> Self {
        let gw = half_w.max(1) as usize;
        let gh = half_h.max(1) as usize;
        Self {
            glow_buf: Pixmap::new(gw as u32, gh as u32).expect("valid glow resolution"),
            ring: vec![0u8; GLOW_RING_ROWS * gw * 3],
            brow: vec![0u8; gw * 3],
            col_sum: vec![[0u32; 3]; gw],
        }
    }

    pub fn clear(&mut self) {
        self.glow_buf.data_mut().fill(0);
    }

    /// O(1)-per-pixel 2-pass separable running-sum box blur with a 10-row streaming ring buffer
    /// + hue-preserving soft-clamp screen composite (fixes BUG-06; bit-identical to full-buffer blur).
    pub fn composite_onto(&mut self, dst: &mut Pixmap, gain: f32) {
        let gw = self.glow_buf.width() as usize;
        let gh = self.glow_buf.height() as usize;
        let radius = 4isize;
        let max_x = gw as isize - 1;
        let max_y = gh as isize - 1;
        // Exact fixed-point reciprocal for win = 9: (sum * 7282) >> 16 == sum / 9 for all 0..=2295
        const DIV9_MUL: u32 = 7282;

        // Precompute hue-preserving soft-knee gain LUT indexed by pixel peak channel m (0..=255).
        const GLOW_CAP: f32 = 155.0;
        let mut scale_lut = [0u32; 256]; // fixed-point 0..=256
        for m in 1..256usize {
            let x = m as f32 * gain;
            let soft = (x * GLOW_CAP) / (x + GLOW_CAP);
            let scale = (soft / m as f32).clamp(0.0, 1.5);
            scale_lut[m] = (scale * 256.0).round() as u32;
        }

        let row_stride = gw * 3;
        let src = self.glow_buf.data();
        let ring = &mut self.ring;
        let brow = &mut self.brow;
        let col_sum = &mut self.col_sum;
        for c in col_sum.iter_mut() {
            *c = [0, 0, 0];
        }

        let mut next_hrow = 0usize;
        let mut ensure_hrow = |target_row: usize, ring_buf: &mut [u8]| {
            while next_hrow <= target_row && next_hrow < gh {
                let src_row_off = next_hrow * gw * 4;
                let dst_row_off = (next_hrow % GLOW_RING_ROWS) * row_stride;
                let mut sr = 0u32;
                let mut sg = 0u32;
                let mut sb = 0u32;
                for k in -radius..=radius {
                    let sx = k.clamp(0, max_x) as usize;
                    let idx = src_row_off + sx * 4;
                    sr += src[idx] as u32;
                    sg += src[idx + 1] as u32;
                    sb += src[idx + 2] as u32;
                }
                ring_buf[dst_row_off] = ((sr * DIV9_MUL) >> 16) as u8;
                ring_buf[dst_row_off + 1] = ((sg * DIV9_MUL) >> 16) as u8;
                ring_buf[dst_row_off + 2] = ((sb * DIV9_MUL) >> 16) as u8;
                for x in 1..gw {
                    let add_x = (x as isize + radius).min(max_x) as usize;
                    let sub_x = (x as isize - radius - 1).max(0) as usize;
                    let add_idx = src_row_off + add_x * 4;
                    let sub_idx = src_row_off + sub_x * 4;
                    sr = sr + src[add_idx] as u32 - src[sub_idx] as u32;
                    sg = sg + src[add_idx + 1] as u32 - src[sub_idx + 1] as u32;
                    sb = sb + src[add_idx + 2] as u32 - src[sub_idx + 2] as u32;
                    let out = dst_row_off + x * 3;
                    ring_buf[out] = ((sr * DIV9_MUL) >> 16) as u8;
                    ring_buf[out + 1] = ((sg * DIV9_MUL) >> 16) as u8;
                    ring_buf[out + 2] = ((sb * DIV9_MUL) >> 16) as u8;
                }
                next_hrow += 1;
            }
        };

        // Initialize vertical running sum with clamped rows -radius..=radius
        for k in -radius..=radius {
            let sy = k.clamp(0, max_y) as usize;
            ensure_hrow(sy, ring);
            let r_off = (sy % GLOW_RING_ROWS) * row_stride;
            for x in 0..gw {
                let idx = r_off + x * 3;
                col_sum[x][0] += ring[idx] as u32;
                col_sum[x][1] += ring[idx + 1] as u32;
                col_sum[x][2] += ring[idx + 2] as u32;
            }
        }

        let dw = dst.width() as usize;
        let dh = dst.height() as usize;
        let dst_data = dst.data_mut();

        for gy in 0..gh {
            for x in 0..gw {
                let out = x * 3;
                brow[out] = ((col_sum[x][0] * DIV9_MUL) >> 16) as u8;
                brow[out + 1] = ((col_sum[x][1] * DIV9_MUL) >> 16) as u8;
                brow[out + 2] = ((col_sum[x][2] * DIV9_MUL) >> 16) as u8;
            }

            // Upsample 2x directly into destination rows (odd bottom row maps to gh - 1)
            let dy_start = gy * 2;
            let dy_end = if gy + 1 == gh {
                dh
            } else {
                (gy * 2 + 2).min(dh)
            };
            for dy in dy_start..dy_end {
                let d_row = dy * dw * 4;
                for dx in 0..dw {
                    let gx = (dx / 2).min(gw - 1);
                    let g_idx = gx * 3;
                    let gr = brow[g_idx];
                    let gg = brow[g_idx + 1];
                    let gb = brow[g_idx + 2];
                    let peak = gr.max(gg).max(gb);
                    if peak == 0 {
                        continue;
                    }
                    let s = scale_lut[peak as usize];
                    let cr = ((gr as u32 * s) >> 8).min(255);
                    let cg = ((gg as u32 * s) >> 8).min(255);
                    let cb = ((gb as u32 * s) >> 8).min(255);
                    let d_idx = d_row + dx * 4;
                    let dr = dst_data[d_idx] as u32;
                    let dg = dst_data[d_idx + 1] as u32;
                    let db = dst_data[d_idx + 2] as u32;
                    dst_data[d_idx] = (dr + ((cr * (255 - dr)) >> 8)).min(255) as u8;
                    dst_data[d_idx + 1] = (dg + ((cg * (255 - dg)) >> 8)).min(255) as u8;
                    dst_data[d_idx + 2] = (db + ((cb * (255 - db)) >> 8)).min(255) as u8;
                }
            }

            if gy + 1 < gh {
                let add_y = (gy as isize + 1 + radius).min(max_y) as usize;
                let sub_y = (gy as isize - radius).max(0) as usize;
                ensure_hrow(add_y, ring);
                let add_row = (add_y % GLOW_RING_ROWS) * row_stride;
                let sub_row = (sub_y % GLOW_RING_ROWS) * row_stride;
                for x in 0..gw {
                    let ai = add_row + x * 3;
                    let si = sub_row + x * 3;
                    col_sum[x][0] = col_sum[x][0] + ring[ai] as u32 - ring[si] as u32;
                    col_sum[x][1] = col_sum[x][1] + ring[ai + 1] as u32 - ring[si + 1] as u32;
                    col_sum[x][2] = col_sum[x][2] + ring[ai + 2] as u32 - ring[si + 2] as u32;
                }
            }
        }
    }

    #[cfg(test)]
    fn composite_onto_reference(&self, dst: &mut Pixmap, gain: f32) {
        let gw = self.glow_buf.width() as usize;
        let gh = self.glow_buf.height() as usize;
        let radius = 4isize;
        let max_x = gw as isize - 1;
        let max_y = gh as isize - 1;
        const DIV9_MUL: u32 = 7282;
        let src = self.glow_buf.data();
        let mut tmp = vec![0u8; gw * gh * 4];
        let mut blurred = vec![0u8; gw * gh * 4];
        let mut col_sum = vec![[0u32; 3]; gw];

        for y in 0..gh {
            let row_off = y * gw * 4;
            let mut sr = 0u32;
            let mut sg = 0u32;
            let mut sb = 0u32;
            for k in -radius..=radius {
                let sx = k.clamp(0, max_x) as usize;
                let idx = row_off + sx * 4;
                sr += src[idx] as u32;
                sg += src[idx + 1] as u32;
                sb += src[idx + 2] as u32;
            }
            tmp[row_off] = ((sr * DIV9_MUL) >> 16) as u8;
            tmp[row_off + 1] = ((sg * DIV9_MUL) >> 16) as u8;
            tmp[row_off + 2] = ((sb * DIV9_MUL) >> 16) as u8;
            tmp[row_off + 3] = 255;

            for x in 1..gw {
                let add_x = (x as isize + radius).min(max_x) as usize;
                let sub_x = (x as isize - radius - 1).max(0) as usize;
                let add_idx = row_off + add_x * 4;
                let sub_idx = row_off + sub_x * 4;
                sr = sr + src[add_idx] as u32 - src[sub_idx] as u32;
                sg = sg + src[add_idx + 1] as u32 - src[sub_idx + 1] as u32;
                sb = sb + src[add_idx + 2] as u32 - src[sub_idx + 2] as u32;
                let out = row_off + x * 4;
                tmp[out] = ((sr * DIV9_MUL) >> 16) as u8;
                tmp[out + 1] = ((sg * DIV9_MUL) >> 16) as u8;
                tmp[out + 2] = ((sb * DIV9_MUL) >> 16) as u8;
                tmp[out + 3] = 255;
            }
        }

        for k in -radius..=radius {
            let sy = k.clamp(0, max_y) as usize;
            let row_off = sy * gw * 4;
            for x in 0..gw {
                let idx = row_off + x * 4;
                col_sum[x][0] += tmp[idx] as u32;
                col_sum[x][1] += tmp[idx + 1] as u32;
                col_sum[x][2] += tmp[idx + 2] as u32;
            }
        }

        for y in 0..gh {
            let out_row = y * gw * 4;
            for x in 0..gw {
                let out = out_row + x * 4;
                blurred[out] = ((col_sum[x][0] * DIV9_MUL) >> 16) as u8;
                blurred[out + 1] = ((col_sum[x][1] * DIV9_MUL) >> 16) as u8;
                blurred[out + 2] = ((col_sum[x][2] * DIV9_MUL) >> 16) as u8;
                blurred[out + 3] = 255;
            }
            if y + 1 < gh {
                let add_y = (y as isize + 1 + radius).min(max_y) as usize;
                let sub_y = (y as isize - radius).max(0) as usize;
                let add_row = add_y * gw * 4;
                let sub_row = sub_y * gw * 4;
                for x in 0..gw {
                    let ai = add_row + x * 4;
                    let si = sub_row + x * 4;
                    col_sum[x][0] = col_sum[x][0] + tmp[ai] as u32 - tmp[si] as u32;
                    col_sum[x][1] = col_sum[x][1] + tmp[ai + 1] as u32 - tmp[si + 1] as u32;
                    col_sum[x][2] = col_sum[x][2] + tmp[ai + 2] as u32 - tmp[si + 2] as u32;
                }
            }
        }

        const GLOW_CAP: f32 = 155.0;
        let mut scale_lut = [0u32; 256];
        for m in 1..256usize {
            let x = m as f32 * gain;
            let soft = (x * GLOW_CAP) / (x + GLOW_CAP);
            let scale = (soft / m as f32).clamp(0.0, 1.5);
            scale_lut[m] = (scale * 256.0).round() as u32;
        }

        let dw = dst.width() as usize;
        let dh = dst.height() as usize;
        let dst_data = dst.data_mut();
        for y in 0..dh {
            let gy = (y / 2).min(gh - 1);
            let g_row = gy * gw * 4;
            let d_row = y * dw * 4;
            for x in 0..dw {
                let gx = (x / 2).min(gw - 1);
                let g_idx = g_row + gx * 4;
                let gr = blurred[g_idx];
                let gg = blurred[g_idx + 1];
                let gb = blurred[g_idx + 2];
                let peak = gr.max(gg).max(gb);
                if peak == 0 {
                    continue;
                }
                let s = scale_lut[peak as usize];
                let cr = ((gr as u32 * s) >> 8).min(255);
                let cg = ((gg as u32 * s) >> 8).min(255);
                let cb = ((gb as u32 * s) >> 8).min(255);
                let d_idx = d_row + x * 4;
                let dr = dst_data[d_idx] as u32;
                let dg = dst_data[d_idx + 1] as u32;
                let db = dst_data[d_idx + 2] as u32;
                dst_data[d_idx] = (dr + ((cr * (255 - dr)) >> 8)).min(255) as u8;
                dst_data[d_idx + 1] = (dg + ((cg * (255 - dg)) >> 8)).min(255) as u8;
                dst_data[d_idx + 2] = (db + ((cb * (255 - db)) >> 8)).min(255) as u8;
            }
        }
    }
}

/// 2-frame anime impact contrast inversion tailored to each of the 4 themes.
pub fn apply_impact_flash(pixmap: &mut Pixmap, theme: Theme) {
    let data = pixmap.data_mut();
    for px in data.chunks_exact_mut(4) {
        let lum = (px[0] as u32 * 77 + px[1] as u32 * 150 + px[2] as u32 * 29) >> 8;
        match theme {
            Theme::Engraving | Theme::TintedEngraving => {
                if lum < 145 {
                    px[0] = 248;
                    px[1] = 242;
                    px[2] = 228;
                } else {
                    px[0] = 16;
                    px[1] = 14;
                    px[2] = 14;
                }
            }
            Theme::Blueprint => {
                if lum > 95 {
                    px[0] = 8;
                    px[1] = 20;
                    px[2] = 36;
                } else {
                    px[0] = 215;
                    px[1] = 250;
                    px[2] = 255;
                }
            }
            Theme::KurzgesagtVector => {
                if lum > 110 {
                    px[0] = 16;
                    px[1] = 12;
                    px[2] = 44;
                } else {
                    px[0] = 255;
                    px[1] = 232;
                    px[2] = 148;
                }
            }
            Theme::MangaBw => {
                if lum > 128 {
                    px[0] = 10;
                    px[1] = 10;
                    px[2] = 13;
                } else {
                    px[0] = 247;
                    px[1] = 244;
                    px[2] = 236;
                }
            }
        }
        px[3] = 255;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backdrop_cache_is_deterministic() {
        let cfg = ThemeConfig::for_theme(Theme::Blueprint);
        let cache = BackdropCache::new(160, 90, &cfg);
        let mut a = Pixmap::new(160, 90).unwrap();
        let mut b = Pixmap::new(160, 90).unwrap();
        cache.apply_to(&mut a, &cfg, 0);
        cache.apply_to(&mut b, &cfg, 5);
        assert_eq!(a.data(), b.data());
    }

    #[test]
    fn scratch_mask_is_cleared_after_shaded_polygon() {
        let cfg = ThemeConfig::for_theme(Theme::TintedEngraving);
        let mut pm = Pixmap::new(200, 120).unwrap();
        let mut mask = Mask::new(200, 120).unwrap();
        let poly = [
            Vec2::new(20.0, 20.0),
            Vec2::new(140.0, 25.0),
            Vec2::new(150.0, 95.0),
            Vec2::new(30.0, 90.0),
        ];
        draw_shaded_polygon(
            &mut pm,
            &mut mask,
            &poly,
            cfg.chamber_fill,
            Some(cfg.chamber_shadow),
            None,
            cfg.ink,
            8.0,
            true,
            3.0,
            42,
            0,
            &cfg,
            Transform::from_scale(1.0, 1.0),
        );
        assert!(
            mask.data().iter().all(|&v| v == 0),
            "reusable scratch mask must be fully zeroed after draw_shaded_polygon"
        );
    }

    #[test]
    fn border_clip_restores_outer_margin() {
        let cfg = ThemeConfig::for_theme(Theme::Engraving);
        let cache = BackdropCache::new(320, 180, &cfg);
        let mut pm = Pixmap::new(320, 180).unwrap();
        // Paint bright crimson across the entire frame to simulate world bleed over margins
        pm.fill(Color::from_rgba8(255, 0, 0, 255));
        cache.clip_and_draw_frame_border(&mut pm, &cfg);

        // Top-left corner pixel (0,0) is strictly outside outer_m and must match cached backdrop
        let base = cache.base_data();
        assert_eq!(&pm.data()[0..4], &base[0..4]);
        // Center pixel inside inner frame stays red (unclipped)
        let mid = ((90 * 320 + 160) * 4) as usize;
        assert_eq!(&pm.data()[mid..mid + 4], &[255, 0, 0, 255]);
    }

    #[test]
    fn glow_soft_clamp_prevents_pure_white_blowout() {
        let mut dst = Pixmap::new(64, 64).unwrap();
        dst.fill(Color::from_rgba8(11, 25, 44, 255));
        let mut glow = GlowScratch::new(32, 32);
        // Simulate extreme stacked overlapping white-hot Blueprint emitters
        for px in glow.glow_buf.data_mut().chunks_exact_mut(4) {
            px[0] = 255;
            px[1] = 255;
            px[2] = 255;
            px[3] = 255;
        }
        glow.composite_onto(&mut dst, 1.35);
        let center = ((32 * 64 + 32) * 4) as usize;
        let r = dst.data()[center];
        let g = dst.data()[center + 1];
        let b = dst.data()[center + 2];
        assert!(
            r < 200 && g < 200 && b < 200,
            "stacked glow should soft-clamp below blowout, got rgb({}, {}, {})",
            r,
            g,
            b
        );
        assert!(b > g && g > r, "glow should preserve navy-blue hue ordering");
    }

    #[test]
    fn streaming_glow_matches_reference() {
        let mut glow = GlowScratch::new(97, 61);
        let mut paint = Paint::default();
        paint.anti_alias = true;
        for (i, &(cx, cy, rad, r, g, b)) in [
            (18.0, 14.0, 11.0, 72u8, 232u8, 255u8),
            (52.0, 30.0, 15.0, 255, 196, 78),
            (88.0, 56.0, 9.0, 255, 92, 112),
            (4.0, 59.0, 7.0, 120, 255, 140),
        ]
        .iter()
        .enumerate()
        {
            paint.set_color(Color::from_rgba8(r, g, b, 210));
            if let Some(c) = PathBuilder::from_circle(cx, cy, rad) {
                glow.glow_buf
                    .fill_path(&c, &paint, FillRule::Winding, Transform::identity(), None);
            }
            if i % 2 == 0 {
                let mut pb = PathBuilder::new();
                pb.move_to(0.0, cy);
                pb.line_to(96.0, 60.0 - cy);
                if let Some(p) = pb.finish() {
                    glow.glow_buf.stroke_path(
                        &p,
                        &paint,
                        &Stroke {
                            width: 2.5,
                            ..Stroke::default()
                        },
                        Transform::identity(),
                        None,
                    );
                }
            }
        }

        for &(dw, dh) in &[(194u32, 122u32), (195u32, 123u32)] {
            let mut dst_ref = Pixmap::new(dw, dh).unwrap();
            let mut dst_new = Pixmap::new(dw, dh).unwrap();
            for y in 0..dh {
                for x in 0..dw {
                    let idx = ((y * dw + x) * 4) as usize;
                    let c = [
                        ((x * 190) / dw) as u8,
                        ((y * 160) / dh) as u8,
                        ((x + y) % 256) as u8,
                        255,
                    ];
                    dst_ref.data_mut()[idx..idx + 4].copy_from_slice(&c);
                    dst_new.data_mut()[idx..idx + 4].copy_from_slice(&c);
                }
            }
            glow.composite_onto_reference(&mut dst_ref, 1.35);
            glow.composite_onto(&mut dst_new, 1.35);
            assert_eq!(
                dst_new.data(),
                dst_ref.data(),
                "streaming glow must be bit-identical for {}x{}",
                dw,
                dh
            );
        }
    }
}
