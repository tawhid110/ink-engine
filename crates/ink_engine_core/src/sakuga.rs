//! Sakuga Anime Animation & VFX Engine (Step 7).
//!
//! Covers:
//! - Step 7.2: Swept smear crescents, dry-brush streaks, multi-echo ghost blades, and
//!   flowing elemental ribbons (`water`, `fire`, `lightning`, `shadow`) with bloom emissive output.
//! - Step 7.3 (added next): 3D-projected Yutapon debris cubes, Kanada 2-tone cel smoke, ground craters.
//! - Step 7.4 (added next): Kurokoma impact frames (`bw_invert`, `spot_color_flash`, `halftone_blast`, `ink_splatter`).

use crate::brush::build_variable_ribbon;
use crate::ink::ThemeConfig;
use crate::noise::hash_2d;
use crate::physics::{ActorPose, CameraState, SlashArc, TimelineClock, Vec2};
use crate::schema::{
    ActorSpec, ElementKind, ImpactBurstStyle, ImpactFrameStyle, NibPreset, Scene, Theme,
};
use std::f32::consts::PI;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, Stroke, Transform,
};

#[inline]
fn hash_u01(a: u32, b: u32, seed: u64) -> f32 {
    let h = hash_2d(a as i32, b as i32, seed);
    ((h >> 40) as u32) as f32 / ((1u32 << 24) as f32)
}

#[inline]
fn signed_polygon_area(poly: &[Vec2]) -> f32 {
    if poly.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0f32;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        sum += a.x * b.y - b.x * a.y;
    }
    sum * 0.5
}

fn fill_poly(pixmap: &mut Pixmap, poly: &[Vec2], color: Color, xform: Transform) {
    if poly.len() < 3 || color.alpha() <= 1e-4 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(poly[0].x, poly[0].y);
    for p in &poly[1..] {
        pb.line_to(p.x, p.y);
    }
    pb.close();
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        pixmap.fill_path(&path, &paint, FillRule::Winding, xform, None);
    }
}

fn stroke_polyline(
    pixmap: &mut Pixmap,
    pts: &[Vec2],
    width: f32,
    color: Color,
    xform: Transform,
) {
    if pts.len() < 2 || width <= 0.1 || color.alpha() <= 1e-4 {
        return;
    }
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
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, xform, None);
    }
}

fn draw_dry_brush_arc(
    pixmap: &mut Pixmap,
    pts: &[Vec2],
    base_width: f32,
    color: Color,
    seed: u64,
    xform: Transform,
) {
    if pts.len() < 2 || color.alpha() <= 1e-4 {
        return;
    }
    let n = pts.len() as f32;
    let pressurized: Vec<[f32; 3]> = pts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let u = i as f32 / (n - 1.0).max(1.0);
            let env = (u.powf(0.6) * (1.0 - u).powf(0.38) * 2.15).clamp(0.12, 1.25);
            [p.x, p.y, env]
        })
        .collect();
    let ribbons = build_variable_ribbon(&pressurized, base_width, NibPreset::DryBrush, false, seed);
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    for rb in &ribbons {
        pixmap.fill_path(rb, &paint, FillRule::Winding, xform, None);
    }
}

/// Builds a closed tapered smear crescent spanning `[arc.start_angle, arc.end_angle]`.
/// Returns `None` when `trail_dt <= 0` or the swept arc is degenerate.
/// Guaranteed positive signed area (`> 0.0`).
pub fn build_smear_crescent(arc: &SlashArc, samples: usize) -> Option<Vec<Vec2>> {
    if arc.trail_dt <= 1e-5 || arc.radius <= 1.0 || arc.intensity <= 1e-4 {
        return None;
    }
    let sweep = arc.end_angle - arc.start_angle;
    if sweep.abs() < 1e-4 {
        return None;
    }
    let steps = samples.clamp(8, 24);
    let mut outer = Vec::with_capacity(steps + 1);
    let mut inner = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let u = i as f32 / steps as f32;
        let ang = arc.start_angle + sweep * u;
        let dir = Vec2::from_angle(ang);
        let taper = (u.powf(0.78) * (1.0 - (u - 0.84).max(0.0) * 5.8).max(0.04))
            .clamp(0.02, 1.0);
        let thickness = taper * arc.radius * 0.38 * arc.intensity;
        let r_out = arc.radius * (0.97 + 0.06 * (u * PI).sin());
        let r_in = (r_out - thickness).max(arc.radius * 0.38);
        outer.push(arc.pivot.add(dir.scale(r_out)));
        inner.push(arc.pivot.add(dir.scale(r_in)));
    }
    let mut poly = outer;
    poly.extend(inner.into_iter().rev());
    if signed_polygon_area(&poly) < 0.0 {
        poly.reverse();
    }
    if signed_polygon_area(&poly) <= 1e-3 {
        return None;
    }
    Some(poly)
}

fn build_jagged_ribbon_poly(
    arc: &SlashArc,
    u_start: f32,
    u_end: f32,
    steps: usize,
    r_base_scale: f32,
    half_width_scale: f32,
    jag_amp: f32,
    seed: u64,
    boil_step: u32,
) -> Vec<Vec2> {
    let sweep = arc.end_angle - arc.start_angle;
    let mut outer = Vec::with_capacity(steps + 1);
    let mut inner = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps.max(1) as f32;
        let u = u_start + (u_end - u_start) * t;
        let ang = arc.start_angle + sweep * u;
        let dir = Vec2::from_angle(ang);
        let env = (t.powf(0.55) * (1.0 - t).powf(0.42) * 2.25).clamp(0.04, 1.1);
        let n_out = hash_u01(i as u32, boil_step, seed) * 2.0 - 1.0;
        let n_in = hash_u01(i as u32, boil_step, seed ^ 0x5A5A) * 2.0 - 1.0;
        let jag = jag_amp * arc.radius * arc.intensity * env;
        let hw = arc.radius * half_width_scale * arc.intensity * env;
        let r_mid = arc.radius * r_base_scale;
        outer.push(arc.pivot.add(dir.scale(r_mid + hw + n_out * jag)));
        inner.push(arc.pivot.add(dir.scale((r_mid - hw + n_in * jag * 0.55).max(arc.radius * 0.28))));
    }
    let mut poly = outer;
    poly.extend(inner.into_iter().rev());
    if signed_polygon_area(&poly) < 0.0 {
        poly.reverse();
    }
    poly
}

fn draw_blade_echoes(
    pixmap: &mut Pixmap,
    actor: &ActorSpec,
    arc: &SlashArc,
    tint: Color,
    xform: Transform,
) {
    if arc.smear_echoes == 0 || !actor.has_blade {
        return;
    }
    let sweep = arc.end_angle - arc.start_angle;
    let sweep_dir = if sweep >= 0.0 { 1.0 } else { -1.0 };
    let max_lag = sweep.abs().min(1.15);
    let arm_reach = actor.height * 0.35;
    let blade_len = arc.radius * 0.72;
    let echoes = arc.smear_echoes.min(6);
    for e in 1..=echoes {
        let frac = e as f32 / echoes as f32;
        let lag = max_lag * (0.14 + 0.62 * frac);
        let ang = arc.end_angle - sweep_dir * lag;
        let dir = Vec2::from_angle(ang);
        let perp = dir.perp();
        let hand = arc.pivot.add(dir.scale(arm_reach));
        let tip = hand.add(dir.scale(blade_len));
        let mid = hand.lerp(tip, 0.32);
        let alpha = (0.46 * (1.0 - frac * 0.74) * arc.intensity).clamp(0.05, 0.55);
        let mut c = tint;
        c.set_alpha(c.alpha() * alpha);
        let hw = (7.5 - frac * 3.0).max(2.2);
        let blade_poly = [
            hand.add(perp.scale(hw * 0.5)),
            mid.add(perp.scale(hw)),
            tip,
            mid.sub(perp.scale(hw)),
            hand.sub(perp.scale(hw * 0.5)),
        ];
        fill_poly(pixmap, &blade_poly, c, xform);
        // Subtle trailing ghost arm arc
        let mut arm_c = tint;
        arm_c.set_alpha(alpha * 0.45);
        stroke_polyline(pixmap, &[arc.pivot, hand], 11.0 * (1.0 - frac * 0.35), arm_c, xform);
    }
}

