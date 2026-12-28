//! Arbitrary SVG 1.1 vector path parser, cache, multi-stop gradient builder,
//! and clipped vector path renderer (Step 3.2).
//!
//! 100% pure-CPU zero-dependency Rust targeting `tiny-skia 0.12`.

use crate::schema::{
    LayerMeta, PaintSpec, Scene, SchematicNode, StrokeLineCap, StrokeLineJoin, StrokeSpec,
    VectorFillRule,
};
use crate::subtitles::parse_subtitle_color;
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint, Path,
    PathBuilder, Pixmap, Point, RadialGradient, SpreadMode, Stroke, StrokeDash, Transform,
};

/// Immutable, `Arc`-shared cache of pre-parsed `tiny_skia::Path` objects for lock-free `rayon` rendering.
#[derive(Default, Clone)]
pub struct VectorPathCache {
    paths: HashMap<String, Arc<Path>>,
}

impl VectorPathCache {
    pub fn new() -> Self {
        Self {
            paths: HashMap::new(),
        }
    }

    pub fn get(&self, id: &str) -> Option<&Arc<Path>> {
        self.paths.get(id)
    }

    pub fn preparse_for_scene(scene: &Scene) -> Self {
        let mut cache = Self::new();
        for node in &scene.schematics {
            if let SchematicNode::VectorPath { id, d, .. } = node {
                if let Ok(path) = parse_svg_path(d) {
                    cache.paths.insert(id.clone(), Arc::new(path));
                }
            }
        }
        cache
    }
}

// ---------------------------------------------------------------------------
// SVG 1.1 Path `d` Parser
// ---------------------------------------------------------------------------

struct PathScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> PathScanner<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws_and_commas(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\r' | b'\n' | b',' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn is_eof(&mut self) -> bool {
        self.skip_ws_and_commas();
        self.pos >= self.bytes.len()
    }

    fn next_command_if_present(&mut self) -> Option<char> {
        self.skip_ws_and_commas();
        let b = self.peek()?;
        if b.is_ascii_alphabetic() {
            self.pos += 1;
            Some(b as char)
        } else {
            None
        }
    }

    fn next_number(&mut self, cmd: char) -> Result<f32, String> {
        self.skip_ws_and_commas();
        let start = self.pos;
        if start >= self.bytes.len() {
            return Err(format!(
                "SVG path error at byte {}: unexpected end of input expecting number for '{}'",
                start, cmd
            ));
        }

        // Optional sign
        if matches!(self.peek(), Some(b'+') | Some(b'-')) {
            self.pos += 1;
        }

        let mut has_digits = false;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                has_digits = true;
                self.pos += 1;
            } else {
                break;
            }
        }

        // Optional decimal fraction
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    has_digits = true;
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }

        if !has_digits {
            let found = self
                .peek()
                .map(|b| format!("'{}'", b as char))
                .unwrap_or_else(|| "EOF".to_string());
            return Err(format!(
                "SVG path error at byte {}: expected number for '{}', found {}",
                start, cmd, found
            ));
        }

        // Optional exponent
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            let exp_pos = self.pos;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.pos += 1;
            }
            let mut exp_digits = false;
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    exp_digits = true;
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if !exp_digits {
                return Err(format!(
                    "SVG path error at byte {}: malformed exponent for '{}'",
                    exp_pos, cmd
                ));
            }
        }

        let slice = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| format!("SVG path error at byte {}: invalid UTF-8", start))?;
        let v: f32 = slice.parse().map_err(|_| {
            format!(
                "SVG path error at byte {}: invalid float '{}' for '{}'",
                start, slice, cmd
            )
        })?;
        if !v.is_finite() {
            return Err(format!(
                "SVG path error at byte {}: non-finite float '{}' for '{}'",
                start, slice, cmd
            ));
        }
        Ok(v)
    }

    /// Parses a single SVG elliptical arc flag (`0` or `1`), supporting packed flags like `01`.
    fn next_flag(&mut self, cmd: char) -> Result<bool, String> {
        self.skip_ws_and_commas();
        let pos = self.pos;
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                Ok(false)
            }
            Some(b'1') => {
                self.pos += 1;
                Ok(true)
            }
            Some(b) => Err(format!(
                "SVG path error at byte {}: expected arc flag '0' or '1' for '{}', found '{}'",
                pos, cmd, b as char
            )),
            None => Err(format!(
                "SVG path error at byte {}: unexpected end of input expecting arc flag for '{}'",
                pos, cmd
            )),
        }
    }
}

