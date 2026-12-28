use crate::ink::{boil_hash, ThemeConfig};
use crate::physics::Vec2;
use crate::schema::{BreakEvent, BreakMode, Theme};
use crate::vfx::build_impact_star_polygon;
use std::f32::consts::PI;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BreakPhase {
    Intact,
    Stress { progress: f32 },
    Broken { dt: f32 },
}

/// Evaluates whether a breakable prop is intact, under pre-break stress, or broken apart.
pub fn evaluate_break_phase(be: Option<&BreakEvent>, time: f32) -> BreakPhase {
    let Some(ev) = be else {
        return BreakPhase::Intact;
    };
    if time < ev.crack_at {
        BreakPhase::Intact
    } else if time < ev.break_at {
        let span = (ev.break_at - ev.crack_at).max(1e-4);
        BreakPhase::Stress {
            progress: ((time - ev.crack_at) / span).clamp(0.0, 1.0),
        }
    } else {
        BreakPhase::Broken {
            dt: (time - ev.break_at).max(0.0),
        }
    }
}

/// Subtle escalating micro-tremor jitter during the `crack_at..break_at` stress phase.
pub fn stress_tremor(time: f32, progress: f32, seed: u32) -> Vec2 {
    let amp = progress * progress * 4.8;
    let step = (time * 60.0).floor() as u32;
    Vec2::new(
        boil_hash(seed ^ 0xA1B2, step, 0) * amp,
        boil_hash(seed ^ 0xC3D4, step, 0) * amp * 0.72,
    )
}

fn seed_u32(seed: Option<u64>, fallback: u32) -> u32 {
    seed.map(|s| (s ^ (s >> 32)) as u32).unwrap_or(fallback)
}

fn fill_poly(pixmap: &mut Pixmap, poly: &[Vec2], color: Color, xform: Transform) {
    if poly.len() < 3 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(poly[0].x, poly[0].y);
    for p in &poly[1..] {
        pb.line_to(p.x, p.y);
    }
    pb.close();
    if let Some(path) = pb.finish() {
        let mut p = Paint::default();
        p.set_color(color);
        p.anti_alias = true;
        pixmap.fill_path(&path, &p, FillRule::Winding, xform, None);
    }
}

fn stroke_poly(pixmap: &mut Pixmap, poly: &[Vec2], color: Color, width: f32, xform: Transform) {
    if poly.len() < 3 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(poly[0].x, poly[0].y);
    for p in &poly[1..] {
        pb.line_to(p.x, p.y);
    }
    pb.close();
    if let Some(path) = pb.finish() {
        let mut p = Paint::default();
        p.set_color(color);
        p.anti_alias = true;
        let st = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &p, &st, xform, None);
    }
}

fn fill_circle(pixmap: &mut Pixmap, center: Vec2, r: f32, color: Color, xform: Transform) {
    if let Some(c) = PathBuilder::from_circle(center.x, center.y, r.max(0.5)) {
        let mut p = Paint::default();
        p.set_color(color);
        p.anti_alias = true;
        pixmap.fill_path(&c, &p, FillRule::Winding, xform, None);
    }
}

fn poly_bounds_and_centroid(poly: &[Vec2]) -> (f32, f32, f32, f32, Vec2) {
    let mut min_x = poly[0].x;
    let mut max_x = poly[0].x;
    let mut min_y = poly[0].y;
    let mut max_y = poly[0].y;
    let mut sx = 0.0f32;
    let mut sy = 0.0f32;
    for p in poly {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
        sx += p.x;
        sy += p.y;
    }
    let inv = 1.0 / poly.len().max(1) as f32;
    (min_x, max_x, min_y, max_y, Vec2::new(sx * inv, sy * inv))
}

fn poly_area_abs(poly: &[Vec2]) -> f32 {
    if poly.len() < 3 {
        return 0.0;
    }
    let mut a = 0.0f32;
    for i in 0..poly.len() {
        let p0 = poly[i];
        let p1 = poly[(i + 1) % poly.len()];
        a += p0.x * p1.y - p1.x * p0.y;
    }
    (a * 0.5).abs()
}

/// Computes the nearest positive ray-segment intersection distance exiting `poly`.
fn ray_polygon_exit(origin: Vec2, dir: Vec2, poly: &[Vec2]) -> f32 {
    let mut best = f32::INFINITY;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let e = b.sub(a);
        let denom = dir.x * e.y - dir.y * e.x;
        if denom.abs() < 1e-6 {
            continue;
        }
        let ao = a.sub(origin);
        let t = (ao.x * e.y - ao.y * e.x) / denom;
        let u = (ao.x * dir.y - ao.y * dir.x) / denom;
        if t > 1e-3 && (-1e-4..=1.0001).contains(&u) && t < best {
            best = t;
        }
    }
    if best.is_finite() {
        best
    } else {
        16.0
    }
}

/// Resolves normalized local `impact_point` (`[-1..1, -1..1]`) to a safe world point inside `poly`.
pub fn resolve_impact_world(poly: &[Vec2], impact_local: Option<[f32; 2]>) -> Vec2 {
    let (min_x, max_x, min_y, max_y, centroid) = poly_bounds_and_centroid(poly);
    let Some([ix, iy]) = impact_local else {
        return centroid;
    };
    let hw = ((max_x - min_x) * 0.5).max(1.0);
    let hh = ((max_y - min_y) * 0.5).max(1.0);
    Vec2::new(
        centroid.x + ix.clamp(-0.62, 0.62) * hw,
        centroid.y + iy.clamp(-0.55, 0.55) * hh,
    )
}

