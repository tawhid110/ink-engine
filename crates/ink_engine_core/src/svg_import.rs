//! Pure-Rust zero-dependency multi-layer SVG asset importer (Step 3.4).
//!
//! Parses `<svg>`, `<defs>` (`linearGradient`/`radialGradient`/`stop`), `<clipPath>`,
//! nested `<g id transform opacity fill stroke style>`, `<path>`, `<rect>`, `<circle>`,
//! `<ellipse>`, `<polygon>`, `<polyline>`, and `<line>` into addressed
//! `SchematicNode::VectorPath` sub-nodes keyed by `"<asset_id>.<group_id>"` (with `#1`,
//! `#2`, ... suffixes when a group owns multiple shapes, sharing the group pivot so
//! animating `"bf.left_wing"` rotates/scales the entire wing cohesively).

use crate::schema::{
    LayerMeta, PaintSpec, SchematicNode, StrokeLineCap, StrokeLineJoin, StrokeSpec, VectorFillRule,
};
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

#[derive(Debug, Clone, Copy)]
struct Mat2D {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Mat2D {
    const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    fn mul(self, r: Mat2D) -> Mat2D {
        Mat2D {
            a: self.a * r.a + self.c * r.b,
            b: self.b * r.a + self.d * r.b,
            c: self.a * r.c + self.c * r.d,
            d: self.b * r.c + self.d * r.d,
            e: self.a * r.e + self.c * r.f + self.e,
            f: self.b * r.e + self.d * r.f + self.f,
        }
    }

