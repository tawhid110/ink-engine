//! Pure-CPU deterministic particle emitter engine (Step 6.1) and
//! f64 RK4 mathematical chaos attractor swarms with glowing rainbow ribbons (Step 6.2).
//!
//! Zero heap allocation per frame during drawing and strictly stateless/lock-free across `rayon`.

use crate::assets::AssetCache;
use crate::noise::{curl_2d, hash_2d};
use crate::schema::{
    AttractorKind, BlendMode2D, ColorRampKind, EmitterShape, LayerMeta, ParticleDrawShape,
    ParticleMotion, Scene, SchematicNode,
};
use crate::subtitles::parse_subtitle_color;
use crate::timeline::Interpolate;
use std::collections::HashMap;
use std::f32::consts::TAU;
use tiny_skia::{Pixmap, PixmapPaint, Point, Transform};

const ATTRACTOR_BAKE_FPS: f64 = 60.0;
const VORTEX_BAKE_FPS: f64 = 30.0;
const MAX_STATE_CLAMP: f64 = 1.0e4;

// ---------------------------------------------------------------------------
// Deterministic Hash Helpers
// ---------------------------------------------------------------------------

#[inline]
fn hash_u01(a: u32, b: u32, seed: u64) -> f32 {
    let h = hash_2d(a as i32, b as i32, seed);
    ((h >> 40) as u32) as f32 / ((1u32 << 24) as f32)
}

#[inline]
fn hash_sym(a: u32, b: u32, seed: u64) -> f32 {
    hash_u01(a, b, seed) * 2.0 - 1.0
}

// ---------------------------------------------------------------------------
// Color Ramps & Lifetime Gradients
// ---------------------------------------------------------------------------

#[inline]
fn hsv_to_rgb(h_deg: f32, s: f32, v: f32) -> [f32; 3] {
    let h = h_deg.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h.floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [(r + m).clamp(0.0, 1.0), (g + m).clamp(0.0, 1.0), (b + m).clamp(0.0, 1.0)]
}

#[inline]
fn sample_rgba_stops(u: f32, stops: &[[f32; 4]]) -> [f32; 4] {
    if stops.is_empty() {
        return [1.0, 1.0, 1.0, 1.0];
    }
    if stops.len() == 1 {
        return stops[0];
    }
    let t = u.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
    let idx = (t.floor() as usize).min(stops.len() - 2);
    let frac = (t - idx as f32).clamp(0.0, 1.0);
    stops[idx].interpolate(&stops[idx + 1], frac)
}

pub fn parse_color_stops(raw: &[String]) -> Vec<[f32; 4]> {
    raw.iter()
        .filter_map(|s| parse_subtitle_color(s).ok())
        .map(|c| [c.red(), c.green(), c.blue(), c.alpha()])
        .collect()
}

pub fn eval_color_ramp(u: f32, ramp: ColorRampKind, custom_stops: &[[f32; 4]]) -> [f32; 4] {
    let u = u.clamp(0.0, 1.0);
    match ramp {
        ColorRampKind::RainbowSpectrum => {
            let [r, g, b] = hsv_to_rgb(u * 310.0, 0.92, 1.0);
            [r, g, b, 1.0]
        }
        ColorRampKind::Thermal => {
            const STOPS: [[f32; 4]; 4] = [
                [0.65, 0.08, 0.04, 1.0],
                [0.98, 0.34, 0.05, 1.0],
                [1.00, 0.72, 0.14, 1.0],
                [1.00, 0.97, 0.80, 1.0],
            ];
            sample_rgba_stops(u, &STOPS)
        }
        ColorRampKind::CyberNeon => {
            const STOPS: [[f32; 4]; 4] = [
                [0.10, 0.28, 1.00, 1.0],
                [0.10, 0.94, 1.00, 1.0],
                [0.98, 0.20, 0.88, 1.0],
                [1.00, 0.82, 0.96, 1.0],
            ];
            sample_rgba_stops(u, &STOPS)
        }
        ColorRampKind::CustomStops => sample_rgba_stops(u, custom_stops),
    }
}

#[inline]
fn lifetime_envelope(age_frac: f32) -> f32 {
    if age_frac <= 0.0 || age_frac >= 1.0 {
        return 0.0;
    }
    let fade_in = (age_frac / 0.08).clamp(0.0, 1.0);
    let fade_out = ((1.0 - age_frac) / 0.28).clamp(0.0, 1.0);
    fade_in * fade_in * (3.0 - 2.0 * fade_in) * fade_out * fade_out * (3.0 - 2.0 * fade_out)
}

// ---------------------------------------------------------------------------
// Direct Fast Premultiplied Splatters (Zero Path Alloc Per Particle!)
// ---------------------------------------------------------------------------

