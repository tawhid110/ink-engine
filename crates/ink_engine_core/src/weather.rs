//! Pure-CPU deterministic anime weather VFX (Step 6.3):
//! - `storm_clouds`: layered FBM-sculpted 2-tone cel-shaded cumulus/thunderheads with sunny->storm morphing
//! - `lightning`: recursive midpoint-displacement branching bolts with emissive plasma + synchronized ambient flash
//! - `rain`: 3-plane angled translucent streaks + elliptical splash ripples on `ground_y`
//! - `sakura` / `snow` / `embers`: 3D-tumbled petals/flakes/sparks with sinusoidal curl drift and foreground DOF bokeh

use crate::ink::ThemeConfig;
use crate::noise::{curl_2d, fbm_1d, hash_2d};
use crate::particles::{splat_aa_segment, splat_pixel, splat_soft_dot};
use crate::schema::{Scene, SchematicNode, WeatherDriftStyle};
use crate::subtitles::parse_subtitle_color;
use std::f32::consts::TAU;
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, Rect,
    SpreadMode, Stroke, Transform,
};

#[inline]
fn hash_u01(a: u32, b: u32, seed: u64) -> f32 {
    let h = hash_2d(a as i32, b as i32, seed);
    ((h >> 40) as u32) as f32 / ((1u32 << 24) as f32)
}

#[inline]
fn hash_sym(a: u32, b: u32, seed: u64) -> f32 {
    hash_u01(a, b, seed) * 2.0 - 1.0
}

#[inline]
fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp_rgba(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let u = t.clamp(0.0, 1.0);
    [
        lerp_f32(a[0], b[0], u),
        lerp_f32(a[1], b[1], u),
        lerp_f32(a[2], b[2], u),
        lerp_f32(a[3], b[3], u),
    ]
}

#[inline]
fn rgba_to_skia(c: [f32; 4], alpha_mul: f32) -> Color {
    Color::from_rgba(
        c[0].clamp(0.0, 1.0),
        c[1].clamp(0.0, 1.0),
        c[2].clamp(0.0, 1.0),
        (c[3] * alpha_mul).clamp(0.0, 1.0),
    )
    .unwrap_or(Color::WHITE)
}

#[inline]
fn parse_rgba_or(s: &str, fallback: [f32; 4]) -> [f32; 4] {
    parse_subtitle_color(s)
        .map(|c| [c.red(), c.green(), c.blue(), c.alpha()])
        .unwrap_or(fallback)
}

#[inline]
fn xform_pt(xform: Transform, x: f32, y: f32) -> (f32, f32) {
    let mut pt = Point::from_xy(x, y);
    xform.map_point(&mut pt);
    (pt.x, pt.y)
}

#[inline]
fn wrap_range(val: f32, min_v: f32, span: f32) -> f32 {
    min_v + (val - min_v).rem_euclid(span.max(1.0))
}

// ---------------------------------------------------------------------------
// 1. Storm Clouds (Layered FBM 2-Tone Cel-Shaded Cumulus / Thunderheads)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct CloudPalette {
    pub sky_top: [f32; 4],
    pub sky_bottom: [f32; 4],
    pub rim: [f32; 4],
    pub body: [f32; 4],
    pub underbelly: [f32; 4],
}

impl CloudPalette {
    #[cfg(test)]
    #[inline]
    pub fn avg_luminance(&self) -> f32 {
        let lum = |c: [f32; 4]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        (lum(self.rim) + lum(self.body) + lum(self.underbelly)) / 3.0
    }
}

/// Interpolates between bright sunlit anime cumulus (`storminess = 0.0`) and deep
/// raging indigo-slate thunderheads (`storminess = 1.0`).
pub fn storm_cloud_palette(storminess: f32) -> CloudPalette {
    let s = storminess.clamp(0.0, 1.0);
    // Warm sunlit cumulus
    const SUNNY_SKY_TOP: [f32; 4] = [0.34, 0.64, 0.96, 0.34];
    const SUNNY_SKY_BOT: [f32; 4] = [0.70, 0.88, 1.00, 0.0];
    const SUNNY_RIM: [f32; 4] = [0.99, 0.99, 0.96, 0.96];
    const SUNNY_BODY: [f32; 4] = [0.91, 0.95, 0.99, 0.94];
    const SUNNY_BELLY: [f32; 4] = [0.66, 0.76, 0.90, 0.92];

    // Brooding anime thunderhead
    const STORM_SKY_TOP: [f32; 4] = [0.05, 0.08, 0.17, 0.78];
    const STORM_SKY_BOT: [f32; 4] = [0.08, 0.13, 0.24, 0.0];
    const STORM_RIM: [f32; 4] = [0.46, 0.56, 0.72, 0.95];
    const STORM_BODY: [f32; 4] = [0.16, 0.21, 0.32, 0.96];
    const STORM_BELLY: [f32; 4] = [0.07, 0.10, 0.18, 0.97];

    CloudPalette {
        sky_top: lerp_rgba(SUNNY_SKY_TOP, STORM_SKY_TOP, s),
        sky_bottom: lerp_rgba(SUNNY_SKY_BOT, STORM_SKY_BOT, s),
        rim: lerp_rgba(SUNNY_RIM, STORM_RIM, s),
        body: lerp_rgba(SUNNY_BODY, STORM_BODY, s),
        underbelly: lerp_rgba(SUNNY_BELLY, STORM_BELLY, s),
    }
}