    fn apply(self, x: f32, y: f32) -> [f32; 2] {
        [
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        ]
    }
}

#[derive(Debug, Clone)]
struct GradStop {
    offset: f32,
    color: String,
    opacity: f32,
}

#[derive(Debug, Clone)]
enum GradDef {
    Linear {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        stops: Vec<GradStop>,
    },
    Radial {
        cx: f32,
        cy: f32,
        r: f32,
        fx: Option<f32>,
        fy: Option<f32>,
        stops: Vec<GradStop>,
    },
}

#[derive(Debug, Clone)]
struct InheritedStyle {
    fill: Option<String>,
    fill_opacity: f32,
    stroke: Option<String>,
    stroke_width: f32,
    stroke_opacity: f32,
    opacity: f32,
    fill_rule: VectorFillRule,
    line_cap: StrokeLineCap,
    line_join: StrokeLineJoin,
}

impl Default for InheritedStyle {
    fn default() -> Self {
        Self {
            fill: Some("#000000".to_string()),
            fill_opacity: 1.0,
            stroke: None,
            stroke_width: 1.0,
            stroke_opacity: 1.0,
            opacity: 1.0,
            fill_rule: VectorFillRule::Winding,
            line_cap: StrokeLineCap::Round,
            line_join: StrokeLineJoin::Round,
        }
    }
}

#[derive(Debug, Clone)]
struct XmlElem {
    tag: String,
    attrs: HashMap<String, String>,
    children: Vec<XmlElem>,
}

// ---------------------------------------------------------------------------
// Minimal Recursive XML Parser
// ---------------------------------------------------------------------------

struct XmlParser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl<'a> XmlParser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            src: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.src.len() && self.src[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn starts_with(&self, pat: &[u8]) -> bool {
        self.src[self.pos..].starts_with(pat)
    }

    fn skip_comments_and_pi(&mut self) {
        loop {
            self.skip_ws();
            if self.starts_with(b"<!--") {
                self.pos += 4;
                while self.pos + 2 < self.src.len() && !self.starts_with(b"-->") {
                    self.pos += 1;
                }
                self.pos = (self.pos + 3).min(self.src.len());
            } else if self.starts_with(b"<?") {
                self.pos += 2;
                while self.pos + 1 < self.src.len() && !self.starts_with(b"?>") {
                    self.pos += 1;
                }
                self.pos = (self.pos + 2).min(self.src.len());
            } else if self.starts_with(b"<!DOCTYPE") || self.starts_with(b"<!doctype") {
                while self.pos < self.src.len() && self.src[self.pos] != b'>' {
                    self.pos += 1;
                }
                self.pos = (self.pos + 1).min(self.src.len());
            } else {
                break;
            }
        }
    }

    fn read_name(&mut self) -> Result<String, String> {
        let start = self.pos;
        while self.pos < self.src.len() {
            let b = self.src[self.pos];
            if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b':' || b == b'.' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(format!("SVG XML error at byte {}: expected name", start));
        }
        std::str::from_utf8(&self.src[start..self.pos])
            .map(|s| s.to_string())
            .map_err(|_| format!("SVG XML error at byte {}: invalid UTF-8", start))
    }

    fn read_attr_value(&mut self) -> Result<String, String> {
        self.skip_ws();
        if self.pos >= self.src.len() {
            return Err("SVG XML error: EOF reading attribute value".to_string());
        }
        let quote = self.src[self.pos];
        if quote != b'"' && quote != b'\'' {
            return Err(format!(
                "SVG XML error at byte {}: expected quote for attribute value",
                self.pos
            ));
        }
        self.pos += 1;
        let start = self.pos;
        while self.pos < self.src.len() && self.src[self.pos] != quote {
            self.pos += 1;
        }
        if self.pos >= self.src.len() {
            return Err(format!("SVG XML error at byte {}: unterminated attribute", start));
        }
        let raw = std::str::from_utf8(&self.src[start..self.pos])
            .map_err(|_| "SVG XML error: invalid UTF-8 in attr".to_string())?;
        self.pos += 1;
        Ok(raw
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&"))
    }

    fn parse_element(&mut self) -> Result<XmlElem, String> {
        self.skip_comments_and_pi();
        if self.pos >= self.src.len() || self.src[self.pos] != b'<' {
            return Err(format!("SVG XML error at byte {}: expected '<'", self.pos));
        }
        self.pos += 1;
        let tag = self.read_name()?;
        let mut attrs = HashMap::new();

        loop {
            self.skip_ws();
            if self.pos >= self.src.len() {
                return Err(format!("SVG XML error: unclosed tag '<{}'", tag));
            }
            if self.starts_with(b"/>") {
                self.pos += 2;
                return Ok(XmlElem {
                    tag,
                    attrs,
                    children: Vec::new(),
                });
            }
            if self.src[self.pos] == b'>' {
                self.pos += 1;
                break;
            }
            let name = self.read_name()?;
            self.skip_ws();
            if self.pos < self.src.len() && self.src[self.pos] == b'=' {
                self.pos += 1;
                let val = self.read_attr_value()?;
                attrs.insert(name, val);
            } else {
                attrs.insert(name, String::new());
            }
        }

        let mut children = Vec::new();
        loop {
            self.skip_comments_and_pi();
            if self.pos >= self.src.len() {
                return Err(format!("SVG XML error: unclosed element '<{}>'", tag));
            }
            if self.starts_with(b"</") {
                self.pos += 2;
                let _close = self.read_name()?;
                self.skip_ws();
                if self.pos < self.src.len() && self.src[self.pos] == b'>' {
                    self.pos += 1;
                }
                break;
            }
            if self.src[self.pos] == b'<' {
                children.push(self.parse_element()?);
            } else {
                // Skip text nodes
                self.pos += 1;
            }
        }
        Ok(XmlElem {
            tag,
            attrs,
            children,
        })
    }
}

// ---------------------------------------------------------------------------
// Transform, Style & Shape Helpers
// ---------------------------------------------------------------------------

fn parse_float_list(s: &str) -> Vec<f32> {
    s.split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .filter_map(|t| t.parse::<f32>().ok())
        .collect()
}