fn draw_element_water(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    arc: &SlashArc,
    boil_step: u32,
    xform: Transform,
    glow_xform: Transform,
) {
    let sweep = arc.end_angle - arc.start_angle;
    let sweep_sign = if sweep.abs() > 1e-4 {
        sweep.signum()
    } else {
        arc.facing.signum()
    };
    let seed = arc.seed as u64 ^ 0x104A_7E12;
    let cobalt = Color::from_rgba8(14, 68, 168, 232);
    let mid_blue = Color::from_rgba8(24, 152, 232, 235);
    let cyan = Color::from_rgba8(96, 224, 255, 245);
    let foam = Color::from_rgba8(246, 253, 255, 252);

    // Sweeping outer cobalt ribbon & cyan body
    let body = build_jagged_ribbon_poly(arc, 0.0, 1.0, 26, 0.90, 0.16, 0.018, seed, boil_step);
    fill_poly(pixmap, &body, cobalt, xform);

    let wave_pts: Vec<Vec2> = (0..=24)
        .map(|i| {
            let u = i as f32 / 24.0;
            let ang = arc.start_angle + sweep * u;
            let ripple = (u * 14.0 + arc.u * 7.5).sin() * arc.radius * 0.022;
            arc.pivot
                .add(Vec2::from_angle(ang).scale(arc.radius * 0.90 + ripple))
        })
        .collect();
    stroke_polyline(pixmap, &wave_pts, 24.0 * arc.intensity, mid_blue, xform);

    let inner_wave: Vec<Vec2> = (0..=20)
        .map(|i| {
            let u = 0.12 + 0.88 * (i as f32 / 20.0);
            let ang = arc.start_angle + sweep * u;
            let ripple = (u * 19.0 + arc.u * 9.0 + 1.2).sin() * arc.radius * 0.018;
            arc.pivot
                .add(Vec2::from_angle(ang).scale(arc.radius * 0.94 + ripple))
        })
        .collect();
    stroke_polyline(pixmap, &inner_wave, 11.0 * arc.intensity, cyan, xform);
    draw_dry_brush_arc(pixmap, &inner_wave, 7.5 * arc.intensity, foam, seed ^ 0x33, xform);

    // Ukiyo-e curling foam crests & spray droplets along outer rim
    for i in 0..7u32 {
        let u = 0.22 + (i as f32 / 6.0) * 0.72;
        let ang = arc.start_angle + sweep * u;
        let dir = Vec2::from_angle(ang);
        let tan = Vec2::new(-dir.y, dir.x).scale(sweep_sign);
        let base = arc.pivot.add(dir.scale(arc.radius * (1.02 + hash_u01(i, 1, seed) * 0.06)));
        let sz = (14.0 + hash_u01(i, 2, seed) * 18.0) * arc.intensity;
        let claw = [
            base.sub(tan.scale(sz * 0.55)),
            base.add(dir.scale(sz * 0.65)).add(tan.scale(sz * 0.25)),
            base.add(dir.scale(sz * 0.92)).add(tan.scale(sz * 0.78)),
            base.add(dir.scale(sz * 0.35)).add(tan.scale(sz * 0.42)),
            base.add(tan.scale(sz * 0.22)),
        ];
        fill_poly(pixmap, &claw, foam, xform);

        let drop_off = arc.radius * (1.08 + hash_u01(i, 3, seed) * 0.14);
        let drop_pos = arc.pivot.add(Vec2::from_angle(ang - sweep * 0.04).scale(drop_off));
        let dr = (4.0 + hash_u01(i, 4, seed) * 5.0) * arc.intensity;
        let mut pb = PathBuilder::new();
        if let Some(p) = PathBuilder::from_circle(drop_pos.x, drop_pos.y, dr) {
            pb.push_path(&p);
        }
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(if i % 2 == 0 { foam } else { cyan });
            paint.anti_alias = true;
            pixmap.fill_path(&path, &paint, FillRule::Winding, xform, None);
        }
    }

    if let Some(gb) = glow_buf.as_deref_mut() {
        stroke_polyline(gb, &inner_wave, 14.0 * arc.intensity, cyan, glow_xform);
    }
}

fn draw_element_fire(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    arc: &SlashArc,
    boil_step: u32,
    xform: Transform,
    glow_xform: Transform,
) {
    let sweep = arc.end_angle - arc.start_angle;
    let seed = arc.seed as u64 ^ 0xF18E_B1AC;
    let crimson = Color::from_rgba8(214, 28, 38, 240);
    let orange = Color::from_rgba8(255, 122, 24, 248);
    let core = Color::from_rgba8(255, 246, 194, 255);

    let outer = build_jagged_ribbon_poly(arc, 0.0, 1.0, 28, 0.91, 0.18, 0.075, seed, boil_step);
    fill_poly(pixmap, &outer, crimson, xform);

    let mid = build_jagged_ribbon_poly(arc, 0.12, 1.0, 24, 0.91, 0.11, 0.052, seed ^ 0x22, boil_step);
    fill_poly(pixmap, &mid, orange, xform);

    let hot = build_jagged_ribbon_poly(arc, 0.28, 1.0, 20, 0.92, 0.052, 0.025, seed ^ 0x44, boil_step);
    fill_poly(pixmap, &hot, core, xform);

    // Rising jagged ember sparks
    for i in 0..14u32 {
        let u = 0.15 + hash_u01(i, 1, seed) * 0.85;
        let ang = arc.start_angle + sweep * u;
        let dir = Vec2::from_angle(ang);
        let r_e = arc.radius * (0.78 + hash_u01(i, 2, seed) * 0.42);
        let base = arc.pivot.add(dir.scale(r_e));
        let sz = (5.0 + hash_u01(i, 3, seed) * 8.0) * arc.intensity;
        let drift = Vec2::new(
            (hash_u01(i, 4, seed) - 0.5) * 14.0,
            -12.0 - hash_u01(i, 5, seed) * 20.0,
        );
        let p = base.add(drift.scale(0.4 + arc.u * 0.8));
        let ember = [
            Vec2::new(p.x, p.y - sz),
            Vec2::new(p.x + sz * 0.55, p.y),
            Vec2::new(p.x, p.y + sz * 0.7),
            Vec2::new(p.x - sz * 0.55, p.y),
        ];
        fill_poly(pixmap, &ember, if i % 3 == 0 { core } else { orange }, xform);
    }

    if let Some(gb) = glow_buf.as_deref_mut() {
        fill_poly(gb, &mid, orange, glow_xform);
        fill_poly(gb, &hot, core, glow_xform);
    }
}

fn build_jagged_bolt(
    arc: &SlashArc,
    r_scale: f32,
    steps: usize,
    amp_scale: f32,
    seed: u64,
    boil_step: u32,
) -> Vec<Vec2> {
    let sweep = arc.end_angle - arc.start_angle;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let u = i as f32 / steps.max(1) as f32;
        let ang = arc.start_angle + sweep * u;
        let jitter = if i == 0 || i == steps {
            0.0
        } else {
            (hash_u01(i as u32, boil_step, seed) * 2.0 - 1.0) * arc.radius * amp_scale
        };
        pts.push(arc.pivot.add(Vec2::from_angle(ang).scale(arc.radius * r_scale + jitter)));
    }
    pts
}

fn draw_element_lightning(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    arc: &SlashArc,
    boil_step: u32,
    xform: Transform,
    glow_xform: Transform,
) {
    let seed = arc.seed as u64 ^ 0x1164_7419;
    let halo = Color::from_rgba8(44, 152, 255, 190);
    let cyan = Color::from_rgba8(98, 240, 255, 248);
    let gold = Color::from_rgba8(255, 228, 107, 245);
    let core = Color::from_rgba8(250, 254, 255, 255);

    let main_bolt = build_jagged_bolt(arc, 0.92, 18, 0.085, seed, boil_step);
    let gold_bolt = build_jagged_bolt(arc, 0.86, 16, 0.11, seed ^ 0x99, boil_step.wrapping_add(1));

    stroke_polyline(pixmap, &main_bolt, 22.0 * arc.intensity, halo, xform);
    stroke_polyline(pixmap, &gold_bolt, 8.5 * arc.intensity, gold, xform);
    stroke_polyline(pixmap, &main_bolt, 10.5 * arc.intensity, cyan, xform);
    stroke_polyline(pixmap, &main_bolt, 4.5 * arc.intensity, core, xform);

    // Branching crackling side zaps
    for i in (3..main_bolt.len().saturating_sub(2)).step_by(3) {
        let p0 = main_bolt[i];
        let dir = p0.sub(arc.pivot).norm();
        let side = if hash_u01(i as u32, 0, seed) > 0.5 { 1.0 } else { -1.0 };
        let bdir = Vec2::new(
            dir.x * 0.72 - dir.y * 0.68 * side,
            dir.y * 0.72 + dir.x * 0.68 * side,
        )
        .norm();
        let blen = arc.radius * (0.14 + hash_u01(i as u32, 2, seed) * 0.16) * arc.intensity;
        let p1 = p0.add(bdir.scale(blen * 0.5)).add(bdir.perp().scale((hash_u01(i as u32, boil_step, seed) - 0.5) * 26.0));
        let p2 = p0.add(bdir.scale(blen));
        stroke_polyline(pixmap, &[p0, p1, p2], 4.2 * arc.intensity, cyan, xform);
        stroke_polyline(pixmap, &[p0, p1, p2], 1.8 * arc.intensity, core, xform);
        if let Some(gb) = glow_buf.as_deref_mut() {
            stroke_polyline(gb, &[p0, p1, p2], 6.0 * arc.intensity, cyan, glow_xform);
        }
    }

    if let Some(gb) = glow_buf.as_deref_mut() {
        stroke_polyline(gb, &main_bolt, 16.0 * arc.intensity, cyan, glow_xform);
        stroke_polyline(gb, &gold_bolt, 9.0 * arc.intensity, gold, glow_xform);
        stroke_polyline(gb, &main_bolt, 6.0 * arc.intensity, core, glow_xform);
    }
}

