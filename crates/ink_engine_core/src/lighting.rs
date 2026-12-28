use crate::ink::boil_hash;
use crate::noise;
use crate::postfx::PostFxScratch;
use crate::schema::{GodRaySpec, LightingSpec};
use std::f32::consts::PI;
use tiny_skia::{
    BlendMode, Color, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, SpreadMode,
    Transform,
};

#[inline]
fn parse_rgb_f32(s: &str, fallback: [f32; 3]) -> [f32; 3] {
    crate::vector::resolve_paint_color(s)
        .map(|c| [c.red(), c.green(), c.blue()])
        .unwrap_or(fallback)
}

/// Applies directional 2D anime cel shadow band and lit-edge silhouette rim-light onto an
/// offscreen premultiplied RGBA `layer_pix`. Strictly preserves outer transparency: pixels with
/// `orig_a == 0` are never modified (zero halo bleed). Optionally accumulates rim-light pixels
/// into `emissive_out` so Step 5.1 bloom gives the silhouette edge a soft glowing halo.
pub fn apply_layer_cel_lighting(
    layer_pix: &mut Pixmap,
    mut emissive_out: Option<&mut PostFxScratch>,
    spec: &LightingSpec,
    res_scale: f32,
) {
    if !spec.enabled {
        return;
    }
    let do_shadow = spec.cel_shadow_offset > 0.01 && spec.cel_shadow_opacity > 1e-4;
    let do_rim = spec.rim_width > 0.01 && spec.rim_intensity > 1e-4;
    let do_ambient = spec.ambient_strength > 1e-4;
    if !do_shadow && !do_rim && !do_ambient {
        return;
    }

    let w = layer_pix.width() as usize;
    let h = layer_pix.height() as usize;
    if w == 0 || h == 0 {
        return;
    }

    let ang = spec.light_angle_deg.to_radians();
    // Unit vector pointing FROM subject TOWARD the light source.
    let lx = ang.cos();
    let ly = ang.sin();

    let sh_dx = (-lx * spec.cel_shadow_offset * res_scale).round() as i32;
    let sh_dy = (-ly * spec.cel_shadow_offset * res_scale).round() as i32;
    let rm_dx = (lx * spec.rim_width * res_scale).round() as i32;
    let rm_dy = (ly * spec.rim_width * res_scale).round() as i32;

    let sh_rgb = parse_rgb_f32(&spec.cel_shadow_color, [0.04, 0.07, 0.16]);
    let rm_rgb = parse_rgb_f32(&spec.rim_color, [0.22, 0.91, 1.0]);
    let amb_rgb = parse_rgb_f32(&spec.ambient_color, [0.06, 0.09, 0.16]);

    let sh_op = spec.cel_shadow_opacity.clamp(0.0, 1.0);
    let rm_int = spec.rim_intensity.clamp(0.0, 3.0);
    let amb_str = spec.ambient_strength.clamp(0.0, 1.0);

    let data = layer_pix.data_mut();
    let mut alphas = vec![0u8; w * h];
    let mut has_any = false;
    for (idx, px) in data.chunks_exact(4).enumerate() {
        let a = px[3];
        alphas[idx] = a;
        if a > 0 {
            has_any = true;
        }
    }
    if !has_any {
        return;
    }

    let sample_alpha = |x: i32, y: i32| -> f32 {
        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
            0.0
        } else {
            alphas[y as usize * w + x as usize] as f32 / 255.0
        }
    };

    // Optional half-res rim emissive accumulation (uses PostFxScratch directly).
    let mut rim_emissive: Option<(usize, usize, Vec<[f32; 3]>)> =
        if do_rim && emissive_out.is_some() {
            let ew = w.div_ceil(2);
            let eh = h.div_ceil(2);
            Some((ew, eh, vec![[0.0; 3]; ew * eh]))
        } else {
            None
        };

    let inv_255 = 1.0 / 255.0;
    for y in 0..h {
        let yi = y as i32;
        let row = y * w;
        for x in 0..w {
            let a_u8 = alphas[row + x];
            if a_u8 == 0 {
                continue;
            }
            let xi = x as i32;
            let orig_a = a_u8 as f32 * inv_255;
            let i = (row + x) * 4;
            let mut r = data[i] as f32 * inv_255;
            let mut g = data[i + 1] as f32 * inv_255;
            let mut b = data[i + 2] as f32 * inv_255;

            if do_ambient {
                let k = 1.0 - amb_str;
                r = r * (k + amb_str * amb_rgb[0]);
                g = g * (k + amb_str * amb_rgb[1]);
                b = b * (k + amb_str * amb_rgb[2]);
            }

            if do_shadow {
                let shifted_a = sample_alpha(xi + sh_dx, yi + sh_dy);
                let shadow_mask = (1.0 - shifted_a).clamp(0.0, 1.0);
                if shadow_mask > 0.001 {
                    let s_amt = shadow_mask * sh_op;
                    r *= 1.0 - s_amt + s_amt * sh_rgb[0];
                    g *= 1.0 - s_amt + s_amt * sh_rgb[1];
                    b *= 1.0 - s_amt + s_amt * sh_rgb[2];
                }
            }

            if do_rim {
                let shifted_a = sample_alpha(xi + rm_dx, yi + rm_dy);
                let rim_mask = (1.0 - shifted_a).clamp(0.0, 1.0);
                if rim_mask > 0.001 {
                    let amt = rim_mask * rm_int * orig_a;
                    let er = rm_rgb[0] * amt;
                    let eg = rm_rgb[1] * amt;
                    let eb = rm_rgb[2] * amt;
                    r = (r + er).min(orig_a);
                    g = (g + eg).min(orig_a);
                    b = (b + eb).min(orig_a);
                    if let Some((ew, _eh, ref mut buf)) = rim_emissive {
                        let eidx = (y / 2) * ew + (x / 2);
                        buf[eidx][0] += er * 0.25;
                        buf[eidx][1] += eg * 0.25;
                        buf[eidx][2] += eb * 0.25;
                    }
                }
            }

            data[i] = (r.clamp(0.0, orig_a) * 255.0).round() as u8;
            data[i + 1] = (g.clamp(0.0, orig_a) * 255.0).round() as u8;
            data[i + 2] = (b.clamp(0.0, orig_a) * 255.0).round() as u8;
            data[i + 3] = a_u8;
        }
    }

    if let (Some(pf), Some((ew, eh, buf))) = (emissive_out.as_deref_mut(), rim_emissive) {
        pf.add_halfres_rgb(&buf, ew, eh, 0.85);
    }
}