/// Converts an SVG endpoint-parameterized elliptical arc to cubic Bezier curves
/// following W3C SVG 1.1 Appendix F.6.5 / F.6.6.
#[allow(clippy::too_many_arguments)]
fn push_svg_arc_as_cubics(
    pb: &mut PathBuilder,
    x1: f64,
    y1: f64,
    rx_in: f64,
    ry_in: f64,
    x_rot_deg: f64,
    large_arc: bool,
    sweep: bool,
    x2: f64,
    y2: f64,
) {
    if (x1 - x2).abs() < 1e-9 && (y1 - y2).abs() < 1e-9 {
        return;
    }
    let mut rx = rx_in.abs();
    let mut ry = ry_in.abs();
    if rx < 1e-9 || ry < 1e-9 {
        pb.line_to(x2 as f32, y2 as f32);
        return;
    }

    let phi = x_rot_deg.to_radians();
    let cos_phi = phi.cos();
    let sin_phi = phi.sin();

    // F.6.5.1: compute (x1', y1')
    let dx2 = (x1 - x2) * 0.5;
    let dy2 = (y1 - y2) * 0.5;
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;

    // F.6.6.3: ensure radii are large enough
    let mut rx2 = rx * rx;
    let mut ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let lambda = x1p2 / rx2 + y1p2 / ry2;
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
        rx2 = rx * rx;
        ry2 = ry * ry;
    }

    // F.6.5.2: compute (cx', cy')
    let num = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let den = (rx2 * y1p2 + ry2 * x1p2).max(1e-18);
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).sqrt();
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * (-ry * x1p / rx);

    // F.6.5.3: compute (cx, cy)
    let cx = cos_phi * cxp - sin_phi * cyp + (x1 + x2) * 0.5;
    let cy = sin_phi * cxp + cos_phi * cyp + (y1 + y2) * 0.5;

    let angle_between = |ux: f64, uy: f64, vx: f64, vy: f64| -> f64 {
        let dot = ux * vx + uy * vy;
        let det = ux * vy - uy * vx;
        det.atan2(dot)
    };

    // F.6.5.5 & F.6.5.6: start angle and sweep angle
    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = angle_between(1.0, 0.0, ux, uy);
    let mut dtheta = angle_between(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += TAU;
    }

    // Split into <= 90 deg segments and approximate each with a cubic Bezier
    let segs = (dtheta.abs() / FRAC_PI_2).ceil().clamp(1.0, 32.0) as usize;
    let step = dtheta / segs as f64;
    let t_alpha = (4.0 / 3.0) * (step * 0.25).tan();

    let map_pt = |ex: f64, ey: f64| -> (f32, f32) {
        let sx = ex * rx;
        let sy = ey * ry;
        let wx = cos_phi * sx - sin_phi * sy + cx;
        let wy = sin_phi * sx + cos_phi * sy + cy;
        (wx as f32, wy as f32)
    };

    let mut cur_t = theta1;
    for _ in 0..segs {
        let next_t = cur_t + step;
        let (s1, c1) = cur_t.sin_cos();
        let (s2, c2) = next_t.sin_cos();

        let p1x = c1 - t_alpha * s1;
        let p1y = s1 + t_alpha * c1;
        let p2x = c2 + t_alpha * s2;
        let p2y = s2 - t_alpha * c2;

        let (x1c, y1c) = map_pt(p1x, p1y);
        let (x2c, y2c) = map_pt(p2x, p2y);
        let (x3c, y3c) = map_pt(c2, s2);
        pb.cubic_to(x1c, y1c, x2c, y2c, x3c, y3c);

        cur_t = next_t;
    }
    // Keep exact endpoint check finite
    let _ = PI;
}