fn draw_element_shadow(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    arc: &SlashArc,
    boil_step: u32,
    xform: Transform,
    glow_xform: Transform,
) {
    let sweep = arc.end_angle - arc.start_angle;
    let seed = arc.seed as u64 ^ 0x54AD_0300;
    let void_black = Color::from_rgba8(14, 7, 26, 245);
    let deep_violet = Color::from_rgba8(44, 15, 78, 232);
    let neon_violet = Color::from_rgba8(177, 78, 255, 248);
    let neon_cyan = Color::from_rgba8(76, 201, 240, 235);

    let outer = build_jagged_ribbon_poly(arc, 0.0, 1.0, 26, 0.90, 0.19, 0.072, seed, boil_step);
    fill_poly(pixmap, &outer, void_black, xform);

    let smoke_mid = build_jagged_ribbon_poly(arc, 0.08, 0.98, 22, 0.87, 0.12, 0.048, seed ^ 0x17, boil_step);
    fill_poly(pixmap, &smoke_mid, deep_violet, xform);

    // Razor glowing neon outer rim + inner cyan accent streak
    let outer_rim: Vec<Vec2> = (0..=22)
        .map(|i| {
            let u = 0.08 + 0.92 * (i as f32 / 22.0);
            let ang = arc.start_angle + sweep * u;
            arc.pivot.add(Vec2::from_angle(ang).scale(arc.radius * 1.02))
        })
        .collect();
    let inner_rim: Vec<Vec2> = (0..=18)
        .map(|i| {
            let u = 0.24 + 0.76 * (i as f32 / 18.0);
            let ang = arc.start_angle + sweep * u;
            arc.pivot.add(Vec2::from_angle(ang).scale(arc.radius * 0.78))
        })
        .collect();
    draw_dry_brush_arc(pixmap, &outer_rim, 9.5 * arc.intensity, neon_violet, seed ^ 0x61, xform);
    stroke_polyline(pixmap, &outer_rim, 3.2 * arc.intensity, neon_cyan, xform);
    draw_dry_brush_arc(pixmap, &inner_rim, 6.0 * arc.intensity, neon_violet, seed ^ 0x62, xform);

    if let Some(gb) = glow_buf.as_deref_mut() {
        stroke_polyline(gb, &outer_rim, 12.0 * arc.intensity, neon_violet, glow_xform);
        stroke_polyline(gb, &inner_rim, 7.0 * arc.intensity, neon_cyan, glow_xform);
    }
}

/// Renders a Sakuga slash with smear crescent, dry-brush streaks, multi-echo ghost blades,
/// and flowing elemental ribbon (`water`, `fire`, `lightning`, `shadow`).
#[allow(clippy::too_many_arguments)]
pub fn draw_sakuga_slash(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    actor: &ActorSpec,
    _pose: &ActorPose,
    arc: &SlashArc,
    accent: Color,
    cfg: &ThemeConfig,
    boil_step: u32,
    xform: Transform,
    glow_xform: Transform,
) {
    let sweep = arc.end_angle - arc.start_angle;
    let seed = arc.seed as u64 ^ 0x5A40_6A00;

    // 1. Multi-echo ghost blades trailing the active slash
    if arc.smear_echoes > 0 {
        let echo_tint = match arc.element {
            ElementKind::Water => Color::from_rgba8(64, 210, 255, 255),
            ElementKind::Fire => Color::from_rgba8(255, 136, 40, 255),
            ElementKind::Lightning => Color::from_rgba8(116, 244, 255, 255),
            ElementKind::Shadow => Color::from_rgba8(177, 78, 255, 255),
            ElementKind::None => accent,
        };
        draw_blade_echoes(pixmap, actor, arc, echo_tint, xform);
    }

    // 2. Base swept smear crescent + dry-brush interior speed streaks
    if let Some(crescent) = build_smear_crescent(arc, 18) {
        let mut base_c = match arc.element {
            ElementKind::Water => Color::from_rgba8(18, 92, 198, 128),
            ElementKind::Fire => Color::from_rgba8(186, 36, 32, 120),
            ElementKind::Lightning => Color::from_rgba8(54, 188, 255, 118),
            ElementKind::Shadow => Color::from_rgba8(20, 10, 38, 165),
            ElementKind::None => accent,
        };
        if arc.element == ElementKind::None {
            base_c.set_alpha(0.68 * arc.intensity);
        }
        fill_poly(pixmap, &crescent, base_c, xform);

        let streak_col = match arc.element {
            ElementKind::None => cfg.ink,
            ElementKind::Shadow => Color::from_rgba8(190, 110, 255, 195),
            _ => Color::from_rgba8(252, 252, 255, 175),
        };
        for (si, &r_sc) in [0.74f32, 0.87, 1.03].iter().enumerate() {
            let pts: Vec<Vec2> = (0..=14)
                .map(|i| {
                    let u = 0.06 + 0.10 * si as f32 + (0.94 - 0.10 * si as f32) * (i as f32 / 14.0);
                    let ang = arc.start_angle + sweep * u.min(1.0);
                    arc.pivot.add(Vec2::from_angle(ang).scale(arc.radius * r_sc))
                })
                .collect();
            draw_dry_brush_arc(
                pixmap,
                &pts,
                (5.5 - si as f32 * 0.9) * arc.intensity,
                streak_col,
                seed.wrapping_add(si as u64 * 37),
                xform,
            );
        }
    }

    // 3. Flowing elemental blade ribbon
    match arc.element {
        ElementKind::Water => {
            draw_element_water(pixmap, glow_buf.as_deref_mut(), arc, boil_step, xform, glow_xform);
        }
        ElementKind::Fire => {
            draw_element_fire(pixmap, glow_buf.as_deref_mut(), arc, boil_step, xform, glow_xform);
        }
        ElementKind::Lightning => {
            draw_element_lightning(pixmap, glow_buf.as_deref_mut(), arc, boil_step, xform, glow_xform);
        }
        ElementKind::Shadow => {
            draw_element_shadow(pixmap, glow_buf.as_deref_mut(), arc, boil_step, xform, glow_xform);
        }
        ElementKind::None => {
            // Crisp white hot core line to finish pure smear slash
            let core_pts: Vec<Vec2> = (0..=16)
                .map(|i| {
                    let u = 0.25 + 0.75 * (i as f32 / 16.0);
                    let ang = arc.start_angle + sweep * u;
                    arc.pivot.add(Vec2::from_angle(ang).scale(arc.radius * 0.91))
                })
                .collect();
            stroke_polyline(
                pixmap,
                &core_pts,
                7.5 * arc.intensity,
                Color::from_rgba8(255, 253, 244, 245),
                xform,
            );
        }
    }
}

/// Renders bright elemental ribbon cores into the Step 5.1 HDR bloom emissive buffer.
pub fn draw_sakuga_slash_emissive(
    emissive_pm: &mut Pixmap,
    arc: &SlashArc,
    _cfg: &ThemeConfig,
    boil_step: u32,
    emissive_xform: Transform,
) {
    let sweep = arc.end_angle - arc.start_angle;
    let seed = arc.seed as u64;
    match arc.element {
        ElementKind::None => {}
        ElementKind::Water => {
            let rim: Vec<Vec2> = (0..=18)
                .map(|i| {
                    let u = 0.22 + 0.78 * (i as f32 / 18.0);
                    let ang = arc.start_angle + sweep * u;
                    arc.pivot.add(Vec2::from_angle(ang).scale(arc.radius * 0.95))
                })
                .collect();
            stroke_polyline(
                emissive_pm,
                &rim,
                10.0 * arc.intensity,
                Color::from_rgba8(140, 236, 255, 220),
                emissive_xform,
            );
        }
        ElementKind::Fire => {
            let mid = build_jagged_ribbon_poly(
                arc,
                0.15,
                1.0,
                20,
                0.91,
                0.095,
                0.045,
                seed ^ 0xF18E_B1AC ^ 0x22,
                boil_step,
            );
            let hot = build_jagged_ribbon_poly(
                arc,
                0.30,
                1.0,
                16,
                0.92,
                0.052,
                0.022,
                seed ^ 0xF18E_B1AC ^ 0x44,
                boil_step,
            );
            fill_poly(emissive_pm, &mid, Color::from_rgba8(255, 118, 22, 235), emissive_xform);
            fill_poly(emissive_pm, &hot, Color::from_rgba8(255, 248, 200, 255), emissive_xform);
        }
        ElementKind::Lightning => {
            let bolt = build_jagged_bolt(arc, 0.92, 18, 0.085, seed ^ 0x1164_7419, boil_step);
            let gold = build_jagged_bolt(
                arc,
                0.86,
                16,
                0.11,
                seed ^ 0x1164_7419 ^ 0x99,
                boil_step.wrapping_add(1),
            );
            stroke_polyline(
                emissive_pm,
                &bolt,
                14.0 * arc.intensity,
                Color::from_rgba8(98, 240, 255, 250),
                emissive_xform,
            );
            stroke_polyline(
                emissive_pm,
                &gold,
                7.5 * arc.intensity,
                Color::from_rgba8(255, 228, 107, 235),
                emissive_xform,
            );
        }
        ElementKind::Shadow => {
            let rim: Vec<Vec2> = (0..=20)
                .map(|i| {
                    let u = 0.08 + 0.92 * (i as f32 / 20.0);
                    let ang = arc.start_angle + sweep * u;
                    arc.pivot.add(Vec2::from_angle(ang).scale(arc.radius * 1.02))
                })
                .collect();
            let inner: Vec<Vec2> = (0..=16)
                .map(|i| {
                    let u = 0.25 + 0.75 * (i as f32 / 16.0);
                    let ang = arc.start_angle + sweep * u;
                    arc.pivot.add(Vec2::from_angle(ang).scale(arc.radius * 0.78))
                })
                .collect();
            stroke_polyline(
                emissive_pm,
                &rim,
                11.0 * arc.intensity,
                Color::from_rgba8(186, 86, 255, 250),
                emissive_xform,
            );
            stroke_polyline(
                emissive_pm,
                &inner,
                7.0 * arc.intensity,
                Color::from_rgba8(76, 201, 240, 230),
                emissive_xform,
            );
        }
    }
}

