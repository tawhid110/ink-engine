//! Arbitrary SVG 1.1 vector path parser, cache, multi-stop gradient builder,
//! and clipped vector path renderer (Step 3.2).
//!
//! 100% pure-CPU zero-dependency Rust targeting `tiny-skia 0.12`.

use crate::schema::{
    LayerMeta, PaintSpec, Scene, SchematicNode, ScreentoneKind, StrokeLineCap, StrokeLineJoin,
    StrokeSpec, VectorFillRule,
};
use crate::subtitles::parse_subtitle_color;
use crate::timeline::Track;
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint, Path,
    PathBuilder, PathSegment, Pixmap, Point, RadialGradient, SpreadMode, Stroke, StrokeDash,
    Transform,
};

const MORPH_SAMPLES: usize = 256;

/// Pre-aligned 256-sample morph pair eliminating winding twists between source and target shapes.
pub struct MorphPair {
    src: Vec<[f32; 2]>,
    dst: Vec<[f32; 2]>,
    closed: bool,
}

impl MorphPair {
    pub fn build(src_path: &Path, dst_path: &Path) -> Option<Self> {
        let src_polys = flatten_path_to_polylines(src_path);
        let dst_polys = flatten_path_to_polylines(dst_path);
        let (src_poly, src_closed) = src_polys.into_iter().max_by(|a, b| {
            polyline_length(&a.0, a.1).total_cmp(&polyline_length(&b.0, b.1))
        })?;
        let (dst_poly, dst_closed) = dst_polys.into_iter().max_by(|a, b| {
            polyline_length(&a.0, a.1).total_cmp(&polyline_length(&b.0, b.1))
        })?;
        let closed = src_closed && dst_closed;
        let src = resample_polyline(&src_poly, src_closed, MORPH_SAMPLES);
        let mut dst_fwd = resample_polyline(&dst_poly, dst_closed, MORPH_SAMPLES);
        if src.len() != MORPH_SAMPLES || dst_fwd.len() != MORPH_SAMPLES {
            return None;
        }
        let mut dst_rev = dst_fwd.clone();
        dst_rev.reverse();

        let (shift_fwd, err_fwd) = best_cyclic_shift(&src, &dst_fwd, closed);
        let (shift_rev, err_rev) = best_cyclic_shift(&src, &dst_rev, closed);
        let dst = if err_rev < err_fwd {
            dst_rev.rotate_left(shift_rev);
            dst_rev
        } else {
            dst_fwd.rotate_left(shift_fwd);
            dst_fwd
        };
        Some(Self { src, dst, closed })
    }

    pub fn eval_path(&self, u: f32) -> Option<Path> {
        let u = u.clamp(0.0, 1.0);
        let inv = 1.0 - u;
        let mut pb = PathBuilder::new();
        for i in 0..self.src.len() {
            let x = self.src[i][0] * inv + self.dst[i][0] * u;
            let y = self.src[i][1] * inv + self.dst[i][1] * u;
            if i == 0 {
                pb.move_to(x, y);
            } else {
                pb.line_to(x, y);
            }
        }
        if self.closed {
            pb.close();
        }
        pb.finish()
    }
}

fn best_cyclic_shift(src: &[[f32; 2]], dst: &[[f32; 2]], closed: bool) -> (usize, f64) {
    let n = src.len();
    if !closed {
        let mut err = 0.0f64;
        for i in 0..n {
            let dx = (src[i][0] - dst[i][0]) as f64;
            let dy = (src[i][1] - dst[i][1]) as f64;
            err += dx * dx + dy * dy;
        }
        return (0, err);
    }
    let mut best_shift = 0usize;
    let mut best_err = f64::INFINITY;
    for shift in (0..n).step_by(2) {
        let mut err = 0.0f64;
        for i in (0..n).step_by(4) {
            let j = (i + shift) % n;
            let dx = (src[i][0] - dst[j][0]) as f64;
            let dy = (src[i][1] - dst[j][1]) as f64;
            err += dx * dx + dy * dy;
        }
        if err < best_err {
            best_err = err;
            best_shift = shift;
        }
    }
    // Refine ±2 around best coarse shift
    let mut refined = best_shift;
    for delta in -2i32..=2 {
        let shift = (best_shift as i32 + delta).rem_euclid(n as i32) as usize;
        let mut err = 0.0f64;
        for i in 0..n {
            let j = (i + shift) % n;
            let dx = (src[i][0] - dst[j][0]) as f64;
            let dy = (src[i][1] - dst[j][1]) as f64;
            err += dx * dx + dy * dy;
        }
        if err < best_err {
            best_err = err;
            refined = shift;
        }
    }
    (refined, best_err)
}