/// Draws procedural branching cracks radiating from `impact_world` strictly inside `poly`
/// using exact 2D ray-polygon exit distances (zero `Mask` allocation).
#[allow(clippy::too_many_arguments)]
pub fn draw_stress_cracks(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    poly: &[Vec2],
    impact_world: Vec2,
    progress: f32,
    seed: u32,
    accent: Color,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    if poly.len() < 3 || progress <= 0.01 {
        return;
    }
    let reach_scale = progress.powf(0.72);
    let ray_count = 8usize;
    let mut pb = PathBuilder::new();
    let mut rays = Vec::with_capacity(ray_count);

    for i in 0..ray_count {
        let base_a = (i as f32 / ray_count as f32) * PI * 2.0;
        let ang = base_a + boil_hash(seed + 11, i as u32, 0) * 0.24;
        let dir = Vec2::from_angle(ang);
        let max_d = ray_polygon_exit(impact_world, dir, poly);
        let len = max_d * (0.58 + 0.42 * reach_scale) * reach_scale;
        let segs = 4u32;
        let mut pts = Vec::with_capacity((segs + 1) as usize);
        pts.push(impact_world);
        pb.move_to(impact_world.x, impact_world.y);

        for s in 1..=segs {
            let u = s as f32 / segs as f32;
            let perp = dir.perp();
            let jig = if s == segs {
                0.0
            } else {
                boil_hash(seed + 23, (i as u32) * 10 + s, 0) * (len * 0.09).min(10.0)
            };
            let pt = impact_world.add(dir.scale(len * u)).add(perp.scale(jig));
            pts.push(pt);
            pb.line_to(pt.x, pt.y);
        }

        // Secondary fork past mid-crack
        if progress > 0.35 {
            let fork_u = ((progress - 0.35) / 0.65).clamp(0.0, 1.0);
            let origin = pts[2];
            let f_sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            let f_dir = Vec2::from_angle(ang + f_sign * 0.62);
            let f_max = ray_polygon_exit(origin, f_dir, poly).min(max_d * 0.42);
            let f_end = origin.add(f_dir.scale(f_max * fork_u));
            pb.move_to(origin.x, origin.y);
            pb.line_to(f_end.x, f_end.y);
        }
        rays.push(pts);
    }

    // Concentric spiderweb cross-rungs near impact once stress climbs past 0.55
    if progress > 0.55 {
        for i in 0..ray_count {
            let a = rays[i][2];
            let b = rays[(i + 1) % ray_count][2];
            pb.move_to(a.x, a.y);
            pb.line_to(b.x, b.y);
        }
    }

    if let Some(path) = pb.finish() {
        // Glow underline on Blueprint / KurzgesagtVector
        if matches!(cfg.theme, Theme::Blueprint | Theme::KurzgesagtVector) {
            let mut gp = Paint::default();
            let mut gc = accent;
            gc.set_alpha(gc.alpha() * (0.45 + 0.45 * progress));
            gp.set_color(gc);
            gp.anti_alias = true;
            let gst = Stroke {
                width: 4.8,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&path, &gp, &gst, xform, None);
            if let Some(gb) = glow_buf.as_deref_mut() {
                gb.stroke_path(&path, &gp, &gst, glow_xform, None);
            }
        }

        // Crisp dark ink seam
        let mut ip = Paint::default();
        ip.set_color(cfg.ink);
        ip.anti_alias = true;
        let ist = Stroke {
            width: 2.0 + progress * 1.4,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &ip, &ist, xform, None);
    }

    // Small glowing core chip dot at impact point
    fill_circle(pixmap, impact_world, 3.2 + progress * 3.0, accent, xform);
    fill_circle(
        pixmap,
        impact_world,
        1.6 + progress * 1.2,
        Color::from_rgba8(255, 253, 244, 255),
        xform,
    );
}

/// Deterministic shard template sliced from a prop polygon before applying motion.
#[derive(Debug, Clone)]
pub struct ShardTemplate {
    pub centroid: Vec2,
    pub local_verts: Vec<Vec2>,
    pub outward_dir: Vec2,
    pub radial_frac: f32,
    pub seed: u32,
}

#[derive(Debug, Clone)]
pub struct SimulatedShard {
    pub center: Vec2,
    pub rot: f32,
    pub world_verts: Vec<Vec2>,
}

/// Slices `poly` radially around `impact` into non-overlapping inner + outer shard polygons.
pub fn slice_polygon_into_shards(
    poly: &[Vec2],
    impact: Vec2,
    target_count: usize,
    seed: u64,
) -> Vec<ShardTemplate> {
    if poly.len() < 3 {
        return Vec::new();
    }
    let s32 = seed_u32(Some(seed), 1337);
    let target = target_count.clamp(4, 32);
    let sectors = (target / 2).clamp(4, 14);
    let use_two_rings = target >= 8;

    let mut angles = Vec::with_capacity(sectors);
    let step = (PI * 2.0) / sectors as f32;
    for i in 0..sectors {
        let jit = boil_hash(s32 + 17, i as u32, 0) * step * 0.24;
        angles.push(-PI + i as f32 * step + jit);
    }
    angles.sort_by(|a, b| a.total_cmp(b));

    let boundary: Vec<Vec2> = angles
        .iter()
        .map(|&a| {
            let dir = Vec2::from_angle(a);
            impact.add(dir.scale(ray_polygon_exit(impact, dir, poly)))
        })
        .collect();

    let mid_ring: Vec<Vec2> = angles
        .iter()
        .enumerate()
        .map(|(i, &_a)| {
            let frac = 0.44 + (boil_hash(s32 + 29, i as u32, 0) * 0.5 + 0.5) * 0.18;
            impact.lerp(boundary[i], frac)
        })
        .collect();

    let make_tpl = |verts: Vec<Vec2>, radial_frac: f32, idx: u32| -> Option<ShardTemplate> {
        if poly_area_abs(&verts) < 12.0 {
            return None;
        }
        let (_, _, _, _, c) = poly_bounds_and_centroid(&verts);
        let local_verts = verts.iter().map(|p| p.sub(c)).collect();
        let diff = c.sub(impact);
        let out_dir = if diff.len() > 1e-3 {
            diff.norm()
        } else {
            Vec2::from_angle(idx as f32 * 0.9)
        };
        Some(ShardTemplate {
            centroid: c,
            local_verts,
            outward_dir: out_dir,
            radial_frac,
            seed: s32.wrapping_add(idx.wrapping_mul(37)),
        })
    };

    let mut shards = Vec::with_capacity(sectors * 2);
    for i in 0..sectors {
        let next = (i + 1) % sectors;
        if use_two_rings {
            if let Some(inner) = make_tpl(vec![impact, mid_ring[i], mid_ring[next]], 0.35, i as u32)
            {
                shards.push(inner);
            }
            if let Some(outer) = make_tpl(
                vec![mid_ring[i], boundary[i], boundary[next], mid_ring[next]],
                0.85,
                (sectors + i) as u32,
            ) {
                shards.push(outer);
            }
        } else if let Some(wedge) =
            make_tpl(vec![impact, boundary[i], boundary[next]], 0.65, i as u32)
        {
            shards.push(wedge);
        }
    }

    shards
}

/// Computes the exact analytical first-bounce timestamp, horizontal impact position,
/// and polygon area for a shard template using the same kinematics as `simulate_shard`.
pub fn shard_first_bounce_info(tpl: &ShardTemplate, force: f32, ground_y: f32) -> (f32, f32, f32) {
    let r01 = boil_hash(tpl.seed, 1, 0) * 0.5 + 0.5;
    let speed = (170.0 + 250.0 * tpl.radial_frac + r01 * 180.0) * force;
    let vx0 = tpl.outward_dir.x * speed;
    let vy0 = tpl.outward_dir.y * speed - (110.0 + r01 * 165.0) * force;
    let g = 1120.0f32;
    let drag_x = 1.15f32;
    let min_local_r = tpl
        .local_verts
        .iter()
        .map(|v| v.len())
        .fold(0.0f32, f32::max)
        .clamp(4.0, 42.0);
    let floor_y = (ground_y - min_local_r * 0.45).max(tpl.centroid.y);
    let h0 = (floor_y - tpl.centroid.y).max(0.0);
    let disc = (vy0 * vy0 + 2.0 * g * h0).max(0.0).sqrt();
    let t_hit = ((-vy0 + disc) / g).max(0.04);
    let x_hit = tpl.centroid.x + (vx0 / drag_x) * (1.0 - (-drag_x * t_hit).exp());
    let area = poly_area_abs(&tpl.local_verts);
    (t_hit, x_hit, area)
}

