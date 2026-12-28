use crate::fracture;
use crate::ink::{boil_hash, ThemeConfig};
use crate::physics::Vec2;
use crate::render::build_pipe_geometry;
use crate::schema::{BioAction, BioAgent, BioKind, BreakMode, ReceptorMode, Theme};
use crate::text::{FontStyle, TextRenderer};
use std::f32::consts::PI;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BioMood {
    Calm,
    Moving,
    Active,
}

#[derive(Debug, Clone)]
pub struct BioEvalState {
    pub pos: Vec2,
    pub rot_rad: f32,
    pub heading: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub mood: BioMood,
    pub crawl_bulge: f32,
    pub engulf_target: Option<(Vec2, f32, f32)>, // (target, reach, progress)
    pub bind_lock: Option<(Vec2, f32)>,         // (target, progress)
    pub degranulate: Option<(Vec2, f32, u32)>,  // (target, progress, count)
    pub divide: Option<(Vec2, f32)>,            // (split_offset, progress)
    pub active_filopodia: f32,
}

struct BioPalette {
    body: Color,
    body_shadow: Color,
    nucleus: Color,
    accent: Color,
    outline: Color,
    hi: Color,
}

/// Resolves semantic color names (`cyan`, `coral`, `emerald`, `#RRGGBB`, etc.) into theme-harmonized RGBA colors.
pub fn resolve_semantic_color(name: &str, cfg: &ThemeConfig) -> Color {
    let key = name.trim().to_ascii_lowercase();
    if let Some(hex) = key.strip_prefix('#') {
        if hex.len() == 6 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&hex[0..2], 16),
                u8::from_str_radix(&hex[2..4], 16),
                u8::from_str_radix(&hex[4..6], 16),
            ) {
                return Color::from_rgba8(r, g, b, 255);
            }
        }
    }
    match key.as_str() {
        "primary" | "ink" => cfg.ink,
        "cyan" => cfg.cyan,
        "amber" | "orange" => cfg.amber,
        "crimson" | "red" => cfg.crimson,
        "teal" => match cfg.theme {
            Theme::KurzgesagtVector => Color::from_rgba8(44, 212, 186, 255),
            Theme::Blueprint => Color::from_rgba8(64, 224, 208, 255),
            Theme::TintedEngraving => Color::from_rgba8(62, 142, 138, 255),
            Theme::Engraving => Color::from_rgba8(68, 128, 124, 255),
            Theme::MangaBw => Color::from_rgba8(140, 140, 146, 255),
        },
        "emerald" | "green" | "lime" => match cfg.theme {
            Theme::KurzgesagtVector => Color::from_rgba8(98, 232, 122, 255),
            Theme::Blueprint => Color::from_rgba8(92, 240, 168, 255),
            Theme::TintedEngraving => Color::from_rgba8(96, 156, 98, 255),
            Theme::Engraving => Color::from_rgba8(88, 134, 82, 255),
            Theme::MangaBw => Color::from_rgba8(118, 118, 124, 255),
        },
        "violet" | "purple" | "indigo" => match cfg.theme {
            Theme::KurzgesagtVector => Color::from_rgba8(152, 118, 255, 255),
            Theme::Blueprint => Color::from_rgba8(168, 142, 255, 255),
            Theme::TintedEngraving => Color::from_rgba8(116, 96, 156, 255),
            Theme::Engraving => Color::from_rgba8(102, 86, 130, 255),
            Theme::MangaBw => Color::from_rgba8(92, 92, 98, 255),
        },
        "coral" | "pink" | "salmon" => match cfg.theme {
            Theme::KurzgesagtVector => Color::from_rgba8(242, 122, 138, 255),
            Theme::Blueprint => Color::from_rgba8(216, 116, 148, 255),
            Theme::TintedEngraving => Color::from_rgba8(196, 122, 112, 255),
            Theme::Engraving => Color::from_rgba8(178, 120, 108, 255),
            Theme::MangaBw => Color::from_rgba8(208, 206, 202, 255),
        },
        "rose" | "vessel" => match cfg.theme {
            Theme::KurzgesagtVector => Color::from_rgba8(186, 48, 86, 255),
            Theme::Blueprint => Color::from_rgba8(164, 58, 92, 255),
            Theme::TintedEngraving => Color::from_rgba8(148, 62, 68, 255),
            Theme::Engraving => Color::from_rgba8(136, 56, 56, 255),
            Theme::MangaBw => Color::from_rgba8(230, 57, 70, 255),
        },
        "gold" | "yellow" => match cfg.theme {
            Theme::KurzgesagtVector => Color::from_rgba8(255, 214, 78, 255),
            Theme::Blueprint => Color::from_rgba8(255, 206, 92, 255),
            Theme::TintedEngraving => Color::from_rgba8(208, 162, 68, 255),
            Theme::Engraving => Color::from_rgba8(182, 140, 62, 255),
            Theme::MangaBw => Color::from_rgba8(192, 190, 184, 255),
        },
        "ivory" | "white" => Color::from_rgba8(246, 244, 236, 255),
        _ => cfg.cyan,
    }
}

fn darken(c: Color, factor: f32) -> Color {
    Color::from_rgba(
        (c.red() * factor).clamp(0.0, 1.0),
        (c.green() * factor).clamp(0.0, 1.0),
        (c.blue() * factor).clamp(0.0, 1.0),
        c.alpha(),
    )
    .unwrap_or(c)
}

fn lighten(c: Color, mix: f32) -> Color {
    Color::from_rgba(
        (c.red() + (1.0 - c.red()) * mix).clamp(0.0, 1.0),
        (c.green() + (1.0 - c.green()) * mix).clamp(0.0, 1.0),
        (c.blue() + (1.0 - c.blue()) * mix).clamp(0.0, 1.0),
        c.alpha(),
    )
    .unwrap_or(c)
}

fn canonical_bio_palette(
    kind: BioKind,
    override_color: Option<&str>,
    cfg: &ThemeConfig,
) -> BioPalette {
    let outline = match cfg.theme {
        Theme::KurzgesagtVector => Color::from_rgba8(22, 18, 48, 255),
        Theme::Blueprint => Color::from_rgba8(216, 240, 255, 255),
        Theme::TintedEngraving => Color::from_rgba8(28, 34, 36, 255),
        Theme::Engraving => cfg.ink,
        Theme::MangaBw => cfg.ink,
    };
    let hi = Color::from_rgba8(255, 253, 246, 225);

    let (mut body, mut nucleus, mut accent) = match kind {
        BioKind::Neutrophil => match cfg.theme {
            Theme::KurzgesagtVector => (
                Color::from_rgba8(228, 238, 255, 255),
                Color::from_rgba8(116, 86, 204, 255),
                Color::from_rgba8(82, 236, 255, 255),
            ),
            Theme::Blueprint => (
                Color::from_rgba8(42, 92, 148, 255),
                Color::from_rgba8(136, 126, 246, 255),
                cfg.cyan,
            ),
            Theme::TintedEngraving => (
                Color::from_rgba8(232, 230, 218, 255),
                Color::from_rgba8(102, 84, 138, 255),
                cfg.cyan,
            ),
            Theme::Engraving => (
                Color::from_rgba8(238, 232, 214, 255),
                Color::from_rgba8(98, 86, 118, 255),
                cfg.cyan,
            ),
            Theme::MangaBw => (
                Color::from_rgba8(244, 242, 236, 255),
                Color::from_rgba8(48, 48, 54, 255),
                cfg.crimson,
            ),
        },
        BioKind::Macrophage => match cfg.theme {
            Theme::KurzgesagtVector => (
                Color::from_rgba8(54, 198, 178, 255),
                Color::from_rgba8(32, 82, 126, 255),
                Color::from_rgba8(132, 248, 226, 255),
            ),
            Theme::Blueprint => (
                Color::from_rgba8(32, 128, 136, 255),
                Color::from_rgba8(20, 56, 98, 255),
                Color::from_rgba8(92, 242, 222, 255),
            ),
            Theme::TintedEngraving => (
                Color::from_rgba8(92, 152, 146, 255),
                Color::from_rgba8(44, 72, 82, 255),
                Color::from_rgba8(196, 228, 218, 255),
            ),
            Theme::Engraving => (
                Color::from_rgba8(178, 196, 182, 255),
                Color::from_rgba8(62, 82, 74, 255),
                cfg.cyan,
            ),
            Theme::MangaBw => (
                Color::from_rgba8(206, 206, 202, 255),
                Color::from_rgba8(34, 34, 40, 255),
                Color::from_rgba8(247, 244, 236, 255),
            ),
        },
        BioKind::Rbc => match cfg.theme {
            Theme::KurzgesagtVector => (
                Color::from_rgba8(232, 68, 86, 255),
                Color::from_rgba8(168, 34, 52, 255),
                Color::from_rgba8(255, 136, 146, 255),
            ),
            Theme::Blueprint => (
                Color::from_rgba8(198, 66, 88, 255),
                Color::from_rgba8(116, 30, 48, 255),
                cfg.crimson,
            ),
            Theme::TintedEngraving => (
                Color::from_rgba8(184, 68, 68, 255),
                Color::from_rgba8(122, 38, 42, 255),
                Color::from_rgba8(224, 128, 118, 255),
            ),
            Theme::Engraving => (
                Color::from_rgba8(176, 66, 56, 255),
                Color::from_rgba8(112, 36, 32, 255),
                cfg.crimson,
            ),
            Theme::MangaBw => (
                Color::from_rgba8(230, 57, 70, 255),
                Color::from_rgba8(92, 18, 26, 255),
                Color::from_rgba8(255, 248, 246, 255),
            ),
        },
        BioKind::Platelet => match cfg.theme {
            Theme::KurzgesagtVector => (
                Color::from_rgba8(255, 206, 92, 255),
                Color::from_rgba8(204, 128, 32, 255),
                Color::from_rgba8(255, 240, 168, 255),
            ),
            Theme::Blueprint => (
                Color::from_rgba8(236, 182, 72, 255),
                Color::from_rgba8(164, 108, 28, 255),
                cfg.amber,
            ),
            Theme::TintedEngraving => (
                Color::from_rgba8(224, 184, 110, 255),
                Color::from_rgba8(164, 118, 52, 255),
                cfg.amber,
            ),
            Theme::Engraving => (
                Color::from_rgba8(218, 182, 116, 255),
                Color::from_rgba8(148, 106, 48, 255),
                cfg.amber,
            ),
            Theme::MangaBw => (
                Color::from_rgba8(224, 222, 216, 255),
                Color::from_rgba8(112, 112, 118, 255),
                cfg.ink,
            ),
        },
        BioKind::Lymphocyte => match cfg.theme {
            Theme::KurzgesagtVector => (
                Color::from_rgba8(126, 212, 255, 255),
                Color::from_rgba8(58, 72, 178, 255),
                Color::from_rgba8(176, 232, 255, 255),
            ),
            Theme::Blueprint => (
                Color::from_rgba8(82, 172, 232, 255),
                Color::from_rgba8(44, 62, 146, 255),
                cfg.cyan,
            ),
            Theme::TintedEngraving => (
                Color::from_rgba8(138, 178, 204, 255),
                Color::from_rgba8(62, 76, 118, 255),
                cfg.cyan,
            ),
            Theme::Engraving => (
                Color::from_rgba8(192, 206, 212, 255),
                Color::from_rgba8(72, 84, 112, 255),
                cfg.cyan,
            ),
            Theme::MangaBw => (
                Color::from_rgba8(186, 186, 190, 255),
                Color::from_rgba8(28, 28, 34, 255),
                Color::from_rgba8(247, 244, 236, 255),
            ),
        },
        BioKind::Antibody => match cfg.theme {
            Theme::KurzgesagtVector => (
                Color::from_rgba8(96, 240, 255, 255),
                Color::from_rgba8(32, 138, 186, 255),
                Color::from_rgba8(255, 224, 96, 255),
            ),
            Theme::Blueprint => (cfg.cyan, Color::from_rgba8(28, 102, 152, 255), cfg.amber),
            Theme::TintedEngraving => (
                Color::from_rgba8(72, 166, 178, 255),
                Color::from_rgba8(36, 98, 112, 255),
                cfg.amber,
            ),
            Theme::Engraving => (
                Color::from_rgba8(62, 128, 138, 255),
                Color::from_rgba8(38, 78, 86, 255),
                cfg.amber,
            ),
            Theme::MangaBw => (
                Color::from_rgba8(247, 244, 236, 255),
                Color::from_rgba8(64, 64, 70, 255),
                cfg.crimson,
            ),
        },
        BioKind::Bacterium => match cfg.theme {
            Theme::KurzgesagtVector => (
                Color::from_rgba8(122, 232, 92, 255),
                Color::from_rgba8(54, 132, 48, 255),
                Color::from_rgba8(212, 255, 132, 255),
            ),
            Theme::Blueprint => (
                Color::from_rgba8(98, 224, 122, 255),
                Color::from_rgba8(34, 108, 62, 255),
                Color::from_rgba8(178, 255, 168, 255),
            ),
            Theme::TintedEngraving => (
                Color::from_rgba8(126, 174, 98, 255),
                Color::from_rgba8(64, 98, 52, 255),
                Color::from_rgba8(212, 232, 148, 255),
            ),
            Theme::Engraving => (
                Color::from_rgba8(146, 172, 106, 255),
                Color::from_rgba8(74, 94, 52, 255),
                cfg.amber,
            ),
            Theme::MangaBw => (
                Color::from_rgba8(126, 126, 132, 255),
                Color::from_rgba8(36, 36, 42, 255),
                Color::from_rgba8(247, 244, 236, 255),
            ),
        },
        BioKind::Virus => match cfg.theme {
            Theme::KurzgesagtVector => (
                Color::from_rgba8(255, 76, 134, 255),
                Color::from_rgba8(152, 32, 82, 255),
                Color::from_rgba8(255, 186, 82, 255),
            ),
            Theme::Blueprint => (
                Color::from_rgba8(255, 92, 140, 255),
                Color::from_rgba8(126, 32, 68, 255),
                cfg.amber,
            ),
            Theme::TintedEngraving => (
                Color::from_rgba8(186, 66, 92, 255),
                Color::from_rgba8(108, 32, 52, 255),
                cfg.amber,
            ),
            Theme::Engraving => (
                Color::from_rgba8(172, 56, 66, 255),
                Color::from_rgba8(98, 28, 34, 255),
                cfg.amber,
            ),
            Theme::MangaBw => (
                Color::from_rgba8(44, 44, 50, 255),
                Color::from_rgba8(14, 14, 18, 255),
                cfg.crimson,
            ),
        },
    };

    if let Some(ov) = override_color {
        let resolved = resolve_semantic_color(ov, cfg);
        body = resolved;
        nucleus = darken(resolved, 0.56);
        accent = lighten(resolved, 0.35);
    }

    let body_shadow = darken(body, 0.72);
    BioPalette {
        body,
        body_shadow,
        nucleus,
        accent,
        outline,
        hi,
    }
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

fn stroke_circle(
    pixmap: &mut Pixmap,
    center: Vec2,
    r: f32,
    color: Color,
    width: f32,
    xform: Transform,
) {
    if let Some(c) = PathBuilder::from_circle(center.x, center.y, r.max(0.5)) {
        let mut p = Paint::default();
        p.set_color(color);
        p.anti_alias = true;
        let st = Stroke {
            width,
            ..Stroke::default()
        };
        pixmap.stroke_path(&c, &p, &st, xform, None);
    }
}

fn stroke_line(
    pixmap: &mut Pixmap,
    a: Vec2,
    b: Vec2,
    color: Color,
    width: f32,
    xform: Transform,
) {
    let mut pb = PathBuilder::new();
    pb.move_to(a.x, a.y);
    pb.line_to(b.x, b.y);
    if let Some(p) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let st = Stroke {
            width,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&p, &paint, &st, xform, None);
    }
}

