//! Manga & Manhwa comic speech bubbles (Step 2.3).
//!
//! Pure-CPU geometric silhouettes for `Speech`, `ShoutSpiky`, `ThoughtCloud`,
//! `WhisperDashed`, and `NarratorBox` with automatic mixed Latin+Bangla text
//! wrapping, dynamic `@entity` tail tracking, pop-in overshoot animation, and
//! zero interior seams along tail roots and scalloped cloud lobes.

use crate::ink::ThemeConfig;
use crate::noise::{fbm_1d, hash_2d};
use crate::physics::Vec2;
use crate::schema::{BreakEvent, BreakMode, BubbleVariant, LayerMeta, ScreentoneKind, Theme};
use crate::subtitles::parse_subtitle_color;
use crate::text::{contains_bangla, FontStyle, TextRenderer};
use std::f32::consts::{PI, TAU};
use tiny_skia::{
    Color, FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap,
    PixmapPaint, Rect, Stroke, StrokeDash, Transform,
};

#[inline]
fn hash_u01(a: u32, b: u32, seed: u64) -> f32 {
    let h = hash_2d(a as i32, b as i32, seed);
    ((h >> 40) as u32) as f32 / ((1u32 << 24) as f32)
}

#[inline]
fn smoothstep(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Computes the two perimeter base vertices and clamped tip pointing from an ellipse
/// centered at `center` with radii `(rx, ry)` toward `target`, valid in all 4 quadrants.
pub fn perimeter_tail_anchor(
    center: [f32; 2],
    rx: f32,
    ry: f32,
    target: [f32; 2],
) -> ([f32; 2], [f32; 2], [f32; 2]) {
    let dx = target[0] - center[0];
    let dy = target[1] - center[1];
    let base_angle = if dx.abs() < 1e-4 && dy.abs() < 1e-4 {
        PI * 0.5
    } else {
        dy.atan2(dx)
    };
    let spread = 0.24f32; // angular half-width on ellipse perimeter
    let a_l = base_angle - spread;
    let a_r = base_angle + spread;

    let base_l = [center[0] + rx * a_l.cos(), center[1] + ry * a_l.sin()];
    let base_r = [center[0] + rx * a_r.cos(), center[1] + ry * a_r.sin()];

    // Distance from center to ellipse edge along `base_angle`
    let cos_a = base_angle.cos();
    let sin_a = base_angle.sin();
    let edge_r = 1.0 / ((cos_a / rx.max(1.0)).powi(2) + (sin_a / ry.max(1.0)).powi(2)).sqrt();
    let dist = dx.hypot(dy);
    let min_tip = edge_r + 22.0;
    let max_tip = edge_r + 170.0;
    let tip_r = if dist > edge_r + 6.0 {
        (dist - 12.0).clamp(min_tip, max_tip)
    } else {
        min_tip
    };
    let tip = [center[0] + cos_a * tip_r, center[1] + sin_a * tip_r];
    (base_l, base_r, tip)
}

/// Builds a closed jagged radial spike polygon for `BubbleVariant::ShoutSpiky`.
/// Inner valleys stay >= 0.90 of `(rx, ry)` so wrapped text never collides with spikes.
pub fn build_shout_spiky_points(
    center: [f32; 2],
    rx: f32,
    ry: f32,
    seed: u64,
    tail_to: Option<[f32; 2]>,
) -> Vec<[f32; 2]> {
    let spikes = 22usize;
    let total = spikes * 2;
    let mut pts = Vec::with_capacity(total);
    let tail_angle = tail_to.map(|t| (t[1] - center[1]).atan2(t[0] - center[0]));

    for i in 0..total {
        let is_outer = i % 2 == 0;
        let angle = (i as f32 / total as f32) * TAU;
        let jitter = hash_u01(i as u32, 7, seed);
        let mut mul = if is_outer {
            1.22 + jitter * 0.24
        } else {
            0.92 + jitter * 0.08
        };

        // Elongate the spike aligned with `tail_to` so shouts naturally point to the speaker
        if is_outer {
            if let Some(ta) = tail_angle {
                let mut da = (angle - ta).rem_euclid(TAU);
                if da > PI {
                    da -= TAU;
                }
                if da.abs() < 0.22 {
                    mul = 1.56 + jitter * 0.10;
                }
            }
        }

        pts.push([
            center[0] + angle.cos() * rx * mul,
            center[1] + angle.sin() * ry * mul,
        ]);
    }
    pts
}

/// Builds overlapping scalloped cloud lobe `(center, radius)` pairs around an ellipse
/// for `BubbleVariant::ThoughtCloud`.
pub fn build_thought_cloud_lobes(
    center: [f32; 2],
    rx: f32,
    ry: f32,
    seed: u64,
) -> Vec<([f32; 2], f32)> {
    let count = 14usize;
    let base_r = (rx.min(ry) * 0.42).max(22.0);
    let mut lobes = Vec::with_capacity(count);
    for i in 0..count {
        let angle = (i as f32 / count as f32) * TAU;
        let j = hash_u01(i as u32, 13, seed);
        let px = center[0] + angle.cos() * rx * 0.86;
        let py = center[1] + angle.sin() * ry * 0.84;
        let r = base_r * (0.88 + j * 0.28);
        lobes.push(([px, py], r));
    }
    lobes
}

fn wrap_bubble_text(
    text_renderer: &mut TextRenderer,
    text: &str,
    font_px: f32,
    max_w: f32,
) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let words: Vec<&str> = para.split_whitespace().collect();
        if words.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        for w in words {
            let candidate = if current.is_empty() {
                w.to_string()
            } else {
                format!("{} {}", current, w)
            };
            let (cw, _) = text_renderer.measure_text(FontStyle::Bold, &candidate, font_px);
            if cw <= max_w || current.is_empty() {
                current = candidate;
            } else {
                lines.push(current);
                current = w.to_string();
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn ellipse_path(center: [f32; 2], rx: f32, ry: f32) -> Option<Path> {
    const K: f32 = 0.5522848;
    let [cx, cy] = center;
    let mut pb = PathBuilder::new();
    pb.move_to(cx + rx, cy);
    pb.cubic_to(cx + rx, cy + ry * K, cx + rx * K, cy + ry, cx, cy + ry);
    pb.cubic_to(cx - rx * K, cy + ry, cx - rx, cy + ry * K, cx - rx, cy);
    pb.cubic_to(cx - rx, cy - ry * K, cx - rx * K, cy - ry, cx, cy - ry);
    pb.cubic_to(cx + rx * K, cy - ry, cx + rx, cy - ry * K, cx + rx, cy);
    pb.close();
    pb.finish()
}

fn polygon_path(pts: &[[f32; 2]]) -> Option<Path> {
    if pts.len() < 3 {
        return None;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(pts[0][0], pts[0][1]);
    for p in &pts[1..] {
        pb.line_to(p[0], p[1]);
    }
    pb.close();
    pb.finish()
}

fn curved_tail_path(base_l: [f32; 2], base_r: [f32; 2], tip: [f32; 2]) -> Option<Path> {
    let mid_x = (base_l[0] + base_r[0]) * 0.5;
    let mid_y = (base_l[1] + base_r[1]) * 0.5;
    let dx = tip[0] - mid_x;
    let dy = tip[1] - mid_y;
    let perp = {
        let len = dx.hypot(dy).max(1.0);
        [-dy / len, dx / len]
    };
    let bow = (dx.hypot(dy) * 0.14).clamp(5.0, 26.0);
    let cl = [
        (base_l[0] + tip[0]) * 0.5 + perp[0] * bow,
        (base_l[1] + tip[1]) * 0.5 + perp[1] * bow,
    ];
    let cr = [
        (base_r[0] + tip[0]) * 0.5 + perp[0] * bow * 0.45,
        (base_r[1] + tip[1]) * 0.5 + perp[1] * bow * 0.45,
    ];
    let mut pb = PathBuilder::new();
    pb.move_to(base_l[0], base_l[1]);
    pb.quad_to(cl[0], cl[1], tip[0], tip[1]);
    pb.quad_to(cr[0], cr[1], base_r[0], base_r[1]);
    pb.close();
    pb.finish()
}

fn bubble_pop_transform(
    variant: BubbleVariant,
    meta: &LayerMeta,
    t: f32,
    pivot: [f32; 2],
) -> Transform {
    let Some(tin) = meta.t_in else {
        return Transform::identity();
    };
    let elapsed = t - tin;
    if elapsed < 0.0 || elapsed > 0.22 {
        return Transform::identity();
    }
    let scale = match variant {
        BubbleVariant::Speech | BubbleVariant::ShoutSpiky => {
            let u = (elapsed / 0.14).clamp(0.0, 1.0);
            if u < 0.65 {
                let k = smoothstep(u / 0.65);
                0.20 + k * 0.88 // 0.20 -> 1.08
            } else {
                let k = smoothstep((u - 0.65) / 0.35);
                1.08 - k * 0.08 // 1.08 -> 1.00
            }
        }
        BubbleVariant::ThoughtCloud | BubbleVariant::WhisperDashed | BubbleVariant::NarratorBox => {
            let u = smoothstep((elapsed / 0.12).clamp(0.0, 1.0));
            0.86 + u * 0.14
        }
    };
    Transform::from_translate(pivot[0], pivot[1])
        .pre_scale(scale, scale)
        .pre_translate(-pivot[0], -pivot[1])
}

fn default_bubble_colors(variant: BubbleVariant, theme: Theme) -> (Color, Color, Color) {
    let (bg, ink, text_col) = match variant {
        BubbleVariant::NarratorBox => (
            Color::from_rgba8(248, 241, 224, 246),
            Color::from_rgba8(18, 20, 28, 255),
            Color::from_rgba8(18, 20, 28, 255),
        ),
        BubbleVariant::ShoutSpiky => (
            Color::from_rgba8(255, 252, 242, 255),
            Color::from_rgba8(12, 14, 22, 255),
            Color::from_rgba8(16, 16, 24, 255),
        ),
        BubbleVariant::WhisperDashed => (
            Color::from_rgba8(246, 248, 252, 228),
            Color::from_rgba8(42, 52, 72, 235),
            Color::from_rgba8(32, 40, 58, 240),
        ),
        _ => (
            Color::from_rgba8(255, 255, 255, 252),
            match theme {
                Theme::Blueprint => Color::from_rgba8(14, 34, 62, 255),
                _ => Color::from_rgba8(16, 18, 26, 255),
            },
            Color::from_rgba8(16, 18, 26, 255),
        ),
    };
    (bg, ink, text_col)
}

/// Renders a comic speech/shout/thought/whisper/narrator bubble with auto-sizing,
/// mixed-script wrapping, pop-in overshoot, and zero interior seams.
#[allow(clippy::too_many_arguments)]
pub fn draw_speech_bubble(
    pixmap: &mut Pixmap,
    text_renderer: &mut TextRenderer,
    center: [f32; 2],
    size: Option<[f32; 2]>,
    text: &str,
    variant: BubbleVariant,
    tail_to: Option<[f32; 2]>,
    style_color: Option<&str>,
    bg_color: Option<&str>,
    font_size: f32,
    meta: &LayerMeta,
    seed: u64,
    t: f32,
    cfg: &ThemeConfig,
    xform: Transform,
) {
    let font_px = font_size.max(8.0);
    let line_h = font_px * 1.24;
    let wrap_limit = size
        .map(|s| (s[0] * 0.72).max(80.0))
        .unwrap_or_else(|| (font_px * 11.5).clamp(200.0, 540.0));
    let lines = wrap_bubble_text(text_renderer, text, font_px, wrap_limit);

    let mut max_line_w = 0.0f32;
    for l in &lines {
        let (lw, _) = text_renderer.measure_text(FontStyle::Bold, l, font_px);
        max_line_w = max_line_w.max(lw);
    }
    let text_block_h = (lines.len() as f32) * line_h;

    let (auto_w, auto_h) = match variant {
        BubbleVariant::Speech | BubbleVariant::WhisperDashed => (
            (max_line_w * 1.48 + 56.0).max(150.0),
            (text_block_h * 1.62 + 44.0).max(96.0),
        ),
        BubbleVariant::ShoutSpiky => (
            (max_line_w * 1.56 + 70.0).max(180.0),
            (text_block_h * 1.68 + 54.0).max(115.0),
        ),
        BubbleVariant::ThoughtCloud => (
            (max_line_w * 1.42 + 64.0).max(165.0),
            (text_block_h * 1.56 + 50.0).max(106.0),
        ),
        BubbleVariant::NarratorBox => (
            (max_line_w + 56.0).max(150.0),
            (text_block_h + 38.0).max(76.0),
        ),
    };
    let bw = size.map(|s| s[0].max(60.0)).unwrap_or(auto_w);
    let bh = size.map(|s| s[1].max(44.0)).unwrap_or(auto_h);
    let rx = bw * 0.5;
    let ry = bh * 0.5;

    let (def_bg, def_ink, def_text) = default_bubble_colors(variant, cfg.theme);
    let fill_col = bg_color
        .and_then(|s| parse_subtitle_color(s).ok())
        .unwrap_or(def_bg);
    let ink_col = style_color
        .and_then(|s| parse_subtitle_color(s).ok())
        .unwrap_or(def_ink);
    let txt_col = if bg_color.is_some() {
        let lum = 0.2126 * fill_col.red() + 0.7152 * fill_col.green() + 0.0722 * fill_col.blue();
        if lum < 0.42 {
            Color::from_rgba8(248, 250, 252, 255)
        } else {
            def_text
        }
    } else {
        def_text
    };

    // Determine pop-in pivot (tail root for Speech/ShoutSpiky when available)
    let tail_geom = tail_to.map(|tgt| perimeter_tail_anchor(center, rx, ry, tgt));
    let pivot = match (variant, tail_geom) {
        (BubbleVariant::Speech | BubbleVariant::ShoutSpiky, Some((bl, br, _))) => {
            [(bl[0] + br[0]) * 0.5, (bl[1] + br[1]) * 0.5]
        }
        _ => center,
    };
    let b_xf = xform.pre_concat(bubble_pop_transform(variant, meta, t, pivot));

    let mut fill_paint = Paint::default();
    fill_paint.set_color(fill_col);
    fill_paint.anti_alias = true;

    let mut ink_paint = Paint::default();
    ink_paint.set_color(ink_col);
    ink_paint.anti_alias = true;

    let mut shadow_paint = Paint::default();
    shadow_paint.set_color(Color::from_rgba8(8, 10, 18, 72));
    shadow_paint.anti_alias = true;
    let sh_xf = b_xf.pre_translate(5.0, 6.0);

    match variant {
        BubbleVariant::Speech => {
            let stroke = Stroke {
                width: 7.0, // drawn behind fill so visible outer contour is crisp 3.5px with zero seam!
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            let body = ellipse_path(center, rx, ry);
            let tail = tail_geom.and_then(|(bl, br, tip)| curved_tail_path(bl, br, tip));

            // 1. Offset comic drop shadow
            if let Some(ref bp) = body {
                pixmap.fill_path(bp, &shadow_paint, FillRule::Winding, sh_xf, None);
            }
            if let Some(ref tp) = tail {
                pixmap.fill_path(tp, &shadow_paint, FillRule::Winding, sh_xf, None);
            }
            // 2. Stroke outer perimeter of BOTH body & tail first
            if let Some(ref bp) = body {
                pixmap.stroke_path(bp, &ink_paint, &stroke, b_xf, None);
            }
            if let Some(ref tp) = tail {
                pixmap.stroke_path(tp, &ink_paint, &stroke, b_xf, None);
            }
            // 3. Fill both cleanly on top — eliminates the interior seam across the tail root!
            if let Some(ref bp) = body {
                pixmap.fill_path(bp, &fill_paint, FillRule::Winding, b_xf, None);
            }
            if let Some(ref tp) = tail {
                pixmap.fill_path(tp, &fill_paint, FillRule::Winding, b_xf, None);
            }
        }
        BubbleVariant::ShoutSpiky => {
            let pts = build_shout_spiky_points(center, rx, ry, seed, tail_to);
            if let Some(poly) = polygon_path(&pts) {
                pixmap.fill_path(&poly, &shadow_paint, FillRule::Winding, sh_xf, None);
                pixmap.fill_path(&poly, &fill_paint, FillRule::Winding, b_xf, None);
                let stroke = Stroke {
                    width: 4.5,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Miter,
                    miter_limit: 4.0,
                    ..Stroke::default()
                };
                pixmap.stroke_path(&poly, &ink_paint, &stroke, b_xf, None);
            }
        }
        BubbleVariant::ThoughtCloud => {
            let lobes = build_thought_cloud_lobes(center, rx, ry, seed);
            let outer_stroke = Stroke {
                width: 6.4, // visible outer rim ~3.2px after inner fill merges all lobes seamlessly
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            let core_body = ellipse_path(center, rx * 0.88, ry * 0.86);
            let lobe_paths: Vec<Path> = lobes
                .iter()
                .filter_map(|&(lp, lr)| ellipse_path(lp, lr, lr))
                .collect();

            // 1. Drop shadow
            if let Some(ref cp) = core_body {
                pixmap.fill_path(cp, &shadow_paint, FillRule::Winding, sh_xf, None);
            }
            for lp in &lobe_paths {
                pixmap.fill_path(lp, &shadow_paint, FillRule::Winding, sh_xf, None);
            }
            // 2. Stroke all lobes first
            for lp in &lobe_paths {
                pixmap.stroke_path(lp, &ink_paint, &outer_stroke, b_xf, None);
            }
            // 3. Fill core + all lobes on top for a seamless scalloped cloud!
            if let Some(ref cp) = core_body {
                pixmap.fill_path(cp, &fill_paint, FillRule::Winding, b_xf, None);
            }
            for lp in &lobe_paths {
                pixmap.fill_path(lp, &fill_paint, FillRule::Winding, b_xf, None);
            }

            // 4. Three shrinking trailing circles toward `tail_to`
            if let Some(tgt) = tail_to {
                let dx = tgt[0] - center[0];
                let dy = tgt[1] - center[1];
                let ang = dy.atan2(dx);
                let edge_r =
                    1.0 / ((ang.cos() / rx.max(1.0)).powi(2) + (ang.sin() / ry.max(1.0)).powi(2))
                        .sqrt();
                let dist = dx.hypot(dy);
                let span = (dist - edge_r).clamp(64.0, 165.0);
                let perp = [-ang.sin(), ang.cos()];
                let circle_stroke = Stroke {
                    width: 2.8,
                    ..Stroke::default()
                };
                for &(frac, rad, sway) in &[(0.28f32, 13.5f32, 6.0f32), (0.58, 9.2, -5.0), (0.86, 5.8, 3.0)] {
                    let cx = center[0] + ang.cos() * (edge_r + span * frac) + perp[0] * sway;
                    let cy = center[1] + ang.sin() * (edge_r + span * frac) + perp[1] * sway;
                    if let Some(cp) = ellipse_path([cx, cy], rad, rad) {
                        pixmap.fill_path(&cp, &shadow_paint, FillRule::Winding, sh_xf, None);
                        pixmap.fill_path(&cp, &fill_paint, FillRule::Winding, b_xf, None);
                        pixmap.stroke_path(&cp, &ink_paint, &circle_stroke, b_xf, None);
                    }
                }
            }
        }
        BubbleVariant::WhisperDashed => {
            let body = ellipse_path(center, rx, ry);
            let tail = tail_geom.and_then(|(bl, br, tip)| curved_tail_path(bl, br, tip));
            let dash = StrokeDash::new(vec![10.0, 7.0], 0.0);
            let stroke = Stroke {
                width: 2.3,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                dash,
                ..Stroke::default()
            };
            if let Some(ref bp) = body {
                pixmap.fill_path(bp, &fill_paint, FillRule::Winding, b_xf, None);
            }
            if let Some(ref tp) = tail {
                pixmap.fill_path(tp, &fill_paint, FillRule::Winding, b_xf, None);
            }
            if let Some(ref bp) = body {
                pixmap.stroke_path(bp, &ink_paint, &stroke, b_xf, None);
            }
            if let Some(ref tp) = tail {
                pixmap.stroke_path(tp, &ink_paint, &stroke, b_xf, None);
            }
        }
        BubbleVariant::NarratorBox => {
            if let Some(outer_r) = Rect::from_xywh(center[0] - rx, center[1] - ry, bw, bh) {
                let outer_p = PathBuilder::from_rect(outer_r);
                pixmap.fill_path(&outer_p, &shadow_paint, FillRule::Winding, sh_xf, None);
                pixmap.fill_path(&outer_p, &fill_paint, FillRule::Winding, b_xf, None);
                let outer_st = Stroke {
                    width: 3.6,
                    line_join: LineJoin::Miter,
                    ..Stroke::default()
                };
                pixmap.stroke_path(&outer_p, &ink_paint, &outer_st, b_xf, None);

                let inset = 6.0f32;
                if bw > inset * 2.0 + 4.0 && bh > inset * 2.0 + 4.0 {
                    if let Some(inner_r) = Rect::from_xywh(
                        center[0] - rx + inset,
                        center[1] - ry + inset,
                        bw - inset * 2.0,
                        bh - inset * 2.0,
                    ) {
                        let inner_p = PathBuilder::from_rect(inner_r);
                        let inner_st = Stroke {
                            width: 1.4,
                            line_join: LineJoin::Miter,
                            ..Stroke::default()
                        };
                        pixmap.stroke_path(&inner_p, &ink_paint, &inner_st, b_xf, None);
                    }
                }
            }
        }
    }

    // Draw centered wrapped text (screen-space transform respects camera zoom + pop-in!)
    let scale = (b_xf.sx.hypot(b_xf.ky)).max(0.05);
    let draw_px = (font_px * scale).clamp(8.0, 180.0);
    let start_y = center[1] - (lines.len().saturating_sub(1) as f32) * line_h * 0.5;
    for (li, line) in lines.iter().enumerate() {
        let mut lp = tiny_skia::Point::from_xy(center[0], start_y + li as f32 * line_h);
        b_xf.map_point(&mut lp);
        text_renderer.draw_text_centered(
            pixmap,
            FontStyle::Bold,
            line,
            lp.x,
            lp.y,
            draw_px,
            txt_col,
        );
    }
}

/// Evaluates a point `(dx, dy)` and tangent angle in radians along a quadratic baseline arc
/// spanning `total_w` centered at `(0, 0)`. `arc_bend == 0.0` produces an exact straight line.
pub fn baseline_arc_point_and_angle(u: f32, total_w: f32, arc_bend: f32) -> ([f32; 2], f32) {
    let uc = u.clamp(0.0, 1.0);
    let x = (uc - 0.5) * total_w;
    if arc_bend.abs() < 1e-5 {
        return ([x, 0.0], 0.0);
    }
    // Quadratic Bezier control height so peak arch at u=0.5 is `-arc_bend * total_w * 0.25`
    let h = -arc_bend * total_w * 0.5;
    let y = 2.0 * (1.0 - uc) * uc * h;
    let dx = total_w.max(1e-3);
    let dy = 2.0 * (1.0 - 2.0 * uc) * h;
    ([x, y], dy.atan2(dx))
}

fn split_sfx_pieces(text: &str) -> Vec<String> {
    if contains_bangla(text) {
        // Keep shaped Bangla words intact so conjuncts & vowel signs never break apart.
        let mut out = Vec::new();
        let mut cur = String::new();
        let mut cur_bn = false;
        for ch in text.chars() {
            let bn = ('\u{0980}'..='\u{09FF}').contains(&ch)
                || matches!(ch, '\u{200C}' | '\u{200D}');
            if bn {
                if !cur.is_empty() && !cur_bn {
                    out.push(std::mem::take(&mut cur));
                }
                cur.push(ch);
                cur_bn = true;
            } else {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                out.push(ch.to_string());
                cur_bn = false;
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
        out
    } else {
        text.chars().map(|c| c.to_string()).collect()
    }
}

/// Renders explosive tilted, arc-warped, shaking kinetic comic SFX typography with
/// 3-layer ink stacking, slam-in overshoot (`0.08s`), decaying FBM tremor (`0.35s`),
/// and crisp exit fade (`0.15s` before `t_out`).
#[allow(clippy::too_many_arguments)]
pub fn draw_sfx_text(
    pixmap: &mut Pixmap,
    text_renderer: &mut TextRenderer,
    at: [f32; 2],
    text: &str,
    font_size: f32,
    tilt_deg: f32,
    arc_bend: f32,
    fill_color: &str,
    fill_color_bottom: Option<&str>,
    outline_color: &str,
    inner_outline_color: Option<&str>,
    jitter: f32,
    shake_amp: f32,
    scale_pop: bool,
    meta: &LayerMeta,
    seed: u64,
    t: f32,
    xform: Transform,
) {
    if text.trim().is_empty() {
        return;
    }
    let fill_top = crate::vector::resolve_paint_color(fill_color)
        .unwrap_or_else(|_| Color::from_rgba8(255, 209, 102, 255));
    let fill_bot = fill_color_bottom.and_then(|s| crate::vector::resolve_paint_color(s).ok());
    let outline_col = crate::vector::resolve_paint_color(outline_color)
        .unwrap_or_else(|_| Color::from_rgba8(13, 16, 32, 255));
    let inner_col = inner_outline_color.and_then(|s| crate::vector::resolve_paint_color(s).ok());

    let elapsed = meta.t_in.map(|tin| (t - tin).max(0.0)).unwrap_or(1.0);
    let pop_scale = if scale_pop && meta.t_in.is_some() {
        if elapsed < 0.08 {
            let u = smoothstep(elapsed / 0.08);
            1.90 - u * 0.94 // 1.90 -> 0.96
        } else if elapsed < 0.16 {
            let u = smoothstep((elapsed - 0.08) / 0.08);
            0.96 + u * 0.04 // 0.96 -> 1.00
        } else {
            1.0
        }
    } else {
        1.0
    };

    let (shake_x, shake_y) = if shake_amp > 0.01 && meta.t_in.is_some() && elapsed < 0.35 {
        let env = (1.0 - elapsed / 0.35).powi(2);
        let sx = fbm_1d(elapsed * 42.0, 2, seed ^ 0xA1B2) * shake_amp * env;
        let sy = fbm_1d(elapsed * 42.0 + 17.0, 2, seed ^ 0xC3D4) * shake_amp * env;
        (sx, sy)
    } else {
        (0.0, 0.0)
    };

    let exit_opacity = if let Some(tout) = meta.t_out {
        let rem = tout - t;
        if rem < 0.15 && rem > 0.0 {
            smoothstep(rem / 0.15)
        } else {
            1.0
        }
    } else {
        1.0
    };
    if exit_opacity <= 1e-3 {
        return;
    }

    let pieces = split_sfx_pieces(text);
    if pieces.is_empty() {
        return;
    }
    let font_px = font_size.clamp(12.0, 260.0);
    let mut advs = Vec::with_capacity(pieces.len());
    let mut total_w = 0.0f32;
    for p in &pieces {
        let (pw, _) = text_renderer.measure_text(FontStyle::Bold, p, font_px);
        let w = pw.max(font_px * 0.22);
        advs.push(w);
        total_w += w;
    }

    let base_xf = xform
        .pre_concat(Transform::from_translate(at[0] + shake_x, at[1] + shake_y))
        .pre_rotate(tilt_deg)
        .pre_scale(pop_scale, pop_scale);

    let paint = PixmapPaint {
        opacity: exit_opacity,
        blend_mode: tiny_skia::BlendMode::SourceOver,
        quality: FilterQuality::Bilinear,
    };

    let mut cursor_x = 0.0f32;
    for (idx, piece) in pieces.iter().enumerate() {
        let adv = advs[idx];
        let u = ((cursor_x + adv * 0.5) / total_w.max(1.0)).clamp(0.0, 1.0);
        cursor_x += adv;
        if piece.trim().is_empty() {
            continue;
        }
        let ([ax, ay], tangent_rad) = baseline_arc_point_and_angle(u, total_w, arc_bend);
        let j_ang = (hash_u01(idx as u32, 31, seed) * 2.0 - 1.0) * jitter * 28.0;
        let j_y = (hash_u01(idx as u32, 53, seed) * 2.0 - 1.0) * jitter * font_px * 0.22;
        let j_s = 1.0 + (hash_u01(idx as u32, 71, seed) * 2.0 - 1.0) * jitter * 0.14;

        if let Some((cluster_pm, cx, cy)) = text_renderer.rasterize_sfx_cluster(
            piece,
            font_px,
            fill_top,
            fill_bot,
            outline_col,
            inner_col,
        ) {
            let g_xf = base_xf
                .pre_concat(Transform::from_translate(ax, ay + j_y))
                .pre_rotate(tangent_rad.to_degrees() + j_ang)
                .pre_scale(j_s, j_s)
                .pre_translate(-cx, -cy);
            pixmap.draw_pixmap(0, 0, cluster_pm.as_ref(), &paint, g_xf, None);
        }
    }
}

// ============================================================================
// Step 8.1 — Dynamic Manhwa Panels, Scroll & Pop-Out Layers
// ============================================================================

/// Builds a closed `tiny_skia::Path` from a slanted manhwa panel polygon.
pub fn build_panel_path(polygon: &[[f32; 2]]) -> Option<Path> {
    if polygon.len() < 3 {
        return None;
    }
    polygon_path(polygon)
}

/// Fills the interior backdrop and optional manga screentone strictly inside `polygon`.
pub fn draw_panel_interior_bg(
    pixmap: &mut Pixmap,
    polygon: &[[f32; 2]],
    bg_color: Option<&str>,
    screentone: Option<&ScreentoneKind>,
    cfg: &ThemeConfig,
    xform: Transform,
) {
    let Some(path) = build_panel_path(polygon) else {
        return;
    };
    let bg = bg_color
        .and_then(|s| crate::vector::resolve_paint_color(s).ok())
        .unwrap_or(match cfg.theme {
            Theme::MangaBw => Color::from_rgba8(245, 242, 234, 255),
            Theme::Blueprint => Color::from_rgba8(14, 34, 62, 255),
            Theme::KurzgesagtVector => Color::from_rgba8(32, 28, 72, 255),
            _ => cfg.bg,
        });
    let mut paint = Paint::default();
    paint.set_color(bg);
    paint.anti_alias = true;
    pixmap.fill_path(&path, &paint, FillRule::Winding, xform, None);

    if let Some(st) = screentone {
        if let Some(mut mask) = tiny_skia::Mask::new(pixmap.width(), pixmap.height()) {
            mask.fill_path(&path, FillRule::Winding, true, xform);
            crate::screentone::draw_screentone_masked(pixmap, &mask, st, xform);
        }
    }
}

/// Strokes the crisp inked frame border (and optional outer gutter halo) around `polygon`.
pub fn draw_panel_border(
    pixmap: &mut Pixmap,
    polygon: &[[f32; 2]],
    border_width: f32,
    border_color: &str,
    gutter_color: Option<&str>,
    xform: Transform,
) {
    if border_width <= 0.05 {
        return;
    }
    let Some(path) = build_panel_path(polygon) else {
        return;
    };
    if let Some(gc_str) = gutter_color {
        if let Ok(gc) = crate::vector::resolve_paint_color(gc_str) {
            let mut gp = Paint::default();
            gp.set_color(gc);
            gp.anti_alias = true;
            let gs = Stroke {
                width: border_width + 12.0,
                line_cap: LineCap::Square,
                line_join: LineJoin::Miter,
                ..Default::default()
            };
            pixmap.stroke_path(&path, &gp, &gs, xform, None);
        }
    }
    let bc = crate::vector::resolve_paint_color(border_color)
        .unwrap_or_else(|_| Color::from_rgba8(10, 10, 13, 255));
    let mut bp = Paint::default();
    bp.set_color(bc);
    bp.anti_alias = true;
    let bs = Stroke {
        width: border_width,
        line_cap: LineCap::Square,
        line_join: LineJoin::Miter,
        ..Default::default()
    };
    pixmap.stroke_path(&path, &bp, &bs, xform, None);
}

/// Draws Voronoi stress cracks right before `shatter_at`, or full exploding Voronoi shards
/// integrated with `src/fracture.rs` after `shatter_at`.
#[allow(clippy::too_many_arguments)]
pub fn draw_panel_shattered(
    pixmap: &mut Pixmap,
    glow_buf: Option<&mut Pixmap>,
    polygon: &[[f32; 2]],
    bg_color: Option<&str>,
    border_color: &str,
    shatter_at: f32,
    shatter_force: f32,
    seed: u64,
    t: f32,
    ground_y: f32,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    if polygon.len() < 3 {
        return;
    }
    let poly_v: Vec<Vec2> = polygon.iter().map(|p| Vec2::from_arr(*p)).collect();
    let cx: f32 = poly_v.iter().map(|p| p.x).sum::<f32>() / poly_v.len() as f32;
    let cy: f32 = poly_v.iter().map(|p| p.y).sum::<f32>() / poly_v.len() as f32;
    let impact_world = Vec2::new(cx, cy);
    let dt = (t - shatter_at).max(0.0);
    let base_fill = bg_color
        .and_then(|s| crate::vector::resolve_paint_color(s).ok())
        .unwrap_or(match cfg.theme {
            Theme::MangaBw => Color::from_rgba8(245, 242, 234, 255),
            _ => cfg.bg,
        });
    let shadow_fill = crate::vector::resolve_paint_color(border_color)
        .unwrap_or_else(|_| Color::from_rgba8(10, 10, 13, 255));
    let be = BreakEvent {
        mode: BreakMode::Shatter,
        crack_at: (shatter_at - 0.18).max(0.0),
        break_at: shatter_at,
        impact_point: Some([0.0, 0.0]),
        shard_count: Some(14),
        force: Some(shatter_force),
        seed: Some(seed),
    };
    crate::fracture::draw_shattered_polygon(
        pixmap,
        glow_buf,
        &poly_v,
        impact_world,
        dt,
        &be,
        base_fill,
        shadow_fill,
        true,
        None,
        ground_y,
        cfg.cyan,
        cfg,
        xform,
        glow_xform,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baseline_arc_straight_when_zero_and_symmetric_when_bent() {
        let ([x0, y0], a0) = baseline_arc_point_and_angle(0.5, 400.0, 0.0);
        assert!(x0.abs() < 1e-4 && y0.abs() < 1e-4 && a0.abs() < 1e-4);

        let ([xl, yl], al) = baseline_arc_point_and_angle(0.2, 400.0, 0.3);
        let ([xr, yr], ar) = baseline_arc_point_and_angle(0.8, 400.0, 0.3);
        assert!((xl + xr).abs() < 1e-3);
        assert!((yl - yr).abs() < 1e-3);
        assert!((al + ar).abs() < 1e-3);
        assert!(yl < -10.0, "positive arc_bend should arch upward");
    }

    #[test]
    fn perimeter_tail_anchor_valid_in_all_four_quadrants() {
        let center = [500.0, 500.0];
        let targets = [
            [800.0, 800.0],
            [200.0, 800.0],
            [200.0, 200.0],
            [800.0, 200.0],
        ];
        for tgt in targets {
            let (bl, br, tip) = perimeter_tail_anchor(center, 120.0, 80.0, tgt);
            for pt in [bl, br, tip] {
                assert!(pt[0].is_finite() && pt[1].is_finite());
            }
            let base_dist = (bl[0] - br[0]).hypot(bl[1] - br[1]);
            assert!(base_dist > 15.0, "tail base vertices must be distinct");
            // Tip must point into the same quadrant as target relative to center
            assert!((tip[0] - center[0]).signum() == (tgt[0] - center[0]).signum());
            assert!((tip[1] - center[1]).signum() == (tgt[1] - center[1]).signum());
        }
    }

    #[test]
    fn shout_spiky_and_thought_cloud_geometry_valid() {
        let pts = build_shout_spiky_points([300.0, 300.0], 140.0, 90.0, 42, Some([500.0, 480.0]));
        assert_eq!(pts.len(), 44);
        assert!(pts.iter().all(|p| p[0].is_finite() && p[1].is_finite()));
        assert!(polygon_path(&pts).is_some());

        let lobes = build_thought_cloud_lobes([300.0, 300.0], 140.0, 90.0, 7);
        assert_eq!(lobes.len(), 14);
        assert!(lobes.iter().all(|(c, r)| c[0].is_finite() && c[1].is_finite() && *r > 10.0));
    }

    #[test]
    fn panel_clips_interior_and_shatter_is_deterministic() {
        let cfg = ThemeConfig::for_theme(Theme::MangaBw);
        let poly = [
            [80.0f32, 100.0],
            [320.0, 70.0],
            [300.0, 280.0],
            [60.0, 310.0],
        ];
        let mut pm = Pixmap::new(400, 400).unwrap();
        let mut interior = Pixmap::new(400, 400).unwrap();
        for px in interior.data_mut().chunks_exact_mut(4) {
            px.copy_from_slice(&[255, 0, 0, 255]);
        }
        let path = build_panel_path(&poly).expect("panel path");
        let mut mask = tiny_skia::Mask::new(400, 400).unwrap();
        mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
        pm.draw_pixmap(0, 0, interior.as_ref(), &PixmapPaint::default(), Transform::identity(), Some(&mask));
        let outside_i = ((10 * 400 + 10) * 4) as usize;
        assert_eq!(pm.data()[outside_i + 3], 0, "clipped child leaked outside slanted panel");
        let inside_i = ((190 * 400 + 190) * 4) as usize;
        assert_eq!(pm.data()[inside_i], 255);
        assert_eq!(pm.data()[inside_i + 3], 255);

        let mut s1 = Pixmap::new(400, 400).unwrap();
        let mut s2 = Pixmap::new(400, 400).unwrap();
        draw_panel_shattered(&mut s1, None, &poly, Some("#F5F2EA"), "#0A0A0D", 1.0, 1.3, 42, 1.35, 380.0, &cfg, Transform::identity(), Transform::identity());
        draw_panel_shattered(&mut s2, None, &poly, Some("#F5F2EA"), "#0A0A0D", 1.0, 1.3, 42, 1.35, 380.0, &cfg, Transform::identity(), Transform::identity());
        assert_eq!(s1.data(), s2.data());
        let non_empty = s1.data().chunks_exact(4).filter(|p| p[3] > 20).count();
        assert!(non_empty > 500, "shattered panel rendered too few pixels ({})", non_empty);
    }
}