/// Parses an SVG 1.1 path `d` string into a `tiny_skia::Path`.
pub fn parse_svg_path(d: &str) -> Result<Path, String> {
    if d.trim().is_empty() {
        return Err("SVG path error: path data 'd' is empty".to_string());
    }
    let mut sc = PathScanner::new(d);
    let mut pb = PathBuilder::new();

    let mut cur = [0.0f32; 2];
    let mut subpath_start = [0.0f32; 2];
    let mut last_ctrl: Option<[f32; 2]> = None;
    let mut prev_cmd: char = '\0';
    let mut active_cmd: char = '\0';
    let mut saw_any_cmd = false;

    while !sc.is_eof() {
        if let Some(ch) = sc.next_command_if_present() {
            active_cmd = ch;
            saw_any_cmd = true;
        } else if active_cmd == '\0' {
            return Err(format!(
                "SVG path error at byte {}: path must begin with a command letter (e.g. 'M')",
                sc.pos
            ));
        }

        match active_cmd {
            'M' | 'm' => {
                let rel = active_cmd == 'm';
                let x = sc.next_number(active_cmd)?;
                let y = sc.next_number(active_cmd)?;
                let p = if rel {
                    [cur[0] + x, cur[1] + y]
                } else {
                    [x, y]
                };
                pb.move_to(p[0], p[1]);
                cur = p;
                subpath_start = p;
                last_ctrl = None;
                prev_cmd = active_cmd;
                // SVG spec: subsequent coordinate pairs after M/m are implicit L/l
                active_cmd = if rel { 'l' } else { 'L' };
            }
            'L' | 'l' => {
                let rel = active_cmd == 'l';
                let x = sc.next_number(active_cmd)?;
                let y = sc.next_number(active_cmd)?;
                let p = if rel {
                    [cur[0] + x, cur[1] + y]
                } else {
                    [x, y]
                };
                pb.line_to(p[0], p[1]);
                cur = p;
                last_ctrl = None;
                prev_cmd = active_cmd;
            }
            'H' | 'h' => {
                let rel = active_cmd == 'h';
                let x = sc.next_number(active_cmd)?;
                let nx = if rel { cur[0] + x } else { x };
                pb.line_to(nx, cur[1]);
                cur[0] = nx;
                last_ctrl = None;
                prev_cmd = active_cmd;
            }
            'V' | 'v' => {
                let rel = active_cmd == 'v';
                let y = sc.next_number(active_cmd)?;
                let ny = if rel { cur[1] + y } else { y };
                pb.line_to(cur[0], ny);
                cur[1] = ny;
                last_ctrl = None;
                prev_cmd = active_cmd;
            }
            'C' | 'c' => {
                let rel = active_cmd == 'c';
                let x1 = sc.next_number(active_cmd)?;
                let y1 = sc.next_number(active_cmd)?;
                let x2 = sc.next_number(active_cmd)?;
                let y2 = sc.next_number(active_cmd)?;
                let x = sc.next_number(active_cmd)?;
                let y = sc.next_number(active_cmd)?;
                let (c1, c2, p) = if rel {
                    (
                        [cur[0] + x1, cur[1] + y1],
                        [cur[0] + x2, cur[1] + y2],
                        [cur[0] + x, cur[1] + y],
                    )
                } else {
                    ([x1, y1], [x2, y2], [x, y])
                };
                pb.cubic_to(c1[0], c1[1], c2[0], c2[1], p[0], p[1]);
                last_ctrl = Some(c2);
                cur = p;
                prev_cmd = active_cmd;
            }
            'S' | 's' => {
                let rel = active_cmd == 's';
                let x2 = sc.next_number(active_cmd)?;
                let y2 = sc.next_number(active_cmd)?;
                let x = sc.next_number(active_cmd)?;
                let y = sc.next_number(active_cmd)?;
                let c1 = match (prev_cmd, last_ctrl) {
                    ('C' | 'c' | 'S' | 's', Some(lc)) => {
                        [2.0 * cur[0] - lc[0], 2.0 * cur[1] - lc[1]]
                    }
                    _ => cur,
                };
                let (c2, p) = if rel {
                    ([cur[0] + x2, cur[1] + y2], [cur[0] + x, cur[1] + y])
                } else {
                    ([x2, y2], [x, y])
                };
                pb.cubic_to(c1[0], c1[1], c2[0], c2[1], p[0], p[1]);
                last_ctrl = Some(c2);
                cur = p;
                prev_cmd = active_cmd;
            }
            'Q' | 'q' => {
                let rel = active_cmd == 'q';
                let x1 = sc.next_number(active_cmd)?;
                let y1 = sc.next_number(active_cmd)?;
                let x = sc.next_number(active_cmd)?;
                let y = sc.next_number(active_cmd)?;
                let (c1, p) = if rel {
                    ([cur[0] + x1, cur[1] + y1], [cur[0] + x, cur[1] + y])
                } else {
                    ([x1, y1], [x, y])
                };
                pb.quad_to(c1[0], c1[1], p[0], p[1]);
                last_ctrl = Some(c1);
                cur = p;
                prev_cmd = active_cmd;
            }
            'T' | 't' => {
                let rel = active_cmd == 't';
                let x = sc.next_number(active_cmd)?;
                let y = sc.next_number(active_cmd)?;
                let c1 = match (prev_cmd, last_ctrl) {
                    ('Q' | 'q' | 'T' | 't', Some(lc)) => {
                        [2.0 * cur[0] - lc[0], 2.0 * cur[1] - lc[1]]
                    }
                    _ => cur,
                };
                let p = if rel {
                    [cur[0] + x, cur[1] + y]
                } else {
                    [x, y]
                };
                pb.quad_to(c1[0], c1[1], p[0], p[1]);
                last_ctrl = Some(c1);
                cur = p;
                prev_cmd = active_cmd;
            }
            'A' | 'a' => {
                let rel = active_cmd == 'a';
                let rx = sc.next_number(active_cmd)?;
                let ry = sc.next_number(active_cmd)?;
                let x_rot = sc.next_number(active_cmd)?;
                let large_arc = sc.next_flag(active_cmd)?;
                let sweep = sc.next_flag(active_cmd)?;
                let x = sc.next_number(active_cmd)?;
                let y = sc.next_number(active_cmd)?;
                let p = if rel {
                    [cur[0] + x, cur[1] + y]
                } else {
                    [x, y]
                };
                push_svg_arc_as_cubics(
                    &mut pb,
                    cur[0] as f64,
                    cur[1] as f64,
                    rx as f64,
                    ry as f64,
                    x_rot as f64,
                    large_arc,
                    sweep,
                    p[0] as f64,
                    p[1] as f64,
                );
                cur = p;
                last_ctrl = None;
                prev_cmd = active_cmd;
            }
            'Z' | 'z' => {
                pb.close();
                cur = subpath_start;
                last_ctrl = None;
                prev_cmd = active_cmd;
                active_cmd = '\0';
            }
            other => {
                return Err(format!(
                    "SVG path error at byte {}: unsupported command '{}'",
                    sc.pos.saturating_sub(1),
                    other
                ));
            }
        }
    }

    if !saw_any_cmd {
        return Err("SVG path error: no commands found".to_string());
    }
    pb.finish()
        .ok_or_else(|| "SVG path error: failed to construct finite path".to_string())
}