/// Renders volumetric radial god-rays + drifting sunlit dust motes deterministically.
pub fn draw_god_rays(
    pixmap: &mut Pixmap,
    spec: &GodRaySpec,
    t: f32,
    scene_w: f32,
    scene_h: f32,
    res_scale: f32,
) {
    if !spec.enabled || spec.intensity <= 1e-4 || spec.ray_count == 0 {
        return;
    }
    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;
    let ox = if spec.origin[0].abs() <= 1.5 {
        spec.origin[0] * w
    } else {
        spec.origin[0] * res_scale
    };
    let oy = if spec.origin[1].abs() <= 1.5 {
        spec.origin[1] * h
    } else {
        spec.origin[1] * res_scale
    };
    let ray_len = spec.length * res_scale.max(0.25) * (scene_w.max(scene_h) / 1920.0).max(0.6);
    let base_rgb = parse_rgb_f32(&spec.color, [1.0, 0.91, 0.72]);
    let r8 = (base_rgb[0] * 255.0).round().clamp(0.0, 255.0) as u8;
    let g8 = (base_rgb[1] * 255.0).round().clamp(0.0, 255.0) as u8;
    let b8 = (base_rgb[2] * 255.0).round().clamp(0.0, 255.0) as u8;

    let count = spec.ray_count.clamp(1, 64);
    let spread = spec.spread_deg.to_radians();
    let center_ang = spec.angle_deg.to_radians();
    let s32 = spec.seed as u32;

    for i in 0..count {
        let u = if count == 1 {
            0.5
        } else {
            i as f32 / (count - 1) as f32
        };
        let jitter = boil_hash(s32, i, 1) * 0.16;
        let drift = noise::fbm_2d(i as f32 * 1.73, t * spec.drift_speed, 2, spec.seed) * 0.08;
        let ang = center_ang + (u - 0.5 + jitter * 0.25) * spread + drift;
        let half_w = (0.018 + 0.045 * (boil_hash(s32, i, 2) * 0.5 + 0.5)) * spread.max(0.2);
        let len_mul = 0.65 + 0.55 * (boil_hash(s32, i, 3) * 0.5 + 0.5);
        let cur_len = ray_len * len_mul;
        let shimmer = 0.72 + 0.28 * (t * (0.9 + spec.drift_speed) + i as f32 * 1.3).sin();
        let a_peak = (spec.intensity * shimmer * (0.45 + 0.55 * (1.0 - (u - 0.5).abs() * 1.6).max(0.0)))
            .clamp(0.0, 0.85);
        let a8 = (a_peak * 255.0).round().clamp(0.0, 255.0) as u8;
        if a8 == 0 {
            continue;
        }

        let a0 = ang - half_w;
        let a1 = ang + half_w;
        let near = 16.0 * res_scale;
        let p0x = ox + a0.cos() * near;
        let p0y = oy + a0.sin() * near;
        let p1x = ox + a1.cos() * near;
        let p1y = oy + a1.sin() * near;
        let p2x = ox + a1.cos() * cur_len;
        let p2y = oy + a1.sin() * cur_len;
        let p3x = ox + a0.cos() * cur_len;
        let p3y = oy + a0.sin() * cur_len;

        let mut pb = PathBuilder::new();
        pb.move_to(p0x, p0y);
        pb.line_to(p1x, p1y);
        pb.line_to(p2x, p2y);
        pb.line_to(p3x, p3y);
        pb.close();
        if let Some(path) = pb.finish() {
            let start = Point::from_xy(ox + ang.cos() * near, oy + ang.sin() * near);
            let end = Point::from_xy(ox + ang.cos() * cur_len, oy + ang.sin() * cur_len);
            let stops = vec![
                GradientStop::new(0.0, Color::from_rgba8(r8, g8, b8, a8)),
                GradientStop::new(0.55, Color::from_rgba8(r8, g8, b8, (a8 as f32 * 0.42) as u8)),
                GradientStop::new(1.0, Color::from_rgba8(r8, g8, b8, 0)),
            ];
            if let Some(shader) = LinearGradient::new(start, end, stops, SpreadMode::Pad, Transform::identity()) {
                let mut paint = Paint::default();
                paint.shader = shader;
                paint.blend_mode = BlendMode::Screen;
                paint.anti_alias = true;
                pixmap.fill_path(&path, &paint, tiny_skia::FillRule::Winding, Transform::identity(), None);
            }
        }
    }

    // Subtle sunlit dust motes floating inside the shaft cone.
    let motes = spec.dust_motes.min(120);
    if motes > 0 {
        let mut paint = Paint::default();
        paint.blend_mode = BlendMode::Screen;
        paint.anti_alias = true;
        for m in 0..motes {
            let u = boil_hash(s32, m + 900, 1) * 0.5 + 0.5;
            let dist = (0.08 + 0.78 * (boil_hash(s32, m + 900, 2) * 0.5 + 0.5)) * ray_len;
            let ang = center_ang + (u - 0.5) * spread * 0.85;
            let drift_x = (t * (10.0 + m as f32 * 0.4) + m as f32 * 2.1).sin() * 18.0 * res_scale;
            let drift_y = ((t * (14.0 + m as f32 * 0.25)) * 0.5).cos() * 14.0 * res_scale;
            let mx = ox + ang.cos() * dist + drift_x;
            let my = oy + ang.sin() * dist + drift_y;
            let rad = (1.6 + 2.6 * (boil_hash(s32, m + 900, 3) * 0.5 + 0.5)) * res_scale;
            let twinkle = 0.4 + 0.6 * (t * 2.2 + m as f32 * PI * 0.37).sin().abs();
            let ma = (spec.intensity * 1.15 * twinkle * (1.0 - dist / ray_len).max(0.1))
                .clamp(0.0, 0.7);
            paint.set_color(Color::from_rgba8(r8, g8, b8, (ma * 255.0) as u8));
            if let Some(c) = PathBuilder::from_circle(mx, my, rad) {
                pixmap.fill_path(&c, &paint, tiny_skia::FillRule::Winding, Transform::identity(), None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Rect;

    fn make_rect_pixmap(w: u32, h: u32, rx: f32, ry: f32, rw: f32, rh: f32) -> Pixmap {
        let mut pm = Pixmap::new(w, h).unwrap();
        let mut p = Paint::default();
        p.set_color(Color::from_rgba8(120, 120, 120, 255));
        pm.fill_rect(Rect::from_xywh(rx, ry, rw, rh).unwrap(), &p, Transform::identity(), None);
        pm
    }

    #[test]
    fn opaque_rect_shadow_on_far_edge_rim_on_lit_edge_zero_alpha_bleed() {
        let mut pm = make_rect_pixmap(160, 160, 40.0, 40.0, 80.0, 80.0);
        let spec = LightingSpec {
            enabled: true,
            light_angle_deg: -180.0, // light strictly from LEFT (-1, 0)
            rim_color: "#38E8FF".to_string(),
            rim_width: 6.0,
            rim_intensity: 1.0,
            cel_shadow_color: "#000000".to_string(),
            cel_shadow_offset: 8.0,
            cel_shadow_opacity: 0.55,
            ambient_strength: 0.0,
            ..LightingSpec::default()
        };
        apply_layer_cel_lighting(&mut pm, None, &spec, 1.0);

        // Outside pixels MUST stay strictly alpha == 0 (zero halo bleed!)
        let d = pm.data();
        for x in 0..160usize {
            assert_eq!(d[(80 * 160 + x) * 4 + 3], if (40..120).contains(&x) { 255 } else { 0 });
        }

        // Lit left edge (x=42, y=80) brightened with cyan rim
        let left_i = (80 * 160 + 42) * 4;
        assert!(d[left_i + 2] > 180, "expected bright cyan rim on lit left edge, got B={}", d[left_i + 2]);

        // Interior (x=80, y=80) untouched gray ~120
        let mid_i = (80 * 160 + 80) * 4;
        assert!((d[mid_i] as i32 - 120).abs() <= 1, "interior must stay untouched, got {}", d[mid_i]);

        // Far right edge (x=117, y=80) darkened by cel shadow
        let right_i = (80 * 160 + 117) * 4;
        assert!(d[right_i] < 80, "expected cel shadow on far right edge, got R={}", d[right_i]);
    }

    #[test]
    fn rim_width_and_shadow_zero_is_exact_noop() {
        let orig = make_rect_pixmap(96, 96, 20.0, 20.0, 56.0, 56.0);
        let mut pm = orig.clone();
        let spec = LightingSpec {
            enabled: true,
            rim_width: 0.0,
            cel_shadow_offset: 0.0,
            ambient_strength: 0.0,
            ..LightingSpec::default()
        };
        apply_layer_cel_lighting(&mut pm, None, &spec, 1.0);
        assert_eq!(orig.data(), pm.data());
    }
}