/// Builds a puffy anime cumulus silhouette from overlapping elliptical/circular lobes
/// plus a solid cloud shelf anchor, eliminating jagged sawtooth peaks.
#[allow(clippy::too_many_arguments)]
fn build_cumulus_lobes(
    x_min: f32,
    x_max: f32,
    base_y: f32,
    y_top_limit: f32,
    band_amp: f32,
    coverage: f32,
    drift_x: f32,
    layer_idx: u32,
    t: f32,
    seed: u64,
    fill_to_ceiling: bool,
    offset_xy: (f32, f32),
    scale_r: f32,
) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    let ls = seed.wrapping_add((layer_idx as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let span = (x_max - x_min).max(400.0);
    let spacing = (band_amp * (0.72 - coverage.clamp(0.1, 1.0) * 0.22)).clamp(58.0, 155.0);
    let cell_lo = ((x_min - drift_x - spacing * 2.0) / spacing).floor() as i32;
    let cell_hi = ((x_max - drift_x + spacing * 2.0) / spacing).ceil() as i32;

    if fill_to_ceiling {
        if let Some(r) = Rect::from_xywh(
            x_min - 40.0 + offset_xy.0,
            y_top_limit + offset_xy.1,
            span + 80.0,
            (base_y - y_top_limit).max(20.0),
        ) {
            pb.push_rect(r);
        }
    }

    for cell in cell_lo..=cell_hi {
        let cu = hash_u01(cell as u32, 1, ls);
        let cv = hash_u01(cell as u32, 2, ls);
        let cw = hash_u01(cell as u32, 3, ls);
        let cy_jit = hash_sym(cell as u32, 4, ls);

        // Occasional gaps at low coverage; dense towering thunderhead wall at high coverage
        if coverage < 0.92 && cu > (coverage * 1.15).clamp(0.2, 1.0) {
            continue;
        }

        let cx = cell as f32 * spacing + drift_x + (cv - 0.5) * spacing * 0.40 + offset_xy.0;
        let swell = 1.0 + 0.04 * (t * 0.55 + cell as f32 * 1.37).sin();
        let rx = (spacing * (0.82 + 0.36 * cw)) * scale_r * swell;
        let ry = (band_amp * (0.50 + 0.34 * cw) * (0.86 + 0.24 * coverage)) * scale_r * swell;
        let cy = if fill_to_ceiling {
            // Billowing underside puffs hanging downward from the ceiling cloud deck
            base_y + cy_jit * band_amp * 0.16 + offset_xy.1
        } else {
            // Towering cumulus domes rising upward from the cloud bank baseline
            base_y - ry * (0.34 + 0.30 * cv) + cy_jit * band_amp * 0.12 + offset_xy.1
        };

        // Add main rounded dome oval
        if let Some(ov) = PathBuilder::from_oval(
            Rect::from_xywh(cx - rx, cy - ry, rx * 2.0, ry * 2.0)?,
        ) {
            pb.push_path(&ov);
        }

        // Add a smaller secondary shoulder puff to give classic hand-painted cumulus silhouette
        if !fill_to_ceiling {
            let side = if cw > 0.5 { 1.0 } else { -1.0 };
            let sub_rx = rx * (0.58 + 0.18 * cv);
            let sub_ry = ry * (0.62 + 0.20 * cu);
            let sub_cx = cx + side * rx * 0.46;
            let sub_cy = cy + ry * 0.14;
            if let Some(ov2) = PathBuilder::from_oval(Rect::from_xywh(
                sub_cx - sub_rx,
                sub_cy - sub_ry,
                sub_rx * 2.0,
                sub_ry * 2.0,
            )?) {
                pb.push_path(&ov2);
            }
        }
    }

    pb.finish()
}

/// Builds a crisp bottom-half cel-shadow clip region for a cloud bank with gentle FBM wave contour.
fn build_cloud_belly_clip(
    x_min: f32,
    x_max: f32,
    shadow_y: f32,
    bottom_y: f32,
    drift_x: f32,
    layer_idx: u32,
    seed: u64,
) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    let step = 28.0f32;
    let ls = seed.wrapping_add(0x4C11_55AA ^ (layer_idx as u64).wrapping_mul(131));
    let mut x = x_min - 40.0;
    let mut first = true;
    while x <= x_max + 60.0 {
        let wave = fbm_1d((x - drift_x * 0.92) * 0.0042 + layer_idx as f32 * 3.1, 3, ls) * 26.0
            + ((x - drift_x * 0.7) * 0.011).sin() * 11.0;
        let y = shadow_y + wave;
        if first {
            pb.move_to(x, y);
            first = false;
        } else {
            pb.line_to(x, y);
        }
        x += step;
    }
    pb.line_to(x_max + 60.0, bottom_y);
    pb.line_to(x_min - 40.0, bottom_y);
    pb.close();
    pb.finish()
}