fn parse_svg_transform(raw: &str) -> Mat2D {
    let mut mat = Mat2D::IDENTITY;
    let mut rest = raw.trim();
    while !rest.is_empty() {
        let Some(open) = rest.find('(') else {
            break;
        };
        let Some(close) = rest[open..].find(')').map(|i| open + i) else {
            break;
        };
        let fname = rest[..open].trim().to_ascii_lowercase();
        let nums = parse_float_list(&rest[open + 1..close]);
        let m = match fname.as_str() {
            "translate" => {
                let tx = nums.first().copied().unwrap_or(0.0);
                let ty = nums.get(1).copied().unwrap_or(0.0);
                Mat2D { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: tx, f: ty }
            }
            "scale" => {
                let sx = nums.first().copied().unwrap_or(1.0);
                let sy = nums.get(1).copied().unwrap_or(sx);
                Mat2D { a: sx, b: 0.0, c: 0.0, d: sy, e: 0.0, f: 0.0 }
            }
            "rotate" => {
                let deg = nums.first().copied().unwrap_or(0.0);
                let (sn, cs) = deg.to_radians().sin_cos();
                let rot = Mat2D { a: cs, b: sn, c: -sn, d: cs, e: 0.0, f: 0.0 };
                if nums.len() >= 3 {
                    let cx = nums[1];
                    let cy = nums[2];
                    let t1 = Mat2D { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: cx, f: cy };
                    let t2 = Mat2D { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: -cx, f: -cy };
                    t1.mul(rot).mul(t2)
                } else {
                    rot
                }
            }
            "skewx" => {
                let t = nums.first().copied().unwrap_or(0.0).to_radians().tan();
                Mat2D { a: 1.0, b: 0.0, c: t, d: 1.0, e: 0.0, f: 0.0 }
            }
            "skewy" => {
                let t = nums.first().copied().unwrap_or(0.0).to_radians().tan();
                Mat2D { a: 1.0, b: t, c: 0.0, d: 1.0, e: 0.0, f: 0.0 }
            }
            "matrix" if nums.len() >= 6 => Mat2D {
                a: nums[0],
                b: nums[1],
                c: nums[2],
                d: nums[3],
                e: nums[4],
                f: nums[5],
            },
            _ => Mat2D::IDENTITY,
        };
        mat = mat.mul(m);
        rest = rest[close + 1..].trim();
    }
    mat
}

fn parse_pct_or_num(raw: Option<&String>, default: f32) -> f32 {
    let Some(s) = raw else {
        return default;
    };
    let t = s.trim();
    if let Some(p) = t.strip_suffix('%') {
        p.trim().parse::<f32>().map(|v| v * 0.01).unwrap_or(default)
    } else {
        t.parse::<f32>().unwrap_or(default)
    }
}

fn merge_style(base: &InheritedStyle, attrs: &HashMap<String, String>) -> InheritedStyle {
    let mut s = base.clone();
    let mut apply_kv = |k: &str, v: &str| {
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        match key.as_str() {
            "fill" => {
                if val.eq_ignore_ascii_case("none") {
                    s.fill = None;
                } else {
                    s.fill = Some(val.to_string());
                }
            }
            "fill-opacity" => {
                if let Ok(n) = val.parse::<f32>() {
                    s.fill_opacity *= n.clamp(0.0, 1.0);
                }
            }
            "stroke" => {
                if val.eq_ignore_ascii_case("none") {
                    s.stroke = None;
                } else {
                    s.stroke = Some(val.to_string());
                }
            }
            "stroke-width" => {
                let clean = val.trim_end_matches("px").trim();
                if let Ok(n) = clean.parse::<f32>() {
                    s.stroke_width = n.max(0.0);
                }
            }
            "stroke-opacity" => {
                if let Ok(n) = val.parse::<f32>() {
                    s.stroke_opacity *= n.clamp(0.0, 1.0);
                }
            }
            "opacity" => {
                if let Ok(n) = val.parse::<f32>() {
                    s.opacity *= n.clamp(0.0, 1.0);
                }
            }
            "fill-rule" => {
                s.fill_rule = if val.eq_ignore_ascii_case("evenodd") {
                    VectorFillRule::EvenOdd
                } else {
                    VectorFillRule::Winding
                };
            }
            "stroke-linecap" => {
                s.line_cap = match val.to_ascii_lowercase().as_str() {
                    "butt" => StrokeLineCap::Butt,
                    "square" => StrokeLineCap::Square,
                    _ => StrokeLineCap::Round,
                };
            }
            "stroke-linejoin" => {
                s.line_join = match val.to_ascii_lowercase().as_str() {
                    "miter" => StrokeLineJoin::Miter,
                    "bevel" => StrokeLineJoin::Bevel,
                    _ => StrokeLineJoin::Round,
                };
            }
            _ => {}
        }
    };
    for (k, v) in attrs {
        if k != "style" {
            apply_kv(k, v);
        }
    }
    if let Some(style_str) = attrs.get("style") {
        for decl in style_str.split(';') {
            if let Some((k, v)) = decl.split_once(':') {
                apply_kv(k, v);
            }
        }
    }
    s
}