/// Flattens a `tiny_skia::Path` into polylines `(points, is_closed)`.
pub fn flatten_path_to_polylines(path: &Path) -> Vec<(Vec<[f32; 2]>, bool)> {
    let mut polys: Vec<(Vec<[f32; 2]>, bool)> = Vec::new();
    let mut cur: Vec<[f32; 2]> = Vec::new();
    let mut last = [0.0f32; 2];

    for seg in path.segments() {
        match seg {
            PathSegment::MoveTo(p) => {
                if cur.len() >= 2 {
                    polys.push((std::mem::take(&mut cur), false));
                } else {
                    cur.clear();
                }
                last = [p.x, p.y];
                cur.push(last);
            }
            PathSegment::LineTo(p) => {
                last = [p.x, p.y];
                cur.push(last);
            }
            PathSegment::QuadTo(c, p) => {
                let p0 = last;
                let steps = 16usize;
                for i in 1..=steps {
                    let t = i as f32 / steps as f32;
                    let inv = 1.0 - t;
                    let x = inv * inv * p0[0] + 2.0 * inv * t * c.x + t * t * p.x;
                    let y = inv * inv * p0[1] + 2.0 * inv * t * c.y + t * t * p.y;
                    cur.push([x, y]);
                }
                last = [p.x, p.y];
            }
            PathSegment::CubicTo(c1, c2, p) => {
                let p0 = last;
                let steps = 20usize;
                for i in 1..=steps {
                    let t = i as f32 / steps as f32;
                    let inv = 1.0 - t;
                    let x = inv * inv * inv * p0[0]
                        + 3.0 * inv * inv * t * c1.x
                        + 3.0 * inv * t * t * c2.x
                        + t * t * t * p.x;
                    let y = inv * inv * inv * p0[1]
                        + 3.0 * inv * inv * t * c1.y
                        + 3.0 * inv * t * t * c2.y
                        + t * t * t * p.y;
                    cur.push([x, y]);
                }
                last = [p.x, p.y];
            }
            PathSegment::Close => {
                if cur.len() >= 2 {
                    polys.push((std::mem::take(&mut cur), true));
                } else {
                    cur.clear();
                }
            }
        }
    }
    if cur.len() >= 2 {
        polys.push((cur, false));
    }
    polys
}