#[inline(always)]
pub(crate) fn splat_pixel(
    data: &mut [u8],
    w: i32,
    h: i32,
    x: i32,
    y: i32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
    additive: bool,
) {
    if x < 0 || y < 0 || x >= w || y >= h || a <= 1e-4 {
        return;
    }
    let idx = ((y * w + x) as usize) * 4;
    let ac = a.clamp(0.0, 1.0);
    let sr = r * ac;
    let sg = g * ac;
    let sb = b * ac;
    if additive {
        let dr = data[idx] as f32 * (1.0 / 255.0) + sr;
        let dg = data[idx + 1] as f32 * (1.0 / 255.0) + sg;
        let db = data[idx + 2] as f32 * (1.0 / 255.0) + sb;
        let da = data[idx + 3] as f32 * (1.0 / 255.0) + ac;
        data[idx] = (dr.min(1.0) * 255.0 + 0.5) as u8;
        data[idx + 1] = (dg.min(1.0) * 255.0 + 0.5) as u8;
        data[idx + 2] = (db.min(1.0) * 255.0 + 0.5) as u8;
        data[idx + 3] = (da.min(1.0) * 255.0 + 0.5) as u8;
    } else {
        let inv = 1.0 - ac;
        let dr = sr + data[idx] as f32 * (1.0 / 255.0) * inv;
        let dg = sg + data[idx + 1] as f32 * (1.0 / 255.0) * inv;
        let db = sb + data[idx + 2] as f32 * (1.0 / 255.0) * inv;
        let da = ac + data[idx + 3] as f32 * (1.0 / 255.0) * inv;
        data[idx] = (dr.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        data[idx + 1] = (dg.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        data[idx + 2] = (db.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        data[idx + 3] = (da.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    }
}

#[inline]
pub fn splat_soft_dot(
    data: &mut [u8],
    w: i32,
    h: i32,
    cx: f32,
    cy: f32,
    radius: f32,
    rgba: [f32; 4],
    additive: bool,
) {
    if radius <= 0.05 || rgba[3] <= 1e-4 {
        return;
    }
    let r = radius.max(0.6);
    if cx + r < 0.0 || cy + r < 0.0 || cx - r > w as f32 || cy - r > h as f32 {
        return;
    }
    let x0 = (cx - r).floor().max(0.0) as i32;
    let y0 = (cy - r).floor().max(0.0) as i32;
    let x1 = (cx + r).ceil().min((w - 1) as f32) as i32;
    let y1 = (cy + r).ceil().min((h - 1) as f32) as i32;
    let inv_r2 = 1.0 / (r * r);
    for py in y0..=y1 {
        let dy = py as f32 + 0.5 - cy;
        let dy2 = dy * dy;
        for px in x0..=x1 {
            let dx = px as f32 + 0.5 - cx;
            let t = 1.0 - (dx * dx + dy2) * inv_r2;
            if t > 0.0 {
                let falloff = t * t;
                splat_pixel(
                    data,
                    w,
                    h,
                    px,
                    py,
                    rgba[0],
                    rgba[1],
                    rgba[2],
                    rgba[3] * falloff,
                    additive,
                );
            }
        }
    }
}

#[inline]
fn splat_sharp_circle(
    data: &mut [u8],
    w: i32,
    h: i32,
    cx: f32,
    cy: f32,
    radius: f32,
    rgba: [f32; 4],
    additive: bool,
) {
    if radius <= 0.05 || rgba[3] <= 1e-4 {
        return;
    }
    let pad = radius + 0.75;
    if cx + pad < 0.0 || cy + pad < 0.0 || cx - pad > w as f32 || cy - pad > h as f32 {
        return;
    }
    let x0 = (cx - pad).floor().max(0.0) as i32;
    let y0 = (cy - pad).floor().max(0.0) as i32;
    let x1 = (cx + pad).ceil().min((w - 1) as f32) as i32;
    let y1 = (cy + pad).ceil().min((h - 1) as f32) as i32;
    for py in y0..=y1 {
        let dy = py as f32 + 0.5 - cy;
        for px in x0..=x1 {
            let dx = px as f32 + 0.5 - cx;
            let d = (dx * dx + dy * dy).sqrt();
            let cov = (radius + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                splat_pixel(
                    data,
                    w,
                    h,
                    px,
                    py,
                    rgba[0],
                    rgba[1],
                    rgba[2],
                    rgba[3] * cov,
                    additive,
                );
            }
        }
    }
}

#[inline]
fn splat_diamond(
    data: &mut [u8],
    w: i32,
    h: i32,
    cx: f32,
    cy: f32,
    radius: f32,
    angle: f32,
    rgba: [f32; 4],
    additive: bool,
) {
    if radius <= 0.05 || rgba[3] <= 1e-4 {
        return;
    }
    let pad = radius * 1.45 + 0.8;
    if cx + pad < 0.0 || cy + pad < 0.0 || cx - pad > w as f32 || cy - pad > h as f32 {
        return;
    }
    let (sa, ca) = angle.sin_cos();
    let x0 = (cx - pad).floor().max(0.0) as i32;
    let y0 = (cy - pad).floor().max(0.0) as i32;
    let x1 = (cx + pad).ceil().min((w - 1) as f32) as i32;
    let y1 = (cy + pad).ceil().min((h - 1) as f32) as i32;
    for py in y0..=y1 {
        let dy = py as f32 + 0.5 - cy;
        for px in x0..=x1 {
            let dx = px as f32 + 0.5 - cx;
            let lx = (dx * ca + dy * sa).abs() * 0.78;
            let ly = (-dx * sa + dy * ca).abs() * 1.25;
            let d = lx + ly;
            let cov = (radius + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                splat_pixel(
                    data,
                    w,
                    h,
                    px,
                    py,
                    rgba[0],
                    rgba[1],
                    rgba[2],
                    rgba[3] * cov,
                    additive,
                );
            }
        }
    }
}

#[inline]
fn splat_petal(
    data: &mut [u8],
    w: i32,
    h: i32,
    cx: f32,
    cy: f32,
    radius: f32,
    angle: f32,
    rgba: [f32; 4],
    additive: bool,
) {
    if radius <= 0.05 || rgba[3] <= 1e-4 {
        return;
    }
    let rx = radius * 1.35;
    let ry = (radius * 0.58).max(0.6);
    let pad = rx + 0.8;
    if cx + pad < 0.0 || cy + pad < 0.0 || cx - pad > w as f32 || cy - pad > h as f32 {
        return;
    }
    let (sa, ca) = angle.sin_cos();
    let inv_rx = 1.0 / rx;
    let inv_ry = 1.0 / ry;
    let x0 = (cx - pad).floor().max(0.0) as i32;
    let y0 = (cy - pad).floor().max(0.0) as i32;
    let x1 = (cx + pad).ceil().min((w - 1) as f32) as i32;
    let y1 = (cy + pad).ceil().min((h - 1) as f32) as i32;
    for py in y0..=y1 {
        let dy = py as f32 + 0.5 - cy;
        for px in x0..=x1 {
            let dx = px as f32 + 0.5 - cx;
            let lx = (dx * ca + dy * sa) * inv_rx;
            let ly = (-dx * sa + dy * ca) * inv_ry;
            let d = (lx * lx + ly * ly).sqrt();
            let cov = ((1.0 - d) * ry + 0.5).clamp(0.0, 1.0);
            if cov > 0.0 {
                splat_pixel(
                    data,
                    w,
                    h,
                    px,
                    py,
                    rgba[0],
                    rgba[1],
                    rgba[2],
                    rgba[3] * cov,
                    additive,
                );
            }
        }
    }
}

/// Fast bounding-box SDF anti-aliased capsule segment (used for streaks, sparks, and ribbon trails).
#[inline]
pub fn splat_aa_segment(
    data: &mut [u8],
    w: i32,
    h: i32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    width: f32,
    rgba: [f32; 4],
    additive: bool,
) {
    if rgba[3] <= 1e-4 {
        return;
    }
    let hw = (width * 0.5).max(0.45);
    let pad = hw + 0.85;
    let min_x = x0.min(x1) - pad;
    let max_x = x0.max(x1) + pad;
    let min_y = y0.min(y1) - pad;
    let max_y = y0.max(y1) + pad;
    if max_x < 0.0 || max_y < 0.0 || min_x > w as f32 || min_y > h as f32 {
        return;
    }
    let bx0 = min_x.floor().max(0.0) as i32;
    let by0 = min_y.floor().max(0.0) as i32;
    let bx1 = max_x.ceil().min((w - 1) as f32) as i32;
    let by1 = max_y.ceil().min((h - 1) as f32) as i32;
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len2 = dx * dx + dy * dy;
    let inv_len2 = if len2 > 1e-6 { 1.0 / len2 } else { 0.0 };
    let r = rgba[0];
    let g = rgba[1];
    let b = rgba[2];
    let a = rgba[3];
    for py in by0..=by1 {
        let pcy = py as f32 + 0.5 - y0;
        for px in bx0..=bx1 {
            let pcx = px as f32 + 0.5 - x0;
            let t = if len2 > 1e-6 {
                ((pcx * dx + pcy * dy) * inv_len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let cx = pcx - dx * t;
            let cy = pcy - dy * t;
            let d = (cx * cx + cy * cy).sqrt();
            let cov = (hw + 0.55 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                splat_pixel(data, w, h, px, py, r, g, b, a * cov, additive);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Emitter Shape Sampling
// ---------------------------------------------------------------------------

fn sample_emitter_shape(
    shape: &EmitterShape,
    center: [f32; 2],
    idx: u32,
    cycle: u32,
    seed: u64,
) -> ([f32; 2], [f32; 2]) {
    let s1 = seed ^ (cycle as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    match shape {
        EmitterShape::Point => (center, [1.0, 0.0]),
        EmitterShape::Line { to } => {
            let u = hash_u01(idx, cycle.wrapping_add(11), s1);
            let p = [center[0] + (to[0] - center[0]) * u, center[1] + (to[1] - center[1]) * u];
            let dx = to[0] - center[0];
            let dy = to[1] - center[1];
            let len = (dx * dx + dy * dy).sqrt().max(1e-4);
            (p, [-dy / len, dx / len])
        }
        EmitterShape::Circle { radius } => {
            let ang = hash_u01(idx, cycle.wrapping_add(23), s1) * TAU;
            let r_fac = hash_u01(idx, cycle.wrapping_add(37), s1).sqrt();
            let (sa, ca) = ang.sin_cos();
            let r = radius.max(0.0) * r_fac;
            ([center[0] + ca * r, center[1] + sa * r], [ca, sa])
        }
        EmitterShape::Rect { size } => {
            let rx = hash_sym(idx, cycle.wrapping_add(41), s1) * size[0] * 0.5;
            let ry = hash_sym(idx, cycle.wrapping_add(59), s1) * size[1] * 0.5;
            ([center[0] + rx, center[1] + ry], [0.0, -1.0])
        }
        EmitterShape::Path { points } => {
            if points.is_empty() {
                return (center, [0.0, -1.0]);
            }
            if points.len() == 1 {
                return (points[0], [0.0, -1.0]);
            }
            let seg_count = points.len() - 1;
            let seg = (hash_u01(idx, cycle.wrapping_add(71), s1) * seg_count as f32) as usize;
            let seg = seg.min(seg_count - 1);
            let u = hash_u01(idx, cycle.wrapping_add(83), s1);
            let a = points[seg];
            let b = points[seg + 1];
            let p = [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u];
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            let len = (dx * dx + dy * dy).sqrt().max(1e-4);
            (p, [-dy / len, dx / len])
        }
    }
}

// ---------------------------------------------------------------------------
// Pre-Baked f64 RK4 Integrators (Attractor Swarms & Vortex Emitters)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct AttractorBake {
    pub count: usize,
    pub steps: usize,
    pub bake_fps: f64,
    /// Layout: `positions[particle_idx * steps + step]` in centered attractor coordinates.
    pub positions: Vec<[f32; 3]>,
}

#[derive(Debug, Clone)]
pub struct VortexBake {
    pub steps: usize,
    pub bake_fps: f64,
    /// Layout: `states[particle_idx * steps + step] = [x, y, vx, vy]`.
    pub states: Vec<[f32; 4]>,
}

/// Immutable, `Arc`-shared deterministic physics pre-bakes for lock-free `rayon` rendering.
#[derive(Debug, Clone, Default)]
pub struct ParticleBakeCache {
    pub attractors: HashMap<String, AttractorBake>,
    pub vortices: HashMap<String, VortexBake>,
}

#[inline]
fn clamp_state_3(s: &mut [f64; 3]) {
    for v in s.iter_mut() {
        if !v.is_finite() {
            *v = 0.0;
        } else {
            *v = v.clamp(-MAX_STATE_CLAMP, MAX_STATE_CLAMP);
        }
    }
}

#[inline]
fn deriv_lorenz(s: [f64; 3]) -> [f64; 3] {
    const SIGMA: f64 = 10.0;
    const RHO: f64 = 28.0;
    const BETA: f64 = 8.0 / 3.0;
    [
        SIGMA * (s[1] - s[0]),
        s[0] * (RHO - s[2]) - s[1],
        s[0] * s[1] - BETA * s[2],
    ]
}

#[inline]
fn deriv_aizawa(s: [f64; 3]) -> [f64; 3] {
    const A: f64 = 0.95;
    const B: f64 = 0.7;
    const C: f64 = 0.6;
    const D: f64 = 3.5;
    const E: f64 = 0.25;
    const F: f64 = 0.1;
    let (x, y, z) = (s[0], s[1], s[2]);
    [
        (z - B) * x - D * y,
        D * x + (z - B) * y,
        C + A * z - (z * z * z) / 3.0 - (x * x + y * y) * (1.0 + E * z) + F * z * x * x * x,
    ]
}

#[inline]
fn deriv_thomas(s: [f64; 3]) -> [f64; 3] {
    const B: f64 = 0.208186;
    let (x, y, z) = (s[0], s[1], s[2]);
    [y.sin() - B * x, z.sin() - B * y, x.sin() - B * z]
}

#[inline]
fn deriv_rossler(s: [f64; 3]) -> [f64; 3] {
    const A: f64 = 0.2;
    const B: f64 = 0.2;
    const C: f64 = 5.7;
    let (x, y, z) = (s[0], s[1], s[2]);
    [-y - z, x + A * y, B + z * (x - C)]
}

#[inline]
fn rk4_step_3<F>(s: [f64; 3], dt: f64, f: F) -> [f64; 3]
where
    F: Fn([f64; 3]) -> [f64; 3],
{
    let k1 = f(s);
    let s2 = [s[0] + 0.5 * dt * k1[0], s[1] + 0.5 * dt * k1[1], s[2] + 0.5 * dt * k1[2]];
    let k2 = f(s2);
    let s3 = [s[0] + 0.5 * dt * k2[0], s[1] + 0.5 * dt * k2[1], s[2] + 0.5 * dt * k2[2]];
    let k3 = f(s3);
    let s4 = [s[0] + dt * k3[0], s[1] + dt * k3[1], s[2] + dt * k3[2]];
    let k4 = f(s4);
    let mut out = [
        s[0] + (dt / 6.0) * (k1[0] + 2.0 * k2[0] + 2.0 * k3[0] + k4[0]),
        s[1] + (dt / 6.0) * (k1[1] + 2.0 * k2[1] + 2.0 * k3[1] + k4[1]),
        s[2] + (dt / 6.0) * (k1[2] + 2.0 * k2[2] + 2.0 * k3[2] + k4[2]),
    ];
    clamp_state_3(&mut out);
    out
}

#[inline]
fn deriv_double_pendulum(s: [f64; 4]) -> [f64; 4] {
    const G: f64 = 9.81;
    let (th1, w1, th2, w2) = (s[0], s[1], s[2], s[3]);
    let delta = th1 - th2;
    let sin_d = delta.sin();
    let cos_d = delta.cos();
    let denom = (2.0 - (2.0 * delta).cos()).max(1e-6);
    let a1 = (-G * 3.0 * th1.sin() - G * (th1 - 2.0 * th2).sin()
        - 2.0 * sin_d * (w2 * w2 + w1 * w1 * cos_d))
        / denom;
    let a2 = (2.0 * sin_d * (2.0 * w1 * w1 + 2.0 * G * th1.cos() + w2 * w2 * cos_d)) / denom;
    [w1, a1, w2, a2]
}

#[inline]
fn rk4_step_4(s: [f64; 4], dt: f64) -> [f64; 4] {
    let k1 = deriv_double_pendulum(s);
    let s2 = [
        s[0] + 0.5 * dt * k1[0],
        s[1] + 0.5 * dt * k1[1],
        s[2] + 0.5 * dt * k1[2],
        s[3] + 0.5 * dt * k1[3],
    ];
    let k2 = deriv_double_pendulum(s2);
    let s3 = [
        s[0] + 0.5 * dt * k2[0],
        s[1] + 0.5 * dt * k2[1],
        s[2] + 0.5 * dt * k2[2],
        s[3] + 0.5 * dt * k2[3],
    ];
    let k3 = deriv_double_pendulum(s3);
    let s4 = [
        s[0] + dt * k3[0],
        s[1] + dt * k3[1],
        s[2] + dt * k3[2],
        s[3] + dt * k3[3],
    ];
    let k4 = deriv_double_pendulum(s4);
    let mut out = [
        s[0] + (dt / 6.0) * (k1[0] + 2.0 * k2[0] + 2.0 * k3[0] + k4[0]),
        s[1] + (dt / 6.0) * (k1[1] + 2.0 * k2[1] + 2.0 * k3[1] + k4[1]),
        s[2] + (dt / 6.0) * (k1[2] + 2.0 * k2[2] + 2.0 * k3[2] + k4[2]),
        s[3] + (dt / 6.0) * (k1[3] + 2.0 * k2[3] + 2.0 * k3[3] + k4[3]),
    ];
    for v in out.iter_mut() {
        if !v.is_finite() {
            *v = 0.0;
        } else {
            *v = v.clamp(-MAX_STATE_CLAMP, MAX_STATE_CLAMP);
        }
    }
    out
}

/// Deterministically integrates `count` trajectories over `duration` seconds using f64 RK4.
/// Adaptive bake FPS scales with `time_scale` so fast orbits stay silky smooth with zero faceting.
pub fn bake_attractor(
    kind: AttractorKind,
    count: usize,
    epsilon: f64,
    time_scale: f64,
    duration: f64,
    prewarm_s: f64,
) -> AttractorBake {
    let count = count.max(1);
    let dur = duration.max(0.1);
    let ts = time_scale.max(0.01);
    let bake_fps = (ATTRACTOR_BAKE_FPS * ts.max(1.0)).clamp(ATTRACTOR_BAKE_FPS, 240.0);
    let steps = (dur * bake_fps).ceil() as usize + 1;
    let prewarm_steps = (prewarm_s.max(0.0) * bake_fps).round() as usize;
    let frame_dt = 1.0 / bake_fps;
    let scaled_dt = frame_dt * ts;
    let sub_steps = ((scaled_dt / 0.008).ceil() as usize).clamp(4, 64);
    let sub_dt = scaled_dt / sub_steps as f64;
    let mut positions = vec![[0.0f32; 3]; count * steps];

    for i in 0..count {
        let u = if count > 1 {
            i as f64 / (count - 1) as f64 - 0.5
        } else {
            0.0
        };
        let delta = u * epsilon;
        let base_off = i * steps;

        match kind {
            AttractorKind::Lorenz => {
                let mut s = [1.0 + delta, 1.0, 1.0];
                for _ in 0..prewarm_steps {
                    for _ in 0..sub_steps {
                        s = rk4_step_3(s, sub_dt, deriv_lorenz);
                    }
                }
                positions[base_off] = [s[0] as f32, s[1] as f32, (s[2] - 27.0) as f32];
                for st in 1..steps {
                    for _ in 0..sub_steps {
                        s = rk4_step_3(s, sub_dt, deriv_lorenz);
                    }
                    positions[base_off + st] = [s[0] as f32, s[1] as f32, (s[2] - 27.0) as f32];
                }
            }
            AttractorKind::Aizawa => {
                let mut s = [0.1 + delta, 0.0, 0.0];
                for _ in 0..prewarm_steps {
                    for _ in 0..sub_steps {
                        s = rk4_step_3(s, sub_dt, deriv_aizawa);
                    }
                }
                positions[base_off] = [(s[0] * 14.0) as f32, (s[1] * 14.0) as f32, (s[2] * 14.0) as f32];
                for st in 1..steps {
                    for _ in 0..sub_steps {
                        s = rk4_step_3(s, sub_dt, deriv_aizawa);
                    }
                    positions[base_off + st] = [
                        (s[0] * 14.0) as f32,
                        (s[1] * 14.0) as f32,
                        (s[2] * 14.0) as f32,
                    ];
                }
            }
            AttractorKind::Thomas => {
                let mut s = [1.1 + delta, 1.1, -0.01];
                for _ in 0..prewarm_steps {
                    for _ in 0..sub_steps {
                        s = rk4_step_3(s, sub_dt, deriv_thomas);
                    }
                }
                positions[base_off] = [(s[0] * 6.0) as f32, (s[1] * 6.0) as f32, (s[2] * 6.0) as f32];
                for st in 1..steps {
                    for _ in 0..sub_steps {
                        s = rk4_step_3(s, sub_dt, deriv_thomas);
                    }
                    positions[base_off + st] = [
                        (s[0] * 6.0) as f32,
                        (s[1] * 6.0) as f32,
                        (s[2] * 6.0) as f32,
                    ];
                }
            }
            AttractorKind::Rossler => {
                let mut s = [0.1 + delta, 0.0, 0.0];
                for _ in 0..prewarm_steps {
                    for _ in 0..sub_steps {
                        s = rk4_step_3(s, sub_dt, deriv_rossler);
                    }
                }
                positions[base_off] = [
                    (s[0] * 1.8) as f32,
                    (s[1] * 1.8) as f32,
                    ((s[2] - 5.0) * 1.8) as f32,
                ];
                for st in 1..steps {
                    for _ in 0..sub_steps {
                        s = rk4_step_3(s, sub_dt, deriv_rossler);
                    }
                    positions[base_off + st] = [
                        (s[0] * 1.8) as f32,
                        (s[1] * 1.8) as f32,
                        ((s[2] - 5.0) * 1.8) as f32,
                    ];
                }
            }
            AttractorKind::DoublePendulum => {
                let mut s = [2.2, 0.0, 2.2 + delta, 0.0];
                for _ in 0..prewarm_steps {
                    for _ in 0..sub_steps {
                        s = rk4_step_4(s, sub_dt);
                    }
                }
                let to_pos = |st4: [f64; 4]| -> [f32; 3] {
                    let x2 = st4[0].sin() + st4[2].sin();
                    let y2 = -st4[0].cos() - st4[2].cos();
                    [(x2 * 10.0) as f32, 0.0, (y2 * 10.0) as f32]
                };
                positions[base_off] = to_pos(s);
                for st in 1..steps {
                    for _ in 0..sub_steps {
                        s = rk4_step_4(s, sub_dt);
                    }
                    positions[base_off + st] = to_pos(s);
                }
            }
        }
    }

    AttractorBake {
        count,
        steps,
        bake_fps,
        positions,
    }
}

fn bake_vortex(
    center: [f32; 2],
    shape: &EmitterShape,
    count: usize,
    lifetime: f32,
    swirl_speed: f32,
    radial_pull: f32,
    seed: u64,
    duration: f32,
) -> VortexBake {
    let count = count.max(1);
    let dur = duration.max(0.1) as f64;
    let steps = (dur * VORTEX_BAKE_FPS).ceil() as usize + 1;
    let frame_dt = 1.0 / VORTEX_BAKE_FPS;
    let sub_steps = 2usize;
    let sub_dt = (frame_dt / sub_steps as f64) as f32;
    let life = lifetime.max(0.1);
    let mut states = vec![[0.0f32; 4]; count * steps];

    for i in 0..count {
        let phase = hash_u01(i as u32, 199, seed);
        let base_off = i * steps;
        let mut cycle = 0u32;
        let mut age = phase * life;
        let (mut p, _) = sample_emitter_shape(shape, center, i as u32, cycle, seed);
        let speed_mul = 0.72 + 0.56 * hash_u01(i as u32, 211, seed);
        let mut vx = 0.0f32;
        let mut vy = 0.0f32;
        let mut prev_x = p[0];
        let mut prev_y = p[1];

        states[base_off] = [p[0], p[1], vx, vy];
        for st in 1..steps {
            for _ in 0..sub_steps {
                let rx = p[0] - center[0];
                let ry = p[1] - center[1];
                let dist = (rx * rx + ry * ry).sqrt().max(12.0);
                let nx = rx / dist;
                let ny = ry / dist;
                // Tangential swirl + gentle radial spring/pull toward orbit band
                let tx = -ny;
                let ty = nx;
                let accel_x = (tx * swirl_speed * speed_mul - nx * radial_pull * (dist * 0.015).clamp(0.2, 4.0)) - vx * 0.65;
                let accel_y = (ty * swirl_speed * speed_mul - ny * radial_pull * (dist * 0.015).clamp(0.2, 4.0)) - vy * 0.65;
                vx += accel_x * sub_dt;
                vy += accel_y * sub_dt;
                p[0] += vx * sub_dt;
                p[1] += vy * sub_dt;
                age += sub_dt;
                if age >= life {
                    age = age.rem_euclid(life);
                    cycle = cycle.wrapping_add(1);
                    let (np, _) = sample_emitter_shape(shape, center, i as u32, cycle, seed);
                    p = np;
                    vx = 0.0;
                    vy = 0.0;
                    prev_x = p[0];
                    prev_y = p[1];
                }
            }
            let dvx = if (p[0] - prev_x).abs() < 200.0 {
                (p[0] - prev_x) / frame_dt as f32
            } else {
                vx
            };
            let dvy = if (p[1] - prev_y).abs() < 200.0 {
                (p[1] - prev_y) / frame_dt as f32
            } else {
                vy
            };
            states[base_off + st] = [p[0], p[1], dvx, dvy];
            prev_x = p[0];
            prev_y = p[1];
        }
    }

    VortexBake {
        steps,
        bake_fps: VORTEX_BAKE_FPS,
        states,
    }
}

impl ParticleBakeCache {
    pub fn prebake_for_scene(scene: &Scene) -> Self {
        let mut cache = Self::default();
        for node in &scene.schematics {
            match node {
                SchematicNode::AttractorSwarm {
                    id,
                    attractor,
                    count,
                    epsilon,
                    time_scale,
                    prewarm_s,
                    ..
                } => {
                    let bake = bake_attractor(
                        *attractor,
                        *count as usize,
                        *epsilon as f64,
                        *time_scale as f64,
                        scene.duration as f64,
                        *prewarm_s as f64,
                    );
                    cache.attractors.insert(id.clone(), bake);
                }
                SchematicNode::ParticleEmitter {
                    id,
                    center,
                    shape,
                    motion: ParticleMotion::Vortex {
                        swirl_speed,
                        radial_pull,
                    },
                    count,
                    lifetime,
                    seed,
                    ..
                } => {
                    let bake = bake_vortex(
                        *center,
                        shape,
                        *count as usize,
                        *lifetime,
                        *swirl_speed,
                        *radial_pull,
                        *seed,
                        scene.duration,
                    );
                    cache.vortices.insert(id.clone(), bake);
                }
                _ => {}
            }
        }
        cache
    }
}

// ---------------------------------------------------------------------------
// Transform Utility
// ---------------------------------------------------------------------------

#[inline]
fn xform_scale(xf: Transform) -> f32 {
    let sx = xf.sx.hypot(xf.ky);
    let sy = xf.kx.hypot(xf.sy);
    ((sx + sy) * 0.5).max(1e-4)
}

#[inline]
fn map_xy(xf: Transform, x: f32, y: f32) -> (f32, f32) {
    let mut pt = Point::from_xy(x, y);
    xf.map_point(&mut pt);
    (pt.x, pt.y)
}

// ---------------------------------------------------------------------------
// Step 6.1 — Particle Emitter Renderer
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub fn draw_particle_emitter(
    pixmap: &mut Pixmap,
    assets: &AssetCache,
    bakes: &ParticleBakeCache,
    id: &str,
    center: [f32; 2],
    shape: &EmitterShape,
    motion: &ParticleMotion,
    draw_shape: &ParticleDrawShape,
    count: u32,
    lifetime: f32,
    size: f32,
    color_stops: &[String],
    color_ramp: ColorRampKind,
    seed: u64,
    meta: &LayerMeta,
    t: f32,
    xform: Transform,
) {
    if count == 0 || lifetime <= 1e-4 || size <= 0.05 {
        return;
    }
    let w = pixmap.width() as i32;
    let h = pixmap.height() as i32;
    let scale = xform_scale(xform);
    let additive = matches!(meta.blend_mode, BlendMode2D::Add | BlendMode2D::Screen);
    let parsed_stops = parse_color_stops(color_stops);
    let custom_sprite = match draw_shape {
        ParticleDrawShape::CustomSprite(key) => assets.get(key).cloned(),
        _ => None,
    };

    let t_eval = t.max(0.0);
    let n = count as usize;
    let vortex_bake = match motion {
        ParticleMotion::Vortex { .. } => bakes.vortices.get(id),
        _ => None,
    };

    if let Some(sprite_pix) = custom_sprite {
        let sw = sprite_pix.width() as f32;
        let sh = sprite_pix.height() as f32;
        let paint_base = PixmapPaint {
            opacity: 1.0,
            blend_mode: if additive {
                tiny_skia::BlendMode::Plus
            } else {
                tiny_skia::BlendMode::SourceOver
            },
            quality: tiny_skia::FilterQuality::Bilinear,
        };
        for i in 0..n {
            let phase = hash_u01(i as u32, 199, seed);
            let total_t = t_eval + phase * lifetime;
            let cycle = (total_t / lifetime).floor() as u32;
            let age = total_t - cycle as f32 * lifetime;
            let age_frac = (age / lifetime).clamp(0.0, 1.0);
            let env = lifetime_envelope(age_frac);
            if env <= 1e-3 {
                continue;
            }
            let (wx, wy, vx, vy) = eval_particle_state(
                motion,
                vortex_bake,
                shape,
                center,
                i as u32,
                cycle,
                age,
                t_eval,
                seed,
            );
            let col = if !parsed_stops.is_empty() {
                sample_rgba_stops(age_frac, &parsed_stops)
            } else {
                eval_color_ramp(age_frac, color_ramp, &parsed_stops)
            };
            let a = (col[3] * env).clamp(0.0, 1.0);
            if a <= 1e-3 {
                continue;
            }
            let p_scale = (size * (0.65 + 0.7 * hash_u01(i as u32, 307, seed))) / sw.max(sh).max(1.0);
            let ang = vy.atan2(vx).to_degrees();
            let xf = xform
                .pre_concat(Transform::from_translate(wx, wy))
                .pre_rotate(ang)
                .pre_scale(p_scale, p_scale)
                .pre_translate(-sw * 0.5, -sh * 0.5);
            let mut paint = paint_base;
            paint.opacity = a;
            pixmap.draw_pixmap(0, 0, (*sprite_pix).as_ref(), &paint, xf, None);
        }
        return;
    }

    let data = pixmap.data_mut();
    for i in 0..n {
        let phase = hash_u01(i as u32, 199, seed);
        let total_t = t_eval + phase * lifetime;
        let cycle = (total_t / lifetime).floor() as u32;
        let age = total_t - cycle as f32 * lifetime;
        let age_frac = (age / lifetime).clamp(0.0, 1.0);
        let env = lifetime_envelope(age_frac);
        if env <= 1e-3 {
            continue;
        }
        let (wx, wy, vx, vy) = eval_particle_state(
            motion,
            vortex_bake,
            shape,
            center,
            i as u32,
            cycle,
            age,
            t_eval,
            seed,
        );
        let (sx, sy) = map_xy(xform, wx, wy);
        let col_raw = if !parsed_stops.is_empty() {
            sample_rgba_stops(age_frac, &parsed_stops)
        } else {
            eval_color_ramp(age_frac, color_ramp, &parsed_stops)
        };
        let rgba = [col_raw[0], col_raw[1], col_raw[2], col_raw[3] * env];
        let p_size = size * scale * (0.62 + 0.78 * hash_u01(i as u32, 307, seed));
        if p_size <= 0.1 || rgba[3] <= 1e-3 {
            continue;
        }

        match draw_shape {
            ParticleDrawShape::SoftDot => {
                splat_soft_dot(data, w, h, sx, sy, p_size, rgba, additive);
            }
            ParticleDrawShape::SharpCircle => {
                splat_sharp_circle(data, w, h, sx, sy, p_size, rgba, additive);
            }
            ParticleDrawShape::Diamond => {
                let ang = vy.atan2(vx);
                splat_diamond(data, w, h, sx, sy, p_size * 1.1, ang, rgba, additive);
            }
            ParticleDrawShape::Petal => {
                let ang = vy.atan2(vx) + (t_eval * 3.0 + i as f32).sin() * 0.65;
                splat_petal(data, w, h, sx, sy, p_size * 1.3, ang, rgba, additive);
            }
            ParticleDrawShape::Streak | ParticleDrawShape::Spark => {
                let (vx_s, vy_s) = (
                    (xform.sx * vx + xform.kx * vy) * 0.032,
                    (xform.ky * vx + xform.sy * vy) * 0.032,
                );
                let tail_scale = if matches!(draw_shape, ParticleDrawShape::Spark) {
                    1.45
                } else {
                    1.0
                };
                let max_len = p_size * if matches!(draw_shape, ParticleDrawShape::Spark) {
                    10.0
                } else {
                    7.5
                };
                let mut tx = vx_s * tail_scale;
                let mut ty = vy_s * tail_scale;
                let len = (tx * tx + ty * ty).sqrt();
                if len > max_len && len > 1e-4 {
                    let k = max_len / len;
                    tx *= k;
                    ty *= k;
                } else if len < p_size * 0.8 {
                    let ang = hash_u01(i as u32, 331, seed) * TAU;
                    tx = ang.cos() * p_size * 1.5;
                    ty = ang.sin() * p_size * 1.5;
                }
                splat_aa_segment(
                    data,
                    w,
                    h,
                    sx - tx,
                    sy - ty,
                    sx,
                    sy,
                    (p_size * 0.65).max(0.8),
                    rgba,
                    additive,
                );
                if matches!(draw_shape, ParticleDrawShape::Spark) {
                    let hot = [1.0, 0.98, 0.92, (rgba[3] * 1.15).min(1.0)];
                    splat_soft_dot(data, w, h, sx, sy, (p_size * 0.95).max(1.0), hot, additive);
                }
            }
            ParticleDrawShape::CustomSprite(_) => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn eval_particle_state(
    motion: &ParticleMotion,
    vortex_bake: Option<&VortexBake>,
    shape: &EmitterShape,
    center: [f32; 2],
    idx: u32,
    cycle: u32,
    age: f32,
    t_eval: f32,
    seed: u64,
) -> (f32, f32, f32, f32) {
    match motion {
        ParticleMotion::Burst {
            speed,
            spread_deg,
            gravity,
        } => {
            let (origin, _) = sample_emitter_shape(shape, center, idx, cycle, seed);
            let s1 = seed ^ (cycle as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93);
            let spread = spread_deg.to_radians();
            let ang = if spread >= TAU - 1e-3 {
                hash_u01(idx, 13, s1) * TAU
            } else {
                -std::f32::consts::FRAC_PI_2 + hash_sym(idx, 13, s1) * spread * 0.5
            };
            let spd = speed * (0.35 + 0.85 * hash_u01(idx, 29, s1));
            let vx0 = ang.cos() * spd;
            let vy0 = ang.sin() * spd;
            let x = origin[0] + vx0 * age;
            let y = origin[1] + vy0 * age + 0.5 * gravity * age * age;
            let vy = vy0 + gravity * age;
            (x, y, vx0, vy)
        }
        ParticleMotion::Fountain {
            speed,
            spread_deg,
            gravity,
        } => {
            let (origin, _) = sample_emitter_shape(shape, center, idx, cycle, seed);
            let s1 = seed ^ (cycle as u64).wrapping_mul(0xA5A5_5A5A_1234_5678);
            let spread = spread_deg.to_radians();
            let ang = -std::f32::consts::FRAC_PI_2 + hash_sym(idx, 17, s1) * spread * 0.5;
            let spd = speed * (0.65 + 0.55 * hash_u01(idx, 31, s1));
            let vx0 = ang.cos() * spd;
            let vy0 = ang.sin() * spd;
            let x = origin[0] + vx0 * age;
            let y = origin[1] + vy0 * age + 0.5 * gravity * age * age;
            let vy = vy0 + gravity * age;
            (x, y, vx0, vy)
        }
        ParticleMotion::CurlDrift {
            speed,
            freq,
            rise,
        } => {
            let (origin, _) = sample_emitter_shape(shape, center, idx, cycle, seed);
            let f = (*freq).max(0.0005);
            let c1 = curl_2d(origin[0] * f, origin[1] * f + t_eval * 0.12, seed);
            let c2 = curl_2d(
                (origin[0] + c1[0] * 48.0) * f,
                (origin[1] + c1[1] * 48.0) * f + t_eval * 0.25,
                seed ^ 0x55AA_55AA_0001_0001,
            );
            let vx = (c1[0] * 0.55 + c2[0] * 0.45) * speed;
            let vy = (c1[1] * 0.55 + c2[1] * 0.45) * speed - rise;
            (origin[0] + vx * age, origin[1] + vy * age, vx, vy)
        }
        ParticleMotion::Rain {
            speed,
            angle_deg,
            width,
            height,
        } => {
            let rx = hash_sym(idx, 53, seed) * width * 0.5;
            let y_base = center[1] - height * 0.5;
            let ang = angle_deg.to_radians();
            let vx = ang.sin() * speed;
            let vy = ang.cos() * speed;
            let y = y_base + (vy * age).rem_euclid(height.max(1.0));
            let x = center[0] + rx + vx * (y - y_base) / vy.max(1.0);
            (x, y, vx, vy)
        }
        ParticleMotion::Vortex { .. } => {
            if let Some(vb) = vortex_bake {
                let fpos = (t_eval as f64 * vb.bake_fps).clamp(0.0, (vb.steps - 1) as f64);
                let s0 = fpos.floor() as usize;
                let s1 = (s0 + 1).min(vb.steps - 1);
                let frac = (fpos - s0 as f64) as f32;
                let base = idx as usize * vb.steps;
                let a = vb.states[base + s0];
                let b = vb.states[base + s1];
                let jump = (b[0] - a[0]).hypot(b[1] - a[1]);
                if jump < 120.0 {
                    (
                        a[0] + (b[0] - a[0]) * frac,
                        a[1] + (b[1] - a[1]) * frac,
                        a[2] + (b[2] - a[2]) * frac,
                        a[3] + (b[3] - a[3]) * frac,
                    )
                } else {
                    (a[0], a[1], a[2], a[3])
                }
            } else {
                (center[0], center[1], 0.0, 0.0)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Step 6.2 — 3D Projected Math Attractor Swarms with Glowing Rainbow Ribbons
// ---------------------------------------------------------------------------

#[inline]
fn project_3d(
    p: [f32; 3],
    anchor: [f32; 2],
    scale: f32,
    cy: f32,
    sy: f32,
    cp: f32,
    sp: f32,
    fov_deg: f32,
) -> (f32, f32, f32) {
    // Rotate around vertical z-axis by yaw
    let rx = p[0] * cy - p[1] * sy;
    let ry = p[0] * sy + p[1] * cy;
    let rz = p[2];
    // Tilt around horizontal x-axis by pitch
    let depth = ry * cp - rz * sp;
    let up = ry * sp + rz * cp;
    let persp = if fov_deg > 1.0 {
        let half_fov = fov_deg.clamp(10.0, 140.0).to_radians() * 0.5;
        let cam_dist = (45.0 / half_fov.tan()).clamp(24.0, 240.0);
        cam_dist / (cam_dist + depth).max(12.0)
    } else {
        1.0
    };
    (
        anchor[0] + rx * scale * persp,
        anchor[1] - up * scale * persp,
        persp,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn draw_attractor_swarm(
    pixmap: &mut Pixmap,
    bakes: &ParticleBakeCache,
    id: &str,
    center: [f32; 2],
    scale: f32,
    trail_len: u32,
    line_width: f32,
    color_ramp: ColorRampKind,
    custom_stops: &[String],
    yaw_deg: f32,
    yaw_deg_per_s: f32,
    pitch_deg: f32,
    fov_deg: f32,
    meta: &LayerMeta,
    t: f32,
    xform: Transform,
) {
    let Some(bake) = bakes.attractors.get(id) else {
        return;
    };
    if bake.count == 0 || bake.steps == 0 {
        return;
    }

    let w = pixmap.width() as i32;
    let h = pixmap.height() as i32;
    let xf_sc = xform_scale(xform);
    let additive = matches!(meta.blend_mode, BlendMode2D::Add | BlendMode2D::Screen);
    let parsed_stops = parse_color_stops(custom_stops);

    let yaw_rad = (yaw_deg + yaw_deg_per_s * t).to_radians();
    let pitch_rad = pitch_deg.to_radians();
    let (sy, cy) = yaw_rad.sin_cos();
    let (sp, cp) = pitch_rad.sin_cos();

    let fstep = (t.max(0.0) as f64 * bake.bake_fps).clamp(0.0, (bake.steps - 1) as f64);
    let head_idx = fstep.floor() as usize;
    let next_idx = (head_idx + 1).min(bake.steps - 1);
    let frac = (fstep - head_idx as f64) as f32;
    let trail_steps = (trail_len as usize).min(head_idx);

    let data = pixmap.data_mut();
    let base_lw = (line_width * xf_sc).max(0.7);
    let dot_r_base = (line_width * 2.15 * xf_sc).max(1.8);
    let core_r_base = (line_width * 0.92 * xf_sc).max(0.9);

    // Subtle visual alpha scaling when hundreds of dots stack on top of each other in Add mode
    let stack_gain = if additive {
        (12.0 / (bake.count as f32).sqrt()).clamp(0.22, 0.92)
    } else {
        1.0
    };

    for i in 0..bake.count {
        let u = if bake.count > 1 {
            i as f32 / (bake.count - 1) as f32
        } else {
            0.5
        };
        let col = eval_color_ramp(u, color_ramp, &parsed_stops);
        let row_off = i * bake.steps;

        let p0 = bake.positions[row_off + head_idx];
        let p1 = bake.positions[row_off + next_idx];
        let head3 = [
            p0[0] + (p1[0] - p0[0]) * frac,
            p0[1] + (p1[1] - p0[1]) * frac,
            p0[2] + (p1[2] - p0[2]) * frac,
        ];
        let (hx_w, hy_w, h_persp) = project_3d(head3, center, scale, cy, sy, cp, sp, fov_deg);
        let (mut prev_sx, mut prev_sy) = map_xy(xform, hx_w, hy_w);
        let head_sx = prev_sx;
        let head_sy = prev_sy;

        // Tapered rainbow ribbon trail walking backward from head
        if trail_steps > 0 {
            let inv_trail = 1.0 / trail_steps as f32;
            for k in 1..=trail_steps {
                let s_idx = head_idx + 1 - k;
                if s_idx == 0 {
                    break;
                }
                let q = bake.positions[row_off + s_idx - 1];
                let (qx_w, qy_w, q_persp) =
                    project_3d(q, center, scale, cy, sy, cp, sp, fov_deg);
                let (cur_sx, cur_sy) = map_xy(xform, qx_w, qy_w);
                let seg_fade = (1.0 - (k - 1) as f32 * inv_trail).clamp(0.0, 1.0);
                let seg_alpha = col[3] * stack_gain * seg_fade.powf(1.8) * 0.62;
                let seg_w = base_lw * q_persp * (0.35 + 0.65 * seg_fade);
                splat_aa_segment(
                    data,
                    w,
                    h,
                    prev_sx,
                    prev_sy,
                    cur_sx,
                    cur_sy,
                    seg_w,
                    [col[0], col[1], col[2], seg_alpha],
                    additive,
                );
                prev_sx = cur_sx;
                prev_sy = cur_sy;
            }
        }

        // Luminous halo head + hot white center core
        let halo_r = dot_r_base * h_persp;
        let core_r = core_r_base * h_persp;
        splat_soft_dot(
            data,
            w,
            h,
            head_sx,
            head_sy,
            halo_r,
            [col[0], col[1], col[2], (col[3] * stack_gain * 0.92).min(1.0)],
            additive,
        );
        splat_soft_dot(
            data,
            w,
            h,
            head_sx,
            head_sy,
            core_r,
            [1.0, 0.98, 0.95, (stack_gain * 0.98).min(1.0)],
            additive,
        );
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn rk4_lorenz_is_bitwise_deterministic_and_bounded_over_60s() {
        let a = bake_attractor(AttractorKind::Lorenz, 500, 0.0005, 1.0, 60.0, 0.0);
        let b = bake_attractor(AttractorKind::Lorenz, 500, 0.0005, 1.0, 60.0, 0.0);
        assert_eq!(a.steps, b.steps);
        assert_eq!(a.positions.len(), b.positions.len());
        // Bitwise identity at t=40s (step 2400) and across entire trajectory
        let idx_40 = (40.0 * a.bake_fps) as usize;
        for i in 0..a.count {
            let pa = a.positions[i * a.steps + idx_40];
            let pb = b.positions[i * b.steps + idx_40];
            assert_eq!(pa[0].to_bits(), pb[0].to_bits());
            assert_eq!(pa[1].to_bits(), pb[1].to_bits());
            assert_eq!(pa[2].to_bits(), pb[2].to_bits());
        }
        for p in &a.positions {
            assert!(p[0].is_finite() && p[1].is_finite() && p[2].is_finite());
            assert!(p[0].abs() < 80.0 && p[1].abs() < 80.0 && p[2].abs() < 80.0);
        }
    }

    #[test]
    fn lorenz_initial_condition_divergence_grows_exponentially() {
        let bake = bake_attractor(AttractorKind::Lorenz, 500, 0.0005, 1.0, 26.0, 0.0);
        let dist_at = |t_sec: f64| -> f32 {
            let s = (t_sec * bake.bake_fps) as usize;
            let p0 = bake.positions[s];
            let p1 = bake.positions[(bake.count - 1) * bake.steps + s];
            ((p1[0] - p0[0]).powi(2) + (p1[1] - p0[1]).powi(2) + (p1[2] - p0[2]).powi(2)).sqrt()
        };
        let d0 = dist_at(0.0);
        let d1 = dist_at(1.0);
        let d16 = dist_at(16.0);
        let d26 = dist_at(26.0);
        assert!(d0 < 0.001, "expected tight initial spread, got {}", d0);
        assert!(d1 < 0.05, "expected tight dot at t=1s, got {}", d1);
        assert!(
            d16 > d0 * 100.0 || d26 > d0 * 1000.0,
            "expected massive butterfly divergence: d0={}, d1={}, d16={}, d26={}",
            d0,
            d1,
            d16,
            d26
        );
    }

    #[test]
    fn all_five_attractors_bake_finitely() {
        for kind in [
            AttractorKind::Lorenz,
            AttractorKind::Aizawa,
            AttractorKind::Thomas,
            AttractorKind::Rossler,
            AttractorKind::DoublePendulum,
        ] {
            let bake = bake_attractor(kind, 12, 0.001, 1.0, 6.0, 0.0);
            assert_eq!(bake.positions.len(), 12 * bake.steps);
            for p in &bake.positions {
                assert!(
                    p[0].is_finite() && p[1].is_finite() && p[2].is_finite(),
                    "non-finite point {:?} in {:?}",
                    p,
                    kind
                );
            }
        }
    }

    #[test]
    fn adaptive_bake_fps_and_prewarm_behave_deterministically() {
        let b_norm = bake_attractor(AttractorKind::Aizawa, 16, 0.002, 1.0, 4.0, 0.0);
        let b_fast = bake_attractor(AttractorKind::Aizawa, 16, 0.002, 2.35, 4.0, 0.0);
        let b_warm = bake_attractor(AttractorKind::Aizawa, 16, 0.002, 1.0, 4.0, 12.0);
        assert!(b_fast.bake_fps > 130.0, "expected adaptive bake_fps > 130, got {}", b_fast.bake_fps);
        assert_ne!(
            b_norm.positions[0], b_warm.positions[0],
            "prewarm_s must advance starting manifold position"
        );
        let p0 = b_warm.positions[0];
        let p1 = b_warm.positions[15 * b_warm.steps];
        let spread = ((p1[0] - p0[0]).powi(2) + (p1[1] - p0[1]).powi(2) + (p1[2] - p0[2]).powi(2)).sqrt();
        assert!(spread.is_finite() && spread > 0.01, "expected spread after prewarm, got {}", spread);
    }

    #[test]
    fn five_thousand_particles_render_fast_and_deterministically() {
        let mut p1 = Pixmap::new(640, 360).unwrap();
        let mut p2 = Pixmap::new(640, 360).unwrap();
        let assets = AssetCache::new();
        let bakes = ParticleBakeCache::default();
        let meta = LayerMeta {
            blend_mode: BlendMode2D::Add,
            ..LayerMeta::default()
        };
        let motion = ParticleMotion::Burst {
            speed: 220.0,
            spread_deg: 360.0,
            gravity: 90.0,
        };
        let stops = vec![
            "#FFFFFF".to_string(),
            "#FFE066".to_string(),
            "#FF5522".to_string(),
            "#22001100".to_string(),
        ];
        let t0 = Instant::now();
        draw_particle_emitter(
            &mut p1,
            &assets,
            &bakes,
            "burst",
            [320.0, 180.0],
            &EmitterShape::Point,
            &motion,
            &ParticleDrawShape::Streak,
            5000,
            1.8,
            2.2,
            &stops,
            ColorRampKind::Thermal,
            42,
            &meta,
            0.75,
            Transform::identity(),
        );
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        draw_particle_emitter(
            &mut p2,
            &assets,
            &bakes,
            "burst",
            [320.0, 180.0],
            &EmitterShape::Point,
            &motion,
            &ParticleDrawShape::Streak,
            5000,
            1.8,
            2.2,
            &stops,
            ColorRampKind::Thermal,
            42,
            &meta,
            0.75,
            Transform::identity(),
        );
        assert_eq!(p1.data(), p2.data(), "particle rendering must be byte-identical");
        assert!(p1.data().iter().any(|&b| b > 0), "expected visible pixels");
        assert!(
            elapsed_ms < 400.0,
            "5000 particles took too long: {:.1}ms",
            elapsed_ms
        );
    }
}