fn color_with_opacity(hex_or_name: &str, opacity: f32) -> String {
    let op = opacity.clamp(0.0, 1.0);
    if op >= 0.999 {
        return hex_or_name.to_string();
    }
    if let Ok(c) = crate::vector::resolve_paint_color(hex_or_name) {
        let r = (c.red() * 255.0).round() as u8;
        let g = (c.green() * 255.0).round() as u8;
        let b = (c.blue() * 255.0).round() as u8;
        let a = (c.alpha() * op * 255.0).round() as u8;
        return format!("#{:02X}{:02X}{:02X}{:02X}", r, g, b, a);
    }
    hex_or_name.to_string()
}

fn resolve_svg_paint(
    raw: &str,
    opacity: f32,
    grads: &HashMap<String, GradDef>,
    world_mat: Mat2D,
    pivot: [f32; 2],
    view_origin: [f32; 2],
    scale: [f32; 2],
) -> Option<PaintSpec> {
    let trimmed = raw.trim();
    if let Some(id_part) = trimmed
        .strip_prefix("url(#")
        .and_then(|r| r.strip_suffix(')'))
    {
        let grad = grads.get(id_part.trim())?;
        let to_local = |gx: f32, gy: f32| -> [f32; 2] {
            let p = world_mat.apply(gx, gy);
            [
                (p[0] - view_origin[0]) * scale[0] - (pivot[0] - view_origin[0]) * scale[0],
                (p[1] - view_origin[1]) * scale[1] - (pivot[1] - view_origin[1]) * scale[1],
            ]
        };
        match grad {
            GradDef::Linear { x1, y1, x2, y2, stops } if stops.len() >= 2 => {
                let s_out: Vec<(f32, String)> = stops
                    .iter()
                    .map(|st| (st.offset, color_with_opacity(&st.color, st.opacity * opacity)))
                    .collect();
                Some(PaintSpec::LinearGradient {
                    from: to_local(*x1, *y1),
                    to: to_local(*x2, *y2),
                    stops: s_out,
                })
            }
            GradDef::Radial { cx, cy, r, fx, fy, stops } if stops.len() >= 2 => {
                let c_pt = to_local(*cx, *cy);
                let edge_pt = to_local(cx + r, *cy);
                let rad = (edge_pt[0] - c_pt[0]).hypot(edge_pt[1] - c_pt[1]).max(1.0);
                let focal = match (fx, fy) {
                    (Some(x), Some(y)) => Some(to_local(*x, *y)),
                    _ => None,
                };
                let s_out: Vec<(f32, String)> = stops
                    .iter()
                    .map(|st| (st.offset, color_with_opacity(&st.color, st.opacity * opacity)))
                    .collect();
                Some(PaintSpec::RadialGradient {
                    center: c_pt,
                    radius: rad,
                    focal,
                    stops: s_out,
                })
            }
            _ => None,
        }
    } else {
        Some(PaintSpec::Solid(color_with_opacity(trimmed, opacity)))
    }
}