// ============================================================================
// Step 7.3 — Yutapon Debris Cubes, Kanada Cel Smoke & Ground Impact Crater
// ============================================================================

#[derive(Debug, Clone, Copy)]
pub struct YutaponCubeState {
    pub center: [f32; 3],
    pub half_extents: [f32; 3],
    #[cfg_attr(not(test), allow(dead_code))]
    pub bound_radius: f32,
    pub rot: [f32; 3],
    pub alpha: f32,
}

#[derive(Debug, Clone)]
pub struct ProjectedCubeFace {
    pub corners: [Vec2; 4],
    pub avg_z: f32,
    pub light_dot: f32,
}

/// Evaluates stateless 3D ballistic motion with ground bounce restitution at `floor_y`.
/// Guarantees every cube center satisfies `center_y <= floor_y - bound_radius` after bounce.
pub fn evaluate_yutapon_cubes(
    at: [f32; 2],
    dt: f32,
    force: f32,
    count: u32,
    seed: u64,
    floor_y: f32,
) -> Vec<YutaponCubeState> {
    if !dt.is_finite() || dt < 0.0 || dt > 2.4 {
        return Vec::new();
    }
    const GRAVITY: f32 = 1480.0;
    const RESTITUTION: f32 = 0.42;
    let n = count.clamp(1, 80);
    let fade = if dt > 1.75 {
        (1.0 - (dt - 1.75) / 0.65).clamp(0.0, 1.0)
    } else {
        1.0
    };
    if fade <= 1e-3 {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(n as usize);
    for i in 0..n {
        let r0 = hash_u01(i, 1, seed);
        let r1 = hash_u01(i, 2, seed);
        let r2 = hash_u01(i, 3, seed);
        let r3 = hash_u01(i, 4, seed);
        let r4 = hash_u01(i, 5, seed);
        let r5 = hash_u01(i, 6, seed);

        // Irregular rectangular prism extents for signature Yutapon silhouette variation
        let base = 11.0 + r0 * 24.0;
        let hx = base * (0.72 + r1 * 0.85);
        let hy = base * (0.58 + r2 * 0.72);
        let hz = base * (0.65 + r3 * 0.78);
        let br = hx.max(hy).max(hz) * 1.05;

        let launch_ang = -PI * (0.14 + r4 * 0.72);
        let speed = (340.0 + r5 * 560.0) * force.clamp(0.1, 5.0);
        let mut vx = launch_ang.cos() * speed * if i % 2 == 0 { 1.0 } else { -1.0 };
        let mut vy = launch_ang.sin() * speed - 180.0 * force;
        let vz = (hash_u01(i, 7, seed) - 0.5) * 420.0 * force;

        let mut x = at[0] + (hash_u01(i, 8, seed) - 0.5) * 44.0;
        let mut y = at[1].min(floor_y - br);
        let mut z = (hash_u01(i, 9, seed) - 0.5) * 32.0;

        let mut wx = (hash_u01(i, 10, seed) - 0.5) * 15.0;
        let mut wy = (hash_u01(i, 11, seed) - 0.5) * 14.0;
        let mut wz = (hash_u01(i, 12, seed) - 0.5) * 16.0;
        let mut rx = hash_u01(i, 13, seed) * PI * 2.0;
        let mut ry = hash_u01(i, 14, seed) * PI * 2.0;
        let mut rz = hash_u01(i, 15, seed) * PI * 2.0;

        // Analytical segment-by-segment bounce solver (up to 3 bounces)
        let mut t_rem = dt;
        let mut bounces = 0u32;
        while t_rem > 1e-5 {
            let max_y = floor_y - br;
            if bounces >= 3 && (y >= max_y - 0.5) && vy.abs() < 40.0 {
                // Resting slide deceleration
                let slide = 1.0 - (t_rem * 3.0).min(1.0);
                x += vx * t_rem * 0.5 * (1.0 + slide);
                y = max_y;
                z += vz * t_rem * 0.35;
                break;
            }
            // Solve y + vy*t + 0.5*g*t^2 = max_y for positive t
            let c = y - max_y;
            let disc = vy * vy - 2.0 * GRAVITY * c;
            let t_hit = if disc >= 0.0 {
                let s = disc.sqrt();
                let t1 = (-vy + s) / GRAVITY;
                if t1 > 1e-5 {
                    t1
                } else {
                    f32::INFINITY
                }
            } else {
                f32::INFINITY
            };

            if t_hit <= t_rem && bounces < 3 {
                x += vx * t_hit;
                y = max_y;
                z += vz * t_hit;
                rx += wx * t_hit;
                ry += wy * t_hit;
                rz += wz * t_hit;

                vy = -(vy + GRAVITY * t_hit).abs() * RESTITUTION;
                vx *= 0.68;
                wx *= 0.58;
                wy *= 0.58;
                wz *= 0.58;
                bounces += 1;
                t_rem -= t_hit;
            } else {
                x += vx * t_rem;
                y = (y + vy * t_rem + 0.5 * GRAVITY * t_rem * t_rem).min(max_y);
                z += vz * t_rem;
                rx += wx * t_rem;
                ry += wy * t_rem;
                rz += wz * t_rem;
                break;
            }
        }

        out.push(YutaponCubeState {
            center: [x, y, z],
            half_extents: [hx, hy, hz],
            bound_radius: br,
            rot: [rx, ry, rz],
            alpha: fade,
        });
    }

    // Back-to-front painter's sort by cube center z
    out.sort_by(|a, b| a.center[2].total_cmp(&b.center[2]));
    out
}

#[inline]
fn rotate_euler_xyz(v: [f32; 3], rot: [f32; 3]) -> [f32; 3] {
    let (sx, cx) = rot[0].sin_cos();
    let (sy, cy) = rot[1].sin_cos();
    let (sz, cz) = rot[2].sin_cos();

    // Rotate X
    let y1 = v[1] * cx - v[2] * sx;
    let z1 = v[1] * sx + v[2] * cx;
    let x1 = v[0];
    // Rotate Y
    let x2 = x1 * cy + z1 * sy;
    let z2 = -x1 * sy + z1 * cy;
    let y2 = y1;
    // Rotate Z
    [x2 * cz - y2 * sz, x2 * sz + y2 * cz, z2]
}

/// Projects a cube through perspective and backface-culls inward faces.
/// Returns `1..=3` outward visible faces sorted back-to-front.
pub fn project_and_cull_cube(
    cube: &YutaponCubeState,
    origin: [f32; 2],
    focal_len: f32,
    light_dir: [f32; 3],
) -> Vec<ProjectedCubeFace> {
    const FACES: [[usize; 4]; 6] = [
        [0, 1, 3, 2], // -Z
        [4, 6, 7, 5], // +Z
        [0, 2, 6, 4], // -X
        [1, 5, 7, 3], // +X
        [0, 4, 5, 1], // -Y
        [2, 3, 7, 6], // +Y
    ];

    let [hx, hy, hz] = cube.half_extents;
    let mut world_v = [[0.0f32; 3]; 8];
    let mut screen_v = [Vec2::default(); 8];
    for (idx, slot) in world_v.iter_mut().enumerate() {
        let lv = [
            if idx & 1 != 0 { hx } else { -hx },
            if idx & 2 != 0 { hy } else { -hy },
            if idx & 4 != 0 { hz } else { -hz },
        ];
        let rv = rotate_euler_xyz(lv, cube.rot);
        let vx = cube.center[0] + rv[0];
        let vy = cube.center[1] + rv[1];
        let vz = cube.center[2] + rv[2];
        *slot = [vx, vy, vz];
        let denom = (focal_len - vz).max(focal_len * 0.28).max(80.0);
        let persp = focal_len / denom;
        screen_v[idx] = Vec2::new(
            origin[0] + (vx - origin[0]) * persp,
            origin[1] + (vy - origin[1]) * persp,
        );
    }

    let mut visible = Vec::with_capacity(3);
    for fi in FACES {
        let a = world_v[fi[0]];
        let b = world_v[fi[1]];
        let c = world_v[fi[2]];
        let d = world_v[fi[3]];
        let fc = [
            (a[0] + b[0] + c[0] + d[0]) * 0.25,
            (a[1] + b[1] + c[1] + d[1]) * 0.25,
            (a[2] + b[2] + c[2] + d[2]) * 0.25,
        ];
        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let mut nx = e1[1] * e2[2] - e1[2] * e2[1];
        let mut ny = e1[2] * e2[0] - e1[0] * e2[2];
        let mut nz = e1[0] * e2[1] - e1[1] * e2[0];
        // Guarantee outward normal orientation
        let out_dot = nx * (fc[0] - cube.center[0])
            + ny * (fc[1] - cube.center[1])
            + nz * (fc[2] - cube.center[2]);
        if out_dot < 0.0 {
            nx = -nx;
            ny = -ny;
            nz = -nz;
        }
        let nlen = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-5);
        nx /= nlen;
        ny /= nlen;
        nz /= nlen;

        // Backface cull: camera looks along -Z, so visible faces have nz > 0
        if nz <= 0.01 {
            continue;
        }
        let light_dot = nx * light_dir[0] + ny * light_dir[1] + nz * light_dir[2];
        visible.push(ProjectedCubeFace {
            corners: [screen_v[fi[0]], screen_v[fi[1]], screen_v[fi[2]], screen_v[fi[3]]],
            avg_z: fc[2],
            light_dot,
        });
    }
    visible.sort_by(|a, b| a.avg_z.total_cmp(&b.avg_z));
    visible
}