pub fn polyline_length(pts: &[[f32; 2]], closed: bool) -> f32 {
    if pts.len() < 2 {
        return 0.0;
    }
    let mut len = 0.0f32;
    for w in pts.windows(2) {
        len += (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
    }
    if closed {
        let a = pts[pts.len() - 1];
        let b = pts[0];
        len += (b[0] - a[0]).hypot(b[1] - a[1]);
    }
    len
}

fn resample_polyline(pts: &[[f32; 2]], closed: bool, count: usize) -> Vec<[f32; 2]> {
    if pts.len() < 2 || count < 2 {
        return Vec::new();
    }
    let mut ring = pts.to_vec();
    if closed {
        let first = ring[0];
        let last = ring[ring.len() - 1];
        if (first[0] - last[0]).hypot(first[1] - last[1]) > 1e-4 {
            ring.push(first);
        }
    }
    let mut cum = Vec::with_capacity(ring.len());
    cum.push(0.0f32);
    for w in ring.windows(2) {
        let d = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        cum.push(cum.last().copied().unwrap() + d);
    }
    let total = *cum.last().unwrap_or(&0.0);
    if total <= 1e-5 {
        return vec![ring[0]; count];
    }
    let denom = if closed { count as f32 } else { (count - 1) as f32 };
    let mut out = Vec::with_capacity(count);
    let mut seg = 0usize;
    for i in 0..count {
        let target_d = (i as f32 / denom) * total;
        while seg + 1 < cum.len() - 1 && cum[seg + 1] < target_d {
            seg += 1;
        }
        let d0 = cum[seg];
        let d1 = cum[seg + 1];
        let frac = if d1 > d0 + 1e-6 {
            ((target_d - d0) / (d1 - d0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let a = ring[seg];
        let b = ring[seg + 1];
        out.push([a[0] + (b[0] - a[0]) * frac, a[1] + (b[1] - a[1]) * frac]);
    }
    out
}

/// Extracts the exact arc-length sub-path `[trim_start * L, trim_end * L]` across all subpaths,
/// returning `(trimmed_path, active_pen_tip_xy)`.
pub fn trim_path(path: &Path, trim_start: f32, trim_end: f32) -> (Option<Path>, Option<[f32; 2]>) {
    let s0 = trim_start.clamp(0.0, 1.0);
    let s1 = trim_end.clamp(0.0, 1.0);
    if s1 <= s0 + 1e-5 {
        return (None, None);
    }
    let polys = flatten_path_to_polylines(path);
    let total_len: f32 = polys.iter().map(|(p, c)| polyline_length(p, *c)).sum();
    if total_len <= 1e-5 {
        return (None, None);
    }
    let d_start = s0 * total_len;
    let d_end = s1 * total_len;

    let mut pb = PathBuilder::new();
    let mut cursor = 0.0f32;
    let mut pen_tip: Option<[f32; 2]> = None;
    let mut emitted_any = false;

    for (raw_pts, closed) in polys {
        let mut pts = raw_pts;
        if closed && pts.len() >= 2 {
            let f = pts[0];
            let l = pts[pts.len() - 1];
            if (f[0] - l[0]).hypot(f[1] - l[1]) > 1e-4 {
                pts.push(f);
            }
        }
        let mut started_sub = false;
        for w in pts.windows(2) {
            let seg_len = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            let seg_a = cursor;
            let seg_b = cursor + seg_len;
            cursor = seg_b;
            if seg_len <= 1e-6 || seg_b <= d_start || seg_a >= d_end {
                continue;
            }
            let t0 = ((d_start - seg_a) / seg_len).clamp(0.0, 1.0);
            let t1 = ((d_end - seg_a) / seg_len).clamp(0.0, 1.0);
            let p0 = [
                w[0][0] + (w[1][0] - w[0][0]) * t0,
                w[0][1] + (w[1][1] - w[0][1]) * t0,
            ];
            let p1 = [
                w[0][0] + (w[1][0] - w[0][0]) * t1,
                w[0][1] + (w[1][1] - w[0][1]) * t1,
            ];
            if !started_sub {
                pb.move_to(p0[0], p0[1]);
                started_sub = true;
            }
            pb.line_to(p1[0], p1[1]);
            pen_tip = Some(p1);
            emitted_any = true;
        }
    }
    if !emitted_any {
        (None, None)
    } else {
        (pb.finish(), pen_tip)
    }
}

/// Immutable, `Arc`-shared cache of pre-parsed `tiny_skia::Path` objects and morph pairs
/// for lock-free `rayon` rendering.
#[derive(Default, Clone)]
pub struct VectorPathCache {
    paths: HashMap<String, Arc<Path>>,
    morph_dst: HashMap<String, Arc<Path>>,
    morph_pairs: HashMap<String, Arc<MorphPair>>,
}

impl VectorPathCache {
    pub fn new() -> Self {
        Self {
            paths: HashMap::new(),
            morph_dst: HashMap::new(),
            morph_pairs: HashMap::new(),
        }
    }

    pub fn get(&self, id: &str) -> Option<&Arc<Path>> {
        self.paths.get(id)
    }

    pub fn preparse_for_scene(scene: &Scene) -> Self {
        let mut cache = Self::new();
        for node in &scene.schematics {
            if let SchematicNode::VectorPath { id, d, morph_to, .. } = node {
                if let Ok(path) = parse_svg_path(d) {
                    if let Some(ref md) = morph_to {
                        if let Ok(dst) = parse_svg_path(md) {
                            if let Some(pair) = MorphPair::build(&path, &dst) {
                                cache.morph_pairs.insert(id.clone(), Arc::new(pair));
                            }
                            cache.morph_dst.insert(id.clone(), Arc::new(dst));
                        }
                    }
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

/// Renders a `SchematicNode::VectorPath` with optional `clip_to` mask, stroke draw-on trim,
/// glowing pen tip, and smooth 256-sample path morphing.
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
    trim_start: &Track<f32>,
    trim_end: &Track<f32>,
    pen_tip_color: Option<&str>,
    pen_tip_radius: f32,
    morph_t: &Track<f32>,
    screentone: Option<&ScreentoneKind>,
    t: f32,
    cam_xform: Transform,
    xform: Transform,
) {
    let Some(base_path) = vector_paths.get(id) else {
        return;
    };
    let mu = if !morph_t.is_empty() {
        morph_t.eval(t, 0.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dynamic_morph: Option<Path> = if mu >= 0.9995 {
        None
    } else if mu > 0.0005 {
        vector_paths.morph_pairs.get(id).and_then(|mp| mp.eval_path(mu))
    } else {
        None
    };
    let active_path: &Path = if let Some(ref mp) = dynamic_morph {
        mp
    } else if mu >= 0.9995 {
        vector_paths
            .morph_dst
            .get(id)
            .map(|p| p.as_ref())
            .unwrap_or(base_path.as_ref())
    } else {
        base_path.as_ref()
    };

    let ts = trim_start.eval(t, 0.0).clamp(0.0, 1.0);
    let te = trim_end.eval(t, 1.0).clamp(0.0, 1.0);
    let is_trimmed = (!trim_start.is_empty() || !trim_end.is_empty()) && (ts > 1e-4 || te < 0.9995);
    let (trimmed_opt, pen_tip_opt) = if is_trimmed {
        trim_path(active_path, ts, te)
    } else {
        (None, None)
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
        if !is_trimmed || te >= 0.999 {
            if let Some(paint) = build_paint(fill_spec) {
                pixmap.fill_path(active_path, &paint, skia_fill_rule, draw_xf, active_mask);
            }
        }
    }

    if let Some(st_kind) = screentone {
        if !is_trimmed || te >= 0.999 {
            let mut st_mask = Mask::new(pixmap.width(), pixmap.height()).expect("valid tone mask");
            st_mask.fill_path(active_path, skia_fill_rule, true, draw_xf);
            if let Some(am) = active_mask {
                for (dm, sm) in st_mask.data_mut().iter_mut().zip(am.data().iter()) {
                    *dm = ((*dm as u16 * *sm as u16) / 255) as u8;
                }
            }
            crate::screentone::draw_screentone_masked(pixmap, &st_mask, st_kind, draw_xf);
        }
    }

    if let Some(stroke_spec) = stroke {
        if stroke_spec.width > 0.0 {
            let stroke_target: Option<&Path> = if is_trimmed {
                trimmed_opt.as_ref()
            } else {
                Some(active_path)
            };
            if let (Some(sp), Some(paint)) = (stroke_target, build_paint(&stroke_spec.color)) {
                if let Some(nib) = stroke_spec.nib {
                    let nib_seed = crate::noise::seed_from_str(id);
                    crate::brush::draw_nib_stroke(
                        pixmap,
                        sp,
                        &paint,
                        stroke_spec.width,
                        nib,
                        nib_seed,
                        draw_xf,
                        active_mask,
                    );
                } else {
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
                    pixmap.stroke_path(sp, &paint, &st, draw_xf, active_mask);
                }
            }
        }
    }

    // Glowing active pen-tip dot during stroke draw-on
    if let (Some(tip_col_str), Some(pt)) = (pen_tip_color, pen_tip_opt) {
        if te > ts + 1e-4 && te < 0.999 {
            if let Ok(tip_col) = resolve_paint_color(tip_col_str) {
                let base_r = if pen_tip_radius > 0.0 {
                    pen_tip_radius
                } else {
                    stroke.map(|s| s.width * 1.45).unwrap_or(8.0)
                };
                if let (Some(halo), Some(hc)) = (
                    PathBuilder::from_circle(pt[0], pt[1], base_r * 2.2),
                    Color::from_rgba(
                        tip_col.red(),
                        tip_col.green(),
                        tip_col.blue(),
                        tip_col.alpha() * 0.34,
                    ),
                ) {
                    let mut hp = Paint::default();
                    hp.set_color(hc);
                    hp.anti_alias = true;
                    pixmap.fill_path(&halo, &hp, FillRule::Winding, draw_xf, active_mask);
                }
                if let Some(dot) = PathBuilder::from_circle(pt[0], pt[1], base_r) {
                    let mut dp = Paint::default();
                    dp.set_color(tip_col);
                    dp.anti_alias = true;
                    pixmap.fill_path(&dot, &dp, FillRule::Winding, draw_xf, active_mask);
                }
                if let Some(core) = PathBuilder::from_circle(pt[0], pt[1], base_r * 0.45) {
                    let mut cp = Paint::default();
                    cp.set_color(Color::from_rgba8(255, 255, 255, 240));
                    cp.anti_alias = true;
                    pixmap.fill_path(&core, &cp, FillRule::Winding, draw_xf, active_mask);
                }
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

    #[test]
    fn trim_path_half_length_and_pen_tip_accuracy() {
        let line = parse_svg_path("M 0 0 L 200 0 L 200 100").unwrap();
        let (half_p, tip) = trim_path(&line, 0.0, 0.5);
        let hp = half_p.expect("half path");
        let polys = flatten_path_to_polylines(&hp);
        let len: f32 = polys.iter().map(|(p, c)| polyline_length(p, *c)).sum();
        assert!((len - 150.0).abs() < 1.5, "expected ~150.0, got {}", len);
        let tip = tip.expect("pen tip");
        assert!((tip[0] - 150.0).abs() < 1.0 && tip[1].abs() < 1.0);
    }

    #[test]
    fn morph_pair_aligns_cw_and_ccw_squares_and_matches_endpoints() {
        let cw = parse_svg_path("M -50 -50 L 50 -50 L 50 50 L -50 50 Z").unwrap();
        let ccw = parse_svg_path("M 50 -50 L -50 -50 L -50 50 L 50 50 Z").unwrap();
        let pair = MorphPair::build(&cw, &ccw).expect("morph pair");
        let mid = pair.eval_path(0.5).expect("mid path");
        let mb = mid.bounds();
        // Properly aligned CW->CCW square must NOT collapse toward origin!
        assert!(
            mb.width() > 90.0 && mb.height() > 90.0,
            "twisted morph collapsed bounds: {:?}",
            mb
        );
    }
}