fn shape_to_svg_d(elem: &XmlElem) -> Option<String> {
    let get_f = |k: &str, d: f32| -> f32 {
        elem.attrs
            .get(k)
            .and_then(|v| v.trim_end_matches("px").trim().parse::<f32>().ok())
            .unwrap_or(d)
    };
    match elem.tag.as_str() {
        "path" => elem.attrs.get("d").cloned(),
        "rect" => {
            let x = get_f("x", 0.0);
            let y = get_f("y", 0.0);
            let w = get_f("width", 0.0);
            let h = get_f("height", 0.0);
            if w <= 0.0 || h <= 0.0 {
                return None;
            }
            let rx = get_f("rx", get_f("ry", 0.0)).clamp(0.0, w * 0.5);
            let ry = get_f("ry", rx).clamp(0.0, h * 0.5);
            if rx > 1e-3 && ry > 1e-3 {
                Some(format!(
                    "M {} {} H {} A {} {} 0 0 1 {} {} V {} A {} {} 0 0 1 {} {} H {} A {} {} 0 0 1 {} {} V {} A {} {} 0 0 1 {} {} Z",
                    x + rx, y, x + w - rx, rx, ry, x + w, y + ry,
                    y + h - ry, rx, ry, x + w - rx, y + h,
                    x + rx, rx, ry, x, y + h - ry,
                    y + ry, rx, ry, x + rx, y
                ))
            } else {
                Some(format!("M {} {} H {} V {} H {} Z", x, y, x + w, y + h, x))
            }
        }
        "circle" => {
            let cx = get_f("cx", 0.0);
            let cy = get_f("cy", 0.0);
            let r = get_f("r", 0.0);
            if r <= 0.0 {
                return None;
            }
            Some(format!(
                "M {} {} A {} {} 0 1 0 {} {} A {} {} 0 1 0 {} {} Z",
                cx - r, cy, r, r, cx + r, cy, r, r, cx - r, cy
            ))
        }
        "ellipse" => {
            let cx = get_f("cx", 0.0);
            let cy = get_f("cy", 0.0);
            let rx = get_f("rx", 0.0);
            let ry = get_f("ry", 0.0);
            if rx <= 0.0 || ry <= 0.0 {
                return None;
            }
            Some(format!(
                "M {} {} A {} {} 0 1 0 {} {} A {} {} 0 1 0 {} {} Z",
                cx - rx, cy, rx, ry, cx + rx, cy, rx, ry, cx - rx, cy
            ))
        }
        "line" => {
            let x1 = get_f("x1", 0.0);
            let y1 = get_f("y1", 0.0);
            let x2 = get_f("x2", 0.0);
            let y2 = get_f("y2", 0.0);
            Some(format!("M {} {} L {} {}", x1, y1, x2, y2))
        }
        "polygon" | "polyline" => {
            let raw = elem.attrs.get("points")?;
            let nums = parse_float_list(raw);
            if nums.len() < 4 {
                return None;
            }
            let mut d = format!("M {} {}", nums[0], nums[1]);
            for pair in nums[2..].chunks_exact(2) {
                d.push_str(&format!(" L {} {}", pair[0], pair[1]));
            }
            if elem.tag == "polygon" {
                d.push_str(" Z");
            }
            Some(d)
        }
        _ => None,
    }
}