// ---------------------------------------------------------------------------
// Paint, Gradient & Validation Helpers
// ---------------------------------------------------------------------------

pub fn resolve_paint_color(raw: &str) -> Result<Color, String> {
    if let Ok(c) = parse_subtitle_color(raw) {
        return Ok(c);
    }
    match raw.trim().to_ascii_lowercase().as_str() {
        "primary" => Ok(Color::from_rgba8(56, 232, 255, 255)),
        "teal" => Ok(Color::from_rgba8(20, 184, 166, 255)),
        "emerald" => Ok(Color::from_rgba8(16, 185, 129, 255)),
        "violet" => Ok(Color::from_rgba8(139, 92, 246, 255)),
        "coral" => Ok(Color::from_rgba8(255, 127, 102, 255)),
        "rose" => Ok(Color::from_rgba8(244, 63, 94, 255)),
        "ivory" => Ok(Color::from_rgba8(247, 244, 236, 255)),
        "white" => Ok(Color::from_rgba8(255, 255, 255, 255)),
        "black" => Ok(Color::from_rgba8(12, 14, 22, 255)),
        _ => Err(format!("unknown color '{}'", raw)),
    }
}

pub fn validate_paint_spec(spec: &PaintSpec, label: &str, errs: &mut Vec<String>) {
    match spec {
        PaintSpec::Solid(s) => {
            if let Err(e) = resolve_paint_color(s) {
                errs.push(format!("{}: {}", label, e));
            }
        }
        PaintSpec::LinearGradient { from, to, stops } => {
            if !from[0].is_finite() || !from[1].is_finite() || !to[0].is_finite() || !to[1].is_finite() {
                errs.push(format!("{}: linear_gradient endpoints must be finite", label));
            }
            if stops.len() < 2 {
                errs.push(format!(
                    "{}: linear_gradient requires >= 2 stops (got {})",
                    label,
                    stops.len()
                ));
            }
            for (si, (pos, col)) in stops.iter().enumerate() {
                if !pos.is_finite() {
                    errs.push(format!("{}: linear_gradient stop[{}] offset must be finite", label, si));
                }
                if let Err(e) = resolve_paint_color(col) {
                    errs.push(format!("{}: linear_gradient stop[{}] {}", label, si, e));
                }
            }
        }
        PaintSpec::RadialGradient {
            center,
            radius,
            focal,
            stops,
        } => {
            if !center[0].is_finite() || !center[1].is_finite() {
                errs.push(format!("{}: radial_gradient center must be finite", label));
            }
            if !radius.is_finite() || *radius <= 0.0 {
                errs.push(format!(
                    "{}: radial_gradient radius must be finite and > 0.0 (got {})",
                    label, radius
                ));
            }
            if let Some(f) = focal {
                if !f[0].is_finite() || !f[1].is_finite() {
                    errs.push(format!("{}: radial_gradient focal must be finite", label));
                }
            }
            if stops.len() < 2 {
                errs.push(format!(
                    "{}: radial_gradient requires >= 2 stops (got {})",
                    label,
                    stops.len()
                ));
            }
            for (si, (pos, col)) in stops.iter().enumerate() {
                if !pos.is_finite() {
                    errs.push(format!("{}: radial_gradient stop[{}] offset must be finite", label, si));
                }
                if let Err(e) = resolve_paint_color(col) {
                    errs.push(format!("{}: radial_gradient stop[{}] {}", label, si, e));
                }
            }
        }
    }
}