pub fn draw_yutapon_cubes(
    pixmap: &mut Pixmap,
    at: [f32; 2],
    dt: f32,
    force: f32,
    count: u32,
    seed: u64,
    floor_y: f32,
    cam: CameraState,
    light_angle_deg: f32,
    cfg: &ThemeConfig,
    xform: Transform,
) {
    let cubes = evaluate_yutapon_cubes(at, dt, force, count, seed, floor_y);
    if cubes.is_empty() {
        return;
    }
    let fov = if cam.fov_deg > 1.0 { cam.fov_deg } else { 48.0 };
    let focal_len = 540.0 / (fov.to_radians() * 0.5).tan().max(0.2);
    let la = light_angle_deg.to_radians();
    let light_dir = [la.cos() * 0.72, la.sin() * 0.72, 0.68];
    let ld_len = (light_dir[0] * light_dir[0] + light_dir[1] * light_dir[1] + light_dir[2] * light_dir[2]).sqrt();
    let light_n = [light_dir[0] / ld_len, light_dir[1] / ld_len, light_dir[2] / ld_len];

    let (lit_col, mid_col, sh_col) = match cfg.theme {
        Theme::Blueprint => (
            Color::from_rgba8(146, 212, 248, 255),
            Color::from_rgba8(62, 128, 186, 255),
            Color::from_rgba8(20, 52, 94, 255),
        ),
        Theme::MangaBw => (
            Color::from_rgba8(244, 241, 234, 255),
            Color::from_rgba8(168, 166, 160, 255),
            Color::from_rgba8(48, 48, 52, 255),
        ),
        Theme::KurzgesagtVector => (
            Color::from_rgba8(216, 224, 248, 255),
            Color::from_rgba8(122, 132, 178, 255),
            Color::from_rgba8(46, 42, 88, 255),
        ),
        _ => (
            Color::from_rgba8(236, 228, 208, 255),
            Color::from_rgba8(178, 168, 146, 255),
            Color::from_rgba8(82, 74, 62, 255),
        ),
    };

    for cube in &cubes {
        let faces = project_and_cull_cube(cube, at, focal_len, light_n);
        if faces.is_empty() {
            continue;
        }
        let mut ink = cfg.ink;
        ink.set_alpha(ink.alpha() * cube.alpha);
        for f in &faces {
            let mut fc = if f.light_dot > 0.35 {
                lit_col
            } else if f.light_dot > -0.15 {
                mid_col
            } else {
                sh_col
            };
            fc.set_alpha(fc.alpha() * cube.alpha);
            fill_poly(pixmap, &f.corners, fc, xform);
            let mut closed = Vec::with_capacity(5);
            closed.extend_from_slice(&f.corners);
            closed.push(f.corners[0]);
            stroke_polyline(pixmap, &closed, 2.8, ink, xform);
        }
    }
}