fn collect_defs(elem: &XmlElem, grads: &mut HashMap<String, GradDef>) {
    match elem.tag.as_str() {
        "linearGradient" => {
            if let Some(id) = elem.attrs.get("id") {
                let stops = parse_stops(&elem.children);
                grads.insert(
                    id.clone(),
                    GradDef::Linear {
                        x1: parse_pct_or_num(elem.attrs.get("x1"), 0.0),
                        y1: parse_pct_or_num(elem.attrs.get("y1"), 0.0),
                        x2: parse_pct_or_num(elem.attrs.get("x2"), 1.0),
                        y2: parse_pct_or_num(elem.attrs.get("y2"), 0.0),
                        stops,
                    },
                );
            }
        }
        "radialGradient" => {
            if let Some(id) = elem.attrs.get("id") {
                let stops = parse_stops(&elem.children);
                grads.insert(
                    id.clone(),
                    GradDef::Radial {
                        cx: parse_pct_or_num(elem.attrs.get("cx"), 0.5),
                        cy: parse_pct_or_num(elem.attrs.get("cy"), 0.5),
                        r: parse_pct_or_num(elem.attrs.get("r"), 0.5),
                        fx: elem.attrs.get("fx").map(|v| parse_pct_or_num(Some(v), 0.5)),
                        fy: elem.attrs.get("fy").map(|v| parse_pct_or_num(Some(v), 0.5)),
                        stops,
                    },
                );
            }
        }
        _ => {
            for ch in &elem.children {
                collect_defs(ch, grads);
            }
        }
    }
}