/// Evaluates analytical shard position, rotation, and ground bounce at `dt >= 0`.
pub fn simulate_shard(tpl: &ShardTemplate, dt: f32, force: f32, ground_y: f32) -> SimulatedShard {
    let dt = dt.max(0.0);
    let r01 = boil_hash(tpl.seed, 1, 0) * 0.5 + 0.5;
    let r02 = boil_hash(tpl.seed, 2, 0);
    let speed = (170.0 + 250.0 * tpl.radial_frac + r01 * 180.0) * force;
    let vx0 = tpl.outward_dir.x * speed;
    let vy0 = tpl.outward_dir.y * speed - (110.0 + r01 * 165.0) * force;
    let g = 1120.0f32;
    let drag_x = 1.15f32;
    let restitution = 0.36f32;
    let friction = 0.52f32;

    let min_local_r = tpl
        .local_verts
        .iter()
        .map(|v| v.len())
        .fold(0.0f32, f32::max)
        .clamp(4.0, 42.0);
    let floor_y = (ground_y - min_local_r * 0.45).max(tpl.centroid.y);
    let h0 = (floor_y - tpl.centroid.y).max(0.0);

    // Solve tpl.centroid.y + vy0 * t + 0.5 * g * t^2 = floor_y
    let disc = (vy0 * vy0 + 2.0 * g * h0).max(0.0).sqrt();
    let t_hit = ((-vy0 + disc) / g).max(0.04);

    let x_at = |t: f32| -> f32 { tpl.centroid.x + (vx0 / drag_x) * (1.0 - (-drag_x * t).exp()) };

    let omega = (r02 * 11.5) * (0.6 + 0.6 * tpl.radial_frac);
    let (cx, cy, rot) = if dt <= t_hit {
        (
            x_at(dt),
            tpl.centroid.y + vy0 * dt + 0.5 * g * dt * dt,
            omega * dt,
        )
    } else {
        let dt2 = dt - t_hit;
        let x_hit = x_at(t_hit);
        let vx_hit = vx0 * (-drag_x * t_hit).exp() * friction;
        let vy_hit = -(vy0 + g * t_hit) * restitution;
        let t_hit2 = (-2.0 * vy_hit / g).max(0.02);
        let (y_pos, slide_t, rot_final) = if dt2 <= t_hit2 {
            (
                floor_y + vy_hit * dt2 + 0.5 * g * dt2 * dt2,
                dt2,
                omega * t_hit + omega * 0.45 * dt2,
            )
        } else {
            (floor_y, t_hit2 + (dt2 - t_hit2) * 0.12, omega * t_hit + omega * 0.45 * t_hit2)
        };
        let x_pos = x_hit + (vx_hit / 3.8) * (1.0 - (-3.8 * slide_t).exp());
        (x_pos, y_pos.min(ground_y - 2.0), rot_final)
    };

    let cs = rot.cos();
    let sn = rot.sin();
    let world_verts = tpl
        .local_verts
        .iter()
        .map(|v| Vec2::new(cx + v.x * cs - v.y * sn, cy + v.x * sn + v.y * cs))
        .collect();

    SimulatedShard {
        center: Vec2::new(cx, cy),
        rot,
        world_verts,
    }
}