pub fn build_paint(spec: &PaintSpec) -> Option<Paint<'static>> {
    match spec {
        PaintSpec::Solid(s) => {
            let col = resolve_paint_color(s).ok()?;
            let mut p = Paint::default();
            p.set_color(col);
            p.anti_alias = true;
            Some(p)
        }
        PaintSpec::LinearGradient { from, to, stops } => {
            let mut sorted: Vec<(f32, Color)> = stops
                .iter()
                .filter_map(|(pos, col)| {
                    Some((pos.clamp(0.0, 1.0), resolve_paint_color(col).ok()?))
                })
                .collect();
            if sorted.len() < 2 {
                return None;
            }
            sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
            let g_stops: Vec<GradientStop> = sorted
                .into_iter()
                .map(|(p, c)| GradientStop::new(p, c))
                .collect();
            let shader = LinearGradient::new(
                Point::from_xy(from[0], from[1]),
                Point::from_xy(to[0], to[1]),
                g_stops,
                SpreadMode::Pad,
                Transform::identity(),
            )?;
            let mut p = Paint::default();
            p.shader = shader;
            p.anti_alias = true;
            Some(p)
        }
        PaintSpec::RadialGradient {
            center,
            radius,
            focal,
            stops,
        } => {
            if *radius <= 1e-4 {
                return None;
            }
            let mut sorted: Vec<(f32, Color)> = stops
                .iter()
                .filter_map(|(pos, col)| {
                    Some((pos.clamp(0.0, 1.0), resolve_paint_color(col).ok()?))
                })
                .collect();
            if sorted.len() < 2 {
                return None;
            }
            sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
            let g_stops: Vec<GradientStop> = sorted
                .into_iter()
                .map(|(p, c)| GradientStop::new(p, c))
                .collect();
            let start = focal.unwrap_or(*center);
            let shader = RadialGradient::new(
                Point::from_xy(start[0], start[1]),
                0.0,
                Point::from_xy(center[0], center[1]),
                *radius,
                g_stops,
                SpreadMode::Pad,
                Transform::identity(),
            )?;
            let mut p = Paint::default();
            p.shader = shader;
            p.anti_alias = true;
            Some(p)
        }
    }
}