/// 3-pass union-silhouette Kanada 2-tone cel smoke puffs (no cluttered internal ink lines).
pub fn draw_kanada_smoke(
    pixmap: &mut Pixmap,
    at: [f32; 2],
    dt: f32,
    force: f32,
    seed: u64,
    floor_y: f32,
    light_angle_deg: f32,
    cfg: &ThemeConfig,
    xform: Transform,
) {
    if !dt.is_finite() || dt < 0.0 || dt > 1.75 {
        return;
    }
    let u = (dt / 1.75).clamp(0.0, 1.0);
    let expand = 1.0 - (1.0 - (u / 0.32).clamp(0.0, 1.0)).powf(2.8);
    let shrink = if u > 0.58 {
        (1.0 - (u - 0.58) / 0.42).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let env = expand * (0.28 + 0.72 * shrink);
    if env <= 0.02 {
        return;
    }
    let alpha = (1.0 - ((u - 0.62).max(0.0) / 0.38)).clamp(0.0, 1.0);
    let la = light_angle_deg.to_radians();
    let lvec = Vec2::new(la.cos(), la.sin());

    let (hi_base, sh_base) = match cfg.theme {
        Theme::Blueprint => (
            Color::from_rgba8(204, 240, 255, 255),
            Color::from_rgba8(72, 134, 188, 255),
        ),
        Theme::MangaBw => (
            Color::from_rgba8(247, 244, 236, 255),
            Color::from_rgba8(152, 150, 146, 255),
        ),
        Theme::KurzgesagtVector => (
            Color::from_rgba8(248, 248, 255, 255),
            Color::from_rgba8(146, 148, 198, 255),
        ),
        _ => (
            Color::from_rgba8(246, 238, 222, 255),
            Color::from_rgba8(170, 158, 138, 255),
        ),
    };
    let mut ink = cfg.ink;
    ink.set_alpha(ink.alpha() * alpha);
    let mut sh_c = sh_base;
    sh_c.set_alpha(alpha);
    let mut hi_c = hi_base;
    hi_c.set_alpha(alpha);

    let lobe_count = 15u32;
    let mut lobes: Vec<(Vec2, f32)> = Vec::with_capacity(lobe_count as usize);
    for i in 0..lobe_count {
        let ang = -PI * (0.04 + (i as f32 / (lobe_count - 1) as f32) * 0.92);
        let r0 = hash_u01(i, 21, seed);
        let r1 = hash_u01(i, 22, seed);
        let dist = (22.0 + r0 * 145.0) * force * (0.35 + 0.85 * u.powf(0.58));
        let cx = at[0] + ang.cos() * dist * 1.38;
        let cy = (at[1].min(floor_y) + ang.sin() * dist * 0.78).min(floor_y - 6.0);
        let radius = (28.0 + r1 * 48.0) * force.sqrt() * env;
        if radius > 2.5 {
            lobes.push((Vec2::new(cx, cy), radius));
        }
    }
    if lobes.is_empty() {
        return;
    }

    let ink_w = 5.5;
    let mut outer_pb = PathBuilder::new();
    let mut body_pb = PathBuilder::new();
    let mut hi_pb = PathBuilder::new();
    for &(c, r) in &lobes {
        if let Some(p) = PathBuilder::from_circle(c.x, c.y, r + ink_w) {
            outer_pb.push_path(&p);
        }
        if let Some(p) = PathBuilder::from_circle(c.x, c.y, r) {
            body_pb.push_path(&p);
        }
        let hc = c.add(lvec.scale(r * 0.24));
        if let Some(p) = PathBuilder::from_circle(hc.x, hc.y, r * 0.82) {
            hi_pb.push_path(&p);
        }
    }

    // Pass 1: single unified outer ink silhouette
    if let Some(path) = outer_pb.finish() {
        let mut p = Paint::default();
        p.set_color(ink);
        p.anti_alias = true;
        pixmap.fill_path(&path, &p, FillRule::Winding, xform, None);
    }
    // Pass 2: cel shadow union fill
    let Some(body_path) = body_pb.finish() else {
        return;
    };
    let mut p_sh = Paint::default();
    p_sh.set_color(sh_c);
    p_sh.anti_alias = true;
    pixmap.fill_path(&body_path, &p_sh, FillRule::Winding, xform, None);

    // Pass 3: offset bright cel highlight clipped strictly inside the union body silhouette
    if let Some(hi_path) = hi_pb.finish() {
        if let Some(mut mask) = Mask::new(pixmap.width(), pixmap.height()) {
            mask.fill_path(&body_path, FillRule::Winding, true, xform);
            let mut p_hi = Paint::default();
            p_hi.set_color(hi_c);
            p_hi.anti_alias = true;
            pixmap.fill_path(&hi_path, &p_hi, FillRule::Winding, xform, Some(&mask));
        }
    }

    // Dissipation angular smoke rings for late fade-out
    if u > 0.55 {
        let ru = (u - 0.55) / 0.45;
        let ring_r = (36.0 + ru * 110.0) * force;
        let mut ring_c = hi_base;
        ring_c.set_alpha((1.0 - ru) * 0.72);
        let mut ring_pts = Vec::with_capacity(13);
        for i in 0..=12 {
            let a = (i as f32 / 12.0) * PI * 2.0;
            let wob = 0.86 + 0.24 * hash_u01(i as u32, 33, seed);
            ring_pts.push(Vec2::new(
                at[0] + a.cos() * ring_r * 1.45 * wob,
                at[1].min(floor_y) - 42.0 * ru + a.sin() * ring_r * 0.45 * wob,
            ));
        }
        stroke_polyline(pixmap, &ring_pts, 6.0 * (1.0 - ru * 0.6), ring_c, xform);
    }
}

/// Perspective-squashed radial ground impact crater cracks on `floor_y`.
pub fn draw_impact_crater(
    pixmap: &mut Pixmap,
    at_x: f32,
    floor_y: f32,
    dt: f32,
    force: f32,
    seed: u64,
    cfg: &ThemeConfig,
    xform: Transform,
) {
    if !dt.is_finite() || dt < 0.0 || dt > 2.4 {
        return;
    }
    let grow = (dt / 0.14).clamp(0.0, 1.0);
    let fade = if dt > 1.65 {
        (1.0 - (dt - 1.65) / 0.75).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let mut ink = cfg.ink;
    ink.set_alpha(0.92 * fade);
    let max_rx = 165.0 * force.sqrt() * grow;
    let rays = 10u32;
    for i in 0..rays {
        let a = (i as f32 / rays as f32) * PI * 2.0 + (hash_u01(i, 41, seed) - 0.5) * 0.28;
        let len = max_rx * (0.58 + hash_u01(i, 42, seed) * 0.65);
        let mid_j = (hash_u01(i, 43, seed) - 0.5) * 0.34;
        let p0 = Vec2::new(at_x, floor_y + 4.0);
        let p1 = Vec2::new(
            at_x + (a + mid_j).cos() * len * 0.48,
            floor_y + 4.0 + (a + mid_j).sin() * len * 0.13,
        );
        let p2 = Vec2::new(at_x + a.cos() * len, floor_y + 4.0 + a.sin() * len * 0.24);
        stroke_polyline(pixmap, &[p0, p1, p2], 3.8 * (1.0 - (i as f32 * 0.04)).max(0.5), ink, xform);
    }
}

/// Unified Sakuga impact burst renderer (`yutapon_cubes`, `kanada_smoke`, or `both`).
#[allow(clippy::too_many_arguments)]
pub fn draw_impact_burst(
    pixmap: &mut Pixmap,
    at: [f32; 2],
    dt: f32,
    style: ImpactBurstStyle,
    force: f32,
    count: u32,
    seed: u64,
    floor_y: f32,
    cam: CameraState,
    light_angle_deg: f32,
    cfg: &ThemeConfig,
    xform: Transform,
) {
    if !dt.is_finite() || dt < 0.0 || dt > 2.4 {
        return;
    }
    draw_impact_crater(pixmap, at[0], floor_y, dt, force, seed, cfg, xform);
    if matches!(style, ImpactBurstStyle::KanadaSmoke | ImpactBurstStyle::Both) {
        draw_kanada_smoke(pixmap, at, dt, force, seed, floor_y, light_angle_deg, cfg, xform);
    }
    if matches!(style, ImpactBurstStyle::YutaponCubes | ImpactBurstStyle::Both) {
        draw_yutapon_cubes(
            pixmap,
            at,
            dt,
            force,
            count,
            seed,
            floor_y,
            cam,
            light_angle_deg,
            cfg,
            xform,
        );
    }
}

// ============================================================================
// Step 7.4 — Kurokoma Impact Frame Engine
// ============================================================================

/// Active Kurokoma state for a single rendered frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ActiveImpactFrame {
    Impact {
        style: ImpactFrameStyle,
        invert_polarity: bool,
        spot_color: Option<[u8; 3]>,
        center_px: [f32; 2],
        seed: u64,
    },
    ChromaticDecay {
        amount_px: f32,
    },
}

fn parse_spot_rgb(s: Option<&str>) -> Option<[u8; 3]> {
    let raw = s?;
    let c = crate::vector::resolve_paint_color(raw).ok()?;
    Some([
        (c.red().clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.green().clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.blue().clamp(0.0, 1.0) * 255.0).round() as u8,
    ])
}

#[inline]
fn world_to_screen_px(pt: [f32; 2], xf: Transform) -> [f32; 2] {
    let mut p = tiny_skia::Point::from_xy(pt[0], pt[1]);
    xf.map_point(&mut p);
    [p.x, p.y]
}

/// Evaluates whether `frame` falls inside any Kurokoma impact window or its post-impact
/// chromatic aberration decay window (both explicit `scene.impact_frames` and hitstop-synced
/// `clock.kurokoma_windows`). Any active `Impact` beats a `ChromaticDecay`.
pub fn resolve_active_impact_frame(
    scene: &Scene,
    clock: &TimelineClock,
    frame: u32,
    cam_xform: Transform,
    out_w: u32,
    out_h: u32,
) -> Option<ActiveImpactFrame> {
    let fps = scene.fps.max(1) as f32;
    let default_center = [out_w as f32 * 0.5, out_h as f32 * 0.5];
    let mut best_decay: Option<f32> = None;

    let check_window = |trigger_frame: u32,
                        frames: u32,
                        ca_decay_frames: u32,
                        style: ImpactFrameStyle,
                        alternating_polarity: bool,
                        spot_color_str: Option<&str>,
                        center_px: [f32; 2],
                        seed: u64,
                        best_decay: &mut Option<f32>|
     -> Option<ActiveImpactFrame> {
        let impact_end = trigger_frame.saturating_add(frames);
        let decay_end = impact_end.saturating_add(ca_decay_frames);
        if frame >= trigger_frame && frame < impact_end {
            let offset = frame - trigger_frame;
            let invert_polarity = alternating_polarity && (offset % 2 == 1);
            return Some(ActiveImpactFrame::Impact {
                style,
                invert_polarity,
                spot_color: parse_spot_rgb(spot_color_str),
                center_px,
                seed: seed.wrapping_add(offset as u64 * 131),
            });
        }
        if ca_decay_frames > 0 && frame >= impact_end && frame < decay_end {
            let d_idx = frame - impact_end;
            let u = if ca_decay_frames == 1 {
                0.0
            } else {
                d_idx as f32 / (ca_decay_frames - 1) as f32
            };
            let amt = 10.0 + (3.0 - 10.0) * u;
            *best_decay = Some(best_decay.map_or(amt, |prev| prev.max(amt)));
        }
        None
    };

    for ev in &scene.impact_frames {
        let tf = (ev.t * fps).round().max(0.0) as u32;
        let center_px = ev
            .center
            .map(|c| world_to_screen_px(c, cam_xform))
            .unwrap_or(default_center);
        if let Some(hit) = check_window(
            tf,
            ev.frames,
            ev.ca_decay_frames,
            ev.style,
            ev.alternating_polarity,
            ev.spot_color.as_deref(),
            center_px,
            ev.seed,
            &mut best_decay,
        ) {
            return Some(hit);
        }
    }

    for kw in &clock.kurokoma_windows {
        let center_px = world_to_screen_px([kw.pos.x, kw.pos.y], cam_xform);
        if let Some(hit) = check_window(
            kw.trigger_frame,
            kw.frames,
            kw.ca_decay_frames,
            kw.style,
            kw.alternating_polarity,
            kw.spot_color.as_deref(),
            center_px,
            kw.seed,
            &mut best_decay,
        ) {
            return Some(hit);
        }
    }

    best_decay.map(|amount_px| ActiveImpactFrame::ChromaticDecay { amount_px })
}

fn draw_kurokoma_radial_spikes(
    pixmap: &mut Pixmap,
    center_px: [f32; 2],
    color: Color,
    seed: u64,
    spike_count: u32,
    res_scale: f32,
) {
    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;
    let max_r = w.hypot(h) * 0.85;
    let inner_base = (140.0 * res_scale).max(40.0);
    for i in 0..spike_count {
        let a = (i as f32 / spike_count as f32) * PI * 2.0 + (hash_u01(i, 1, seed) - 0.5) * 0.08;
        let dir = Vec2::from_angle(a);
        let perp = dir.perp();
        let r_in = inner_base * (0.65 + hash_u01(i, 2, seed) * 1.15);
        let hw = (3.0 + hash_u01(i, 3, seed) * 11.0) * res_scale;
        let p_tip = Vec2::new(center_px[0] + dir.x * r_in, center_px[1] + dir.y * r_in);
        let p_outer = Vec2::new(center_px[0] + dir.x * max_r, center_px[1] + dir.y * max_r);
        let tri = [p_tip, p_outer.add(perp.scale(hw)), p_outer.sub(perp.scale(hw))];
        fill_poly(pixmap, &tri, color, Transform::identity());
    }
}

fn draw_kurokoma_ink_splatter(
    pixmap: &mut Pixmap,
    center_px: [f32; 2],
    ink_col: Color,
    seed: u64,
    res_scale: f32,
) {
    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;
    let diag = w.hypot(h);
    // Bold tearing splash arcs around border + scattered ink droplets
    for i in 0..22u32 {
        let a = (i as f32 / 22.0) * PI * 2.0 + (hash_u01(i, 11, seed) - 0.5) * 0.22;
        let dir = Vec2::from_angle(a);
        let perp = dir.perp();
        let dist = diag * (0.28 + hash_u01(i, 12, seed) * 0.26);
        let px = center_px[0] + dir.x * dist;
        let py = center_px[1] + dir.y * dist;
        let len = (55.0 + hash_u01(i, 13, seed) * 140.0) * res_scale;
        let hw = (8.0 + hash_u01(i, 14, seed) * 20.0) * res_scale;
        let p0 = Vec2::new(px, py).sub(dir.scale(len * 0.35));
        let p1 = Vec2::new(px, py).add(dir.scale(len * 0.65));
        let quad = [
            p0.add(perp.scale(hw * 0.3)),
            Vec2::new(px, py).add(perp.scale(hw)),
            p1,
            Vec2::new(px, py).sub(perp.scale(hw)),
            p0.sub(perp.scale(hw * 0.3)),
        ];
        fill_poly(pixmap, &quad, ink_col, Transform::identity());

        // Trailing droplet
        let dr = (5.0 + hash_u01(i, 15, seed) * 14.0) * res_scale;
        let dp = Vec2::new(px, py).sub(dir.scale(len * 0.52));
        if let Some(circle) = PathBuilder::from_circle(dp.x, dp.y, dr) {
            let mut paint = Paint::default();
            paint.set_color(ink_col);
            paint.anti_alias = true;
            pixmap.fill_path(&circle, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
}

/// Applies a Kurokoma anime impact frame directly onto `pixmap`.
#[allow(clippy::too_many_arguments)]
pub fn apply_kurokoma_impact_frame(
    pixmap: &mut Pixmap,
    style: ImpactFrameStyle,
    invert_polarity: bool,
    spot_color: Option<[u8; 3]>,
    center_px: [f32; 2],
    seed: u64,
    _theme: Theme,
    res_scale: f32,
) {
    let w = pixmap.width();
    let h = pixmap.height();
    let (dark_rgb, light_rgb) = ([10u8, 10, 14], [248u8, 246, 240]);
    let (bg_low, bg_high) = if invert_polarity {
        (light_rgb, dark_rgb)
    } else {
        (dark_rgb, light_rgb)
    };

    match style {
        ImpactFrameStyle::BwInvert => {
            for px in pixmap.data_mut().chunks_exact_mut(4) {
                let lum = (px[0] as u32 * 77 + px[1] as u32 * 150 + px[2] as u32 * 29) >> 8;
                let out = if lum < 122 { bg_low } else { bg_high };
                px[0] = out[0];
                px[1] = out[1];
                px[2] = out[2];
                px[3] = 255;
            }
            let spike_col = if invert_polarity {
                Color::from_rgba8(10, 10, 14, 245)
            } else {
                Color::from_rgba8(248, 246, 240, 245)
            };
            draw_kurokoma_radial_spikes(pixmap, center_px, spike_col, seed, 36, res_scale);
        }
        ImpactFrameStyle::SpotColorFlash => {
            let target = spot_color.unwrap_or([230, 38, 66]);
            let t_len = ((target[0] as f32).powi(2)
                + (target[1] as f32).powi(2)
                + (target[2] as f32).powi(2))
            .sqrt()
            .max(1.0);
            let tr = target[0] as f32 / t_len;
            let tg = target[1] as f32 / t_len;
            let tb = target[2] as f32 / t_len;

            for px in pixmap.data_mut().chunks_exact_mut(4) {
                let (r, g, b) = (px[0], px[1], px[2]);
                let max_c = r.max(g).max(b);
                let min_c = r.min(g).min(b);
                let chroma = max_c.saturating_sub(min_c);
                let is_spot = if chroma >= 48 {
                    let plen = ((r as f32).powi(2) + (g as f32).powi(2) + (b as f32).powi(2))
                        .sqrt()
                        .max(1.0);
                    let sim = (r as f32 * tr + g as f32 * tg + b as f32 * tb) / plen;
                    sim >= 0.86
                } else {
                    false
                };
                if is_spot {
                    px[3] = 255;
                } else {
                    let lum = (r as u32 * 77 + g as u32 * 150 + b as u32 * 29) >> 8;
                    let out = if lum < 126 { bg_low } else { bg_high };
                    px[0] = out[0];
                    px[1] = out[1];
                    px[2] = out[2];
                    px[3] = 255;
                }
            }
            let burst_col = Color::from_rgba8(target[0], target[1], target[2], 235);
            draw_kurokoma_radial_spikes(pixmap, center_px, burst_col, seed, 24, res_scale);
        }
        ImpactFrameStyle::HalftoneBlast => {
            let cell = (9.0 * res_scale).max(5.0);
            let inv_cell = 1.0 / cell;
            let cos45 = 0.707_106_77f32;
            let sin45 = 0.707_106_77f32;
            let data = pixmap.data_mut();
            for y in 0..h {
                let fy = y as f32;
                let dy = fy - center_px[1];
                for x in 0..w {
                    let fx = x as f32;
                    let dx = fx - center_px[0];
                    let idx = ((y * w + x) * 4) as usize;
                    let lum = (data[idx] as u32 * 77
                        + data[idx + 1] as u32 * 150
                        + data[idx + 2] as u32 * 29) as f32
                        / (256.0 * 255.0);
                    let u = (fx * cos45 - fy * sin45) * inv_cell;
                    let v = (fx * sin45 + fy * cos45) * inv_cell;
                    let cx = u.fract().abs() - 0.5;
                    let cy = v.fract().abs() - 0.5;
                    let dist = cx.hypot(cy);
                    // Concentric shock wave modulation
                    let ring = ((dx.hypot(dy) / (58.0 * res_scale.max(0.4))).sin() * 0.12).clamp(-0.12, 0.12);
                    let darkness = (1.0 - lum + ring).clamp(0.0, 1.0);
                    let dot_r = darkness.sqrt() * 0.56;
                    let out = if dist < dot_r { bg_low } else { bg_high };
                    data[idx] = out[0];
                    data[idx + 1] = out[1];
                    data[idx + 2] = out[2];
                    data[idx + 3] = 255;
                }
            }
        }
        ImpactFrameStyle::InkSplatter => {
            for px in pixmap.data_mut().chunks_exact_mut(4) {
                let lum = (px[0] as u32 * 77 + px[1] as u32 * 150 + px[2] as u32 * 29) >> 8;
                let out = if lum < 120 { bg_low } else { bg_high };
                px[0] = out[0];
                px[1] = out[1];
                px[2] = out[2];
                px[3] = 255;
            }
            let splat_col = if invert_polarity {
                Color::from_rgba8(10, 10, 14, 255)
            } else {
                Color::from_rgba8(248, 246, 240, 255)
            };
            draw_kurokoma_radial_spikes(pixmap, center_px, splat_col, seed ^ 0x42, 28, res_scale);
            draw_kurokoma_ink_splatter(pixmap, center_px, splat_col, seed, res_scale);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::ActorMood;
    use crate::schema::{AccentColor, Theme};

    fn sample_arc(element: ElementKind, trail_dt: f32) -> SlashArc {
        SlashArc {
            pivot: Vec2::new(260.0, 260.0),
            radius: 190.0,
            start_angle: -1.8,
            end_angle: 0.75,
            intensity: 0.95,
            element,
            smear_echoes: 3,
            trail_dt,
            u: 0.52,
            facing: 1.0,
            seed: 42,
        }
    }

    fn sample_actor() -> ActorSpec {
        ActorSpec {
            id: "samurai".to_string(),
            base_pos: [260.0, 420.0],
            height: 240.0,
            facing: 1.0,
            scarf_len: 120.0,
            has_blade: true,
            accent: AccentColor::Crimson,
            style: None,
            headgear: None,
            actions: vec![],
            meta: crate::schema::LayerMeta::default(),
        }
    }

    fn sample_pose() -> ActorPose {
        let p = Vec2::new(260.0, 260.0);
        ActorPose {
            root_pos: Vec2::new(260.0, 420.0),
            hip: Vec2::new(260.0, 320.0),
            shoulder: p,
            head: Vec2::new(260.0, 220.0),
            knee_l: p,
            foot_l: p,
            knee_r: p,
            foot_r: p,
            elbow_l: p,
            hand_l: p,
            elbow_r: p,
            hand_r: p,
            blade_tip: Some(Vec2::new(420.0, 280.0)),
            scarf_points: vec![],
            squash_x: 1.0,
            squash_y: 1.0,
            facing: 1.0,
            mood: ActorMood::Intense,
            slash_arc: None,
            airborne_height: 0.0,
            active_gait: None,
            motion_speed_x: 0.0,
            active_dash_start: None,
        }
    }

    #[test]
    fn smear_crescent_has_positive_area_and_zero_trail_is_none() {
        let arc = sample_arc(ElementKind::Fire, 0.11);
        let poly = build_smear_crescent(&arc, 16).expect("expected crescent polygon");
        assert!(signed_polygon_area(&poly) > 100.0);
        assert!(poly.iter().all(|p| p.x.is_finite() && p.y.is_finite()));

        let zero = sample_arc(ElementKind::Fire, 0.0);
        assert!(build_smear_crescent(&zero, 16).is_none());
    }

    #[test]
    fn elemental_ribbons_render_deterministically_for_all_elements() {
        let cfg = ThemeConfig::for_theme(Theme::KurzgesagtVector);
        let actor = sample_actor();
        let pose = sample_pose();
        let accent = cfg.accent(AccentColor::Crimson);

        for elem in [
            ElementKind::Water,
            ElementKind::Fire,
            ElementKind::Lightning,
            ElementKind::Shadow,
        ] {
            let arc = sample_arc(elem, 0.11);
            let mut a = Pixmap::new(560, 560).unwrap();
            let mut b = Pixmap::new(560, 560).unwrap();
            let mut e_pm = Pixmap::new(280, 280).unwrap();
            draw_sakuga_slash(
                &mut a,
                None,
                &actor,
                &pose,
                &arc,
                accent,
                &cfg,
                3,
                Transform::identity(),
                Transform::from_scale(0.5, 0.5),
            );
            draw_sakuga_slash(
                &mut b,
                None,
                &actor,
                &pose,
                &arc,
                accent,
                &cfg,
                3,
                Transform::identity(),
                Transform::from_scale(0.5, 0.5),
            );
            draw_sakuga_slash_emissive(
                &mut e_pm,
                &arc,
                &cfg,
                3,
                Transform::from_scale(0.5, 0.5),
            );
            assert_eq!(a.data(), b.data(), "non-deterministic render for {:?}", elem);
            let non_empty = a.data().chunks_exact(4).filter(|px| px[3] > 16).count();
            assert!(non_empty > 400, "element {:?} drew too few pixels ({})", elem, non_empty);
            let emissive_px = e_pm.data().chunks_exact(4).filter(|px| px[3] > 16).count();
            assert!(emissive_px > 40, "element {:?} drew too few emissive pixels", elem);
        }
    }

    #[test]
    fn yutapon_cubes_never_penetrate_ground_and_backface_cull() {
        let floor_y = 840.0;
        let light = [-0.5f32, -0.5, 0.7];
        for dt in [0.05f32, 0.20, 0.55, 1.0, 1.6] {
            let cubes = evaluate_yutapon_cubes([960.0, 820.0], dt, 1.3, 32, 1337, floor_y);
            assert_eq!(cubes.len(), 32);
            for cube in &cubes {
                assert!(
                    cube.center[1] <= floor_y - cube.bound_radius + 0.05,
                    "cube penetrated floor at dt={}: cy={} br={}",
                    dt,
                    cube.center[1],
                    cube.bound_radius
                );
                let faces = project_and_cull_cube(cube, [960.0, 820.0], 1100.0, light);
                assert!(
                    (1..=3).contains(&faces.len()),
                    "convex cube must have 1..=3 visible faces (got {})",
                    faces.len()
                );
            }
        }
        // Determinism check
        let a = evaluate_yutapon_cubes([960.0, 820.0], 0.45, 1.2, 24, 99, floor_y);
        let b = evaluate_yutapon_cubes([960.0, 820.0], 0.45, 1.2, 24, 99, floor_y);
        for (ca, cb) in a.iter().zip(b.iter()) {
            assert_eq!(ca.center, cb.center);
            assert_eq!(ca.rot, cb.rot);
        }
    }

    #[test]
    fn kanada_smoke_expands_and_dissipates() {
        let cfg = ThemeConfig::for_theme(Theme::TintedEngraving);
        let mut counts = Vec::new();
        for dt in [0.08f32, 0.35, 1.1] {
            let mut a = Pixmap::new(640, 480).unwrap();
            let mut b = Pixmap::new(640, 480).unwrap();
            draw_kanada_smoke(&mut a, [320.0, 400.0], dt, 1.1, 777, 420.0, -135.0, &cfg, Transform::identity());
            draw_kanada_smoke(&mut b, [320.0, 400.0], dt, 1.1, 777, 420.0, -135.0, &cfg, Transform::identity());
            assert_eq!(a.data(), b.data());
            let non_empty = a.data().chunks_exact(4).filter(|px| px[3] > 20).count();
            assert!(non_empty > 500, "smoke at dt={} too sparse ({})", dt, non_empty);
            counts.push(non_empty);
        }
        assert!(counts[1] > counts[0], "smoke should expand from 0.08s ({}) to 0.35s ({})", counts[0], counts[1]);
    }

    #[test]
    fn kurokoma_exact_frame_window_and_decay() {
        let scene = Scene {
            title: "Kurokoma Window Test".to_string(),
            width: 640,
            height: 360,
            fps: 30,
            duration: 2.0,
            theme: Theme::MangaBw,
            ground_y: 300.0,
            parallax: false,
            depth_preset: crate::schema::DepthPreset::Auto,
            camera: vec![],
            camera_tracks: crate::schema::CameraTracks::default(),
            schematics: vec![],
            actors: vec![],
            bio_agents: vec![],
            postfx: crate::schema::PostFxSpec::default(),
            lighting: crate::schema::LightingSpec::default(),
            impact_frames: vec![crate::schema::ImpactFrameEvent {
                t: 0.5, // frame 15
                style: ImpactFrameStyle::BwInvert,
                frames: 2,
                spot_color: None,
                alternating_polarity: true,
                ca_decay_frames: 2,
                center: None,
                seed: 7,
            }],
            audio_bindings: vec![],
            scenes: vec![],
            base_dir: None,
        };
        let clock = TimelineClock::build(&scene);
        assert!(resolve_active_impact_frame(&scene, &clock, 14, Transform::identity(), 640, 360).is_none());
        match resolve_active_impact_frame(&scene, &clock, 15, Transform::identity(), 640, 360) {
            Some(ActiveImpactFrame::Impact { invert_polarity, style, .. }) => {
                assert_eq!(style, ImpactFrameStyle::BwInvert);
                assert!(!invert_polarity);
            }
            other => panic!("expected frame 15 impact polarity=false, got {:?}", other),
        }
        match resolve_active_impact_frame(&scene, &clock, 16, Transform::identity(), 640, 360) {
            Some(ActiveImpactFrame::Impact { invert_polarity, .. }) => {
                assert!(invert_polarity);
            }
            other => panic!("expected frame 16 impact polarity=true, got {:?}", other),
        }
        match resolve_active_impact_frame(&scene, &clock, 17, Transform::identity(), 640, 360) {
            Some(ActiveImpactFrame::ChromaticDecay { amount_px }) => assert!(amount_px > 6.0),
            other => panic!("expected frame 17 chromatic decay, got {:?}", other),
        }
        match resolve_active_impact_frame(&scene, &clock, 18, Transform::identity(), 640, 360) {
            Some(ActiveImpactFrame::ChromaticDecay { amount_px }) => assert!(amount_px <= 3.5),
            other => panic!("expected frame 18 chromatic decay, got {:?}", other),
        }
        assert!(resolve_active_impact_frame(&scene, &clock, 19, Transform::identity(), 640, 360).is_none());
    }

    #[test]
    fn kurokoma_bw_invert_polarity_flips() {
        let mut a = Pixmap::new(64, 64).unwrap();
        let mut b = Pixmap::new(64, 64).unwrap();
        // Fill dark left half, bright right half
        for pm in [&mut a, &mut b] {
            for y in 0..64u32 {
                for x in 0..64u32 {
                    let i = ((y * 64 + x) * 4) as usize;
                    let v = if x < 32 { 30u8 } else { 220u8 };
                    pm.data_mut()[i..i + 4].copy_from_slice(&[v, v, v, 255]);
                }
            }
        }
        apply_kurokoma_impact_frame(&mut a, ImpactFrameStyle::BwInvert, false, None, [32.0, 32.0], 1, Theme::MangaBw, 1.0);
        apply_kurokoma_impact_frame(&mut b, ImpactFrameStyle::BwInvert, true, None, [32.0, 32.0], 1, Theme::MangaBw, 1.0);
        // Corner pixel (0,0) is outside radial spike tips and should flip polarity cleanly
        assert!(a.data()[0] < 40 && b.data()[0] > 200);
    }

    #[test]
    fn kurokoma_spot_color_preserves_target_channel() {
        let mut pm = Pixmap::new(64, 64).unwrap();
        for y in 0..64u32 {
            for x in 0..64u32 {
                let i = ((y * 64 + x) * 4) as usize;
                let rgb = if x < 16 && y < 16 {
                    [235u8, 36, 62] // crimson spot
                } else {
                    [72u8, 128, 210] // blue background should turn B&W
                };
                pm.data_mut()[i..i + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
        }
        apply_kurokoma_impact_frame(
            &mut pm,
            ImpactFrameStyle::SpotColorFlash,
            false,
            Some([230, 38, 66]),
            [56.0, 56.0],
            5,
            Theme::MangaBw,
            1.0,
        );
        // Crimson corner stays vivid crimson (R >> G, B)
        let spot_i = ((4 * 64 + 4) * 4) as usize;
        assert!(pm.data()[spot_i] > 200 && pm.data()[spot_i + 1] < 80);
        // Blue corner (4, 48) collapses to stark B&W (|R - B| <= 8)
        let bg_i = ((48 * 64 + 4) * 4) as usize;
        let diff = (pm.data()[bg_i] as i32 - pm.data()[bg_i + 2] as i32).abs();
        assert!(diff <= 8, "expected background collapsed to B&W, got {:?}", &pm.data()[bg_i..bg_i + 4]);
    }
}