/// Renders shattered polygon shards, glint sparks, micro-flare, and optional liquid splash.
#[allow(clippy::too_many_arguments)]
pub fn draw_shattered_polygon(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    poly: &[Vec2],
    impact_world: Vec2,
    dt: f32,
    be: &BreakEvent,
    base_fill: Color,
    shadow_fill: Color,
    is_glass: bool,
    liquid_color: Option<Color>,
    ground_y: f32,
    accent: Color,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    let count = be.shard_count.unwrap_or(12) as usize;
    let force = be.force.unwrap_or(1.0);
    let seed = be.seed.unwrap_or(42);
    let templates = slice_polygon_into_shards(poly, impact_world, count, seed);

    for tpl in &templates {
        let sh = simulate_shard(tpl, dt, force, ground_y);
        fill_poly(pixmap, &sh.world_verts, base_fill, xform);

        // Faceted shadow triangle on lower-right half of shard
        if sh.world_verts.len() >= 3 {
            let tri = [sh.center, sh.world_verts[1], sh.world_verts[2]];
            let mut sc = shadow_fill;
            sc.set_alpha(sc.alpha() * 0.72);
            fill_poly(pixmap, &tri, sc, xform);
        }

        // Shimmering specular glass streak on glass shards
        if is_glass && sh.world_verts.len() >= 3 {
            let shimmer = (sh.rot * 2.0).cos().abs();
            if shimmer > 0.25 {
                let mut hc = Color::from_rgba8(255, 255, 255, (shimmer * 215.0) as u8);
                if cfg.theme == Theme::Blueprint {
                    hc = Color::from_rgba8(210, 248, 255, (shimmer * 220.0) as u8);
                }
                let a = sh.world_verts[0].lerp(sh.center, 0.28);
                let b = sh.world_verts[1].lerp(sh.center, 0.35);
                let mut pb = PathBuilder::new();
                pb.move_to(a.x, a.y);
                pb.line_to(b.x, b.y);
                if let Some(p) = pb.finish() {
                    let mut hp = Paint::default();
                    hp.set_color(hc);
                    hp.anti_alias = true;
                    let hs = Stroke {
                        width: 2.2,
                        line_cap: LineCap::Round,
                        ..Stroke::default()
                    };
                    pixmap.stroke_path(&p, &hp, &hs, xform, None);
                }
            }
        }

        stroke_poly(pixmap, &sh.world_verts, cfg.ink, 2.0, xform);

        if let Some(gb) = glow_buf.as_deref_mut() {
            if is_glass && dt < 1.2 {
                let mut gc = accent;
                gc.set_alpha(gc.alpha() * (0.45 * (1.0 - dt / 1.2).max(0.0)));
                stroke_poly(gb, &sh.world_verts, gc, 2.6, glow_xform);
            }
        }
    }

    // Tight burst of glass glint sparks + brief 4-point micro-flare on shatter
    if dt <= 0.42 {
        let u = (dt / 0.42).clamp(0.0, 1.0);
        let s32 = seed_u32(Some(seed), 999);
        let spark_col = if is_glass {
            Color::from_rgba8(245, 252, 255, (255.0 * (1.0 - u)) as u8)
        } else {
            let mut c = accent;
            c.set_alpha(c.alpha() * (1.0 - u));
            c
        };
        let drag = 5.0f32;
        let tf = (1.0 - (-drag * dt).exp()) / drag;
        for i in 0..16u32 {
            let ang = boil_hash(s32 + 5, i, 0) * PI;
            let v0 = (260.0 + (boil_hash(s32 + 9, i, 0) * 0.5 + 0.5) * 520.0) * force;
            let dir = Vec2::from_angle(ang);
            let head = impact_world.add(dir.scale(v0 * tf));
            let streak = (v0 * (-drag * dt).exp() * 0.08).clamp(5.0, 44.0);
            let tail = head.sub(dir.scale(streak));
            let perp = dir.perp().scale(2.4 * (1.0 - u * 0.5));
            let needle = [
                head,
                tail.lerp(head, 0.7).add(perp),
                tail,
                tail.lerp(head, 0.7).sub(perp),
            ];
            fill_poly(pixmap, &needle, spark_col, xform);
            if let Some(gb) = glow_buf.as_deref_mut() {
                fill_poly(gb, &needle, spark_col, glow_xform);
            }
        }
    }
    if dt <= 0.14 {
        let u = (dt / 0.14).clamp(0.0, 1.0);
        let star = build_impact_star_polygon(
            impact_world,
            72.0 * (1.0 - u * 0.45),
            44.0 * (1.0 - u * 0.45),
            12.0,
            0.25,
        );
        let mut fc = Color::from_rgba8(255, 253, 240, (245.0 * (1.0 - u)) as u8);
        fill_poly(pixmap, &star, fc, xform);
        if let Some(gb) = glow_buf.as_deref_mut() {
            fc.set_alpha(0.85 * (1.0 - u));
            fill_poly(gb, &star, fc, glow_xform);
        }
    }

    // Optional deterministic liquid splash droplets when shattering a filled bottle
    if let Some(lcol) = liquid_color {
        if dt <= 1.25 {
            let s32 = seed_u32(Some(seed), 777);
            let alpha = if dt <= 0.85 {
                1.0
            } else {
                (1.0 - (dt - 0.85) / 0.40).clamp(0.0, 1.0)
            };
            let g = 980.0f32;
            for i in 0..18u32 {
                let ang = -PI * 0.5 + boil_hash(s32 + 41, i, 0) * 1.45;
                let v0 = (160.0 + (boil_hash(s32 + 43, i, 0) * 0.5 + 0.5) * 340.0) * force;
                let vx = ang.cos() * v0;
                let vy = ang.sin() * v0;
                let dx = vx * dt * (-0.9 * dt).exp().max(0.35);
                let raw_y = impact_world.y + vy * dt + 0.5 * g * dt * dt;
                let r = (5.0 + (boil_hash(s32 + 47, i, 0) * 0.5 + 0.5) * 7.5)
                    * (1.0 - (dt / 1.4).min(0.45));
                let pos = Vec2::new(impact_world.x + dx, raw_y.min(ground_y - r * 0.4));
                let mut dc = lcol;
                dc.set_alpha(dc.alpha() * alpha);
                fill_circle(pixmap, pos, r, dc, xform);
                fill_circle(
                    pixmap,
                    Vec2::new(pos.x - r * 0.28, pos.y - r * 0.28),
                    r * 0.34,
                    Color::from_rgba8(255, 255, 255, (210.0 * alpha) as u8),
                    xform,
                );
                if let Some(gb) = glow_buf.as_deref_mut() {
                    let mut gc = dc;
                    gc.set_alpha(gc.alpha() * 0.55);
                    fill_circle(gb, pos, r * 1.35, gc, glow_xform);
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RuptureDroplet {
    pub center: Vec2,
    pub vel: Vec2,
    pub radius: f32,
    pub alpha: f32,
    pub is_bubble: bool,
}

#[derive(Debug, Clone)]
pub struct RuptureState {
    pub flap_points: Vec<Vec2>,
    pub flap_alpha: f32,
    pub pressure_ring_r: f32,
    pub pressure_ring_alpha: f32,
    pub droplets: Vec<RuptureDroplet>,
}

/// Evaluates elastic membrane tear-open recoil, curling flaps, pressure ring,
/// and directional viscous fluid droplet spray.
pub fn evaluate_rupture(
    center: Vec2,
    radius: f32,
    rupture_angle: f32,
    dt: f32,
    count: usize,
    force: f32,
    seed: u64,
) -> RuptureState {
    let dt = dt.max(0.0);
    let s32 = seed_u32(Some(seed), 2025);

    // Torn bilayer wall recoils & curls backward over ~0.95s
    let recoil_u = (dt / 0.95).clamp(0.0, 1.0);
    let recoil_e = 1.0 - (1.0 - recoil_u).powi(3);
    let gap_half = 0.20 + recoil_e * (PI * 0.72);
    let remaining_arc = (PI - gap_half).max(0.08);
    let opposite = rupture_angle + PI;
    let flap_alpha = if recoil_u < 0.45 {
        1.0
    } else {
        (1.0 - (recoil_u - 0.45) / 0.55).clamp(0.0, 1.0)
    };

    let segs = 22usize;
    let mut flap_points = Vec::with_capacity(segs + 1);
    let shrink_r = radius * (1.12 - recoil_e * 0.34);
    for i in 0..=segs {
        let u = i as f32 / segs as f32; // 0 = torn tip A, 1 = torn tip B
        let edge_dist = (u * 2.0 - 1.0).abs(); // 1 at both torn ends, 0 at back spine
        let ang = opposite - remaining_arc + u * (remaining_arc * 2.0);
        // Elastic outward curl near both torn tips
        let curl = (edge_dist * edge_dist * edge_dist) * radius * 0.34 * recoil_e;
        let p_rad = shrink_r + curl;
        flap_points.push(center.add(Vec2::from_angle(ang).scale(p_rad)));
    }

    // Expanding soft pressure ring centered near the tear origin
    let ring_u = (dt / 0.44).clamp(0.0, 1.0);
    let ring_e = 1.0 - (1.0 - ring_u).powi(3);
    let pressure_ring_r = radius * (0.28 + 1.85 * ring_e);
    let pressure_ring_alpha = (1.0 - ring_u).clamp(0.0, 1.0);

    // Directional viscous spray of internal fluid droplets & micro-bubbles
    let n_drops = count.clamp(6, 40);
    let mut droplets = Vec::with_capacity(n_drops);
    if dt <= 1.25 {
        let drop_alpha = if dt <= 0.78 {
            1.0
        } else {
            (1.0 - (dt - 0.78) / 0.47).clamp(0.0, 1.0)
        };
        let drag = 3.2f32;
        let decel = (-drag * dt).exp();
        let tf = (1.0 - decel) / drag;
        let tear_origin = center.add(Vec2::from_angle(rupture_angle).scale(radius * 0.72));
        for i in 0..n_drops {
            let r01 = boil_hash(s32 + 13, i as u32, 0);
            let r02 = boil_hash(s32 + 19, i as u32, 0) * 0.5 + 0.5;
            let ang = rupture_angle + r01 * 1.12;
            let v0 = (190.0 + r02 * 440.0) * force;
            let dir = Vec2::from_angle(ang);
            let pos = tear_origin
                .add(dir.scale(v0 * tf))
                .add(Vec2::new(0.0, 0.5 * 160.0 * dt * dt));
            let vel = dir.scale(v0 * decel).add(Vec2::new(0.0, 160.0 * dt));
            let is_bubble = i % 3 == 0;
            let rad = if is_bubble {
                6.0 + r02 * 10.5
            } else {
                8.0 + r02 * 13.0
            } * (1.0 - (dt / 1.8).min(0.35));
            droplets.push(RuptureDroplet {
                center: pos,
                vel,
                radius: rad.max(2.0),
                alpha: drop_alpha,
                is_bubble,
            });
        }
    }

    RuptureState {
        flap_points,
        flap_alpha,
        pressure_ring_r,
        pressure_ring_alpha,
        droplets,
    }
}

/// Renders recoiling torn bilayer membrane flaps, pressure ring, and cel-shaded fluid spray.
#[allow(clippy::too_many_arguments)]
pub fn draw_rupture_effects(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    center: Vec2,
    radius: f32,
    rupture_angle: f32,
    state: &RuptureState,
    accent: Color,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    // 1. Expanding soft pressure ring around tear point
    if state.pressure_ring_alpha > 0.02 {
        let tear_c = center.add(Vec2::from_angle(rupture_angle).scale(radius * 0.62));
        if let Some(ring) = PathBuilder::from_circle(tear_c.x, tear_c.y, state.pressure_ring_r) {
            let mut rp = Paint::default();
            let mut rc = accent;
            rc.set_alpha(rc.alpha() * state.pressure_ring_alpha * 0.72);
            rp.set_color(rc);
            rp.anti_alias = true;
            let rst = Stroke {
                width: (7.5 * state.pressure_ring_alpha).max(1.8),
                ..Stroke::default()
            };
            pixmap.stroke_path(&ring, &rp, &rst, xform, None);
            if let Some(gb) = glow_buf.as_deref_mut() {
                gb.stroke_path(&ring, &rp, &rst, glow_xform, None);
            }
        }
    }

    // 2. Thick recoiling double-wall bilayer membrane flaps
    if state.flap_alpha > 0.02 && state.flap_points.len() >= 3 {
        let mut pb = PathBuilder::new();
        pb.move_to(state.flap_points[0].x, state.flap_points[0].y);
        for p in &state.flap_points[1..] {
            pb.line_to(p.x, p.y);
        }
        if let Some(flap_path) = pb.finish() {
            // Outer ink silhouette
            let mut op = Paint::default();
            let mut oc = cfg.ink;
            oc.set_alpha(oc.alpha() * state.flap_alpha);
            op.set_color(oc);
            op.anti_alias = true;
            let ost = Stroke {
                width: 17.5,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&flap_path, &op, &ost, xform, None);

            // Outer membrane wall accent fill
            let mut ap = Paint::default();
            let mut ac = accent;
            ac.set_alpha(ac.alpha() * state.flap_alpha);
            ap.set_color(ac);
            ap.anti_alias = true;
            let ast = Stroke {
                width: 12.0,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&flap_path, &ap, &ast, xform, None);

            // Inner pale bilayer line
            let mut ip = Paint::default();
            let ic = Color::from_rgba8(255, 252, 240, (220.0 * state.flap_alpha) as u8);
            ip.set_color(ic);
            ip.anti_alias = true;
            let ist = Stroke {
                width: 4.2,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&flap_path, &ip, &ist, xform, None);

            if let Some(gb) = glow_buf.as_deref_mut() {
                gb.stroke_path(&flap_path, &ap, &ast, glow_xform, None);
            }
        }
    }

    // 3. Directional shaded fluid droplets & translucent micro-bubbles
    let mut shadow_tint = Color::from_rgba8(22, 18, 36, 95);
    for d in &state.droplets {
        if d.alpha <= 0.02 {
            continue;
        }
        let r = d.radius;
        if d.is_bubble {
            if let Some(c) = PathBuilder::from_circle(d.center.x, d.center.y, r) {
                let mut fp = Paint::default();
                let mut fc = Color::from_rgba8(236, 248, 255, 115);
                fc.set_alpha(fc.alpha() * d.alpha);
                fp.set_color(fc);
                fp.anti_alias = true;
                pixmap.fill_path(&c, &fp, FillRule::Winding, xform, None);

                let mut sp = Paint::default();
                let mut sc = accent;
                sc.set_alpha(sc.alpha() * d.alpha * 0.9);
                sp.set_color(sc);
                sp.anti_alias = true;
                let st = Stroke {
                    width: 2.0,
                    ..Stroke::default()
                };
                pixmap.stroke_path(&c, &sp, &st, xform, None);
                fill_circle(
                    pixmap,
                    Vec2::new(d.center.x - r * 0.30, d.center.y - r * 0.30),
                    r * 0.28,
                    Color::from_rgba8(255, 255, 255, (230.0 * d.alpha) as u8),
                    xform,
                );
            }
        } else {
            // Solid 2-tone cel-shaded fluid droplet (subtle velocity stretch on fast drops)
            let speed = d.vel.len();
            let tail_opt = if speed > 130.0 {
                let dir = d.vel.scale(1.0 / speed);
                let tail = d.center.sub(dir.scale((speed * 0.036).min(r * 1.9)));
                let perp = dir.perp().scale(r * 0.72);
                Some([d.center.add(perp), tail, d.center.sub(perp)])
            } else {
                None
            };
            let mut oc = cfg.ink;
            oc.set_alpha(oc.alpha() * d.alpha);
            if let Some(ref tail_tri) = tail_opt {
                fill_poly(pixmap, tail_tri, oc, xform);
            }
            fill_circle(pixmap, d.center, r + 1.8, oc, xform);
            let mut bc = accent;
            bc.set_alpha(bc.alpha() * d.alpha);
            if let Some(ref tail_tri) = tail_opt {
                fill_poly(pixmap, tail_tri, bc, xform);
            }
            fill_circle(pixmap, d.center, r, bc, xform);
            shadow_tint.set_alpha(0.36 * d.alpha);
            fill_circle(
                pixmap,
                Vec2::new(d.center.x + r * 0.18, d.center.y + r * 0.22),
                r * 0.65,
                shadow_tint,
                xform,
            );
            fill_circle(
                pixmap,
                Vec2::new(d.center.x - r * 0.28, d.center.y - r * 0.28),
                r * 0.30,
                Color::from_rgba8(255, 255, 255, (230.0 * d.alpha) as u8),
                xform,
            );
            if let Some(gb) = glow_buf.as_deref_mut() {
                let mut gc = bc;
                gc.set_alpha(gc.alpha() * 0.55);
                fill_circle(gb, d.center, r * 1.4, gc, glow_xform);
            }
        }
    }
}

/// Builds the iconic tapered laboratory flask / potion vial silhouette.
pub fn build_glass_bottle_polygon(center: Vec2, width: f32, height: f32) -> Vec<Vec2> {
    let hw = width * 0.5;
    let hh = height * 0.5;
    vec![
        Vec2::new(center.x - hw * 0.34, center.y - hh * 0.86),
        Vec2::new(center.x + hw * 0.34, center.y - hh * 0.86),
        Vec2::new(center.x + hw * 0.26, center.y - hh * 0.72),
        Vec2::new(center.x + hw * 0.28, center.y - hh * 0.30),
        Vec2::new(center.x + hw * 0.86, center.y + hh * 0.08),
        Vec2::new(center.x + hw, center.y + hh * 0.52),
        Vec2::new(center.x + hw * 0.78, center.y + hh * 0.94),
        Vec2::new(center.x + hw * 0.52, center.y + hh),
        Vec2::new(center.x - hw * 0.52, center.y + hh),
        Vec2::new(center.x - hw * 0.78, center.y + hh * 0.94),
        Vec2::new(center.x - hw, center.y + hh * 0.52),
        Vec2::new(center.x - hw * 0.86, center.y + hh * 0.08),
        Vec2::new(center.x - hw * 0.28, center.y - hh * 0.30),
        Vec2::new(center.x - hw * 0.26, center.y - hh * 0.72),
    ]
}

fn glass_colors(cfg: &ThemeConfig) -> (Color, Color) {
    match cfg.theme {
        Theme::Blueprint => (
            Color::from_rgba8(64, 152, 212, 95),
            Color::from_rgba8(24, 72, 118, 130),
        ),
        Theme::KurzgesagtVector => (
            Color::from_rgba8(184, 236, 255, 110),
            Color::from_rgba8(82, 154, 212, 130),
        ),
        Theme::TintedEngraving => (
            Color::from_rgba8(208, 226, 228, 165),
            Color::from_rgba8(136, 162, 168, 175),
        ),
        Theme::Engraving => (
            Color::from_rgba8(232, 238, 234, 175),
            Color::from_rgba8(178, 190, 184, 175),
        ),
        Theme::MangaBw => (
            Color::from_rgba8(244, 242, 236, 185),
            Color::from_rgba8(166, 166, 172, 185),
        ),
    }
}

/// Renders a breakable laboratory flask / vial with liquid meniscus, cork stopper,
/// specular shine streaks, stress cracks, and shatter/splash physics.
#[allow(clippy::too_many_arguments)]
pub fn draw_glass_bottle(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    center: Vec2,
    width: f32,
    height: f32,
    fill_level: f32,
    accent: Color,
    break_event: Option<&BreakEvent>,
    real_time: f32,
    ground_y: f32,
    idx: u32,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    let phase = evaluate_break_phase(break_event, real_time);
    let (glass_fill, glass_shadow) = glass_colors(cfg);
    let seed = break_event
        .and_then(|b| b.seed)
        .map(|s| s as u32)
        .unwrap_or(8200 + idx * 19);

    let tremor = match phase {
        BreakPhase::Stress { progress } => stress_tremor(real_time, progress, seed),
        _ => Vec2::default(),
    };
    let c = center.add(tremor);
    let poly = build_glass_bottle_polygon(c, width, height);
    let impact = resolve_impact_world(&poly, break_event.and_then(|b| b.impact_point));

    if let BreakPhase::Broken { dt } = phase {
        let Some(be) = break_event else {
            return;
        };
        match be.mode {
            BreakMode::Shatter => {
                draw_shattered_polygon(
                    pixmap,
                    glow_buf,
                    &poly,
                    impact,
                    dt,
                    be,
                    glass_fill,
                    glass_shadow,
                    true,
                    if fill_level > 0.05 { Some(accent) } else { None },
                    ground_y,
                    accent,
                    cfg,
                    xform,
                    glow_xform,
                );
            }
            BreakMode::Rupture => {
                let rup_ang = impact.sub(c).y.atan2(impact.sub(c).x);
                let state = evaluate_rupture(
                    c,
                    width.min(height) * 0.45,
                    rup_ang,
                    dt,
                    be.shard_count.unwrap_or(18) as usize,
                    be.force.unwrap_or(1.0),
                    be.seed.unwrap_or(seed as u64),
                );
                draw_rupture_effects(
                    pixmap,
                    glow_buf,
                    c,
                    width.min(height) * 0.45,
                    rup_ang,
                    &state,
                    accent,
                    cfg,
                    xform,
                    glow_xform,
                );
            }
        }
        return;
    }

    // Cork stopper
    let hw = width * 0.5;
    let hh = height * 0.5;
    if let Some(cr) = Rect::from_xywh(c.x - hw * 0.24, c.y - hh * 1.04, hw * 0.48, hh * 0.22) {
        let cp = PathBuilder::from_rect(cr);
        let mut fp = Paint::default();
        fp.set_color(Color::from_rgba8(184, 132, 82, 255));
        fp.anti_alias = true;
        pixmap.fill_path(&cp, &fp, FillRule::Winding, xform, None);
        let mut sp = Paint::default();
        sp.set_color(cfg.ink);
        sp.anti_alias = true;
        pixmap.stroke_path(
            &cp,
            &sp,
            &Stroke {
                width: 2.2,
                ..Stroke::default()
            },
            xform,
            None,
        );
    }

    // Translucent glass body fill
    fill_poly(pixmap, &poly, glass_fill, xform);

    // Inner glowing/tinted liquid fill with gentle animated meniscus wave
    if fill_level > 0.02 {
        let liq_top = c.y + hh - height * 0.54 * fill_level.clamp(0.0, 1.0);
        let wave = (real_time * 3.8 + idx as f32).sin() * 3.2;
        let liq_hw = (hw * (0.76 + 0.22 * (1.0 - fill_level))).clamp(hw * 0.32, hw * 0.94);
        let liq_poly = [
            Vec2::new(c.x - liq_hw, liq_top + wave),
            Vec2::new(c.x, liq_top - wave * 0.7),
            Vec2::new(c.x + liq_hw, liq_top + wave * 0.8),
            Vec2::new(c.x + hw * 0.93, c.y + hh * 0.52),
            Vec2::new(c.x + hw * 0.72, c.y + hh * 0.90),
            Vec2::new(c.x + hw * 0.48, c.y + hh * 0.96),
            Vec2::new(c.x - hw * 0.48, c.y + hh * 0.96),
            Vec2::new(c.x - hw * 0.72, c.y + hh * 0.90),
            Vec2::new(c.x - hw * 0.93, c.y + hh * 0.52),
        ];
        fill_poly(pixmap, &liq_poly, accent, xform);
        // Bright meniscus highlight
        let mut mp = PathBuilder::new();
        mp.move_to(c.x - liq_hw * 0.92, liq_top + wave);
        mp.line_to(c.x + liq_hw * 0.92, liq_top + wave * 0.8);
        if let Some(p) = mp.finish() {
            let mut hp = Paint::default();
            hp.set_color(Color::from_rgba8(255, 255, 255, 165));
            hp.anti_alias = true;
            pixmap.stroke_path(
                &p,
                &hp,
                &Stroke {
                    width: 2.6,
                    line_cap: LineCap::Round,
                    ..Stroke::default()
                },
                xform,
                None,
            );
        }
        // 3 rising micro-bubbles inside liquid
        for b in 0..3u32 {
            let bu = (real_time * (0.45 + b as f32 * 0.14) + b as f32 * 0.37).fract();
            let bx = c.x + (boil_hash(seed, b, 0) * hw * 0.42);
            let by = (c.y + hh * 0.86) - bu * (c.y + hh * 0.86 - liq_top - 8.0).max(8.0);
            fill_circle(
                pixmap,
                Vec2::new(bx, by),
                3.0 + b as f32 * 1.1,
                Color::from_rgba8(255, 255, 255, 170),
                xform,
            );
        }
        if let Some(gb) = glow_buf.as_deref_mut() {
            let mut gc = accent;
            gc.set_alpha(gc.alpha() * 0.62);
            fill_poly(gb, &liq_poly, gc, glow_xform);
        }
    }

    // Crisp diagonal glass specular streaks
    let mut hi_pb = PathBuilder::new();
    hi_pb.move_to(c.x - hw * 0.56, c.y + hh * 0.16);
    hi_pb.line_to(c.x - hw * 0.28, c.y + hh * 0.72);
    hi_pb.move_to(c.x - hw * 0.70, c.y + hh * 0.42);
    hi_pb.line_to(c.x - hw * 0.60, c.y + hh * 0.62);
    if let Some(hp) = hi_pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(255, 255, 255, 210));
        paint.anti_alias = true;
        pixmap.stroke_path(
            &hp,
            &paint,
            &Stroke {
                width: 4.5,
                line_cap: LineCap::Round,
                ..Stroke::default()
            },
            xform,
            None,
        );
    }

    // Outer glass rim outline
    stroke_poly(pixmap, &poly, cfg.ink, 3.2, xform);

    // Pre-break stress cracks clipped cleanly inside bottle silhouette
    if let BreakPhase::Stress { progress } = phase {
        draw_stress_cracks(
            pixmap, glow_buf, &poly, impact, progress, seed, accent, cfg, xform, glow_xform,
        );
    }
}

/// Renders a pressurized organic vesicle / proto-cell with wobbling double-wall bilayer,
/// internal nucleus/organelles, stress swelling, and native rupture recoil + fluid spray.
#[allow(clippy::too_many_arguments)]
pub fn draw_membrane_orb(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    center: Vec2,
    radius: f32,
    wobble_hz: f32,
    accent: Color,
    break_event: Option<&BreakEvent>,
    real_time: f32,
    ground_y: f32,
    idx: u32,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    let phase = evaluate_break_phase(break_event, real_time);
    let seed = break_event
        .and_then(|b| b.seed)
        .map(|s| s as u32)
        .unwrap_or(9100 + idx * 29);

    let impact_local = break_event.and_then(|b| b.impact_point).unwrap_or([-0.75, -0.25]);
    let rupture_angle = impact_local[1].atan2(impact_local[0]);

    let (swell, strain_pulse, tremor) = match phase {
        BreakPhase::Intact => (1.0, 0.0, Vec2::default()),
        BreakPhase::Stress { progress } => (
            1.0 + progress * 0.18,
            progress,
            stress_tremor(real_time, progress * 0.85, seed),
        ),
        BreakPhase::Broken { dt } => {
            let Some(be) = break_event else {
                return;
            };
            let impact_world = center.add(Vec2::from_angle(rupture_angle).scale(radius * 0.72));
            match be.mode {
                BreakMode::Rupture => {
                    let state = evaluate_rupture(
                        center,
                        radius,
                        rupture_angle,
                        dt,
                        be.shard_count.unwrap_or(20) as usize,
                        be.force.unwrap_or(1.0),
                        be.seed.unwrap_or(seed as u64),
                    );
                    draw_rupture_effects(
                        pixmap,
                        glow_buf,
                        center,
                        radius,
                        rupture_angle,
                        &state,
                        accent,
                        cfg,
                        xform,
                        glow_xform,
                    );
                }
                BreakMode::Shatter => {
                    let ring_poly: Vec<Vec2> = (0..18)
                        .map(|i| {
                            let a = (i as f32 / 18.0) * PI * 2.0;
                            center.add(Vec2::from_angle(a).scale(radius))
                        })
                        .collect();
                    let mut sh = accent;
                    sh.set_alpha(0.55);
                    draw_shattered_polygon(
                        pixmap,
                        glow_buf,
                        &ring_poly,
                        impact_world,
                        dt,
                        be,
                        accent,
                        sh,
                        false,
                        Some(accent),
                        ground_y,
                        accent,
                        cfg,
                        xform,
                        glow_xform,
                    );
                }
            }
            return;
        }
    };

    let c = center.add(tremor);
    let r_base = radius * swell;
    let pts: Vec<Vec2> = (0..32)
        .map(|i| {
            let a = (i as f32 / 32.0) * PI * 2.0;
            let w1 = (a * 3.0 + real_time * wobble_hz * PI * 2.0).sin() * (0.025 + strain_pulse * 0.032);
            let w2 = (a * 5.0 - real_time * wobble_hz * PI * 1.4).cos() * (0.014 + strain_pulse * 0.020);
            // Localized bulge right at rupture tear point during stress
            let ang_diff = (a - rupture_angle).cos().max(0.0);
            let bulge = ang_diff.powi(4) * strain_pulse * 0.16;
            c.add(Vec2::from_angle(a).scale(r_base * (1.0 + w1 + w2 + bulge)))
        })
        .collect();

    // Translucent interior fill
    let mut fill_c = accent;
    fill_c.set_alpha(match cfg.theme {
        Theme::Blueprint => 0.28,
        Theme::KurzgesagtVector => 0.44,
        _ => 0.56,
    });
    fill_poly(pixmap, &pts, fill_c, xform);

    // 2-tone cel shadow crescent inside bottom-right
    let mut sh_c = Color::from_rgba8(20, 16, 36, 68);
    if cfg.theme == Theme::KurzgesagtVector {
        sh_c = Color::from_rgba8(24, 18, 56, 86);
    }
    fill_circle(
        pixmap,
        Vec2::new(c.x + r_base * 0.14, c.y + r_base * 0.16),
        r_base * 0.72,
        sh_c,
        xform,
    );

    // Internal floating nucleus & 3 organelle vesicles
    let nuc_off = Vec2::new(
        (real_time * 1.1 + idx as f32).sin() * r_base * 0.07,
        (real_time * 0.9 + idx as f32).cos() * r_base * 0.06,
    );
    let nuc_c = c.add(nuc_off);
    let mut nuc_col = accent;
    nuc_col.set_alpha(0.88);
    fill_circle(pixmap, nuc_c, r_base * 0.31, cfg.ink, xform);
    fill_circle(pixmap, nuc_c, r_base * 0.27, nuc_col, xform);
    fill_circle(
        pixmap,
        Vec2::new(nuc_c.x - r_base * 0.08, nuc_c.y - r_base * 0.08),
        r_base * 0.09,
        Color::from_rgba8(255, 255, 255, 210),
        xform,
    );
    for o in 0..3u32 {
        let oa = real_time * (0.6 + o as f32 * 0.2) + o as f32 * 2.1;
        let op = c.add(Vec2::from_angle(oa).scale(r_base * 0.56));
        fill_circle(pixmap, op, r_base * 0.095, Color::from_rgba8(255, 250, 232, 185), xform);
    }

    // Double-wall lipid bilayer outline
    stroke_poly(pixmap, &pts, cfg.ink, 9.0 - strain_pulse * 2.4, xform);
    stroke_poly(pixmap, &pts, accent, 5.2 - strain_pulse * 1.5, xform);
    stroke_poly(
        pixmap,
        &pts,
        Color::from_rgba8(255, 252, 240, 200),
        1.8,
        xform,
    );

    if let Some(gb) = glow_buf.as_deref_mut() {
        let mut gc = accent;
        gc.set_alpha(gc.alpha() * (0.48 + strain_pulse * 0.42));
        stroke_poly(gb, &pts, gc, 6.5, glow_xform);
    }

    // Glossy upper-left specular arc
    let mut hi_pb = PathBuilder::new();
    for i in 0..=8 {
        let a = -PI * 0.86 + (i as f32 / 8.0) * 0.72;
        let p = c.add(Vec2::from_angle(a).scale(r_base * 0.76));
        if i == 0 {
            hi_pb.move_to(p.x, p.y);
        } else {
            hi_pb.line_to(p.x, p.y);
        }
    }
    if let Some(hp) = hi_pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(255, 255, 255, 210));
        paint.anti_alias = true;
        pixmap.stroke_path(
            &hp,
            &paint,
            &Stroke {
                width: 4.4,
                line_cap: LineCap::Round,
                ..Stroke::default()
            },
            xform,
            None,
        );
    }

    // Thinning wall tension lines & hot glow around impending rupture site
    if strain_pulse > 0.02 {
        let tear_pt = c.add(Vec2::from_angle(rupture_angle).scale(r_base * 1.06));
        fill_circle(
            pixmap,
            tear_pt,
            8.0 + strain_pulse * 12.0,
            Color::from_rgba8(255, 250, 232, (220.0 * strain_pulse) as u8),
            xform,
        );
        let mut tpb = PathBuilder::new();
        for t in 0..5u32 {
            let ta = rupture_angle + ((t as f32 - 2.0) * 0.34);
            let p0 = c.add(Vec2::from_angle(ta).scale(r_base * 1.12));
            let p1 = c.add(Vec2::from_angle(ta).scale(r_base * (1.20 + strain_pulse * 0.16)));
            tpb.move_to(p0.x, p0.y);
            tpb.line_to(p1.x, p1.y);
        }
        if let Some(tp) = tpb.finish() {
            let mut paint = Paint::default();
            paint.set_color(Color::from_rgba8(255, 244, 198, (235.0 * strain_pulse) as u8));
            paint.anti_alias = true;
            pixmap.stroke_path(
                &tp,
                &paint,
                &Stroke {
                    width: 2.8,
                    line_cap: LineCap::Round,
                    ..Stroke::default()
                },
                xform,
                None,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shatter_shards_are_deterministic_and_bounce_on_ground() {
        let bottle = build_glass_bottle_polygon(Vec2::new(500.0, 740.0), 120.0, 190.0);
        let impact = resolve_impact_world(&bottle, Some([-0.3, -0.1]));
        let s1 = slice_polygon_into_shards(&bottle, impact, 14, 42);
        let s2 = slice_polygon_into_shards(&bottle, impact, 14, 42);
        assert!(s1.len() >= 8, "expected multiple shards, got {}", s1.len());
        assert_eq!(s1.len(), s2.len());
        for (a, b) in s1.iter().zip(s2.iter()) {
            assert_eq!(a.local_verts.len(), b.local_verts.len());
            let sim_a = simulate_shard(a, 0.35, 1.1, 840.0);
            let sim_b = simulate_shard(b, 0.35, 1.1, 840.0);
            assert_eq!(sim_a.center.x, sim_b.center.x);
            assert_eq!(sim_a.center.y, sim_b.center.y);
            // Shards must settle/bounce cleanly above ground_y
            let late = simulate_shard(a, 2.0, 1.1, 840.0);
            assert!(
                late.center.y <= 840.0,
                "shard fell through ground_y: {}",
                late.center.y
            );
        }
    }

    #[test]
    fn rupture_recoil_and_droplets_are_deterministic() {
        let a = evaluate_rupture(Vec2::new(1200.0, 600.0), 100.0, -2.8, 0.28, 20, 1.1, 77);
        let b = evaluate_rupture(Vec2::new(1200.0, 600.0), 100.0, -2.8, 0.28, 20, 1.1, 77);
        assert_eq!(a.droplets.len(), 20);
        assert_eq!(a.flap_points.len(), b.flap_points.len());
        assert_eq!(a.droplets[0].center.x, b.droplets[0].center.x);
        assert_eq!(a.droplets[0].center.y, b.droplets[0].center.y);
        assert!(a.pressure_ring_r > 100.0);
    }

    #[test]
    fn glass_bottle_and_membrane_orb_render_all_phases_without_panic() {
        let cfg = ThemeConfig::for_theme(Theme::KurzgesagtVector);
        let mut pm = Pixmap::new(640, 360).unwrap();
        let mut glow = Pixmap::new(320, 180).unwrap();
        let shatter_ev = BreakEvent {
            mode: BreakMode::Shatter,
            crack_at: 1.0,
            break_at: 1.5,
            impact_point: Some([-0.3, 0.0]),
            shard_count: Some(12),
            force: Some(1.1),
            seed: Some(42),
        };
        let rupture_ev = BreakEvent {
            mode: BreakMode::Rupture,
            crack_at: 1.0,
            break_at: 1.5,
            impact_point: Some([-0.7, -0.2]),
            shard_count: Some(18),
            force: Some(1.1),
            seed: Some(77),
        };
        for t in [0.5f32, 1.25, 1.75] {
            draw_glass_bottle(
                &mut pm,
                Some(&mut glow),
                Vec2::new(200.0, 220.0),
                90.0,
                150.0,
                0.65,
                cfg.cyan,
                Some(&shatter_ev),
                t,
                320.0,
                0,
                &cfg,
                Transform::identity(),
                Transform::from_scale(0.5, 0.5),
            );
            draw_membrane_orb(
                &mut pm,
                Some(&mut glow),
                Vec2::new(450.0, 200.0),
                72.0,
                1.4,
                cfg.amber,
                Some(&rupture_ev),
                t,
                320.0,
                1,
                &cfg,
                Transform::identity(),
                Transform::from_scale(0.5, 0.5),
            );
        }
        assert!(pm.data().iter().any(|&v| v != 0));
    }
}