pub fn node_transform(at: [f32; 2], scale: [f32; 2], rot_deg: f32) -> Transform {
    Transform::from_translate(at[0], at[1])
        .pre_rotate(rot_deg)
        .pre_scale(scale[0], scale[1])
}

fn entity_local_xf(meta: &LayerMeta, origin: [f32; 2], t: f32) -> Transform {
    if !meta.keyframes.has_spatial_transform() {
        return Transform::identity();
    }
    let pos = meta.keyframes.pos.eval(t, origin);
    let scale = meta.keyframes.scale.eval(t, [1.0, 1.0]);
    let rot_deg = meta.keyframes.rot_deg.eval(t, 0.0);
    Transform::from_translate(pos[0], pos[1])
        .pre_rotate(rot_deg)
        .pre_scale(scale[0], scale[1])
        .pre_translate(-origin[0], -origin[1])
}

/// Renders a `SchematicNode::VectorPath` with optional `clip_to` mask referencing another `VectorPath`.
#[allow(clippy::too_many_arguments)]
pub fn draw_vector_path(
    pixmap: &mut Pixmap,
    scratch_mask: &mut Mask,
    vector_paths: &VectorPathCache,
    scene: &Scene,
    id: &str,
    at: [f32; 2],
    scale: [f32; 2],
    rot_deg: f32,
    fill: Option<&PaintSpec>,
    stroke: Option<&StrokeSpec>,
    clip_to: Option<&str>,
    fill_rule: VectorFillRule,
    t: f32,
    cam_xform: Transform,
    xform: Transform,
) {
    let Some(path) = vector_paths.get(id) else {
        return;
    };
    let draw_xf = xform.pre_concat(node_transform(at, scale, rot_deg));
    let skia_fill_rule = match fill_rule {
        VectorFillRule::Winding => FillRule::Winding,
        VectorFillRule::EvenOdd => FillRule::EvenOdd,
    };

    // Prepare clip mask if `clip_to` references another VectorPath
    let mut temp_mask: Option<Mask> = None;
    let using_scratch_mask = if let Some(cid) = clip_to {
        let clip_node = scene.schematics.iter().find_map(|n| match n {
            SchematicNode::VectorPath {
                id: nid,
                at: cat,
                scale: cscale,
                rot_deg: crot,
                fill_rule: cfr,
                meta: cmeta,
                ..
            } if nid == cid => Some((*cat, *cscale, *crot, *cfr, cmeta)),
            _ => None,
        });
        let clip_path = vector_paths.get(cid);
        if let (Some((cat, cscale, crot, cfr, cmeta)), Some(cp)) = (clip_node, clip_path) {
            let clip_local = entity_local_xf(cmeta, cat, t);
            let clip_xf = cam_xform
                .pre_concat(clip_local)
                .pre_concat(node_transform(cat, cscale, crot));
            let c_rule = match cfr {
                VectorFillRule::Winding => FillRule::Winding,
                VectorFillRule::EvenOdd => FillRule::EvenOdd,
            };
            if pixmap.width() == scratch_mask.width() && pixmap.height() == scratch_mask.height() {
                scratch_mask.data_mut().fill(0);
                scratch_mask.fill_path(cp, c_rule, true, clip_xf);
                true
            } else {
                let mut m = Mask::new(pixmap.width(), pixmap.height()).expect("valid temp clip mask");
                m.fill_path(cp, c_rule, true, clip_xf);
                temp_mask = Some(m);
                false
            }
        } else {
            false
        }
    } else {
        false
    };

    let active_mask: Option<&Mask> = if using_scratch_mask {
        Some(scratch_mask)
    } else {
        temp_mask.as_ref()
    };

    if let Some(fill_spec) = fill {
        if let Some(paint) = build_paint(fill_spec) {
            pixmap.fill_path(path, &paint, skia_fill_rule, draw_xf, active_mask);
        }
    }

    if let Some(stroke_spec) = stroke {
        if stroke_spec.width > 0.0 {
            if let Some(paint) = build_paint(&stroke_spec.color) {
                let dash = if stroke_spec.dash.len() >= 2
                    && stroke_spec.dash.iter().all(|v| v.is_finite() && *v > 0.0)
                {
                    StrokeDash::new(stroke_spec.dash.clone(), 0.0)
                } else {
                    None
                };
                let st = Stroke {
                    width: stroke_spec.width,
                    line_cap: match stroke_spec.line_cap {
                        StrokeLineCap::Butt => LineCap::Butt,
                        StrokeLineCap::Round => LineCap::Round,
                        StrokeLineCap::Square => LineCap::Square,
                    },
                    line_join: match stroke_spec.line_join {
                        StrokeLineJoin::Miter => LineJoin::Miter,
                        StrokeLineJoin::Round => LineJoin::Round,
                        StrokeLineJoin::Bevel => LineJoin::Bevel,
                    },
                    dash,
                    ..Stroke::default()
                };
                pixmap.stroke_path(path, &paint, &st, draw_xf, active_mask);
            }
        }
    }

    if using_scratch_mask {
        scratch_mask.data_mut().fill(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_svg_commands_implicit_lines_and_packed_arc_flags() {
        let d = "M0 0 10 0 L20 10 l10,0 H40 h5 V20 v5 C50 25 55 10 60 15 c5 0 10 5 15 0 \
                 S90 25 95 15 s10 -5 15 0 Q120 0 130 15 q10 15 20 0 T170 15 t20 0 \
                 A25 25 0 01215 40 a15,15 -30 10-20,25 Z";
        let path = parse_svg_path(d).expect("valid full SVG command path");
        let bounds = path.bounds();
        assert!(bounds.left().is_finite() && bounds.right() > 200.0);
        assert!(bounds.top().is_finite() && bounds.bottom() > 50.0);
    }

    #[test]
    fn svg_arc_endpoint_and_degenerate_line_accuracy() {
        let path = parse_svg_path("M 0 0 A 50 50 0 0 1 100 0 A 0 0 0 0 0 120 20").unwrap();
        let last_pt = path.points().last().copied().unwrap();
        assert!((last_pt.x - 120.0).abs() < 0.05);
        assert!((last_pt.y - 20.0).abs() < 0.05);
    }

    #[test]
    fn malformed_svg_path_returns_clear_error_with_offset() {
        let err1 = parse_svg_path("10 20").unwrap_err();
        assert!(err1.contains("byte 0") && err1.contains("command"), "got: {}", err1);

        let err2 = parse_svg_path("M 0 0 X 10 20").unwrap_err();
        assert!(err2.contains("unsupported command 'X'"), "got: {}", err2);

        let err3 = parse_svg_path("M 0 0 A 20 20 0 2 0 40 0").unwrap_err();
        assert!(err3.contains("arc flag"), "got: {}", err3);
    }

    #[test]
    fn gradient_stops_clamp_and_sort_cleanly() {
        let lin = PaintSpec::LinearGradient {
            from: [0.0, 0.0],
            to: [100.0, 0.0],
            stops: vec![
                (1.4, "#FF3B7F".to_string()),
                (-0.2, "#38E8FF".to_string()),
                (0.5, "#6366F1".to_string()),
            ],
        };
        assert!(build_paint(&lin).is_some());

        let rad = PaintSpec::RadialGradient {
            center: [50.0, 50.0],
            radius: 60.0,
            focal: Some([35.0, 35.0]),
            stops: vec![(0.0, "#FFFFFF".to_string()), (1.0, "#38E8FF".to_string())],
        };
        assert!(build_paint(&rad).is_some());
    }
}