fn parse_stops(children: &[XmlElem]) -> Vec<GradStop> {
    let mut stops = Vec::new();
    for ch in children {
        if ch.tag != "stop" {
            continue;
        }
        let offset = parse_pct_or_num(ch.attrs.get("offset"), 0.0).clamp(0.0, 1.0);
        let mut color = ch
            .attrs
            .get("stop-color")
            .cloned()
            .unwrap_or_else(|| "#FFFFFF".to_string());
        let mut opacity = ch
            .attrs
            .get("stop-opacity")
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(1.0)
            .clamp(0.0, 1.0);
        if let Some(st) = ch.attrs.get("style") {
            for decl in st.split(';') {
                if let Some((k, v)) = decl.split_once(':') {
                    match k.trim().to_ascii_lowercase().as_str() {
                        "stop-color" => color = v.trim().to_string(),
                        "stop-opacity" => {
                            if let Ok(n) = v.trim().parse::<f32>() {
                                opacity = n.clamp(0.0, 1.0);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        stops.push(GradStop {
            offset,
            color,
            opacity,
        });
    }
    stops
}

fn bake_path_matrix_to_d(
    d: &str,
    mat: Mat2D,
    view_origin: [f32; 2],
    pivot: [f32; 2],
    scale: [f32; 2],
) -> Option<String> {
    let path = crate::vector::parse_svg_path(d).ok()?;
    let mut out = String::new();
    let xf = |p: tiny_skia::Point| -> [f32; 2] {
        let wp = mat.apply(p.x, p.y);
        [
            (wp[0] - pivot[0]) * scale[0],
            (wp[1] - pivot[1]) * scale[1],
        ]
    };
    let _ = view_origin;
    for seg in path.segments() {
        match seg {
            tiny_skia::PathSegment::MoveTo(p) => {
                let q = xf(p);
                out.push_str(&format!("M {:.3} {:.3} ", q[0], q[1]));
            }
            tiny_skia::PathSegment::LineTo(p) => {
                let q = xf(p);
                out.push_str(&format!("L {:.3} {:.3} ", q[0], q[1]));
            }
            tiny_skia::PathSegment::QuadTo(c, p) => {
                let qc = xf(c);
                let qp = xf(p);
                out.push_str(&format!("Q {:.3} {:.3} {:.3} {:.3} ", qc[0], qc[1], qp[0], qp[1]));
            }
            tiny_skia::PathSegment::CubicTo(c1, c2, p) => {
                let q1 = xf(c1);
                let q2 = xf(c2);
                let qp = xf(p);
                out.push_str(&format!(
                    "C {:.3} {:.3} {:.3} {:.3} {:.3} {:.3} ",
                    q1[0], q1[1], q2[0], q2[1], qp[0], qp[1]
                ));
            }
            tiny_skia::PathSegment::Close => out.push_str("Z "),
        }
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Imports a multi-layer SVG string into addressed `SchematicNode::VectorPath` sub-nodes.
pub fn import_svg_str(
    svg_text: &str,
    asset_id: &str,
    at: [f32; 2],
    scale: [f32; 2],
    rot_deg: f32,
    base_meta: &LayerMeta,
) -> Result<Vec<SchematicNode>, String> {
    let mut parser = XmlParser::new(svg_text);
    let root = parser.parse_element()?;
    if root.tag != "svg" && !root.tag.ends_with(":svg") {
        return Err(format!("SVG error: root element must be '<svg>', found '<{}>'", root.tag));
    }

    let (vx, vy, vw, vh) = if let Some(vb) = root.attrs.get("viewBox") {
        let nums = parse_float_list(vb);
        if nums.len() >= 4 {
            (nums[0], nums[1], nums[2].max(1.0), nums[3].max(1.0))
        } else {
            (0.0, 0.0, 400.0, 400.0)
        }
    } else {
        let w = root
            .attrs
            .get("width")
            .and_then(|s| s.trim_end_matches("px").trim().parse::<f32>().ok())
            .unwrap_or(400.0);
        let h = root
            .attrs
            .get("height")
            .and_then(|s| s.trim_end_matches("px").trim().parse::<f32>().ok())
            .unwrap_or(400.0);
        (0.0, 0.0, w.max(1.0), h.max(1.0))
    };
    let view_origin = [vx + vw * 0.5, vy + vh * 0.5];

    let mut grads = HashMap::new();
    collect_defs(&root, &mut grads);

    let mut nodes: Vec<SchematicNode> = Vec::new();
    let mut id_counts: HashMap<String, usize> = HashMap::new();

    #[allow(clippy::too_many_arguments)]
    fn walk(
        elem: &XmlElem,
        asset_id: &str,
        group_id: Option<&str>,
        parent_mat: Mat2D,
        parent_style: &InheritedStyle,
        grads: &HashMap<String, GradDef>,
        view_origin: [f32; 2],
        at: [f32; 2],
        scale: [f32; 2],
        rot_deg: f32,
        base_meta: &LayerMeta,
        nodes: &mut Vec<SchematicNode>,
        id_counts: &mut HashMap<String, usize>,
    ) {
        if elem.tag == "defs" || elem.tag == "clipPath" || elem.tag == "title" || elem.tag == "desc"
        {
            return;
        }
        let local_mat = elem
            .attrs
            .get("transform")
            .map(|t| parse_svg_transform(t))
            .unwrap_or(Mat2D::IDENTITY);
        let mat = parent_mat.mul(local_mat);
        let style = merge_style(parent_style, &elem.attrs);
        let cur_group = elem.attrs.get("id").map(String::as_str).or(group_id);

        if elem.tag == "g" || elem.tag == "svg" || elem.tag.ends_with(":svg") {
            for ch in &elem.children {
                walk(
                    ch,
                    asset_id,
                    cur_group,
                    mat,
                    &style,
                    grads,
                    view_origin,
                    at,
                    scale,
                    rot_deg,
                    base_meta,
                    nodes,
                    id_counts,
                );
            }
            return;
        }

        if let Some(raw_d) = shape_to_svg_d(elem) {
            // Use the SVG viewBox center as shared hinge pivot so left_wing / right_wing
            // animate symmetrically around the asset origin!
            let pivot = view_origin;
            let Some(baked_d) = bake_path_matrix_to_d(&raw_d, mat, view_origin, pivot, scale) else {
                return;
            };
            let base_name = if let Some(gid) = cur_group {
                format!("{}.{}", asset_id, gid)
            } else {
                format!("{}.layer", asset_id)
            };
            let count = id_counts.entry(base_name.clone()).or_insert(0);
            let node_id = if *count == 0 {
                base_name.clone()
            } else {
                format!("{}#{}", base_name, count)
            };
            *count += 1;

            let fill = style.fill.as_deref().and_then(|f| {
                resolve_svg_paint(
                    f,
                    style.fill_opacity * style.opacity,
                    grads,
                    mat,
                    pivot,
                    view_origin,
                    scale,
                )
            });
            let stroke_scale = (mat.a.hypot(mat.b) + mat.c.hypot(mat.d)) * 0.5
                * (scale[0].abs() + scale[1].abs()) * 0.5;
            let stroke = style.stroke.as_deref().and_then(|st_col| {
                if style.stroke_width <= 1e-4 {
                    return None;
                }
                let paint = resolve_svg_paint(
                    st_col,
                    style.stroke_opacity * style.opacity,
                    grads,
                    mat,
                    pivot,
                    view_origin,
                    scale,
                )?;
                Some(StrokeSpec {
                    color: paint,
                    width: (style.stroke_width * stroke_scale).max(0.5),
                    line_cap: style.line_cap,
                    line_join: style.line_join,
                    dash: Vec::new(),
                    nib: None,
                })
            });

            nodes.push(SchematicNode::VectorPath {
                id: node_id,
                d: baked_d,
                at,
                scale: [1.0, 1.0],
                rot_deg,
                fill,
                stroke,
                clip_to: None,
                fill_rule: style.fill_rule,
                trim_start: crate::timeline::Track::default(),
                trim_end: crate::timeline::Track::default(),
                pen_tip_color: None,
                pen_tip_radius: 0.0,
                morph_to: None,
                morph_t: crate::timeline::Track::default(),
                screentone: None,
                meta: base_meta.clone(),
            });
        }
    }

    let root_style = InheritedStyle::default();
    walk(
        &root,
        asset_id,
        None,
        Mat2D::IDENTITY,
        &root_style,
        &grads,
        view_origin,
        at,
        scale,
        rot_deg,
        base_meta,
        &mut nodes,
        &mut id_counts,
    );

    if nodes.is_empty() {
        return Err(format!("SVG '{}' contained no supported shape elements", asset_id));
    }
    Ok(nodes)
}

/// Loads and imports a multi-layer `.svg` file resolved against `base_dir`.
#[cfg(not(target_arch = "wasm32"))]
pub fn import_svg_file(
    src: &str,
    base_dir: Option<&Path>,
    asset_id: &str,
    at: [f32; 2],
    scale: [f32; 2],
    rot_deg: f32,
    base_meta: &LayerMeta,
) -> Result<Vec<SchematicNode>, String> {
    let resolved = crate::assets::resolve_asset_path(src, base_dir);
    let raw = fs::read_to_string(&resolved)
        .map_err(|e| format!("Failed to read SVG asset '{}': {}", resolved.display(), e))?;
    import_svg_str(&raw, asset_id, at, scale, rot_deg, base_meta)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_nested_groups_transforms_and_defs_gradients() {
        let svg = r##"
<svg viewBox="0 0 200 200" xmlns="http://www.w3.org/2000/svg">
  <defs>
    <linearGradient id="wingGrad" x1="0" y1="0" x2="100" y2="100">
      <stop offset="0%" stop-color="#38E8FF"/>
      <stop offset="100%" stop-color="#FF3B7F"/>
    </linearGradient>
  </defs>
  <g id="left_wing" transform="translate(100,100)">
    <path d="M 0 0 C -40 -60 -90 -20 -60 20 Z" fill="url(#wingGrad)" stroke="#FFFFFF" stroke-width="2"/>
    <circle cx="-40" cy="-10" r="8" fill="#FFD166"/>
  </g>
  <g id="body" transform="translate(100,100)">
    <rect x="-5" y="-30" width="10" height="60" rx="4" fill="#111827"/>
  </g>
</svg>
"##;
        let nodes = import_svg_str(svg, "bf", [540.0, 540.0], [1.5, 1.5], 0.0, &LayerMeta::default())
            .expect("valid svg");
        let ids: Vec<&str> = nodes.iter().map(SchematicNode::id).collect();
        assert_eq!(ids, vec!["bf.left_wing", "bf.left_wing#1", "bf.body"]);
        match &nodes[0] {
            SchematicNode::VectorPath { fill: Some(PaintSpec::LinearGradient { stops, .. }), .. } => {
                assert_eq!(stops.len(), 2);
            }
            _ => panic!("expected resolved linear gradient"),
        }
    }
}