fn sample_polyline(pts: &[Vec2], lens: &[f32], mut dist: f32) -> (Vec2, Vec2) {
    let Some((&last, _)) = pts.split_last() else {
        return (Vec2::default(), Vec2::new(1.0, 0.0));
    };
    if pts.len() < 2 || lens.is_empty() {
        return (last, Vec2::new(1.0, 0.0));
    }
    for (i, &l) in lens.iter().enumerate() {
        if dist <= l || i == lens.len() - 1 {
            let u = (dist / l.max(1e-4)).clamp(0.0, 1.0);
            let tang = pts[i + 1].sub(pts[i]).norm();
            return (pts[i].lerp(pts[i + 1], u), tang);
        }
        dist -= l;
    }
    let prev = pts[pts.len().saturating_sub(2)];
    (last, last.sub(prev).norm())
}

/// Computes segment lengths and total arc length for a polyline.
pub fn polyline_lengths(pts: &[Vec2]) -> (Vec<f32>, f32) {
    let mut lens = Vec::with_capacity(pts.len().saturating_sub(1));
    let mut total = 0.0f32;
    for w in pts.windows(2) {
        let l = w[1].sub(w[0]).len();
        lens.push(l);
        total += l;
    }
    (lens, total)
}

/// Returns the arc-length distance along `pts` of the point closest to `p`.
pub fn project_arc_length(pts: &[[f32; 2]], p: [f32; 2]) -> f32 {
    if pts.len() < 2 {
        return 0.0;
    }
    let target = Vec2::from_arr(p);
    let mut best_dist_sq = f32::INFINITY;
    let mut best_s = 0.0f32;
    let mut acc_s = 0.0f32;
    for w in pts.windows(2) {
        let a = Vec2::from_arr(w[0]);
        let b = Vec2::from_arr(w[1]);
        let ab = b.sub(a);
        let seg_len_sq = ab.len_sq();
        let seg_len = seg_len_sq.sqrt();
        let u = if seg_len_sq > 1e-6 {
            let ap = target.sub(a);
            ((ap.x * ab.x + ap.y * ab.y) / seg_len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let proj = a.lerp(b, u);
        let d_sq = target.sub(proj).len_sq();
        if d_sq < best_dist_sq {
            best_dist_sq = d_sq;
            best_s = acc_s + u * seg_len;
        }
        acc_s += seg_len;
    }
    best_s
}

/// Samples position and unit tangent along a polyline flow path.
/// When `wrap` is true, loops seamlessly along the spline with optional `start_s` offset and `speed` (px/s).
pub fn flow_sample(
    points: &[[f32; 2]],
    t_rel: f32,
    dur: f32,
    wrap: bool,
    start_s: Option<f32>,
    speed: Option<f32>,
) -> (Vec2, Vec2) {
    if points.is_empty() {
        return (Vec2::default(), Vec2::new(1.0, 0.0));
    }
    let pts: Vec<Vec2> = points.iter().map(|p| Vec2::from_arr(*p)).collect();
    if pts.len() < 2 {
        return (pts[0], Vec2::new(1.0, 0.0));
    }
    let (lens, total) = polyline_lengths(&pts);
    if total <= 1e-4 {
        return (pts[0], Vec2::new(1.0, 0.0));
    }
    let s = if wrap {
        let spd = speed.unwrap_or_else(|| total / dur.max(1e-4));
        (start_s.unwrap_or(0.0) + spd * t_rel).rem_euclid(total)
    } else {
        (t_rel / dur.max(1e-4)).clamp(0.0, 1.0) * total
    };
    sample_polyline(&pts, &lens, s)
}

fn smoothstep(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Evaluates a `BioAgent`'s deterministic state as a pure function of scene time `t`.
pub fn evaluate_bio_state(agent: &BioAgent, t: f32) -> BioEvalState {
    let mut anchor = Vec2::from_arr(agent.pos);
    let mut pos = anchor;
    let mut rot_rad = 0.0f32;
    let mut heading = 0.0f32;
    let mut scale_x = 1.0f32;
    let mut scale_y = 1.0f32;
    let mut mood = BioMood::Calm;
    let mut crawl_bulge = 0.0f32;
    let mut engulf_target = None;
    let mut bind_lock = None;
    let mut degranulate = None;
    let mut divide = None;
    let mut divide_done: Option<Vec2> = None;
    let mut active = false;
    let mut active_filopodia = 0.2f32;
    let mut is_bound = false;

    for act in &agent.actions {
        let (ts, te) = act.time_window();
        if t < ts {
            break;
        }
        let dur = (te - ts).max(1e-4);
        let u = ((t - ts) / dur).clamp(0.0, 1.0);

        if t <= te {
            active = true;
            match act {
                BioAction::Idle { .. } => {
                    mood = BioMood::Calm;
                    let breath = (t * 2.8 + (agent.seed % 17) as f32).sin() * 0.03;
                    scale_x = 1.0 + breath;
                    scale_y = 1.0 - breath * 0.8;
                }
                BioAction::CrawlTo { to, wobble, .. } => {
                    mood = BioMood::Moving;
                    let dst = Vec2::from_arr(*to);
                    let e = smoothstep(u);
                    let diff = dst.sub(anchor);
                    heading = diff.y.atan2(diff.x);
                    pos = anchor.lerp(dst, e);
                    let wob = if *wobble > 0.0 { *wobble } else { 0.7 };
                    let pulse = (u * PI * 4.0).sin() * 0.08 * wob;
                    scale_x = 1.08 + pulse;
                    scale_y = 0.94 - pulse * 0.7;
                    crawl_bulge = 0.24 * wob * (0.5 + 0.5 * (u * PI * 6.0).sin());
                    active_filopodia = 0.65;
                }
                BioAction::FlowAlong {
                    points,
                    spin_deg_s,
                    wrap,
                    start_s,
                    speed,
                    ..
                } => {
                    mood = BioMood::Moving;
                    if points.len() >= 2 {
                        let (p, tang) = flow_sample(points, t - ts, dur, *wrap, *start_s, *speed);
                        let bob = (t * 3.4 + (agent.seed % 13) as f32).sin() * 4.5;
                        pos = p.add(tang.perp().scale(bob));
                        heading = tang.y.atan2(tang.x);
                        rot_rad = (t - ts) * spin_deg_s.to_radians();
                    }
                }
                BioAction::Engulf { target, reach, .. } => {
                    mood = BioMood::Active;
                    let tgt = Vec2::from_arr(*target);
                    let dir = tgt.sub(anchor);
                    heading = dir.y.atan2(dir.x);
                    let r = if *reach > 0.0 { *reach } else { agent.radius * 1.1 };
                    let approach = smoothstep((u * 1.25).min(1.0));
                    pos = anchor.lerp(tgt, approach * 0.36);
                    engulf_target = Some((tgt, r, u));
                    active_filopodia = 0.9;
                }
                BioAction::Bind { target, .. } => {
                    mood = BioMood::Active;
                    let tgt = Vec2::from_arr(*target);
                    let diff = tgt.sub(anchor);
                    let dist = diff.len().max(1.0);
                    heading = diff.y.atan2(diff.x);
                    rot_rad = heading - PI * 0.5;
                    let dock_dist = (dist - agent.radius * 1.15).max(0.0);
                    let e = smoothstep((u * 1.8).min(1.0));
                    pos = anchor.add(diff.scale(e * dock_dist / dist));
                    bind_lock = Some((tgt, u));
                    active_filopodia = 1.0;
                    is_bound = true;
                }
                BioAction::Degranulate { target, count, .. } => {
                    mood = BioMood::Active;
                    let tgt = Vec2::from_arr(*target);
                    let diff = tgt.sub(anchor);
                    heading = diff.y.atan2(diff.x);
                    let n = if *count > 0 { *count } else { 14 };
                    degranulate = Some((tgt, u, n));
                    let recoil = (u * PI * 4.0).sin().max(0.0) * 0.06;
                    scale_x = 1.0 + recoil;
                    scale_y = 1.0 - recoil * 0.6;
                }
                BioAction::Divide { split_offset, .. } => {
                    mood = BioMood::Active;
                    let off = Vec2::from_arr(*split_offset);
                    divide = Some((off, u));
                    heading = off.y.atan2(off.x);
                }
            }
            break;
        } else {
            // Carry anchor, orientation, and division state forward across completed actions
            match act {
                BioAction::CrawlTo { to, .. } => {
                    let dst = Vec2::from_arr(*to);
                    let diff = dst.sub(anchor);
                    if diff.len_sq() > 1e-4 {
                        heading = diff.y.atan2(diff.x);
                    }
                    anchor = dst;
                    pos = anchor;
                    is_bound = false;
                }
                BioAction::FlowAlong {
                    points,
                    spin_deg_s,
                    wrap,
                    start_s,
                    speed,
                    ..
                } => {
                    if *wrap && points.len() >= 2 {
                        let (p, tang) = flow_sample(points, dur, dur, true, *start_s, *speed);
                        anchor = p;
                        pos = anchor;
                        heading = tang.y.atan2(tang.x);
                        rot_rad = dur * spin_deg_s.to_radians();
                    } else if let Some(last) = points.last() {
                        anchor = Vec2::from_arr(*last);
                        pos = anchor;
                    }
                    is_bound = false;
                }
                BioAction::Bind { target, .. } => {
                    let tgt = Vec2::from_arr(*target);
                    let diff = tgt.sub(anchor);
                    let dist = diff.len().max(1.0);
                    heading = diff.y.atan2(diff.x);
                    let dock_dist = (dist - agent.radius * 1.15).max(0.0);
                    anchor = anchor.add(diff.scale(dock_dist / dist));
                    pos = anchor;
                    rot_rad = heading - PI * 0.5;
                    active_filopodia = 0.85;
                    is_bound = true;
                }
                BioAction::Engulf { target, .. } => {
                    let tgt = Vec2::from_arr(*target);
                    let diff = tgt.sub(anchor);
                    if diff.len_sq() > 1e-4 {
                        heading = diff.y.atan2(diff.x);
                    }
                    anchor = anchor.lerp(tgt, 0.36);
                    pos = anchor;
                }
                BioAction::Divide { split_offset, .. } => {
                    let off = Vec2::from_arr(*split_offset);
                    divide_done = Some(off);
                    heading = off.y.atan2(off.x);
                    pos = anchor;
                }
                _ => {
                    pos = anchor;
                }
            }
        }
    }

    if divide.is_none() {
        if let Some(off) = divide_done {
            divide = Some((off, 1.0));
        }
    }
    if !active {
        let breath = (t * 2.8 + (agent.seed % 17) as f32).sin() * 0.03;
        scale_x = 1.0 + breath;
        scale_y = 1.0 - breath * 0.8;
    }

    // Subtle deterministic FBM Brownian thermal drift for floating Virus & unbound Antibody.
    let drift_amp = match agent.kind {
        BioKind::Virus => 5.5,
        BioKind::Antibody if !is_bound => 4.5,
        _ => 0.0,
    };
    if drift_amp > 0.0 {
        let s = agent.seed.wrapping_add(0xB100_0001);
        pos.x += crate::noise::fbm_1d(t * 1.15, 3, s) * drift_amp;
        pos.y += crate::noise::fbm_1d(t * 1.05 + 41.7, 3, s ^ 0x55AA_33CC) * drift_amp;
    }

    BioEvalState {
        pos,
        rot_rad,
        heading,
        scale_x,
        scale_y,
        mood,
        crawl_bulge,
        engulf_target,
        bind_lock,
        degranulate,
        divide,
        active_filopodia,
    }
}

fn amoeboid_poly(
    center: Vec2,
    rx: f32,
    ry: f32,
    lobes: f32,
    amp: f32,
    heading: f32,
    bulge: f32,
    t: f32,
    seed: u32,
) -> Vec<Vec2> {
    const N: usize = 40;
    let freq = (lobes * 0.32).clamp(1.2, 2.4);
    (0..N)
        .map(|i| {
            let a = (i as f32 / N as f32) * PI * 2.0;
            // Periodic around (cos a, sin a) so there is zero seam at a = 0 / 2*PI.
            let nx = a.cos() * freq + t * 0.42;
            let ny = a.sin() * freq + t * 0.34;
            let w = crate::noise::fbm_2d(nx, ny, 3, seed as u64) * (amp * 1.65);
            let fwd = (a - heading).cos().max(0.0).powi(3) * bulge;
            let scale = (1.0 + w + fwd).max(0.55);
            Vec2::new(
                center.x + a.cos() * rx * scale,
                center.y + a.sin() * ry * scale,
            )
        })
        .collect()
}

fn draw_bio_eyes(
    pixmap: &mut Pixmap,
    center: Vec2,
    radius: f32,
    heading: f32,
    mood: BioMood,
    pal: &BioPalette,
    dark_body: bool,
    xform: Transform,
) {
    let look = Vec2::from_angle(heading).scale(radius * 0.14);
    let base = Vec2::new(center.x + look.x * 0.5, center.y - radius * 0.08 + look.y * 0.35);
    let sep = radius * 0.24;
    let eye_r = (radius * 0.14).clamp(3.0, 9.0);
    let sclera = if dark_body {
        Color::from_rgba8(248, 251, 255, 255)
    } else {
        Color::from_rgba8(24, 22, 34, 255)
    };
    let pupil = if dark_body {
        Color::from_rgba8(22, 20, 38, 255)
    } else {
        Color::from_rgba8(255, 255, 255, 255)
    };

    for side in [-1.0f32, 1.0f32] {
        let ep = Vec2::new(base.x + side * sep, base.y);
        fill_circle(pixmap, ep, eye_r, sclera, xform);
        let p_off = Vec2::from_angle(heading).scale(eye_r * 0.22);
        if dark_body {
            fill_circle(pixmap, ep.add(p_off), eye_r * 0.52, pupil, xform);
            fill_circle(
                pixmap,
                Vec2::new(ep.x - eye_r * 0.22, ep.y - eye_r * 0.24),
                eye_r * 0.25,
                pal.hi,
                xform,
            );
        } else {
            fill_circle(
                pixmap,
                Vec2::new(ep.x - eye_r * 0.24, ep.y - eye_r * 0.26),
                eye_r * 0.34,
                pupil,
                xform,
            );
        }

        // Mood-reactive eyebrows
        let tilt = match mood {
            BioMood::Calm => 0.0,
            BioMood::Moving => 0.22,
            BioMood::Active => 0.48,
        };
        let by = ep.y - eye_r * 1.45;
        let bl = Vec2::new(ep.x - eye_r * 0.95, by - side * tilt * eye_r * 0.8);
        let br = Vec2::new(ep.x + eye_r * 0.95, by + side * tilt * eye_r * 0.8);
        stroke_line(pixmap, bl, br, pal.outline, (radius * 0.06).clamp(1.6, 3.0), xform);
    }
}

fn is_dark_color(c: Color) -> bool {
    (0.299 * c.red() + 0.587 * c.green() + 0.114 * c.blue()) < 0.48
}

/// Renders one `BioAgent` instance (supports `Divide`, `BreakEvent::Rupture`, expressive eyes,
/// and all 8 canonical `BioKind`s) with zero `Mask` allocations.
#[allow(clippy::too_many_arguments)]
pub fn draw_bio_agent(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    agent: &BioAgent,
    idx: u32,
    real_time: f32,
    ground_y: f32,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    let pal = canonical_bio_palette(agent.kind, agent.color.as_deref(), cfg);
    let state = evaluate_bio_state(agent, real_time);
    let seed = (agent.seed as u32).wrapping_add(idx.wrapping_mul(131)).wrapping_add(4001);

    // Check Part 5 rupture / shatter break_event integration
    let phase = fracture::evaluate_break_phase(agent.break_event.as_ref(), real_time);
    let (swell, tremor) = match phase {
        fracture::BreakPhase::Intact => (1.0f32, Vec2::default()),
        fracture::BreakPhase::Stress { progress } => (
            1.0 + progress * 0.18,
            fracture::stress_tremor(real_time, progress * 0.85, seed),
        ),
        fracture::BreakPhase::Broken { dt } => {
            let Some(be) = agent.break_event.as_ref() else {
                return;
            };
            let impact_local = be.impact_point.unwrap_or([-0.6, -0.25]);
            let rup_ang = impact_local[1].atan2(impact_local[0]);
            let force = be.force.unwrap_or(1.0);
            let drops = be.shard_count.unwrap_or(18) as usize;
            let bseed = be.seed.unwrap_or(seed as u64);
            if be.mode == BreakMode::Rupture {
                let rstate = fracture::evaluate_rupture(
                    state.pos,
                    agent.radius,
                    rup_ang,
                    dt,
                    drops,
                    force,
                    bseed,
                );
                fracture::draw_rupture_effects(
                    pixmap,
                    glow_buf,
                    state.pos,
                    agent.radius,
                    rup_ang,
                    &rstate,
                    pal.body,
                    cfg,
                    xform,
                    glow_xform,
                );
            } else {
                let ring: Vec<Vec2> = (0..14)
                    .map(|i| {
                        let a = (i as f32 / 14.0) * PI * 2.0;
                        state.pos.add(Vec2::from_angle(a).scale(agent.radius))
                    })
                    .collect();
                let impact_w = state.pos.add(Vec2::from_angle(rup_ang).scale(agent.radius * 0.6));
                fracture::draw_shattered_polygon(
                    pixmap,
                    glow_buf,
                    &ring,
                    impact_w,
                    dt,
                    be,
                    pal.body,
                    pal.body_shadow,
                    false,
                    Some(pal.body),
                    ground_y,
                    pal.accent,
                    cfg,
                    xform,
                    glow_xform,
                );
            }
            return;
        }
    };

    // Action overlay: Bind lock-on ring behind target docking
    if let Some((tgt, u)) = state.bind_lock {
        let pulse = 0.72 + 0.28 * (u * PI * 4.0).sin();
        let rr = agent.radius * (0.95 + 0.35 * (1.0 - u));
        let mut rc = pal.accent;
        rc.set_alpha(0.75 * pulse);
        stroke_circle(pixmap, tgt, rr, rc, 2.8, xform);
        if let Some(gb) = glow_buf.as_deref_mut() {
            stroke_circle(gb, tgt, rr, rc, 4.4, glow_xform);
        }
    }

    // Action overlay: Divide splits into two elongating -> pinching -> separated daughter cells
    if let Some((split_off, u)) = state.divide {
        let center = state.pos.add(tremor);
        let r = agent.radius * swell;
        if u < 0.40 {
            let stretch = 1.0 + (u / 0.40) * 0.52;
            draw_single_bio_body(
                pixmap,
                glow_buf.as_deref_mut(),
                agent.kind,
                center,
                r * stretch,
                r / stretch.sqrt(),
                &state,
                &pal,
                agent.expressive,
                real_time,
                seed,
                cfg,
                xform,
                glow_xform,
            );
        } else {
            let sep_u = smoothstep((u - 0.40) / 0.60);
            let half = split_off.scale(0.5 * sep_u);
            let (c1, c2) = if u >= 1.0 {
                let d1 = Vec2::new(
                    (real_time * 1.3 + seed as f32 * 0.1).sin() * 2.5,
                    (real_time * 1.1).cos() * 2.0,
                );
                let d2 = Vec2::new(
                    (real_time * 1.3 + seed as f32 * 0.1 + 2.1).sin() * 2.5,
                    (real_time * 1.1 + 1.7).cos() * 2.0,
                );
                (center.sub(half).sub(d1), center.add(half).add(d2))
            } else {
                (center.sub(half), center.add(half))
            };
            let dr = r * (0.96 - 0.14 * sep_u);
            // Pinching cytoplasm bridge while separating
            if u < 0.74 {
                let bridge_w = dr * (0.78 * (1.0 - (u - 0.40) / 0.34)).max(3.0);
                stroke_line(pixmap, c1, c2, pal.outline, bridge_w + 5.0, xform);
                stroke_line(pixmap, c1, c2, pal.body, bridge_w, xform);
            }
            draw_single_bio_body(
                pixmap,
                glow_buf.as_deref_mut(),
                agent.kind,
                c1,
                dr,
                dr,
                &state,
                &pal,
                agent.expressive,
                real_time,
                seed + 7,
                cfg,
                xform,
                glow_xform,
            );
            draw_single_bio_body(
                pixmap,
                glow_buf.as_deref_mut(),
                agent.kind,
                c2,
                dr,
                dr,
                &state,
                &pal,
                agent.expressive,
                real_time,
                seed + 19,
                cfg,
                xform,
                glow_xform,
            );
        }
        return;
    }

    let c = state.pos.add(tremor);
    let rx = agent.radius * state.scale_x * swell;
    let ry = agent.radius * state.scale_y * swell;

    // Action overlay: Engulf twin curved pseudopod arms wrapping target
    if let Some((tgt, reach, u)) = state.engulf_target {
        let dir = tgt.sub(c).norm();
        let perp = dir.perp();
        let cup_e = smoothstep((u * 1.4).min(1.0));
        let arm_reach = reach * cup_e;
        let close = (u - 0.45).max(0.0) / 0.55;
        let spread = agent.radius * (0.95 - close * 0.42);
        for side in [-1.0f32, 1.0f32] {
            let base = c.add(perp.scale(side * agent.radius * 0.56));
            let elbow = c
                .add(dir.scale(arm_reach * 0.68))
                .add(perp.scale(side * (agent.radius * 0.85)));
            let tip = c
                .add(dir.scale(arm_reach * 1.25))
                .add(perp.scale(side * spread * 0.48));
            let mut ap = PathBuilder::new();
            ap.move_to(base.x, base.y);
            ap.quad_to(elbow.x, elbow.y, tip.x, tip.y);
            if let Some(path) = ap.finish() {
                let mut op = Paint::default();
                op.set_color(pal.outline);
                op.anti_alias = true;
                pixmap.stroke_path(
                    &path,
                    &op,
                    &Stroke {
                        width: agent.radius * 0.44 + 5.6,
                        line_cap: LineCap::Round,
                        ..Stroke::default()
                    },
                    xform,
                    None,
                );
                let mut bp = Paint::default();
                bp.set_color(pal.body);
                bp.anti_alias = true;
                pixmap.stroke_path(
                    &path,
                    &bp,
                    &Stroke {
                        width: agent.radius * 0.44,
                        line_cap: LineCap::Round,
                        ..Stroke::default()
                    },
                    xform,
                    None,
                );
            }
        }
    }

    draw_single_bio_body(
        pixmap,
        glow_buf.as_deref_mut(),
        agent.kind,
        c,
        rx,
        ry,
        &state,
        &pal,
        agent.expressive,
        real_time,
        seed,
        cfg,
        xform,
        glow_xform,
    );

    // Action overlay: Degranulate directional antimicrobial granule spray
    if let Some((tgt, u, count)) = state.degranulate {
        let dir = tgt.sub(c).norm();
        let base_ang = dir.y.atan2(dir.x);
        let dist_max = tgt.sub(c).len().max(agent.radius * 2.0);
        for i in 0..count {
            let phase = (u * 1.65 + (i as f32 / count.max(1) as f32) * 0.45).fract();
            let ang = base_ang + boil_hash(seed + 55, i, 0) * 0.48;
            let spd = 0.55 + (boil_hash(seed + 61, i, 0) * 0.5 + 0.5) * 0.65;
            let p_base = c.add(Vec2::from_angle(ang).scale(agent.radius * 0.72 + phase * dist_max * spd));
            let [cx, cy] = crate::noise::curl_2d(
                p_base.x * 0.015 + real_time * 1.2,
                p_base.y * 0.015,
                (seed as u64) ^ (i as u64 * 31),
            );
            let p = Vec2::new(p_base.x + cx * 14.0 * phase, p_base.y + cy * 14.0 * phase);
            let gr = (3.5 + (boil_hash(seed + 67, i, 0) * 0.5 + 0.5) * 4.5) * (1.0 - phase * 0.45);
            let mut gc = pal.accent;
            gc.set_alpha((1.0 - phase * 0.85).clamp(0.1, 1.0));
            fill_circle(pixmap, p, gr + 1.2, pal.outline, xform);
            fill_circle(pixmap, p, gr, gc, xform);
            if let Some(gb) = glow_buf.as_deref_mut() {
                fill_circle(gb, p, gr * 1.75, gc, glow_xform);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_single_bio_body(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    kind: BioKind,
    center: Vec2,
    rx: f32,
    ry: f32,
    state: &BioEvalState,
    pal: &BioPalette,
    expressive: bool,
    real_time: f32,
    seed: u32,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    let r = rx.min(ry);
    let out_w = (r * 0.085).clamp(2.2, 4.0);

    match kind {
        BioKind::Neutrophil => {
            let poly = amoeboid_poly(
                center,
                rx,
                ry,
                5.0,
                0.08,
                state.heading,
                state.crawl_bulge,
                real_time,
                seed,
            );
            fill_poly(pixmap, &poly, pal.body, xform);
            fill_circle(
                pixmap,
                Vec2::new(center.x + rx * 0.14, center.y + ry * 0.16),
                r * 0.72,
                Color::from_rgba(
                    pal.body_shadow.red(),
                    pal.body_shadow.green(),
                    pal.body_shadow.blue(),
                    0.35,
                )
                .unwrap_or(pal.body_shadow),
                xform,
            );
            // Multi-lobed (3-4 lobe) nucleus linked by thin chromatin bridges
            let lobe_offsets = [
                Vec2::new(-r * 0.34, -r * 0.18),
                Vec2::new(-r * 0.02, r * 0.30),
                Vec2::new(r * 0.34, -r * 0.12),
                Vec2::new(r * 0.04, -r * 0.34),
            ];
            let lobe_r = r * 0.23;
            for w in lobe_offsets.windows(2) {
                stroke_line(
                    pixmap,
                    center.add(w[0]),
                    center.add(w[1]),
                    pal.nucleus,
                    (r * 0.10).max(2.5),
                    xform,
                );
            }
            for &off in &lobe_offsets {
                fill_circle(pixmap, center.add(off), lobe_r, pal.nucleus, xform);
            }
            // Cytoplasmic granules
            for g in 0..8u32 {
                let ga = g as f32 * 0.8 + (seed % 7) as f32;
                let gd = r * (0.48 + (boil_hash(seed, g, 0) * 0.5 + 0.5) * 0.24);
                let gp = center.add(Vec2::from_angle(ga).scale(gd));
                fill_circle(pixmap, gp, (r * 0.055).max(1.8), pal.nucleus, xform);
            }
            stroke_poly(pixmap, &poly, pal.outline, out_w, xform);
            if expressive {
                draw_bio_eyes(
                    pixmap,
                    center,
                    r,
                    state.heading,
                    state.mood,
                    pal,
                    is_dark_color(pal.body),
                    xform,
                );
            }
        }
        BioKind::Macrophage => {
            let poly = amoeboid_poly(
                center,
                rx,
                ry,
                6.0,
                0.13,
                state.heading,
                state.crawl_bulge,
                real_time * 0.85,
                seed,
            );
            fill_poly(pixmap, &poly, pal.body, xform);
            // Soft bottom-right shadow lobe
            fill_circle(
                pixmap,
                Vec2::new(center.x + rx * 0.16, center.y + ry * 0.18),
                r * 0.72,
                Color::from_rgba(
                    pal.body_shadow.red(),
                    pal.body_shadow.green(),
                    pal.body_shadow.blue(),
                    0.42,
                )
                .unwrap_or(pal.body_shadow),
                xform,
            );
            // Kidney-bean nucleus
            let nc = Vec2::new(center.x - r * 0.22, center.y + r * 0.14);
            fill_circle(pixmap, nc, r * 0.28, pal.nucleus, xform);
            fill_circle(
                pixmap,
                Vec2::new(nc.x + r * 0.26, nc.y - r * 0.14),
                r * 0.24,
                pal.nucleus,
                xform,
            );
            fill_circle(
                pixmap,
                Vec2::new(nc.x + r * 0.02, nc.y - r * 0.22),
                r * 0.14,
                pal.body,
                xform,
            );
            // Phagosome vacuoles
            for (vx, vy, vr) in [(0.34, 0.28, 0.12), (-0.38, -0.28, 0.09)] {
                fill_circle(
                    pixmap,
                    Vec2::new(center.x + r * vx, center.y + r * vy),
                    r * vr,
                    pal.accent,
                    xform,
                );
            }
            stroke_poly(pixmap, &poly, pal.outline, out_w, xform);
            if expressive {
                draw_bio_eyes(
                    pixmap,
                    center,
                    r,
                    state.heading,
                    state.mood,
                    pal,
                    is_dark_color(pal.body),
                    xform,
                );
            }
        }
        BioKind::Rbc => {
            let cs = state.rot_rad.cos();
            let sn = state.rot_rad.sin();
            let rot = |lx: f32, ly: f32| {
                Vec2::new(center.x + lx * cs - ly * sn, center.y + lx * sn + ly * cs)
            };
            let outer: Vec<Vec2> = (0..28)
                .map(|i| {
                    let a = (i as f32 / 28.0) * PI * 2.0;
                    rot(a.cos() * rx, a.sin() * ry * 0.72)
                })
                .collect();
            fill_poly(pixmap, &outer, pal.body, xform);
            // Central biconcave pallor depression
            let inner: Vec<Vec2> = (0..20)
                .map(|i| {
                    let a = (i as f32 / 20.0) * PI * 2.0;
                    rot(a.cos() * rx * 0.52, a.sin() * ry * 0.34)
                })
                .collect();
            fill_poly(pixmap, &inner, pal.nucleus, xform);
            // Subtle upper highlight arc
            stroke_line(
                pixmap,
                rot(-rx * 0.54, -ry * 0.42),
                rot(rx * 0.24, -ry * 0.48),
                Color::from_rgba8(255, 224, 224, 155),
                (r * 0.14).max(2.0),
                xform,
            );
            stroke_poly(pixmap, &outer, pal.outline, out_w * 0.9, xform);
            if expressive {
                draw_bio_eyes(
                    pixmap,
                    center,
                    r * 0.85,
                    state.heading,
                    state.mood,
                    pal,
                    true,
                    xform,
                );
            }
        }
        BioKind::Platelet => {
            let spikes = 7usize;
            let mut poly = Vec::with_capacity(spikes * 2);
            for i in 0..spikes {
                let a = state.rot_rad + (i as f32 / spikes as f32) * PI * 2.0;
                let tip_mul = 1.0 + state.active_filopodia * 0.65 + (boil_hash(seed, i as u32, 0) * 0.18);
                let in_a = a + PI / spikes as f32;
                poly.push(center.add(Vec2::from_angle(a).scale(r * tip_mul)));
                poly.push(center.add(Vec2::from_angle(in_a).scale(r * 0.46)));
            }
            fill_poly(pixmap, &poly, pal.body, xform);
            fill_circle(pixmap, center, r * 0.38, pal.body_shadow, xform);
            for g in 0..3u32 {
                let ga = g as f32 * 2.1 + 0.4;
                fill_circle(
                    pixmap,
                    center.add(Vec2::from_angle(ga).scale(r * 0.22)),
                    (r * 0.11).max(1.8),
                    pal.nucleus,
                    xform,
                );
            }
            stroke_poly(pixmap, &poly, pal.outline, out_w * 0.85, xform);
            if expressive {
                draw_bio_eyes(
                    pixmap,
                    center,
                    r * 0.9,
                    state.heading,
                    state.mood,
                    pal,
                    is_dark_color(pal.body),
                    xform,
                );
            }
        }
        BioKind::Lymphocyte => {
            let poly: Vec<Vec2> = (0..28)
                .map(|i| {
                    let a = (i as f32 / 28.0) * PI * 2.0;
                    Vec2::new(center.x + a.cos() * rx, center.y + a.sin() * ry)
                })
                .collect();
            fill_poly(pixmap, &poly, pal.body, xform);
            // Large spherical nucleus (~76% diameter)
            let nuc_c = Vec2::new(center.x - r * 0.05, center.y + r * 0.04);
            fill_circle(pixmap, nuc_c, r * 0.76, pal.nucleus, xform);
            fill_circle(
                pixmap,
                Vec2::new(nuc_c.x - r * 0.22, nuc_c.y - r * 0.24),
                r * 0.20,
                Color::from_rgba8(255, 255, 255, 95),
                xform,
            );
            stroke_poly(pixmap, &poly, pal.outline, out_w, xform);
            if expressive {
                draw_bio_eyes(pixmap, center, r, state.heading, state.mood, pal, true, xform);
            }
        }
        BioKind::Antibody => {
            let cs = state.rot_rad.cos();
            let sn = state.rot_rad.sin();
            let rot = |lx: f32, ly: f32| {
                Vec2::new(center.x + lx * cs - ly * sn, center.y + lx * sn + ly * cs)
            };
            let sw = (r * 0.28).max(4.5);
            let stem_bot = rot(0.0, r * 0.96);
            let neck = rot(0.0, -r * 0.02);
            let arm_l = rot(-r * 0.88, -r * 0.84);
            let arm_r = rot(r * 0.88, -r * 0.84);

            // Outer ink silhouette
            for (a, b) in [(stem_bot, neck), (neck, arm_l), (neck, arm_r)] {
                stroke_line(pixmap, a, b, pal.outline, sw + out_w * 1.9, xform);
            }
            // Heavy chain body
            for (a, b) in [(stem_bot, neck), (neck, arm_l), (neck, arm_r)] {
                stroke_line(pixmap, a, b, pal.body, sw, xform);
            }
            // Glowing Fab antigen-binding tips
            fill_circle(pixmap, arm_l, sw * 0.62, pal.accent, xform);
            fill_circle(pixmap, arm_r, sw * 0.62, pal.accent, xform);
            if let Some(gb) = glow_buf.as_deref_mut() {
                fill_circle(gb, arm_l, sw * 1.15, pal.accent, glow_xform);
                fill_circle(gb, arm_r, sw * 1.15, pal.accent, glow_xform);
            }
            // Light chain outer shoulder ticks
            stroke_line(pixmap, rot(-r * 0.34, -r * 0.36), arm_l, pal.nucleus, sw * 0.38, xform);
            stroke_line(pixmap, rot(r * 0.34, -r * 0.36), arm_r, pal.nucleus, sw * 0.38, xform);
            if expressive {
                draw_bio_eyes(
                    pixmap,
                    rot(0.0, r * 0.38),
                    r * 0.62,
                    state.heading,
                    state.mood,
                    pal,
                    is_dark_color(pal.body),
                    xform,
                );
            }
        }
        BioKind::Bacterium => {
            let cs = state.heading.cos();
            let sn = state.heading.sin();
            let rot = |lx: f32, ly: f32| {
                Vec2::new(center.x + lx * cs - ly * sn, center.y + lx * sn + ly * cs)
            };
            // Animated waving flagella trailing behind
            for f in 0..3u32 {
                let fy = (f as f32 - 1.0) * ry * 0.34;
                let mut fpb = PathBuilder::new();
                for s in 0..=10 {
                    let u = s as f32 / 10.0;
                    let lx = -rx * 0.92 - u * rx * 1.15;
                    let ly = fy + (u * 7.5 - real_time * 9.5 + f as f32 * 1.8).sin() * (ry * 0.24 * u);
                    let pt = rot(lx, ly);
                    if s == 0 {
                        fpb.move_to(pt.x, pt.y);
                    } else {
                        fpb.line_to(pt.x, pt.y);
                    }
                }
                if let Some(fp) = fpb.finish() {
                    let mut p = Paint::default();
                    p.set_color(pal.outline);
                    p.anti_alias = true;
                    pixmap.stroke_path(
                        &fp,
                        &p,
                        &Stroke {
                            width: (r * 0.08).clamp(2.0, 3.6),
                            line_cap: LineCap::Round,
                            ..Stroke::default()
                        },
                        xform,
                        None,
                    );
                }
            }
            // Rod capsule body (layered cell wall)
            let half_len = rx * 0.68;
            let cap_r = ry * 0.56;
            let p_l = rot(-half_len, 0.0);
            let p_r = rot(half_len, 0.0);
            stroke_line(pixmap, p_l, p_r, pal.outline, cap_r * 2.0 + out_w * 2.0, xform);
            stroke_line(pixmap, p_l, p_r, pal.body_shadow, cap_r * 2.0, xform);
            stroke_line(pixmap, p_l, p_r, pal.body, cap_r * 1.66, xform);
            // Coiled nucleoid ribbon
            let mut npb = PathBuilder::new();
            for s in 0..=12 {
                let u = s as f32 / 12.0;
                let lx = (u * 2.0 - 1.0) * half_len * 0.78;
                let ly = (u * PI * 3.0 + real_time * 1.2).sin() * cap_r * 0.34;
                let pt = rot(lx, ly);
                if s == 0 {
                    npb.move_to(pt.x, pt.y);
                } else {
                    npb.line_to(pt.x, pt.y);
                }
            }
            if let Some(np) = npb.finish() {
                let mut p = Paint::default();
                p.set_color(pal.nucleus);
                p.anti_alias = true;
                pixmap.stroke_path(
                    &np,
                    &p,
                    &Stroke {
                        width: (cap_r * 0.24).max(2.5),
                        line_cap: LineCap::Round,
                        ..Stroke::default()
                    },
                    xform,
                    None,
                );
            }
            if let Some(gb) = glow_buf.as_deref_mut() {
                stroke_line(gb, p_l, p_r, pal.body, cap_r * 1.4, glow_xform);
            }
            if expressive {
                draw_bio_eyes(
                    pixmap,
                    rot(half_len * 0.42, 0.0),
                    r * 0.85,
                    state.heading,
                    state.mood,
                    pal,
                    is_dark_color(pal.body),
                    xform,
                );
            }
        }
        BioKind::Virus => {
            // 12 radial clubbed spike proteins
            let spikes = 12usize;
            for i in 0..spikes {
                let a = state.rot_rad + real_time * 0.28 + (i as f32 / spikes as f32) * PI * 2.0;
                let dir = Vec2::from_angle(a);
                let p0 = center.add(dir.scale(r * 0.72));
                let p1 = center.add(dir.scale(r * 1.18));
                stroke_line(pixmap, p0, p1, pal.outline, (r * 0.14).max(2.8) + 2.4, xform);
                stroke_line(pixmap, p0, p1, pal.accent, (r * 0.12).max(2.2), xform);
                fill_circle(pixmap, p1, (r * 0.15).max(3.2) + 1.4, pal.outline, xform);
                fill_circle(pixmap, p1, (r * 0.15).max(3.2), pal.accent, xform);
                if let Some(gb) = glow_buf.as_deref_mut() {
                    fill_circle(gb, p1, (r * 0.20).max(4.0), pal.accent, glow_xform);
                }
            }
            // Faceted icosahedral/hexagonal capsid
            let sides = 8usize;
            let capsid: Vec<Vec2> = (0..sides)
                .map(|i| {
                    let a = state.rot_rad * 0.5 + (i as f32 / sides as f32) * PI * 2.0;
                    center.add(Vec2::from_angle(a).scale(r * 0.82))
                })
                .collect();
            fill_poly(pixmap, &capsid, pal.body, xform);
            // Coiled inner genome spiral
            let mut spb = PathBuilder::new();
            for s in 0..=16 {
                let u = s as f32 / 16.0;
                let a = u * PI * 4.2 + real_time * 0.8;
                let sr = r * (0.10 + u * 0.42);
                let pt = center.add(Vec2::from_angle(a).scale(sr));
                if s == 0 {
                    spb.move_to(pt.x, pt.y);
                } else {
                    spb.line_to(pt.x, pt.y);
                }
            }
            if let Some(sp) = spb.finish() {
                let mut p = Paint::default();
                p.set_color(pal.nucleus);
                p.anti_alias = true;
                pixmap.stroke_path(
                    &sp,
                    &p,
                    &Stroke {
                        width: (r * 0.11).max(2.2),
                        line_cap: LineCap::Round,
                        ..Stroke::default()
                    },
                    xform,
                    None,
                );
            }
            stroke_poly(pixmap, &capsid, pal.outline, out_w, xform);
            if expressive {
                draw_bio_eyes(
                    pixmap,
                    center,
                    r * 0.9,
                    state.heading,
                    state.mood,
                    pal,
                    true,
                    xform,
                );
            }
        }
    }

    let _ = cfg; // reserved for future per-theme stipple extensions
}

/// Renders a blood vessel lumen with translucent plasma interior, animated laminar flow streaks,
/// and scalloped endothelial cell walls along both edges (zero `Mask` allocations).
#[allow(clippy::too_many_arguments)]
pub fn draw_vessel(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    points: &[[f32; 2]],
    radius: f32,
    active_color: &str,
    flow_speed: f32,
    real_time: f32,
    _idx: u32,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    if points.len() < 2 {
        return;
    }
    let pts: Vec<Vec2> = points.iter().map(|p| Vec2::from_arr(*p)).collect();
    let wall_col = resolve_semantic_color(active_color, cfg);
    let wall_outer = darken(wall_col, 0.70);
    let mut lumen_col = wall_col;
    lumen_col.set_alpha(match cfg.theme {
        Theme::Blueprint => 0.24,
        Theme::KurzgesagtVector => 0.34,
        _ => 0.42,
    });

    // Outer muscular wall + inner plasma lumen using Part 1 uniform miter geometry
    let (outer_poly, _) = build_pipe_geometry(&pts, radius + 12.0);
    let (lumen_poly, _) = build_pipe_geometry(&pts, radius);
    fill_poly(pixmap, &outer_poly, wall_outer, xform);
    stroke_poly(pixmap, &outer_poly, cfg.ink, 3.0, xform);
    fill_poly(pixmap, &lumen_poly, lumen_col, xform);

    // Scalloped endothelial cell tiles + flattened oval nuclei along both lumen walls
    let mut lens = Vec::with_capacity(pts.len() - 1);
    let mut total = 0.0f32;
    for w in pts.windows(2) {
        let l = w[1].sub(w[0]).len();
        lens.push(l);
        total += l;
    }
    let cell_len = 56.0f32;
    let mut d = cell_len * 0.5;
    while d < total - 12.0 {
        let (p, tang) = sample_polyline(&pts, &lens, d);
        let norm = tang.perp();
        for side in [-1.0f32, 1.0f32] {
            let ec = p.add(norm.scale(side * (radius + 5.5)));
            let hw = cell_len * 0.46;
            let ht = 7.5;
            let cell_poly = [
                ec.sub(tang.scale(hw)).sub(norm.scale(ht)),
                ec.add(tang.scale(hw)).sub(norm.scale(ht)),
                ec.add(tang.scale(hw)).add(norm.scale(ht)),
                ec.sub(tang.scale(hw)).add(norm.scale(ht)),
            ];
            fill_poly(pixmap, &cell_poly, lighten(wall_col, 0.14), xform);
            stroke_poly(pixmap, &cell_poly, cfg.ink, 1.8, xform);
            fill_circle(pixmap, ec, 3.4, darken(wall_col, 0.52), xform);
        }
        d += cell_len;
    }

    // Animated laminar plasma flow streaks
    if flow_speed.abs() > 0.1 {
        let spacing = 115.0f32;
        let phase = (real_time * flow_speed).rem_euclid(spacing);
        let mut s = phase;
        let mut sc = lighten(wall_col, 0.52);
        sc.set_alpha(0.36);
        let mut row = 0u32;
        while s < total {
            let lane = ((row % 3) as f32 - 1.0) * (radius * 0.46);
            let (p0, t0) = sample_polyline(&pts, &lens, s);
            let (p1, t1) = sample_polyline(&pts, &lens, (s + 48.0).min(total));
            let a = p0.add(t0.perp().scale(lane));
            let b = p1.add(t1.perp().scale(lane));
            stroke_line(pixmap, a, b, sc, 3.2, xform);
            if let Some(gb) = glow_buf.as_deref_mut() {
                stroke_line(gb, a, b, sc, 4.4, glow_xform);
            }
            s += spacing;
            row += 1;
        }
    }
}

/// Renders a stratified epithelial/mucosal cell layer with basement membrane, polygonal cells,
/// nuclei, and an optional ragged wound/breach opening.
#[allow(clippy::too_many_arguments)]
pub fn draw_tissue_layer(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    rect: [f32; 4],
    rows: u32,
    active_color: &str,
    breach_x: Option<f32>,
    breach_width: f32,
    idx: u32,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    let [x, y, w, h] = rect;
    let base_col = resolve_semantic_color(active_color, cfg);
    let rows = rows.max(1);
    let row_h = (h - 14.0).max(16.0) / rows as f32;
    let cell_w = (row_h * 1.45).clamp(48.0, 92.0);
    let breach_half = breach_width * 0.5;

    // Basement membrane strip along bottom edge
    if let Some(br) = Rect::from_xywh(x, y + h - 14.0, w, 14.0) {
        let bp = PathBuilder::from_rect(br);
        let mut p = Paint::default();
        p.set_color(darken(base_col, 0.55));
        p.anti_alias = true;
        pixmap.fill_path(&bp, &p, FillRule::Winding, xform, None);
        let mut sp = Paint::default();
        sp.set_color(cfg.ink);
        sp.anti_alias = true;
        pixmap.stroke_path(
            &bp,
            &sp,
            &Stroke {
                width: 2.2,
                ..Stroke::default()
            },
            xform,
            None,
        );
    }

    for r in 0..rows {
        let stagger = if r % 2 == 1 { cell_w * 0.45 } else { 0.0 };
        let cy_top = y + r as f32 * row_h;
        let cy_mid = cy_top + row_h * 0.5;
        let mut cx = x - stagger;
        let mut col_i = 0u32;
        while cx < x + w {
            let x0 = cx.max(x);
            let x1 = (cx + cell_w).min(x + w);
            let mid_x = (x0 + x1) * 0.5;
            if x1 - x0 < 14.0 {
                cx += cell_w;
                col_i += 1;
                continue;
            }
            if let Some(bx) = breach_x {
                // Carve ragged V/U wound opening narrowing gently toward basement membrane
                let depth_mul = 1.0 - (r as f32 / rows as f32) * 0.25;
                if (mid_x - bx).abs() < breach_half * depth_mul {
                    cx += cell_w;
                    col_i += 1;
                    continue;
                }
            }

            let near_breach = breach_x
                .map(|bx| (mid_x - bx).abs() < breach_half + cell_w * 1.1)
                .unwrap_or(false);
            let fill = if near_breach {
                lighten(cfg.crimson, 0.12)
            } else {
                let shade = 0.88 + (boil_hash(idx * 31 + r * 17, col_i, 0) * 0.5 + 0.5) * 0.22;
                lighten(darken(base_col, shade), if r == 0 { 0.14 } else { 0.0 })
            };

            let pad = 2.0;
            let poly = [
                Vec2::new(x0 + pad + 3.0, cy_top + pad),
                Vec2::new(x1 - pad - 3.0, cy_top + pad),
                Vec2::new(x1 - pad, cy_top + row_h * 0.25),
                Vec2::new(x1 - pad, cy_top + row_h * 0.82),
                Vec2::new(x1 - pad - 4.0, cy_top + row_h - pad),
                Vec2::new(x0 + pad + 4.0, cy_top + row_h - pad),
                Vec2::new(x0 + pad, cy_top + row_h * 0.82),
                Vec2::new(x0 + pad, cy_top + row_h * 0.25),
            ];
            fill_poly(pixmap, &poly, fill, xform);
            stroke_poly(pixmap, &poly, cfg.ink, 2.0, xform);
            fill_circle(
                pixmap,
                Vec2::new(mid_x, cy_mid + 2.0),
                (row_h * 0.16).clamp(3.5, 9.0),
                darken(fill, 0.56),
                xform,
            );
            if near_breach {
                if let Some(gb) = glow_buf.as_deref_mut() {
                    let mut gc = cfg.crimson;
                    gc.set_alpha(0.32);
                    stroke_poly(gb, &poly, gc, 3.0, glow_xform);
                }
            }

            cx += cell_w;
            col_i += 1;
        }
    }
}

/// Renders a crisp vector microscope / cutaway inspection lens ring with reticle ticks,
/// curved specular glare arc, and `fontdue` label pill tag (zero `Mask` allocation).
#[allow(clippy::too_many_arguments)]
pub fn draw_cutaway_lens(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    text: &mut TextRenderer,
    center: Vec2,
    radius: f32,
    label: &str,
    active_color: &str,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    let accent = resolve_semantic_color(active_color, cfg);
    // Subtle dark bezel ring + glowing inner rim
    stroke_circle(pixmap, center, radius + 5.0, cfg.ink, 11.0, xform);
    stroke_circle(pixmap, center, radius + 4.0, accent, 4.2, xform);
    stroke_circle(
        pixmap,
        center,
        radius - 6.0,
        Color::from_rgba8(255, 255, 255, 90),
        1.6,
        xform,
    );
    if let Some(gb) = glow_buf.as_deref_mut() {
        let mut gc = accent;
        gc.set_alpha(0.62);
        stroke_circle(gb, center, radius + 4.0, gc, 6.5, glow_xform);
    }

    // 36 degree ticks + 4 major crosshair notches
    for i in 0..36u32 {
        let a = (i as f32 / 36.0) * PI * 2.0;
        let is_major = i % 9 == 0;
        let r0 = radius - if is_major { 18.0 } else { 9.0 };
        let r1 = radius - 2.0;
        let dir = Vec2::from_angle(a);
        stroke_line(
            pixmap,
            center.add(dir.scale(r0)),
            center.add(dir.scale(r1)),
            if is_major { accent } else { cfg.ink_soft },
            if is_major { 3.0 } else { 1.4 },
            xform,
        );
    }

    // Curved top-left glass glare arc
    let mut gpb = PathBuilder::new();
    for s in 0..=10 {
        let a = -PI * 0.84 + (s as f32 / 10.0) * 0.56;
        let p = center.add(Vec2::from_angle(a).scale(radius * 0.90));
        if s == 0 {
            gpb.move_to(p.x, p.y);
        } else {
            gpb.line_to(p.x, p.y);
        }
    }
    if let Some(gp) = gpb.finish() {
        let mut p = Paint::default();
        p.set_color(Color::from_rgba8(255, 255, 255, 130));
        p.anti_alias = true;
        pixmap.stroke_path(
            &gp,
            &p,
            &Stroke {
                width: 4.0,
                line_cap: LineCap::Round,
                ..Stroke::default()
            },
            xform,
            None,
        );
    }

    // Label pill tag seated along top bezel
    if !label.trim().is_empty() {
        let scale = xform.sx.max(0.05);
        let px = (16.0 * scale).clamp(9.0, 28.0);
        let (tw, th) = text.measure_text(FontStyle::Mono, label, px);
        let pw = tw / scale + 26.0;
        let ph = (th / scale + 12.0).max(26.0);
        let pill_c = Vec2::new(center.x, center.y - radius - 4.0);
        if let Some(pr) = Rect::from_xywh(pill_c.x - pw * 0.5, pill_c.y - ph * 0.5, pw, ph) {
            let rp = PathBuilder::from_rect(pr);
            let mut fp = Paint::default();
            fp.set_color(cfg.panel_fill);
            fp.anti_alias = true;
            pixmap.fill_path(&rp, &fp, FillRule::Winding, xform, None);
            let mut sp = Paint::default();
            sp.set_color(accent);
            sp.anti_alias = true;
            pixmap.stroke_path(
                &rp,
                &sp,
                &Stroke {
                    width: 2.2,
                    ..Stroke::default()
                },
                xform,
                None,
            );
        }
        let sc = Vec2::new(
            xform.sx * pill_c.x + xform.kx * pill_c.y + xform.tx,
            xform.ky * pill_c.x + xform.sy * pill_c.y + xform.ty,
        );
        let txt_col = match cfg.theme {
            Theme::Blueprint | Theme::KurzgesagtVector => Color::from_rgba8(236, 246, 255, 255),
            _ => cfg.ink,
        };
        text.draw_text_centered(pixmap, FontStyle::Mono, label, sc.x, sc.y, px, txt_col);
    }
}

/// Draws a multipolar neuron with FBM soma, branching dendrites, myelin sheaths with
/// Nodes of Ranvier, terminal boutons, and saltatory action-potential sparks.
#[allow(clippy::too_many_arguments)]
pub fn draw_neuron(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    soma: Vec2,
    axon_end: Vec2,
    radius: f32,
    myelin_segments: u32,
    active_color: &str,
    impulse_times: &[f32],
    impulse_duration: f32,
    real_time: f32,
    idx: u32,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    let diff = axon_end.sub(soma);
    let span = diff.len();
    if span <= 20.0 {
        return;
    }
    let dir = diff.scale(1.0 / span);
    let perp = dir.perp();
    let base_col = resolve_semantic_color(active_color, cfg);
    let outline = match cfg.theme {
        Theme::Blueprint => Color::from_rgba8(216, 240, 255, 255),
        Theme::KurzgesagtVector => Color::from_rgba8(22, 18, 48, 255),
        _ => cfg.ink,
    };
    let myelin_fill = match cfg.theme {
        Theme::KurzgesagtVector => Color::from_rgba8(242, 232, 198, 255),
        Theme::Blueprint => Color::from_rgba8(44, 114, 162, 255),
        Theme::TintedEngraving => Color::from_rgba8(226, 214, 186, 255),
        Theme::Engraving => Color::from_rgba8(236, 228, 208, 255),
        Theme::MangaBw => Color::from_rgba8(242, 240, 234, 255),
    };
    let spark_col = match cfg.theme {
        Theme::Engraving => Color::from_rgba8(216, 128, 36, 255),
        _ => Color::from_rgba8(255, 236, 110, 255),
    };
    let seed = idx.wrapping_mul(197).wrapping_add(7001);
    let out_w = (radius * 0.08).clamp(2.2, 4.0);

    // 1. Branching dendrites radiating opposite the axon
    let dend_angles = [-2.58f32, -2.18, -1.78, 1.78, 2.18, 2.58];
    let base_ang = dir.y.atan2(dir.x);
    for (di, &rel) in dend_angles.iter().enumerate() {
        let a = base_ang + rel + crate::noise::fbm_1d(real_time * 0.5 + di as f32 * 2.1, 2, seed as u64 + di as u64) * 0.04;
        let d_dir = Vec2::from_angle(a);
        let d_len = radius * (1.72 + (di % 2) as f32 * 0.42);
        let p0 = soma.add(d_dir.scale(radius * 0.72));
        let p_mid = soma.add(d_dir.scale(radius + d_len * 0.52));
        let p1 = soma.add(d_dir.scale(radius + d_len));
        let fork_dir = Vec2::from_angle(a + if di % 2 == 0 { 0.46 } else { -0.46 });
        let pf = p_mid.add(fork_dir.scale(radius * 0.92));

        let dw = (radius * 0.19).clamp(4.0, 9.5);
        stroke_line(pixmap, p0, p1, outline, dw + out_w * 1.8, xform);
        stroke_line(pixmap, p_mid, pf, outline, dw * 0.72 + out_w * 1.5, xform);
        stroke_line(pixmap, p0, p1, base_col, dw, xform);
        stroke_line(pixmap, p_mid, pf, lighten(base_col, 0.14), dw * 0.72, xform);
    }

    // 2. Axon shaft & axon hillock
    let hillock_end = soma.add(dir.scale(radius * 1.28));
    let shaft_end = axon_end.sub(dir.scale(radius * 0.65));
    let shaft_w = (radius * 0.24).clamp(6.0, 14.0);
    let hillock = [
        soma.add(dir.scale(radius * 0.52)).add(perp.scale(radius * 0.48)),
        hillock_end.add(perp.scale(shaft_w * 0.55)),
        hillock_end.sub(perp.scale(shaft_w * 0.55)),
        soma.add(dir.scale(radius * 0.52)).sub(perp.scale(radius * 0.48)),
    ];
    fill_poly(pixmap, &hillock, base_col, xform);
    stroke_poly(pixmap, &hillock, outline, out_w * 0.85, xform);

    stroke_line(pixmap, hillock_end, shaft_end, outline, shaft_w + out_w * 1.8, xform);
    stroke_line(pixmap, hillock_end, shaft_end, darken(base_col, 0.88), shaft_w, xform);

    // 3. Segmented myelin sheaths with visible Nodes of Ranvier
    let seg_count = myelin_segments.max(1);
    let axon_len = shaft_end.sub(hillock_end).len().max(12.0);
    let node_gap = (axon_len / (seg_count as f32 * 5.8)).clamp(8.0, 22.0);
    let seg_len = ((axon_len - node_gap * (seg_count as f32 + 1.0)) / seg_count as f32).max(10.0);
    let sheath_r = (radius * 0.30).clamp(8.0, 18.0);
    let mut node_positions = Vec::with_capacity(seg_count as usize + 1);
    node_positions.push(hillock_end.add(dir.scale(node_gap * 0.5)));

    for s in 0..seg_count {
        let s0 = node_gap + s as f32 * (seg_len + node_gap);
        let s1 = s0 + seg_len;
        let a = hillock_end.add(dir.scale(s0));
        let b = hillock_end.add(dir.scale(s1));
        stroke_line(pixmap, a, b, outline, sheath_r * 2.0 + out_w * 1.8, xform);
        stroke_line(pixmap, a, b, darken(myelin_fill, 0.82), sheath_r * 2.0, xform);
        stroke_line(pixmap, a, b, myelin_fill, sheath_r * 1.62, xform);
        // Subtle specular highlight along top edge of myelin sheath
        let hi_off = perp.scale(-sheath_r * 0.48);
        stroke_line(
            pixmap,
            a.add(dir.scale(seg_len * 0.14)).add(hi_off),
            b.sub(dir.scale(seg_len * 0.14)).add(hi_off),
            Color::from_rgba8(255, 255, 255, 130),
            (sheath_r * 0.28).max(1.8),
            xform,
        );
        node_positions.push(hillock_end.add(dir.scale(s1 + node_gap * 0.5)));
    }

    // 4. Branched axon terminal boutons
    let term_spreads = [-0.52f32, 0.0, 0.52];
    let term_len = radius * 0.92;
    let mut term_tips = Vec::with_capacity(3);
    for &sp in &term_spreads {
        let t_dir = Vec2::from_angle(base_ang + sp);
        let tip = shaft_end.add(t_dir.scale(term_len));
        let bulb_r = (radius * 0.24).clamp(6.0, 14.0);
        stroke_line(pixmap, shaft_end, tip, outline, shaft_w * 0.72 + out_w * 1.6, xform);
        stroke_line(pixmap, shaft_end, tip, base_col, shaft_w * 0.72, xform);
        fill_circle(pixmap, tip, bulb_r + out_w * 0.75, outline, xform);
        fill_circle(pixmap, tip, bulb_r, lighten(base_col, 0.18), xform);
        // Tiny vesicle dots inside bouton
        for v in 0..3u32 {
            let va = base_ang + sp + (v as f32 - 1.0) * 0.85;
            fill_circle(
                pixmap,
                tip.add(Vec2::from_angle(va).scale(bulb_r * 0.42)),
                (bulb_r * 0.20).max(1.6),
                spark_col,
                xform,
            );
        }
        term_tips.push((tip, t_dir));
    }

    // 5. Multipolar FBM soma + cel shadow + nucleus
    let soma_poly = amoeboid_poly(soma, radius, radius * 0.94, 5.0, 0.07, base_ang, 0.0, real_time * 0.45, seed);
    fill_poly(pixmap, &soma_poly, base_col, xform);
    fill_circle(
        pixmap,
        Vec2::new(soma.x + radius * 0.16, soma.y + radius * 0.16),
        radius * 0.66,
        Color::from_rgba(
            darken(base_col, 0.68).red(),
            darken(base_col, 0.68).green(),
            darken(base_col, 0.68).blue(),
            0.38,
        )
        .unwrap_or(base_col),
        xform,
    );
    stroke_poly(pixmap, &soma_poly, outline, out_w, xform);
    fill_circle(pixmap, soma, radius * 0.42, darken(base_col, 0.48), xform);
    fill_circle(
        pixmap,
        Vec2::new(soma.x - radius * 0.10, soma.y - radius * 0.10),
        radius * 0.17,
        lighten(base_col, 0.42),
        xform,
    );

    // 6. Saltatory action-potential sparks jumping node-to-node
    let dur = impulse_duration.max(0.1);
    for &t0 in impulse_times {
        let dt = real_time - t0;
        if dt < 0.0 || dt > dur * 1.40 {
            continue;
        }
        let u = dt / dur;
        if u <= 1.0 && node_positions.len() >= 2 {
            let hops = (node_positions.len() - 1) as f32;
            let f_pos = (u * hops).clamp(0.0, hops - 0.0001);
            let h_idx = f_pos.floor() as usize;
            let h_u = f_pos.fract();
            let a = node_positions[h_idx];
            let b = node_positions[h_idx + 1];
            let arc_h = (sheath_r * 1.45) * (h_u * PI).sin();
            let spark_pt = a.lerp(b, h_u).add(perp.scale(-arc_h));

            // Glowing arc trail behind the leaping action potential
            let mut apb = PathBuilder::new();
            for k in 0..=8 {
                let ku = h_u * (k as f32 / 8.0);
                let pt = a.lerp(b, ku).add(perp.scale(-(sheath_r * 1.45) * (ku * PI).sin()));
                if k == 0 {
                    apb.move_to(pt.x, pt.y);
                } else {
                    apb.line_to(pt.x, pt.y);
                }
            }
            if let Some(ap) = apb.finish() {
                let mut sp = Paint::default();
                sp.set_color(spark_col);
                sp.anti_alias = true;
                pixmap.stroke_path(
                    &ap,
                    &sp,
                    &Stroke {
                        width: (sheath_r * 0.42).max(3.5),
                        line_cap: LineCap::Round,
                        ..Stroke::default()
                    },
                    xform,
                    None,
                );
                if let Some(gb) = glow_buf.as_deref_mut() {
                    gb.stroke_path(
                        &ap,
                        &sp,
                        &Stroke {
                            width: (sheath_r * 0.85).max(7.0),
                            line_cap: LineCap::Round,
                            ..Stroke::default()
                        },
                        glow_xform,
                        None,
                    );
                }
            }

            // Active node halo ring + bright spark core
            stroke_circle(pixmap, a, sheath_r * (1.2 + h_u * 0.55), spark_col, 2.8, xform);
            fill_circle(pixmap, spark_pt, sheath_r * 0.62, spark_col, xform);
            fill_circle(
                pixmap,
                spark_pt,
                sheath_r * 0.30,
                Color::from_rgba8(255, 255, 248, 255),
                xform,
            );
            if let Some(gb) = glow_buf.as_deref_mut() {
                fill_circle(gb, spark_pt, sheath_r * 1.45, spark_col, glow_xform);
            }
        }
        // Terminal bouton vesicle glow/release pulse
        if (0.78..=1.40).contains(&u) {
            let p_u = ((u - 0.78) / 0.62).clamp(0.0, 1.0);
            let fade = (1.0 - p_u).clamp(0.0, 1.0);
            for (tip, t_dir) in &term_tips {
                let mut ring_c = spark_col;
                ring_c.set_alpha(fade * 0.88);
                stroke_circle(pixmap, *tip, radius * (0.28 + p_u * 0.42), ring_c, 3.0, xform);
                for vi in -1i32..=1 {
                    let spread = Vec2::from_angle(t_dir.y.atan2(t_dir.x) + vi as f32 * 0.45);
                    let vp = tip.add(spread.scale(radius * (0.26 + p_u * 0.65)));
                    fill_circle(pixmap, vp, (radius * 0.085).max(2.6), ring_c, xform);
                    if let Some(gb) = glow_buf.as_deref_mut() {
                        fill_circle(gb, vp, (radius * 0.16).max(4.5), ring_c, glow_xform);
                    }
                }
            }
        }
    }
}

/// Draws a transmembrane ion-channel receptor embedded in a curved lipid bilayer,
/// animating agonist opening (ion stream) or antagonist blockade (bounced ions).
#[allow(clippy::too_many_arguments)]
pub fn draw_synapse_receptor(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    center: Vec2,
    width: f32,
    active_color: &str,
    ligand_color: Option<&str>,
    mode: ReceptorMode,
    dock_at: Option<f32>,
    open_duration: f32,
    real_time: f32,
    idx: u32,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    let sc = (width / 220.0).max(0.35);
    let prot_col = resolve_semantic_color(active_color, cfg);
    let lig_col = match ligand_color {
        Some(lc) => resolve_semantic_color(lc, cfg),
        None => match mode {
            ReceptorMode::Agonist => match cfg.theme {
                Theme::Engraving => Color::from_rgba8(186, 134, 42, 255),
                _ => Color::from_rgba8(255, 212, 76, 255),
            },
            ReceptorMode::Antagonist => cfg.crimson,
        },
    };
    let lipid_col = match cfg.theme {
        Theme::KurzgesagtVector => Color::from_rgba8(116, 146, 232, 255),
        Theme::Blueprint => Color::from_rgba8(82, 168, 224, 255),
        Theme::TintedEngraving => Color::from_rgba8(148, 126, 108, 255),
        Theme::Engraving => Color::from_rgba8(142, 128, 108, 255),
        Theme::MangaBw => Color::from_rgba8(148, 148, 152, 255),
    };
    let outline = match cfg.theme {
        Theme::Blueprint => Color::from_rgba8(216, 240, 255, 255),
        Theme::KurzgesagtVector => Color::from_rgba8(22, 18, 48, 255),
        _ => cfg.ink,
    };
    let ion_col = match mode {
        ReceptorMode::Agonist => lighten(cfg.cyan, 0.35),
        ReceptorMode::Antagonist => Color::from_rgba8(255, 138, 110, 255),
    };

    // Determine docking & pore opening progress (pure function of time)
    let (lig_u, post_dock_dt) = match dock_at {
        Some(da) => {
            let appro = ((real_time - (da - 0.65)) / 0.65).clamp(0.0, 1.0);
            let e = 1.0 - (1.0 - appro).powi(3);
            let post = (real_time - da).max(0.0);
            (e, if real_time >= da { Some(post) } else { None })
        }
        None => (0.0, None),
    };
    let open_dur = open_duration.max(0.2);
    let pore_open = match (mode, post_dock_dt) {
        (ReceptorMode::Agonist, Some(dt)) => {
            let ramp = smoothstep((dt / 0.28).min(1.0));
            let hold = if dt > open_dur {
                (1.0 - (dt - open_dur) / 0.45).clamp(0.0, 1.0)
            } else {
                1.0
            };
            ramp * hold
        }
        _ => 0.0,
    };

    let hw = width * 0.5;
    let mem_half_h = 26.0 * sc;
    let base_pore = 11.0 * sc;
    let pore_gap = base_pore + pore_open * 16.0 * sc;
    let lobe_w = 38.0 * sc;
    let lobe_h = 46.0 * sc;
    let out_w = (2.6 * sc).clamp(1.6, 3.8);

    // 1. Curved double-wall lipid bilayer split cleanly around receptor lobes
    let inner_edge = pore_gap + lobe_w * 0.85;
    let head_r = (6.8 * sc).clamp(3.2, 9.5);
    let step = head_r * 2.15;
    let curve_y = |x: f32| {
        let u = (x - center.x) / hw.max(1.0);
        center.y + u * u * 10.0 * sc
    };

    for side in [-1.0f32, 1.0f32] {
        let x_start = if side < 0.0 { center.x - hw } else { center.x + inner_edge };
        let x_end = if side < 0.0 { center.x - inner_edge } else { center.x + hw };
        if x_end <= x_start + head_r {
            continue;
        }
        // Soft bilayer band fill
        let mut bp = PathBuilder::new();
        bp.move_to(x_start, curve_y(x_start) - mem_half_h);
        bp.line_to(x_end, curve_y(x_end) - mem_half_h);
        bp.line_to(x_end, curve_y(x_end) + mem_half_h);
        bp.line_to(x_start, curve_y(x_start) + mem_half_h);
        bp.close();
        if let Some(path) = bp.finish() {
            let mut fp = Paint::default();
            let mut band = darken(lipid_col, 0.72);
            band.set_alpha(0.32);
            fp.set_color(band);
            fp.anti_alias = true;
            pixmap.fill_path(&path, &fp, FillRule::Winding, xform, None);
        }

        let mut x = x_start + head_r;
        let mut hi = 0u32;
        while x <= x_end - head_r * 0.4 {
            let my = curve_y(x);
            let yt = my - mem_half_h;
            let yb = my + mem_half_h;
            let wiggle = (real_time * 2.0 + hi as f32 * 0.7 + idx as f32).sin() * 1.4 * sc;
            // Hydrophobic tail pairs
            for tx in [-head_r * 0.32, head_r * 0.32] {
                stroke_line(
                    pixmap,
                    Vec2::new(x + tx, yt + head_r * 0.6),
                    Vec2::new(x + tx + wiggle, my - 2.0 * sc),
                    Color::from_rgba(lipid_col.red(), lipid_col.green(), lipid_col.blue(), 0.55)
                        .unwrap_or(lipid_col),
                    (1.5 * sc).max(1.0),
                    xform,
                );
                stroke_line(
                    pixmap,
                    Vec2::new(x + tx, yb - head_r * 0.6),
                    Vec2::new(x + tx - wiggle, my + 2.0 * sc),
                    Color::from_rgba(lipid_col.red(), lipid_col.green(), lipid_col.blue(), 0.55)
                        .unwrap_or(lipid_col),
                    (1.5 * sc).max(1.0),
                    xform,
                );
            }
            fill_circle(pixmap, Vec2::new(x, yt), head_r + 1.1, outline, xform);
            fill_circle(pixmap, Vec2::new(x, yt), head_r, lipid_col, xform);
            fill_circle(pixmap, Vec2::new(x, yb), head_r + 1.1, outline, xform);
            fill_circle(pixmap, Vec2::new(x, yb), head_r, lipid_col, xform);
            x += step;
            hi += 1;
        }
    }

    // Channel pore glowing interior when open
    if pore_open > 0.05 {
        let mut p_col = ion_col;
        p_col.set_alpha(0.32 * pore_open);
        if let Some(pr) = Rect::from_xywh(
            center.x - pore_gap,
            center.y - lobe_h * 0.92,
            pore_gap * 2.0,
            lobe_h * 1.84,
        ) {
            let mut fp = Paint::default();
            fp.set_color(p_col);
            fp.anti_alias = true;
            pixmap.fill_path(&PathBuilder::from_rect(pr), &fp, FillRule::Winding, xform, None);
            if let Some(gb) = glow_buf.as_deref_mut() {
                gb.fill_path(&PathBuilder::from_rect(pr), &fp, FillRule::Winding, glow_xform, None);
            }
        }
    }

    // 2. Two-lobed transmembrane protein with geometric V-shaped binding pocket
    for side in [-1.0f32, 1.0f32] {
        let in_x = center.x + side * pore_gap;
        let out_x = center.x + side * (pore_gap + lobe_w);
        let pocket_x = in_x + side * (lobe_w * 0.36);
        let poly = [
            Vec2::new(pocket_x, center.y - lobe_h),
            Vec2::new(out_x - side * 4.0 * sc, center.y - lobe_h * 0.96),
            Vec2::new(out_x, center.y - lobe_h * 0.45),
            Vec2::new(out_x, center.y + lobe_h * 0.55),
            Vec2::new(out_x - side * 6.0 * sc, center.y + lobe_h),
            Vec2::new(in_x + side * 4.0 * sc, center.y + lobe_h),
            Vec2::new(in_x, center.y + lobe_h * 0.48),
            Vec2::new(in_x, center.y - lobe_h * 0.52),
        ];
        fill_poly(pixmap, &poly, prot_col, xform);
        // Inner darker pore rim for depth
        stroke_line(
            pixmap,
            Vec2::new(in_x + side * 2.5 * sc, center.y - lobe_h * 0.45),
            Vec2::new(in_x + side * 2.5 * sc, center.y + lobe_h * 0.85),
            darken(prot_col, 0.62),
            (5.0 * sc).max(2.0),
            xform,
        );
        // Specular highlight strip on outer shoulder
        stroke_line(
            pixmap,
            Vec2::new(out_x - side * 9.0 * sc, center.y - lobe_h * 0.72),
            Vec2::new(out_x - side * 9.0 * sc, center.y + lobe_h * 0.12),
            Color::from_rgba8(255, 255, 255, 110),
            (3.2 * sc).max(1.4),
            xform,
        );
        stroke_poly(pixmap, &poly, outline, out_w, xform);
    }

    // 3. Approaching ligand / drug molecule
    let hover_y = center.y - lobe_h - 86.0 * sc;
    let dock_y = center.y - lobe_h * 0.82;
    let bob = if post_dock_dt.is_none() {
        (real_time * 3.1 + idx as f32).sin() * 4.0 * sc
    } else {
        0.0
    };
    let lig_c = Vec2::new(center.x, hover_y + (dock_y - hover_y) * lig_u + bob);
    let lr = 18.0 * sc;
    match mode {
        ReceptorMode::Agonist => {
            let gem = [
                Vec2::new(lig_c.x, lig_c.y - lr * 1.1),
                Vec2::new(lig_c.x + lr * 0.92, lig_c.y - lr * 0.18),
                Vec2::new(lig_c.x, lig_c.y + lr * 1.05),
                Vec2::new(lig_c.x - lr * 0.92, lig_c.y - lr * 0.18),
            ];
            fill_poly(pixmap, &gem, lig_col, xform);
            stroke_poly(pixmap, &gem, outline, out_w * 0.9, xform);
            fill_circle(
                pixmap,
                Vec2::new(lig_c.x - lr * 0.22, lig_c.y - lr * 0.26),
                lr * 0.26,
                Color::from_rgba8(255, 255, 255, 160),
                xform,
            );
        }
        ReceptorMode::Antagonist => {
            let wedge = [
                Vec2::new(lig_c.x - lr * 1.18, lig_c.y - lr * 0.82),
                Vec2::new(lig_c.x + lr * 1.18, lig_c.y - lr * 0.82),
                Vec2::new(lig_c.x + lr * 0.86, lig_c.y + lr * 0.92),
                Vec2::new(lig_c.x - lr * 0.86, lig_c.y + lr * 0.92),
            ];
            fill_poly(pixmap, &wedge, lig_col, xform);
            stroke_poly(pixmap, &wedge, outline, out_w * 0.9, xform);
            // Crisp blocker bar across wedge
            stroke_line(
                pixmap,
                Vec2::new(lig_c.x - lr * 0.56, lig_c.y),
                Vec2::new(lig_c.x + lr * 0.56, lig_c.y),
                Color::from_rgba8(255, 248, 244, 235),
                (3.8 * sc).max(1.8),
                xform,
            );
        }
    }
    if let Some(gb) = glow_buf.as_deref_mut() {
        let mut gc = lig_col;
        gc.set_alpha(0.55);
        fill_circle(gb, lig_c, lr * 1.15, gc, glow_xform);
    }

    // 4. Lock-on pulse ring on docking moment
    if let Some(dt) = post_dock_dt {
        if dt < 0.42 {
            let ru = dt / 0.42;
            let mut rc = lig_col;
            rc.set_alpha((1.0 - ru) * 0.9);
            stroke_circle(pixmap, lig_c, lr * (1.1 + ru * 1.5), rc, (3.2 * sc).max(1.6), xform);
        }
    }

    // 5. Ion stream (agonist) vs bounced ions + crimson block glyph (antagonist)
    match mode {
        ReceptorMode::Agonist if pore_open > 0.12 => {
            for i in 0..10u32 {
                let phase = (real_time * 1.45 + i as f32 * 0.19).fract();
                let iy = center.y - lobe_h * 0.42 + phase * (lobe_h * 2.02);
                let spread = ((i as f32 * 2.3).sin()) * (pore_gap * 0.52);
                let ix = center.x + spread;
                let ir = (4.8 * sc).max(2.2);
                let alpha = (phase * PI).sin().clamp(0.15, 1.0) * pore_open;
                let mut ic = ion_col;
                ic.set_alpha(alpha);
                fill_circle(pixmap, Vec2::new(ix, iy), ir + 1.0, outline, xform);
                fill_circle(pixmap, Vec2::new(ix, iy), ir, ic, xform);
                if let Some(gb) = glow_buf.as_deref_mut() {
                    fill_circle(gb, Vec2::new(ix, iy), ir * 1.85, ic, glow_xform);
                }
            }
        }
        ReceptorMode::Antagonist if post_dock_dt.is_some() => {
            let dt = post_dock_dt.unwrap_or(0.0);
            let pulse = 0.72 + 0.28 * (dt * 6.0).sin().abs();
            // Crimson/amber X block glyph seated on the closed gate
            let xr = 13.0 * sc;
            let yc = center.y + 4.0 * sc;
            let mut xc = cfg.crimson;
            xc.set_alpha(pulse);
            stroke_line(
                pixmap,
                Vec2::new(center.x - xr, yc - xr),
                Vec2::new(center.x + xr, yc + xr),
                outline,
                (6.8 * sc).max(3.0),
                xform,
            );
            stroke_line(
                pixmap,
                Vec2::new(center.x - xr, yc + xr),
                Vec2::new(center.x + xr, yc - xr),
                outline,
                (6.8 * sc).max(3.0),
                xform,
            );
            stroke_line(
                pixmap,
                Vec2::new(center.x - xr, yc - xr),
                Vec2::new(center.x + xr, yc + xr),
                xc,
                (3.6 * sc).max(1.8),
                xform,
            );
            stroke_line(
                pixmap,
                Vec2::new(center.x - xr, yc + xr),
                Vec2::new(center.x + xr, yc - xr),
                xc,
                (3.6 * sc).max(1.8),
                xform,
            );
            // 6 endogenous ions bouncing back up off the closed gate
            for i in 0..6u32 {
                let phase = (real_time * 0.95 + i as f32 * 0.27).fract();
                let bounce = (phase * 2.0 - 1.0).abs(); // 1 -> 0 (hit) -> 1
                let iy = center.y - lobe_h * 1.15 - bounce * 72.0 * sc;
                let ix = center.x + ((i as f32 - 2.5) * 20.0 * sc) * (0.4 + bounce * 0.7);
                let ir = (4.4 * sc).max(2.0);
                fill_circle(pixmap, Vec2::new(ix, iy), ir + 1.0, outline, xform);
                fill_circle(pixmap, Vec2::new(ix, iy), ir, ion_col, xform);
            }
        }
        _ => {}
    }
}

/// Draws a true 2.5D depth-sorted double-stranded DNA helix along any angle `from -> to`,
/// rotating at `spin_hz` and optionally unzipping from `from` into a Y-shaped replication fork.
#[allow(clippy::too_many_arguments)]
pub fn draw_dna_helix(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    from: Vec2,
    to: Vec2,
    width: f32,
    turns: f32,
    active_color: &str,
    spin_hz: f32,
    unzip_at: Option<f32>,
    unzip_duration: f32,
    real_time: f32,
    _idx: u32,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    let diff = to.sub(from);
    let span = diff.len();
    if span <= 24.0 {
        return;
    }
    let dir = diff.scale(1.0 / span);
    let perp = dir.perp();
    let n_steps = (turns * 16.0).round().clamp(24.0, 96.0) as usize;
    let half_w = width * 0.5;
    let unzip_p = match unzip_at {
        Some(ua) if real_time >= ua => {
            smoothstep(((real_time - ua) / unzip_duration.max(0.2)).clamp(0.0, 1.0)) * 0.68
        }
        _ => 0.0,
    };

    let strand_a = resolve_semantic_color(active_color, cfg);
    let strand_b = match cfg.theme {
        Theme::KurzgesagtVector => Color::from_rgba8(168, 118, 255, 255),
        Theme::Blueprint => Color::from_rgba8(255, 198, 96, 255),
        Theme::TintedEngraving => Color::from_rgba8(186, 128, 72, 255),
        Theme::Engraving => cfg.amber,
        Theme::MangaBw => cfg.crimson,
    };
    let outline = match cfg.theme {
        Theme::Blueprint => Color::from_rgba8(216, 240, 255, 255),
        Theme::KurzgesagtVector => Color::from_rgba8(22, 18, 48, 255),
        _ => cfg.ink,
    };
    let at_l = cfg.cyan;
    let at_r = match cfg.theme {
        Theme::Engraving => Color::from_rgba8(182, 140, 62, 255),
        _ => Color::from_rgba8(255, 214, 78, 255),
    };
    let gc_l = resolve_semantic_color("emerald", cfg);
    let gc_r = resolve_semantic_color("coral", cfg);

    let spin = real_time * spin_hz * PI * 2.0;
    let mut pa = Vec::with_capacity(n_steps);
    let mut pb = Vec::with_capacity(n_steps);
    let mut za = Vec::with_capacity(n_steps);
    let mut us = Vec::with_capacity(n_steps);

    for i in 0..n_steps {
        let u = i as f32 / (n_steps - 1) as f32;
        let center_p = from.add(dir.scale(u * span));
        let ang = u * turns * PI * 2.0 + spin;
        let wave = ang.sin();
        let depth = ang.cos(); // +1 front for A, -1 back for A
        let fork_sep = if unzip_p > 0.0 && u < unzip_p {
            let fu = 1.0 - u / unzip_p;
            fu.powf(0.85) * (width * 0.92)
        } else {
            0.0
        };
        let off_a = wave * half_w + fork_sep;
        let off_b = -wave * half_w - fork_sep;
        pa.push(center_p.add(perp.scale(off_a)));
        pb.push(center_p.add(perp.scale(off_b)));
        za.push(depth);
        us.push(u);
    }

    let ribbon_w = (width * 0.16).clamp(5.0, 14.0);
    let rung_w = (width * 0.095).clamp(2.8, 7.5);

    // Pass 1: back sugar-phosphate ribbon segments
    for i in 0..n_steps - 1 {
        let zm = (za[i] + za[i + 1]) * 0.5;
        if zm < 0.0 {
            stroke_line(pixmap, pa[i], pa[i + 1], outline, ribbon_w + 3.4, xform);
            stroke_line(pixmap, pa[i], pa[i + 1], darken(strand_a, 0.68), ribbon_w * 0.92, xform);
        } else {
            stroke_line(pixmap, pb[i], pb[i + 1], outline, ribbon_w + 3.4, xform);
            stroke_line(pixmap, pb[i], pb[i + 1], darken(strand_b, 0.68), ribbon_w * 0.92, xform);
        }
    }

    // Pass 2: complementary base-pair rungs (A-T / G-C)
    let rung_step = (n_steps / (turns * 4.5).round().max(6.0) as usize).max(2);
    for (ri, i) in (0..n_steps).step_by(rung_step).enumerate() {
        let (c_left, c_right) = if ri % 2 == 0 { (at_l, at_r) } else { (gc_l, gc_r) };
        let a = pa[i];
        let b = pb[i];
        let mid = a.lerp(b, 0.5);
        if unzip_p > 0.02 && us[i] < unzip_p - 0.02 {
            // Unzipped template arms carry open half-rungs + snapping nascent partner tips
            let stub_len = (width * 0.24).max(8.0);
            let ab = b.sub(a).norm();
            let a_tip = a.add(ab.scale(stub_len));
            let b_tip = b.sub(ab.scale(stub_len));
            stroke_line(pixmap, a, a_tip, outline, rung_w + 2.4, xform);
            stroke_line(pixmap, a, a_tip, c_left, rung_w, xform);
            stroke_line(pixmap, b, b_tip, outline, rung_w + 2.4, xform);
            stroke_line(pixmap, b, b_tip, c_right, rung_w, xform);

            // Complementary floating nucleotide pip snapping toward open stub near fork
            let near_fork = ((us[i] / unzip_p).clamp(0.0, 1.0)).powi(2);
            let gap_snap = (1.0 - near_fork) * 10.0;
            fill_circle(pixmap, a_tip.add(ab.scale(gap_snap + 5.0)), rung_w * 0.58, c_right, xform);
            fill_circle(pixmap, b_tip.sub(ab.scale(gap_snap + 5.0)), rung_w * 0.58, c_left, xform);
        } else {
            stroke_line(pixmap, a, b, outline, rung_w + 2.8, xform);
            stroke_line(pixmap, a, mid, c_left, rung_w, xform);
            stroke_line(pixmap, mid, b, c_right, rung_w, xform);
            // Tiny hydrogen-bond notch at rung midpoint
            fill_circle(pixmap, mid, rung_w * 0.28, outline, xform);
        }
    }

    // Pass 3: front sugar-phosphate ribbon segments + crisp highlight & glow
    for i in 0..n_steps - 1 {
        let zm = (za[i] + za[i + 1]) * 0.5;
        let (p0, p1, col) = if zm >= 0.0 {
            (pa[i], pa[i + 1], strand_a)
        } else {
            (pb[i], pb[i + 1], strand_b)
        };
        stroke_line(pixmap, p0, p1, outline, ribbon_w + 4.0, xform);
        stroke_line(pixmap, p0, p1, col, ribbon_w, xform);
        stroke_line(
            pixmap,
            p0,
            p1,
            lighten(col, 0.42),
            (ribbon_w * 0.30).max(1.5),
            xform,
        );
        if let Some(gb) = glow_buf.as_deref_mut() {
            let mut gc = col;
            gc.set_alpha(0.32);
            stroke_line(gb, p0, p1, gc, ribbon_w * 1.45, glow_xform);
        }
    }

    // Glowing rotating helicase enzyme collar ring at the replication fork junction
    if unzip_p > 0.02 {
        let fork_pt = from.add(dir.scale(unzip_p * span));
        let hr = (width * 0.44).clamp(16.0, 42.0);
        let heli_col = match cfg.theme {
            Theme::Engraving => Color::from_rgba8(186, 128, 36, 255),
            _ => Color::from_rgba8(255, 224, 102, 255),
        };
        let mut ring = Vec::with_capacity(6);
        let rot = real_time * 2.4;
        for k in 0..6 {
            let a = rot + (k as f32 / 6.0) * PI * 2.0;
            ring.push(fork_pt.add(Vec2::from_angle(a).scale(hr)));
        }
        fill_poly(
            pixmap,
            &ring,
            Color::from_rgba(heli_col.red(), heli_col.green(), heli_col.blue(), 0.24)
                .unwrap_or(heli_col),
            xform,
        );
        stroke_poly(pixmap, &ring, outline, 4.6, xform);
        stroke_poly(pixmap, &ring, heli_col, 2.8, xform);
        fill_circle(pixmap, fork_pt, hr * 0.26, heli_col, xform);
        if let Some(gb) = glow_buf.as_deref_mut() {
            let mut gc = heli_col;
            gc.set_alpha(0.68);
            stroke_poly(gb, &ring, gc, 6.0, glow_xform);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{BreakEvent, BreakMode};

    #[test]
    fn all_eight_bio_kinds_and_actions_render_deterministically() {
        let kinds = [
            BioKind::Neutrophil,
            BioKind::Macrophage,
            BioKind::Rbc,
            BioKind::Platelet,
            BioKind::Lymphocyte,
            BioKind::Antibody,
            BioKind::Bacterium,
            BioKind::Virus,
        ];
        let cfg = ThemeConfig::for_theme(Theme::KurzgesagtVector);
        let mut pm1 = Pixmap::new(800, 450).unwrap();
        let mut pm2 = Pixmap::new(800, 450).unwrap();
        let mut glow = Pixmap::new(400, 225).unwrap();

        for (i, kind) in kinds.iter().enumerate() {
            let x = 80.0 + i as f32 * 90.0;
            let agent = BioAgent {
                id: format!("bio_{}", i),
                kind: *kind,
                pos: [x, 220.0],
                radius: 30.0,
                color: None,
                expressive: i % 2 == 0,
                seed: i as u64 + 1,
                break_event: if *kind == BioKind::Bacterium {
                    Some(BreakEvent {
                        mode: BreakMode::Rupture,
                        crack_at: 1.0,
                        break_at: 1.5,
                        impact_point: Some([-0.5, -0.2]),
                        shard_count: Some(12),
                        force: Some(1.0),
                        seed: Some(9),
                    })
                } else {
                    None
                },
                meta: crate::schema::LayerMeta::default(),
                actions: vec![match i % 7 {
                    0 => BioAction::Idle {
                        t_start: 0.0,
                        t_end: 3.0,
                    },
                    1 => BioAction::CrawlTo {
                        t_start: 0.0,
                        t_end: 3.0,
                        to: [x + 40.0, 240.0],
                        wobble: 0.8,
                    },
                    2 => BioAction::FlowAlong {
                        t_start: 0.0,
                        t_end: 3.0,
                        points: vec![[x - 20.0, 200.0], [x + 30.0, 250.0]],
                        spin_deg_s: 30.0,
                        wrap: false,
                        start_s: None,
                        speed: None,
                    },
                    3 => BioAction::Engulf {
                        t_start: 0.0,
                        t_end: 3.0,
                        target: [x + 45.0, 220.0],
                        reach: 32.0,
                    },
                    4 => BioAction::Bind {
                        t_start: 0.0,
                        t_end: 3.0,
                        target: [x + 40.0, 200.0],
                    },
                    5 => BioAction::Degranulate {
                        t_start: 0.0,
                        t_end: 3.0,
                        target: [x + 70.0, 220.0],
                        count: 10,
                    },
                    _ => BioAction::Divide {
                        t_start: 0.0,
                        t_end: 3.0,
                        split_offset: [55.0, 0.0],
                    },
                }],
            };
            draw_bio_agent(
                &mut pm1,
                Some(&mut glow),
                &agent,
                i as u32,
                1.8,
                420.0,
                &cfg,
                Transform::identity(),
                Transform::from_scale(0.5, 0.5),
            );
            draw_bio_agent(
                &mut pm2,
                None,
                &agent,
                i as u32,
                1.8,
                420.0,
                &cfg,
                Transform::identity(),
                Transform::from_scale(0.5, 0.5),
            );
        }
        assert!(pm1.data().iter().any(|&v| v != 0));
        assert_eq!(pm1.data(), pm2.data(), "bio rendering must be deterministic");
    }

    fn make_test_bio(kind: BioKind, pos: [f32; 2], actions: Vec<BioAction>) -> BioAgent {
        BioAgent {
            id: "test_bio".to_string(),
            kind,
            pos,
            radius: 30.0,
            color: None,
            expressive: true,
            seed: 7,
            break_event: None,
            actions,
            meta: crate::schema::LayerMeta::default(),
        }
    }

    #[test]
    fn divide_persists_after_completion() {
        let off = [68.0, -18.0];
        let agent = make_test_bio(
            BioKind::Lymphocyte,
            [500.0, 400.0],
            vec![BioAction::Divide {
                t_start: 0.0,
                t_end: 1.0,
                split_offset: off,
            }],
        );
        let st = evaluate_bio_state(&agent, 2.0);
        let (got_off, got_u) = st.divide.expect("divide state must persist after t_end");
        assert!((got_off.x - off[0]).abs() < 1e-4);
        assert!((got_off.y - off[1]).abs() < 1e-4);
        assert!((got_u - 1.0).abs() < 1e-4);
    }

    #[test]
    fn bind_and_crawl_persist_end_state() {
        let crawler = make_test_bio(
            BioKind::Neutrophil,
            [200.0, 300.0],
            vec![BioAction::CrawlTo {
                t_start: 0.0,
                t_end: 1.0,
                to: [500.0, 420.0],
                wobble: 0.7,
            }],
        );
        let cs = evaluate_bio_state(&crawler, 3.0);
        assert!((cs.pos.x - 500.0).abs() < 1e-3);
        assert!((cs.pos.y - 420.0).abs() < 1e-3);
        assert!(cs.heading.abs() > 0.1, "heading must persist after crawl_to");

        let binder = make_test_bio(
            BioKind::Antibody,
            [200.0, 200.0],
            vec![BioAction::Bind {
                t_start: 0.0,
                t_end: 1.0,
                target: [400.0, 350.0],
            }],
        );
        let at_end = evaluate_bio_state(&binder, 1.0);
        let later = evaluate_bio_state(&binder, 3.0);
        assert!((later.pos.x - at_end.pos.x).abs() < 1e-3);
        assert!((later.pos.y - at_end.pos.y).abs() < 1e-3);
        assert!((later.rot_rad - at_end.rot_rad).abs() < 1e-4);
    }

    #[test]
    fn wrap_flow_is_continuous() {
        let agent = make_test_bio(
            BioKind::Rbc,
            [50.0, 200.0],
            vec![BioAction::FlowAlong {
                t_start: 0.0,
                t_end: 10.0,
                points: vec![[0.0, 200.0], [1000.0, 200.0]],
                spin_deg_s: 30.0,
                wrap: true,
                start_s: Some(50.0),
                speed: Some(100.0),
            }],
        );
        let mut prev = evaluate_bio_state(&agent, 0.0).pos;
        let mut wraps = 0u32;
        for f in 1..300u32 {
            let t = f as f32 / 30.0;
            let cur = evaluate_bio_state(&agent, t).pos;
            let dx = (cur.x - prev.x).abs();
            if dx > 20.0 {
                wraps += 1;
                assert!(dx > 900.0, "unexpected mid-path jump dx={} at t={}", dx, t);
            }
            prev = cur;
        }
        assert_eq!(wraps, 1, "expected exactly 1 seamless wrap in 10s");
    }
}