#[allow(clippy::too_many_arguments)]
pub fn draw_storm_clouds(
    pixmap: &mut Pixmap,
    scene_w: f32,
    scene_h: f32,
    storminess: f32,
    wind_speed: f32,
    coverage: f32,
    sky_height: f32,
    layers: u32,
    seed: u64,
    t: f32,
    _cfg: &ThemeConfig,
    xform: Transform,
) {
    let s = storminess.clamp(0.0, 1.0);
    let pal = storm_cloud_palette(s);
    let sky_h = scene_h * sky_height.clamp(0.15, 1.0);
    let x_min = -260.0;
    let x_max = scene_w + 260.0;
    let y_top = -180.0;

    // Atmospheric sky gradient wash fading gently into the lower backdrop
    let wash_bot = sky_h + scene_h * 0.30;
    if let Some(grad) = LinearGradient::new(
        Point::from_xy(scene_w * 0.5, y_top),
        Point::from_xy(scene_w * 0.5, wash_bot),
        vec![
            GradientStop::new(0.0, rgba_to_skia(pal.sky_top, 1.0)),
            GradientStop::new(
                0.60,
                rgba_to_skia(lerp_rgba(pal.sky_top, pal.sky_bottom, 0.55), 1.0),
            ),
            GradientStop::new(1.0, rgba_to_skia(pal.sky_bottom, 0.0)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        if let Some(rect) = Rect::from_xywh(x_min, y_top, x_max - x_min, wash_bot - y_top) {
            let mut p = Paint::default();
            p.shader = grad;
            pixmap.fill_path(&PathBuilder::from_rect(rect), &p, FillRule::Winding, xform, None);
        }
    }

    let n_layers = layers.clamp(1, 6);

    // Reusable per-bank mask for crisp 2-tone cel underbelly clipping inside puffy cumulus lobes
    let mut bank_mask = tiny_skia::Mask::new(pixmap.width(), pixmap.height());

    // Render banks from distant (top/high) to near (lower/darker/heavier)
    for l in 0..n_layers {
        let lf = if n_layers <= 1 {
            1.0
        } else {
            l as f32 / (n_layers - 1) as f32
        };
        let depth_darken = 1.0 - lf * (0.14 + 0.14 * s);
        let bank_alpha = 0.84 + lf * 0.14;
        let drift_x = wind_speed * t * (0.30 + 0.36 * lf);
        let fill_to_ceiling = l == 0;
        let base_y = if fill_to_ceiling {
            y_top + (sky_h - y_top) * 0.44
        } else {
            y_top + (sky_h - y_top) * (0.52 + 0.44 * lf)
        };
        let band_amp = (sky_h * (0.20 + 0.16 * lf)).max(58.0);

        let rim_off = if fill_to_ceiling {
            (0.0, 6.0)
        } else {
            (-2.5, -5.5)
        };
        let rim_path = build_cumulus_lobes(
            x_min,
            x_max,
            base_y,
            y_top,
            band_amp,
            coverage,
            drift_x,
            l,
            t,
            seed,
            fill_to_ceiling,
            rim_off,
            1.0,
        );
        let body_path = build_cumulus_lobes(
            x_min,
            x_max,
            base_y,
            y_top,
            band_amp,
            coverage,
            drift_x,
            l,
            t,
            seed,
            fill_to_ceiling,
            (0.0, 0.0),
            1.0,
        );

        // 1. Sunlit / moonlit cel rim highlight along upper crests (or soft bottom edge on ceiling bank)
        if let Some(ref rp) = rim_path {
            let mut p = Paint::default();
            let c = [
                pal.rim[0] * (0.90 + 0.10 * depth_darken),
                pal.rim[1] * (0.90 + 0.10 * depth_darken),
                pal.rim[2] * (0.92 + 0.08 * depth_darken),
                pal.rim[3],
            ];
            p.set_color(rgba_to_skia(c, bank_alpha));
            p.anti_alias = true;
            pixmap.fill_path(rp, &p, FillRule::Winding, xform, None);
        }

        // 2. Main puffy cel cloud body
        if let Some(ref bp) = body_path {
            let mut p = Paint::default();
            let c = [
                pal.body[0] * depth_darken,
                pal.body[1] * depth_darken,
                pal.body[2] * depth_darken,
                pal.body[3],
            ];
            p.set_color(rgba_to_skia(c, bank_alpha));
            p.anti_alias = true;
            pixmap.fill_path(bp, &p, FillRule::Winding, xform, None);

            // 3. Crisp 2-tone cel underbelly clipped strictly inside the puffy cumulus silhouette
            let shadow_y = if fill_to_ceiling {
                base_y - band_amp * 0.28
            } else {
                base_y - band_amp * 0.18
            };
            let bottom_y = base_y + band_amp * 1.4;
            if let (Some(ref mut mask), Some(clip_path)) = (
                bank_mask.as_mut(),
                build_cloud_belly_clip(x_min, x_max, shadow_y, bottom_y, drift_x, l, seed),
            ) {
                mask.clear();
                mask.fill_path(bp, FillRule::Winding, true, xform);
                let mut sp = Paint::default();
                let sc = [
                    pal.underbelly[0] * depth_darken,
                    pal.underbelly[1] * depth_darken,
                    pal.underbelly[2] * depth_darken,
                    pal.underbelly[3],
                ];
                sp.set_color(rgba_to_skia(sc, bank_alpha));
                sp.anti_alias = true;
                pixmap.fill_path(&clip_path, &sp, FillRule::Winding, xform, Some(mask));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Branching Lightning Bolts + Synchronized Ambient Flash
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightningSegment {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub depth: u32,
    pub thickness_scale: f32,
}

#[allow(clippy::too_many_arguments)]
fn subdivide_bolt(
    a: [f32; 2],
    b: [f32; 2],
    levels: u32,
    depth: u32,
    thickness_scale: f32,
    jaggedness: f32,
    seed: u64,
    bounds: (f32, f32, f32, f32),
    out: &mut Vec<LightningSegment>,
) {
    if levels == 0 {
        out.push(LightningSegment {
            a,
            b,
            depth,
            thickness_scale,
        });
        return;
    }
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1.0 || !len.is_finite() {
        out.push(LightningSegment {
            a,
            b,
            depth,
            thickness_scale,
        });
        return;
    }
    let nx = -dy / len;
    let ny = dx / len;
    let jitter = hash_sym(levels, out.len() as u32, seed);
    let disp = jitter * len * jaggedness.clamp(0.01, 1.0);
    let mx = ((a[0] + b[0]) * 0.5 + nx * disp).clamp(bounds.0, bounds.2);
    let my = ((a[1] + b[1]) * 0.5 + ny * disp).clamp(bounds.1, bounds.3);
    let mid = [mx, my];

    subdivide_bolt(
        a,
        mid,
        levels - 1,
        depth,
        thickness_scale,
        jaggedness,
        seed.wrapping_mul(31).wrapping_add(17),
        bounds,
        out,
    );
    subdivide_bolt(
        mid,
        b,
        levels - 1,
        depth,
        thickness_scale,
        jaggedness,
        seed.wrapping_mul(31).wrapping_add(43),
        bounds,
        out,
    );
}

/// Generates a strictly deterministic branching lightning bolt tree for `(seed, strike_idx)`.
pub fn generate_lightning_tree(
    from: [f32; 2],
    to: [f32; 2],
    seed: u64,
    strike_idx: usize,
    branch_depth: u32,
    jaggedness: f32,
) -> Vec<LightningSegment> {
    let base_seed = seed ^ (hash_2d(strike_idx as i32, 0x1337, seed.wrapping_add(11)));
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let span = (dx * dx + dy * dy).sqrt().max(50.0);
    let pad = span * 1.5;
    let bounds = (
        from[0].min(to[0]) - pad,
        from[1].min(to[1]) - pad,
        from[0].max(to[0]) + pad,
        from[1].max(to[1]) + pad,
    );

    let mut out = Vec::with_capacity(128);
    let mut trunk = Vec::with_capacity(32);
    subdivide_bolt(
        from,
        to,
        5, // 32 jagged trunk segments
        0,
        1.0,
        jaggedness,
        base_seed,
        bounds,
        &mut trunk,
    );

    // Queue side branches forked off interior trunk nodes
    let max_depth = branch_depth.min(5);
    let mut queue: Vec<(LightningSegment, usize, u64)> = Vec::new();
    for (idx, seg) in trunk.iter().enumerate() {
        if idx >= 3 && idx + 3 < trunk.len() && max_depth > 0 {
            let p = hash_u01(idx as u32, 7, base_seed);
            if p < 0.24 {
                queue.push((*seg, idx, base_seed.wrapping_add(idx as u64 * 977)));
            }
        }
    }
    out.extend(trunk);

    let mut b_counter = 0usize;
    let max_branches = 28usize;
    let mut qi = 0usize;
    while qi < queue.len() && b_counter < max_branches {
        let (parent, _pidx, bseed) = queue[qi];
        qi += 1;
        let next_depth = parent.depth + 1;
        if next_depth > max_depth {
            continue;
        }
        let pdx = parent.b[0] - parent.a[0];
        let pdy = parent.b[1] - parent.a[1];
        let p_ang = pdy.atan2(pdx);
        // Aim roughly down the main bolt vector with a dramatic side fork of +/- 18..48 deg
        let main_ang = dy.atan2(dx);
        let base_ang = lerp_f32(main_ang, p_ang, 0.35);
        let side = if hash_u01(b_counter as u32, 13, bseed) < 0.5 {
            -1.0
        } else {
            1.0
        };
        let fork_deg = 18.0 + hash_u01(b_counter as u32, 19, bseed) * 30.0;
        let fork_ang = base_ang + side * fork_deg.to_radians();
        let len_frac = (0.34 + hash_u01(b_counter as u32, 23, bseed) * 0.26)
            * 0.68f32.powi((next_depth - 1) as i32);
        let b_len = (span * len_frac).max(24.0);
        let start = parent.b;
        let end = [
            (start[0] + fork_ang.cos() * b_len).clamp(bounds.0, bounds.2),
            (start[1] + fork_ang.sin() * b_len).clamp(bounds.1, bounds.3),
        ];
        let thick = 0.44f32.powi(next_depth as i32);

        let mut child_segs = Vec::with_capacity(8);
        subdivide_bolt(
            start,
            end,
            3,
            next_depth,
            thick,
            jaggedness * 1.15,
            bseed ^ 0x5B7F_2291,
            bounds,
            &mut child_segs,
        );
        if next_depth < max_depth && child_segs.len() >= 4 {
            let fork_i = child_segs.len() / 2;
            if hash_u01(b_counter as u32, 31, bseed) < 0.45 {
                queue.push((
                    child_segs[fork_i],
                    fork_i,
                    bseed.wrapping_mul(17).wrapping_add(101),
                ));
            }
        }
        out.extend(child_segs);
        b_counter += 1;
    }

    out
}

/// Returns `Some((strike_idx, bolt_intensity, flash_intensity))` if a lightning strike is active at `t`.
pub fn eval_lightning_state(
    t: f32,
    strike_at: &[f32],
    duration: f32,
    flash_frames: u32,
    fps: f32,
) -> Option<(usize, f32, f32)> {
    if strike_at.is_empty() || duration <= 0.0 {
        return None;
    }
    let flash_dt = (flash_frames as f32 / fps.max(1.0)).max(0.0);
    let mut best: Option<(usize, f32, f32)> = None;

    for (i, &ts) in strike_at.iter().enumerate() {
        let dt = t - ts;
        if dt < 0.0 || dt >= duration {
            continue;
        }
        let (bolt_i, flash_i) = if dt < flash_dt {
            (1.0, 1.0)
        } else {
            let rem = (duration - flash_dt).max(1e-4);
            let frac = ((dt - flash_dt) / rem).clamp(0.0, 1.0);
            let restrike = 0.28 * (-((frac - 0.34) / 0.08).powi(2)).exp();
            let flicker = 0.58 + 0.42 * (dt * 52.0).sin().abs() + restrike;
            let b = ((1.0 - frac).powf(1.35) * flicker).clamp(0.0, 1.0);
            let f_decay = (1.0 - (dt - flash_dt) / 0.12).clamp(0.0, 1.0);
            let f = f_decay * f_decay * 0.45;
            (b, f)
        };
        if best.map_or(true, |(_, bb, _)| bolt_i > bb) {
            best = Some((i, bolt_i, flash_i));
        }
    }
    best
}

#[allow(clippy::too_many_arguments)]
pub fn draw_lightning(
    pixmap: &mut Pixmap,
    from: [f32; 2],
    to: [f32; 2],
    color_str: &str,
    strike_at: &[f32],
    flash_frames: u32,
    duration: f32,
    branch_depth: u32,
    jaggedness: f32,
    width: f32,
    seed: u64,
    t: f32,
    fps: f32,
    xform: Transform,
) {
    let Some((strike_idx, bolt_i, _flash_i)) =
        eval_lightning_state(t, strike_at, duration, flash_frames, fps)
    else {
        return;
    };
    if bolt_i <= 1e-3 {
        return;
    }

    let base_col = parse_rgba_or(color_str, [0.66, 0.94, 1.0, 1.0]);
    let segs = generate_lightning_tree(from, to, seed, strike_idx, branch_depth, jaggedness);
    let scale = ((xform.sx.abs() + xform.sy.abs()) * 0.5).max(0.05);
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let data = pixmap.data_mut();

    // Pass 1: wide colored outer plasma aura (additive)
    for seg in &segs {
        let (x0, y0) = xform_pt(xform, seg.a[0], seg.a[1]);
        let (x1, y1) = xform_pt(xform, seg.b[0], seg.b[1]);
        let w_outer = (width * 3.2 * seg.thickness_scale * scale).max(1.2);
        splat_aa_segment(
            data,
            pw,
            ph,
            x0,
            y0,
            x1,
            y1,
            w_outer,
            [base_col[0], base_col[1], base_col[2], 0.28 * bolt_i * base_col[3]],
            true,
        );
    }
    // Pass 2: crisp colored mid jacket
    for seg in &segs {
        let (x0, y0) = xform_pt(xform, seg.a[0], seg.a[1]);
        let (x1, y1) = xform_pt(xform, seg.b[0], seg.b[1]);
        let w_mid = (width * 1.55 * seg.thickness_scale * scale).max(0.8);
        splat_aa_segment(
            data,
            pw,
            ph,
            x0,
            y0,
            x1,
            y1,
            w_mid,
            [base_col[0], base_col[1], base_col[2], 0.78 * bolt_i * base_col[3]],
            true,
        );
    }
    // Pass 3: searing white electric core
    for seg in &segs {
        let (x0, y0) = xform_pt(xform, seg.a[0], seg.a[1]);
        let (x1, y1) = xform_pt(xform, seg.b[0], seg.b[1]);
        let w_core = (width * 0.55 * seg.thickness_scale * scale).max(0.55);
        splat_aa_segment(
            data,
            pw,
            ph,
            x0,
            y0,
            x1,
            y1,
            w_core,
            [1.0, 1.0, 1.0, 0.96 * bolt_i],
            true,
        );
    }

    // Impact corona flare at bolt destination
    if bolt_i > 0.2 {
        let (tx, ty) = xform_pt(xform, to[0], to[1]);
        splat_soft_dot(
            data,
            pw,
            ph,
            tx,
            ty,
            (width * 8.0 * scale).max(12.0),
            [base_col[0], base_col[1], base_col[2], 0.42 * bolt_i],
            true,
        );
        splat_soft_dot(
            data,
            pw,
            ph,
            tx,
            ty,
            (width * 3.2 * scale).max(5.0),
            [1.0, 1.0, 1.0, 0.75 * bolt_i],
            true,
        );
    }
}

/// Computes the peak synchronized lightning ambient screen flash across all visible bolts at `t`.
pub fn compute_scene_lightning_flash(scene: &Scene, t: f32) -> Option<([f32; 3], f32)> {
    let fps = scene.fps.max(1) as f32;
    let mut best_strength = 0.0f32;
    let mut best_rgb = [0.78f32, 0.92, 1.0];

    for node in &scene.schematics {
        if let SchematicNode::Lightning {
            color,
            strike_at,
            flash_frames,
            duration,
            ambient_flash,
            meta,
            ..
        } = node
        {
            let alpha = meta.effective_alpha(t);
            if alpha <= 1e-4 || *ambient_flash <= 1e-4 {
                continue;
            }
            if let Some((_, _, flash_i)) =
                eval_lightning_state(t, strike_at, *duration, *flash_frames, fps)
            {
                let strength = (ambient_flash * flash_i * alpha).clamp(0.0, 0.55);
                if strength > best_strength {
                    best_strength = strength;
                    let c = parse_rgba_or(color, [0.75, 0.93, 1.0, 1.0]);
                    best_rgb = [
                        lerp_f32(c[0], 1.0, 0.45),
                        lerp_f32(c[1], 1.0, 0.45),
                        lerp_f32(c[2], 1.0, 0.45),
                    ];
                }
            }
        }
    }

    if best_strength > 1e-4 {
        Some((best_rgb, best_strength))
    } else {
        None
    }
}

/// Applies a fast screen-blend tinted lightning ambient flash directly over `pixmap`.
pub fn apply_lightning_ambient_flash(pixmap: &mut Pixmap, rgb: [f32; 3], strength: f32) {
    let s = strength.clamp(0.0, 0.55);
    if s <= 1e-4 {
        return;
    }
    let fr = rgb[0].clamp(0.0, 1.0) * s;
    let fg = rgb[1].clamp(0.0, 1.0) * s;
    let fb = rgb[2].clamp(0.0, 1.0) * s;
    let data = pixmap.data_mut();
    for px in data.chunks_exact_mut(4) {
        let a = px[3] as f32 * (1.0 / 255.0);
        if a <= 1e-4 {
            continue;
        }
        let r = px[0] as f32 * (1.0 / 255.0);
        let g = px[1] as f32 * (1.0 / 255.0);
        let b = px[2] as f32 * (1.0 / 255.0);
        // Premultiplied screen blend preserves highlights without crushing blacks or clipping hard
        let nr = r + fr * (a - r);
        let ng = g + fg * (a - g);
        let nb = b + fb * (a - b);
        px[0] = (nr.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        px[1] = (ng.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        px[2] = (nb.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    }
}

// ---------------------------------------------------------------------------
// 3. Three-Plane Layered Rain + Ground Splash Ripples
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub fn draw_rain(
    pixmap: &mut Pixmap,
    scene_w: f32,
    scene_h: f32,
    ground_y: f32,
    intensity: f32,
    angle_deg: f32,
    color_str: &str,
    splash_ripples: bool,
    seed: u64,
    t: f32,
    xform: Transform,
) {
    let inten = intensity.clamp(0.0, 2.5);
    if inten <= 1e-3 {
        return;
    }
    let col = parse_rgba_or(color_str, [0.81, 0.91, 1.0, 1.0]);
    let eff_gy = ground_y.clamp(80.0, scene_h + 120.0);
    let rad = angle_deg.clamp(-70.0, 70.0).to_radians();
    let dx_dir = rad.sin();
    let dy_dir = rad.cos().max(0.25);
    let norm = (dx_dir * dx_dir + dy_dir * dy_dir).sqrt();
    let ux = dx_dir / norm;
    let uy = dy_dir / norm;

    let min_x = -160.0f32;
    let span_x = (scene_w + 320.0).max(200.0);
    let min_y = -180.0f32;
    let span_y = (eff_gy - min_y).max(200.0);
    let w_factor = (scene_w / 1080.0).clamp(0.45, 2.5);
    let scale = ((xform.sx.abs() + xform.sy.abs()) * 0.5).max(0.05);

    let planes: [(u32, f32, f32, f32, f32, f32, f32); 3] = [
        // (base_count, speed, len_min, len_max, width, alpha, seed_salt)
        (145, 780.0, 28.0, 46.0, 1.0, 0.28, 1.0),   // z_far
        (85, 1180.0, 54.0, 84.0, 1.55, 0.48, 2.0),  // z_mid
        (36, 1680.0, 96.0, 148.0, 2.35, 0.64, 3.0), // z_near
    ];

    {
        let pw = pixmap.width() as i32;
        let ph = pixmap.height() as i32;
        let data = pixmap.data_mut();

        for (plane_i, &(base_cnt, speed, len_lo, len_hi, width, alpha, salt)) in
            planes.iter().enumerate()
        {
            let count = ((base_cnt as f32 * inten * w_factor).round() as u32).clamp(1, 600);
            let p_seed = seed.wrapping_add((plane_i as u64 + 1).wrapping_mul(0x7F4A_7C15_9E37_79B9) ^ salt as u64);
            let stroke_w = (width * scale).max(0.65);

            for i in 0..count {
                let rx = hash_u01(i, 1, p_seed);
                let ry = hash_u01(i, 2, p_seed);
                let rl = hash_u01(i, 3, p_seed);
                let rs = 0.88 + hash_u01(i, 4, p_seed) * 0.24;

                let travel = speed * rs * t;
                let hx = wrap_range(min_x + rx * span_x + ux * travel, min_x, span_x);
                let hy = wrap_range(min_y + ry * span_y + uy * travel, min_y, span_y);
                let len = lerp_f32(len_lo, len_hi, rl);
                let tx = hx - ux * len;
                let ty = hy - uy * len;

                // Softly attenuate streak tip right below ground plane
                if ty > eff_gy {
                    continue;
                }
                let clamp_hy = hy.min(eff_gy + 6.0);
                let clamp_hx = hx - ux * (hy - clamp_hy) / uy;
                let (x0, y0) = xform_pt(xform, tx, ty);
                let (x1, y1) = xform_pt(xform, clamp_hx, clamp_hy);

                let streak_a = alpha * col[3] * (0.72 + 0.28 * rl);
                splat_aa_segment(
                    data,
                    pw,
                    ph,
                    x0,
                    y0,
                    x1,
                    y1,
                    stroke_w,
                    [col[0], col[1], col[2], streak_a],
                    false,
                );
            }
        }
    }

    // Animated elliptical splash ripples + micro-crown droplets on wet ground
    if splash_ripples {
        let ripple_cnt = ((36.0 * inten * w_factor).round() as u32).clamp(4, 120);
        let r_seed = seed.wrapping_add(0xC6BC_2796_92B5_C323);
        let mut crown_drops: Vec<(f32, f32, f32, f32, f32)> = Vec::new();

        for i in 0..ripple_cnt {
            let period = 0.45 + hash_u01(i, 11, r_seed) * 0.30;
            let phase = hash_u01(i, 12, r_seed) * period;
            let cycle = ((t + phase) / period).floor() as i32;
            let age = ((t + phase) / period).fract().clamp(0.0, 1.0);
            let rx_u = hash_u01(i, (cycle & 0xFFFF) as u32 + 37, r_seed);
            let ry_u = hash_u01(i, (cycle & 0xFFFF) as u32 + 73, r_seed);
            let gx = 40.0 + rx_u * (scene_w - 80.0).max(40.0);
            let gy = eff_gy - 2.0 + ry_u * 26.0;

            let rad_x = lerp_f32(3.0, 24.0 + ry_u * 8.0, age);
            let rad_y = lerp_f32(1.0, 5.5 + ry_u * 1.8, age);
            let fade = (1.0 - age).powf(1.6) * (0.48 * col[3]);

            // Draw crisp elliptical ripple ring via tiny-skia
            let mut pb = PathBuilder::new();
            const SEG: usize = 16;
            for k in 0..=SEG {
                let ang = k as f32 / SEG as f32 * TAU;
                let px = gx + ang.cos() * rad_x;
                let py = gy + ang.sin() * rad_y;
                if k == 0 {
                    pb.move_to(px, py);
                } else {
                    pb.line_to(px, py);
                }
            }
            pb.close();
            if let Some(path) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(rgba_to_skia(col, fade));
                paint.anti_alias = true;
                let st = Stroke {
                    width: lerp_f32(1.8, 0.9, age),
                    ..Stroke::default()
                };
                pixmap.stroke_path(&path, &paint, &st, xform, None);
            }

            // Two tiny bouncing splash droplets on young impacts
            if age < 0.28 {
                let u = age / 0.28;
                let lift = 14.0 * u * (1.0 - u) * 2.2;
                let spread = 4.0 + u * 10.0;
                let da = (1.0 - u) * 0.65 * col[3];
                crown_drops.push((gx - spread * 0.6, gy - lift * 0.4, gx - spread, gy - lift, da));
                crown_drops.push((gx + spread * 0.6, gy - lift * 0.4, gx + spread, gy - lift, da));
            }
        }

        if !crown_drops.is_empty() {
            let pw = pixmap.width() as i32;
            let ph = pixmap.height() as i32;
            let data = pixmap.data_mut();
            let dw = (1.25 * scale).max(0.75);
            for (x0, y0, x1, y1, da) in crown_drops {
                let (sx0, sy0) = xform_pt(xform, x0, y0);
                let (sx1, sy1) = xform_pt(xform, x1, y1);
                splat_aa_segment(
                    data,
                    pw,
                    ph,
                    sx0,
                    sy0,
                    sx1,
                    sy1,
                    dw,
                    [col[0], col[1], col[2], da],
                    false,
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 4. Sakura / Snow / Embers (3D-Tumbled Petals, Curl Drift & DOF Bokeh)
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn splat_tumbled_petal(
    data: &mut [u8],
    w: i32,
    h: i32,
    cx: f32,
    cy: f32,
    size: f32,
    angle: f32,
    tumble: f32,
    rgba: [f32; 4],
    softness: f32,
) {
    if size <= 0.3 || rgba[3] <= 1e-4 {
        return;
    }
    let rx = size * 1.25;
    let ry = (size * 0.72 * tumble.clamp(0.22, 1.0)).max(0.65);
    let edge_blur = (softness.max(0.0) * size * 0.55).max(0.8);
    let pad = rx + edge_blur + 1.0;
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
            // Subtle sakura tip pinch & notch at +x edge
            let pinch = 1.0 - 0.30 * lx.clamp(-1.0, 1.0);
            let notch = if lx > 0.55 {
                let n = (1.0 - (ly.abs() * 2.8)).clamp(0.0, 1.0);
                n * 0.34 * ((lx - 0.55) / 0.45).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = (lx * lx + (ly / pinch.max(0.35)).powi(2)).sqrt() + notch;
            let cov = if softness > 0.2 {
                let t = ((1.0 - d) / (0.58 * softness)).clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            } else {
                ((1.0 - d) * ry + 0.55).clamp(0.0, 1.0)
            };
            if cov > 1e-3 {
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
                    false,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_sakura_drift(
    pixmap: &mut Pixmap,
    scene_w: f32,
    scene_h: f32,
    style: WeatherDriftStyle,
    count: u32,
    wind_x: f32,
    fall_speed: f32,
    size: f32,
    color_str: &str,
    secondary_color: Option<&str>,
    dof_foreground: bool,
    seed: u64,
    t: f32,
    xform: Transform,
) {
    let total = count.clamp(1, 2000);
    let (def_c1, def_c2) = match style {
        WeatherDriftStyle::Sakura => ([1.0, 0.72, 0.84, 1.0], [1.0, 0.90, 0.94, 1.0]),
        WeatherDriftStyle::Snow => ([0.94, 0.97, 1.0, 1.0], [0.76, 0.86, 0.98, 1.0]),
        WeatherDriftStyle::Embers => ([1.0, 0.42, 0.10, 1.0], [1.0, 0.88, 0.40, 1.0]),
    };
    let c1 = parse_rgba_or(color_str, def_c1);
    let c2 = secondary_color
        .map(|s| parse_rgba_or(s, def_c2))
        .unwrap_or(def_c2);

    let min_x = -80.0f32;
    let min_y = -80.0f32;
    let span_x = (scene_w + 160.0).max(200.0);
    let span_y = (scene_h + 160.0).max(200.0);
    let scale = ((xform.sx.abs() + xform.sy.abs()) * 0.5).max(0.05);

    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let data = pixmap.data_mut();

    for i in 0..total {
        let r0 = hash_u01(i, 1, seed);
        let r1 = hash_u01(i, 2, seed);
        let r2 = hash_u01(i, 3, seed);
        let r3 = hash_u01(i, 4, seed);
        let r4 = hash_u01(i, 5, seed);
        let r5 = hash_u01(i, 6, seed);

        // Assign plane: far (0..0.38), mid (0.38..0.86), near_dof (0.86..1.0)
        let is_dof = dof_foreground && r5 >= 0.86;
        let is_far = r5 < 0.38;
        let depth_scale = if is_dof {
            2.3 + (r5 - 0.86) / 0.14 * 1.1
        } else if is_far {
            0.52 + r2 * 0.28
        } else {
            0.88 + r2 * 0.38
        };

        let speed_mul = if is_dof { 1.45 } else if is_far { 0.62 } else { 1.0 };
        let phase = r3 * TAU;
        let sway_freq = 1.2 + r4 * 1.8;
        let sway_amp = (16.0 + r2 * 28.0) * depth_scale;

        let base_x = min_x + r0 * span_x + wind_x * speed_mul * t;
        let base_y = min_y + r1 * span_y + fall_speed * speed_mul * t;
        let curl = curl_2d(base_x * 0.0024 + t * 0.11, base_y * 0.0024, seed ^ 0x9911);
        let wx = wrap_range(
            base_x + curl[0] * 48.0 + (t * sway_freq + phase).sin() * sway_amp,
            min_x,
            span_x,
        );
        let wy = wrap_range(
            base_y + curl[1] * 26.0 + (t * sway_freq * 0.65 + phase * 1.3).cos() * (sway_amp * 0.22),
            min_y,
            span_y,
        );
        let (sx, sy) = xform_pt(xform, wx, wy);
        let p_size = (size * depth_scale * scale).max(0.8);

        match style {
            WeatherDriftStyle::Sakura => {
                let tumble = 0.25 + 0.75 * (t * (2.1 + r4 * 2.4) + phase).cos().abs();
                let angle = phase + t * (1.2 + r3 * 1.9) * if r0 > 0.5 { 1.0 } else { -1.0 };
                let mix = (0.5 + 0.5 * (t * 2.3 + phase).sin()).clamp(0.0, 1.0);
                let mut col = lerp_rgba(c1, c2, mix);
                col[3] *= if is_dof {
                    0.34 + 0.18 * r2
                } else if is_far {
                    0.56
                } else {
                    0.88
                };
                let softness = if is_dof { 1.15 } else if is_far { 0.35 } else { 0.0 };
                splat_tumbled_petal(data, pw, ph, sx, sy, p_size, angle, tumble, col, softness);
            }
            WeatherDriftStyle::Snow => {
                let alpha = if is_dof {
                    0.26 + 0.16 * r2
                } else if is_far {
                    0.44
                } else {
                    0.84
                };
                let col = lerp_rgba(c1, c2, r4);
                splat_soft_dot(
                    data,
                    pw,
                    ph,
                    sx,
                    sy,
                    p_size * if is_dof { 1.35 } else { 1.05 },
                    [col[0], col[1], col[2], alpha * col[3]],
                    false,
                );
                if !is_dof {
                    splat_soft_dot(
                        data,
                        pw,
                        ph,
                        sx,
                        sy,
                        (p_size * 0.45).max(0.6),
                        [1.0, 1.0, 1.0, (alpha * 0.9).min(1.0)],
                        false,
                    );
                }
            }
            WeatherDriftStyle::Embers => {
                let flicker = 0.65 + 0.35 * (t * (8.0 + r4 * 10.0) + phase).sin().abs();
                let mix = (0.35 + 0.65 * r4).clamp(0.0, 1.0);
                let col = lerp_rgba(c1, c2, mix);
                let alpha = flicker * if is_dof { 0.32 } else if is_far { 0.52 } else { 0.88 };
                // Outer warm halo
                splat_soft_dot(
                    data,
                    pw,
                    ph,
                    sx,
                    sy,
                    p_size * if is_dof { 1.85 } else { 1.65 },
                    [c1[0], c1[1], c1[2], alpha * 0.55],
                    true,
                );
                // Crisp hot core
                splat_soft_dot(
                    data,
                    pw,
                    ph,
                    sx,
                    sy,
                    (p_size * 0.55).max(0.6),
                    [col[0], col[1], col[2], alpha],
                    true,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lightning_tree_deterministic_and_bounded() {
        let from = [540.0, 180.0];
        let to = [490.0, 1380.0];
        let a = generate_lightning_tree(from, to, 42, 0, 3, 0.24);
        let b = generate_lightning_tree(from, to, 42, 0, 3, 0.24);
        let c = generate_lightning_tree(from, to, 42, 1, 3, 0.24);
        assert!(a.len() >= 32);
        assert_eq!(a, b);
        assert_ne!(a, c);
        for seg in &a {
            assert!(seg.a[0].is_finite() && seg.a[1].is_finite());
            assert!(seg.b[0].is_finite() && seg.b[1].is_finite());
            assert!(seg.thickness_scale > 0.0 && seg.thickness_scale <= 1.0);
        }
    }

    #[test]
    fn lightning_envelope_flash_and_decay() {
        let strikes = [1.0f32, 3.0];
        assert!(eval_lightning_state(0.95, &strikes, 0.42, 2, 30.0).is_none());
        let (idx, bolt_peak, flash_peak) =
            eval_lightning_state(1.01, &strikes, 0.42, 2, 30.0).unwrap();
        assert_eq!(idx, 0);
        assert!((bolt_peak - 1.0).abs() < 1e-5);
        assert!((flash_peak - 1.0).abs() < 1e-5);
        let (_, bolt_mid, flash_mid) =
            eval_lightning_state(1.20, &strikes, 0.42, 2, 30.0).unwrap();
        assert!(bolt_mid > 0.0 && bolt_mid < 1.0);
        assert!(flash_mid < flash_peak);
        assert!(eval_lightning_state(1.45, &strikes, 0.42, 2, 30.0).is_none());
    }

    #[test]
    fn storm_clouds_storminess_palette_luminance() {
        let sunny = storm_cloud_palette(0.0);
        let mid = storm_cloud_palette(0.5);
        let stormy = storm_cloud_palette(1.0);
        assert!(sunny.avg_luminance() > mid.avg_luminance());
        assert!(mid.avg_luminance() > stormy.avg_luminance());
        assert!(sunny.rim[0] > stormy.rim[0]);
        assert!(sunny.body[0] > stormy.body[0]);
        assert!(sunny.underbelly[0] > stormy.underbelly[0]);
    }

    #[test]
    fn weather_nodes_render_smoke() {
        let cfg = ThemeConfig::for_theme(crate::schema::Theme::KurzgesagtVector);
        let xf = Transform::identity();

        let mut p_clouds = Pixmap::new(320, 320).unwrap();
        draw_storm_clouds(&mut p_clouds, 320.0, 320.0, 0.9, 40.0, 0.8, 0.5, 3, 7, 1.2, &cfg, xf);
        assert!(p_clouds.data().chunks_exact(4).any(|px| px[3] > 0));

        let mut p_bolt = Pixmap::new(320, 320).unwrap();
        draw_lightning(
            &mut p_bolt,
            [160.0, 20.0],
            [140.0, 300.0],
            "#A8F0FF",
            &[1.0],
            2,
            0.42,
            3,
            0.24,
            5.0,
            99,
            1.02,
            30.0,
            xf,
        );
        assert!(p_bolt.data().chunks_exact(4).any(|px| px[0] > 180 && px[3] > 0));

        let mut p_rain = Pixmap::new(320, 320).unwrap();
        draw_rain(&mut p_rain, 320.0, 320.0, 260.0, 1.0, 14.0, "#CFE8FF", true, 5, 1.5, xf);
        assert!(p_rain.data().chunks_exact(4).any(|px| px[3] > 0));

        for style in [
            WeatherDriftStyle::Sakura,
            WeatherDriftStyle::Snow,
            WeatherDriftStyle::Embers,
        ] {
            let mut p_drift = Pixmap::new(320, 320).unwrap();
            let fall = if style == WeatherDriftStyle::Embers { -90.0 } else { 80.0 };
            draw_sakura_drift(
                &mut p_drift,
                320.0,
                320.0,
                style,
                80,
                25.0,
                fall,
                7.0,
                "#FFB7D5",
                Some("#FFE6F0"),
                true,
                13,
                1.0,
                xf,
            );
            assert!(p_drift.data().chunks_exact(4).any(|px| px[3] > 0));
        }
    }
}
