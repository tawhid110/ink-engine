use crate::ink::{build_rim_shadow_poly, draw_shaded_polygon, draw_theme_stroke, LineStyle, ThemeConfig};
use crate::noise;
use crate::physics::{ActorMood, ActorPose, Vec2};
use crate::schema::{ActorSpec, ActorStyle, Headgear, Theme};
use crate::vfx;
use std::f32::consts::PI;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

struct CharPalette {
    skin: Color,
    skin_sh: Color,
    coat: Color,
    coat_sh: Color,
    back_limb: Color,
    pants: Color,
    boot: Color,
    boot_sole: Color,
    belt: Color,
    visor_bg: Color,
    outline: Color,
    hi: Color,
    metal: Color,
}

fn palette_for(cfg: &ThemeConfig, style: ActorStyle) -> CharPalette {
    match cfg.theme {
        Theme::KurzgesagtVector => CharPalette {
            skin: match style {
                ActorStyle::Kurzgesagt => Color::from_rgba8(248, 224, 200, 255),
                _ => Color::from_rgba8(232, 238, 252, 255),
            },
            skin_sh: match style {
                ActorStyle::Kurzgesagt => Color::from_rgba8(216, 178, 152, 255),
                _ => Color::from_rgba8(176, 188, 226, 255),
            },
            coat: Color::from_rgba8(242, 246, 255, 255),
            coat_sh: Color::from_rgba8(184, 196, 232, 255),
            back_limb: Color::from_rgba8(74, 70, 128, 255),
            pants: Color::from_rgba8(52, 50, 98, 255),
            boot: Color::from_rgba8(32, 28, 66, 255),
            boot_sole: Color::from_rgba8(146, 148, 206, 255),
            belt: Color::from_rgba8(34, 30, 68, 255),
            visor_bg: Color::from_rgba8(18, 16, 44, 255),
            outline: Color::from_rgba8(16, 14, 40, 255),
            hi: Color::from_rgba8(255, 255, 255, 225),
            metal: Color::from_rgba8(196, 208, 236, 255),
        },
        Theme::Blueprint => CharPalette {
            skin: Color::from_rgba8(48, 96, 148, 255),
            skin_sh: Color::from_rgba8(26, 58, 98, 255),
            coat: Color::from_rgba8(36, 82, 134, 255),
            coat_sh: Color::from_rgba8(18, 44, 78, 255),
            back_limb: Color::from_rgba8(18, 40, 72, 255),
            pants: Color::from_rgba8(24, 56, 94, 255),
            boot: Color::from_rgba8(14, 34, 62, 255),
            boot_sole: Color::from_rgba8(116, 212, 255, 230),
            belt: Color::from_rgba8(12, 28, 52, 255),
            visor_bg: Color::from_rgba8(8, 20, 38, 255),
            outline: Color::from_rgba8(216, 238, 255, 255),
            hi: Color::from_rgba8(196, 240, 255, 210),
            metal: Color::from_rgba8(140, 200, 240, 255),
        },
        Theme::TintedEngraving => CharPalette {
            skin: match style {
                ActorStyle::Kurzgesagt => Color::from_rgba8(240, 216, 188, 255),
                _ => Color::from_rgba8(236, 229, 212, 255),
            },
            skin_sh: match style {
                ActorStyle::Kurzgesagt => Color::from_rgba8(204, 168, 136, 255),
                _ => Color::from_rgba8(192, 180, 156, 255),
            },
            coat: Color::from_rgba8(236, 229, 212, 255),
            coat_sh: Color::from_rgba8(188, 178, 154, 255),
            back_limb: Color::from_rgba8(78, 92, 96, 255),
            pants: Color::from_rgba8(62, 76, 82, 255),
            boot: Color::from_rgba8(42, 48, 50, 255),
            boot_sole: Color::from_rgba8(148, 156, 152, 255),
            belt: Color::from_rgba8(48, 44, 38, 255),
            visor_bg: Color::from_rgba8(28, 34, 38, 255),
            outline: Color::from_rgba8(26, 31, 33, 255),
            hi: Color::from_rgba8(255, 252, 242, 215),
            metal: Color::from_rgba8(168, 178, 176, 255),
        },
        Theme::Engraving => CharPalette {
            skin: Color::from_rgba8(242, 234, 216, 255),
            skin_sh: Color::from_rgba8(204, 190, 164, 255),
            coat: Color::from_rgba8(238, 230, 212, 255),
            coat_sh: Color::from_rgba8(198, 184, 156, 255),
            back_limb: Color::from_rgba8(82, 74, 64, 255),
            pants: Color::from_rgba8(64, 56, 48, 255),
            boot: Color::from_rgba8(38, 34, 28, 255),
            boot_sole: Color::from_rgba8(166, 152, 128, 255),
            belt: Color::from_rgba8(36, 30, 24, 255),
            visor_bg: Color::from_rgba8(24, 20, 18, 255),
            outline: Color::from_rgba8(24, 21, 18, 255),
            hi: Color::from_rgba8(255, 252, 242, 200),
            metal: Color::from_rgba8(184, 174, 152, 255),
        },
        Theme::MangaBw => CharPalette {
            skin: Color::from_rgba8(247, 244, 236, 255),
            skin_sh: Color::from_rgba8(208, 206, 200, 255),
            coat: Color::from_rgba8(245, 242, 235, 255),
            coat_sh: Color::from_rgba8(178, 176, 170, 255),
            back_limb: Color::from_rgba8(54, 54, 60, 255),
            pants: Color::from_rgba8(24, 24, 28, 255),
            boot: Color::from_rgba8(12, 12, 16, 255),
            boot_sole: Color::from_rgba8(182, 180, 174, 255),
            belt: Color::from_rgba8(10, 10, 13, 255),
            visor_bg: Color::from_rgba8(10, 10, 13, 255),
            outline: Color::from_rgba8(10, 10, 13, 255),
            hi: Color::from_rgba8(255, 254, 250, 240),
            metal: Color::from_rgba8(186, 186, 190, 255),
        },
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

fn stroke_poly_boiled(
    pixmap: &mut Pixmap,
    poly: &[Vec2],
    color: Color,
    width: f32,
    boil_amp: f32,
    real_time: f32,
    seed: u64,
    xform: Transform,
) {
    if poly.len() < 3 {
        return;
    }
    let mut pb = PathBuilder::new();
    for (i, p) in poly.iter().enumerate() {
        let (x, y) = if boil_amp > 1e-4 {
            let [bx, by] = noise::boil_offset(i as u32, real_time, boil_amp.min(0.6), seed);
            (p.x + bx, p.y + by)
        } else {
            (p.x, p.y)
        };
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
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

/// Renders horizontal speed-blur streaks and up to 3 fading tinted FlashStep afterimage silhouettes.
#[allow(clippy::too_many_arguments)]
pub fn draw_flash_step_afterimages(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    actor: &ActorSpec,
    current_pose: &ActorPose,
    ghost_poses: &[ActorPose],
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    let accent = cfg.accent(actor.accent);
    let h = actor.height;
    let f = current_pose.facing.signum();

    // 1. Horizontal tapered speed-blur streaks behind torso/shoulders scaled by motion speed
    let speed_norm = (current_pose.motion_speed_x / 650.0).clamp(0.4, 1.8);
    let streak_offsets = [-0.20f32, -0.04, 0.14, 0.30];
    let streak_lens = [0.78f32, 1.05, 0.92, 0.65];
    for (i, (&yo, &ls)) in streak_offsets.iter().zip(streak_lens.iter()).enumerate() {
        let p_front = Vec2::new(
            current_pose.shoulder.x - f * h * 0.08,
            current_pose.shoulder.y + h * yo,
        );
        let p_back = Vec2::new(
            p_front.x - f * h * ls * speed_norm,
            p_front.y,
        );
        let mut sc = accent;
        sc.set_alpha(0.32 - (i as f32 * 0.04).min(0.14));
        let perp = Vec2::new(0.0, (4.5 - i as f32 * 0.5).max(2.0));
        let tri = [p_front.add(perp), p_front.sub(perp), p_back];
        fill_poly(pixmap, &tri, sc, xform);
        if let Some(gb) = glow_buf.as_deref_mut() {
            let mut gc = accent;
            gc.set_alpha(0.24);
            fill_poly(gb, &tri, gc, glow_xform);
        }
    }

    // 2. Up to 3 fading tinted ghost silhouettes sampled analytically (oldest -> newest)
    let alphas = [0.16f32, 0.28, 0.42];
    let start_idx = alphas.len().saturating_sub(ghost_poses.len());
    for (gi, gpose) in ghost_poses.iter().enumerate() {
        let alpha = alphas[start_idx + gi];
        let mut tint = accent;
        tint.set_alpha(alpha);
        let mut limb_tint = accent;
        limb_tint.set_alpha(alpha * 0.85);

        // Simplified silhouette limbs
        stroke_line(pixmap, gpose.hip, gpose.knee_l, limb_tint, h * 0.068, xform);
        stroke_line(pixmap, gpose.knee_l, gpose.foot_l, limb_tint, h * 0.056, xform);
        stroke_line(pixmap, gpose.hip, gpose.knee_r, tint, h * 0.072, xform);
        stroke_line(pixmap, gpose.knee_r, gpose.foot_r, tint, h * 0.060, xform);
        stroke_line(pixmap, gpose.shoulder, gpose.elbow_l, limb_tint, h * 0.052, xform);
        stroke_line(pixmap, gpose.elbow_l, gpose.hand_l, limb_tint, h * 0.044, xform);
        stroke_line(pixmap, gpose.shoulder, gpose.elbow_r, tint, h * 0.056, xform);
        stroke_line(pixmap, gpose.elbow_r, gpose.hand_r, tint, h * 0.046, xform);

        // Coat / torso polygon
        let spine_dir = gpose.shoulder.sub(gpose.hip).norm();
        let right_v = {
            let p = spine_dir.perp();
            if p.x * gpose.facing >= 0.0 { p } else { p.scale(-1.0) }
        };
        let sh_w = h * 0.115 * gpose.squash_x;
        let hem_w = h * 0.145 * gpose.squash_x;
        let hem = gpose.hip.sub(spine_dir.scale(h * 0.105));
        let torso_poly = [
            gpose.shoulder.sub(right_v.scale(sh_w)),
            gpose.shoulder.add(right_v.scale(sh_w * 0.92)),
            hem.add(right_v.scale(hem_w * 0.86)),
            hem.sub(right_v.scale(hem_w * 1.06)),
        ];
        fill_poly(pixmap, &torso_poly, tint, xform);

        // Head circle
        fill_circle(pixmap, gpose.head, h * 0.098, tint, xform);

        // Trailing blade streak
        if let Some(tip) = gpose.blade_tip {
            stroke_line(pixmap, gpose.hand_r, tip, tint, h * 0.022, xform);
        }

        if let Some(gb) = glow_buf.as_deref_mut() {
            let mut gt = accent;
            gt.set_alpha(alpha * 0.55);
            fill_poly(gb, &torso_poly, gt, glow_xform);
            fill_circle(gb, gpose.head, h * 0.10, gt, glow_xform);
        }
    }
}

/// Dispatches actor rendering to `MinimalInk`, `Kurzgesagt`, or `StylizedInk`.
#[allow(clippy::too_many_arguments)]
pub fn draw_actor(
    pixmap: &mut Pixmap,
    scratch_mask: &mut Mask,
    glow_buf: Option<&mut Pixmap>,
    actor: &ActorSpec,
    pose: &ActorPose,
    idx: u32,
    cfg: &ThemeConfig,
    boil_step: u32,
    real_time: f32,
    xform: Transform,
    glow_xform: Transform,
) {
    match actor.resolved_style() {
        ActorStyle::MinimalInk => draw_minimal_ink_actor(
            pixmap,
            scratch_mask,
            glow_buf,
            actor,
            pose,
            idx,
            cfg,
            boil_step,
            xform,
            glow_xform,
        ),
        style @ (ActorStyle::Kurzgesagt | ActorStyle::StylizedInk) => draw_upgraded_actor(
            pixmap,
            scratch_mask,
            glow_buf,
            actor,
            pose,
            style,
            idx,
            cfg,
            boil_step,
            real_time,
            xform,
            glow_xform,
        ),
    }
}

/// Preserves the sleek Part 1-3 minimalist geometric silhouette unchanged.
#[allow(clippy::too_many_arguments)]
fn draw_minimal_ink_actor(
    pixmap: &mut Pixmap,
    scratch_mask: &mut Mask,
    mut glow_buf: Option<&mut Pixmap>,
    actor: &ActorSpec,
    pose: &ActorPose,
    idx: u32,
    cfg: &ThemeConfig,
    boil_step: u32,
    xform: Transform,
    glow_xform: Transform,
) {
    let accent = cfg.accent(actor.accent);
    let h = actor.height;
    let seed = 5000 + idx * 97;

    draw_contact_shadow(pixmap, pose, h, cfg, xform);

    // Trailing scarf
    if pose.scarf_points.len() >= 3 {
        draw_theme_stroke(
            pixmap,
            &pose.scarf_points,
            h * 0.085,
            0.08,
            0.72,
            seed + 11,
            boil_step,
            1.6,
            accent,
            cfg,
            xform,
        );
        if cfg.line_style == LineStyle::HandDrawnBoil {
            draw_theme_stroke(
                pixmap,
                &pose.scarf_points,
                2.6,
                0.05,
                0.65,
                seed + 12,
                boil_step,
                1.9,
                cfg.ink,
                cfg,
                xform,
            );
        }
        if let Some(gb) = glow_buf.as_deref_mut() {
            draw_theme_stroke(
                gb,
                &pose.scarf_points,
                h * 0.075,
                0.08,
                0.7,
                seed + 11,
                boil_step,
                1.0,
                accent,
                cfg,
                glow_xform,
            );
        }
    }

    let back_limb_col = match cfg.theme {
        Theme::KurzgesagtVector => cfg.actor_shadow,
        _ => cfg.ink_soft,
    };
    let front_limb_col = match cfg.theme {
        Theme::KurzgesagtVector => cfg.actor_fill,
        _ => cfg.ink,
    };
    draw_ink_limb(
        pixmap,
        pose.hip,
        pose.knee_l,
        pose.foot_l,
        h * 0.062,
        back_limb_col,
        seed + 20,
        boil_step,
        cfg,
        xform,
    );
    draw_ink_limb(
        pixmap,
        pose.shoulder,
        pose.elbow_l,
        pose.hand_l,
        h * 0.048,
        back_limb_col,
        seed + 30,
        boil_step,
        cfg,
        xform,
    );

    let spine_dir = pose.shoulder.sub(pose.hip).norm();
    let spine_perp = spine_dir.perp();
    let sh_w = h * 0.115 * pose.squash_x;
    let hip_w = h * 0.082 * pose.squash_x;
    let coat_flare = h * 0.14 * pose.squash_x;
    let coat_bot = pose.hip.sub(spine_dir.scale(h * 0.09));
    let torso_poly = [
        pose.shoulder.add(spine_perp.scale(sh_w)),
        pose.shoulder.sub(spine_perp.scale(sh_w)),
        pose.hip.sub(spine_perp.scale(hip_w)),
        coat_bot.sub(spine_perp.scale(coat_flare)),
        coat_bot.add(spine_perp.scale(coat_flare)),
        pose.hip.add(spine_perp.scale(hip_w)),
    ];
    draw_shaded_polygon(
        pixmap,
        scratch_mask,
        &torso_poly,
        cfg.actor_fill,
        Some(cfg.actor_shadow),
        None,
        cfg.ink,
        7.5,
        true,
        4.6,
        seed + 40,
        boil_step,
        cfg,
        xform,
    );

    draw_ink_limb(
        pixmap,
        pose.hip,
        pose.knee_r,
        pose.foot_r,
        h * 0.068,
        front_limb_col,
        seed + 50,
        boil_step,
        cfg,
        xform,
    );

    let head_r = h * 0.095;
    let mut head_poly = Vec::with_capacity(14);
    for i in 0..14 {
        let a = (i as f32 / 14.0) * PI * 2.0;
        head_poly.push(Vec2::new(
            pose.head.x + a.cos() * head_r * pose.squash_x,
            pose.head.y + a.sin() * head_r * 1.08 * pose.squash_y,
        ));
    }
    draw_shaded_polygon(
        pixmap,
        scratch_mask,
        &head_poly,
        cfg.actor_fill,
        Some(cfg.actor_shadow),
        None,
        cfg.ink,
        6.5,
        true,
        4.2,
        seed + 60,
        boil_step,
        cfg,
        xform,
    );
    let eye_a = Vec2::new(
        pose.head.x + pose.facing * head_r * 0.15,
        pose.head.y - head_r * 0.1,
    );
    let eye_b = Vec2::new(
        pose.head.x + pose.facing * head_r * 0.88,
        pose.head.y - head_r * 0.16,
    );
    draw_theme_stroke(
        pixmap,
        &[eye_a, eye_b],
        5.5,
        0.1,
        0.4,
        seed + 62,
        boil_step,
        0.6,
        accent,
        cfg,
        xform,
    );

    draw_ink_limb(
        pixmap,
        pose.shoulder,
        pose.elbow_r,
        pose.hand_r,
        h * 0.054,
        front_limb_col,
        seed + 70,
        boil_step,
        cfg,
        xform,
    );
    if let Some(tip) = pose.blade_tip {
        let blade_pts = [pose.hand_r, tip];
        let blade_col = match cfg.theme {
            Theme::KurzgesagtVector => cfg.cyan,
            _ => cfg.ink,
        };
        draw_theme_stroke(
            pixmap,
            &blade_pts,
            7.5,
            0.05,
            0.75,
            seed + 80,
            boil_step,
            0.8,
            blade_col,
            cfg,
            xform,
        );
        if let Some(gb) = glow_buf.as_deref_mut() {
            draw_theme_stroke(
                gb,
                &blade_pts,
                6.0,
                0.05,
                0.7,
                seed + 80,
                boil_step,
                0.5,
                cfg.cyan,
                cfg,
                glow_xform,
            );
        }
    }

    if let Some(ref arc) = pose.slash_arc {
        if arc.element != crate::schema::ElementKind::None || arc.smear_echoes > 0 {
            crate::sakuga::draw_sakuga_slash(
                pixmap,
                glow_buf.as_deref_mut(),
                actor,
                pose,
                arc,
                accent,
                cfg,
                boil_step,
                xform,
                glow_xform,
            );
        } else {
            vfx::draw_multilayer_slash_smear(
                pixmap,
                glow_buf.as_deref_mut(),
                arc,
                accent,
                cfg,
                boil_step,
                xform,
                glow_xform,
            );
        }
    }
}

/// Renders upgraded `Kurzgesagt` and `StylizedInk` rigs with strict back-to-front painter's order.
#[allow(clippy::too_many_arguments)]
fn draw_upgraded_actor(
    pixmap: &mut Pixmap,
    scratch_mask: &mut Mask,
    mut glow_buf: Option<&mut Pixmap>,
    actor: &ActorSpec,
    pose: &ActorPose,
    style: ActorStyle,
    idx: u32,
    cfg: &ThemeConfig,
    boil_step: u32,
    real_time: f32,
    xform: Transform,
    glow_xform: Transform,
) {
    let pal = palette_for(cfg, style);
    let accent = cfg.accent(actor.accent);
    let h = actor.height;
    let f = pose.facing.signum();
    let seed = 5000 + idx * 97;
    // Scoped 12 FPS ink boil (<= 0.6 px) strictly on dynamic foreground hand-drawn ink strokes.
    let ink_boil_amp = match cfg.theme {
        Theme::KurzgesagtVector => 0.0,
        Theme::Engraving => 0.55,
        Theme::TintedEngraving => 0.48,
        Theme::MangaBw => 0.52,
        Theme::Blueprint => {
            if style == ActorStyle::StylizedInk {
                0.42
            } else {
                0.0
            }
        }
    };
    let out_w = match style {
        ActorStyle::Kurzgesagt => (h * 0.011).clamp(2.2, 3.6),
        _ => (h * 0.013).clamp(2.6, 4.2),
    };
    let hatch_coat = match style {
        ActorStyle::Kurzgesagt => 0.0,
        _ => 7.5,
    };

    // 1. Dynamic ground contact shadow
    draw_contact_shadow(pixmap, pose, h, cfg, xform);

    // 2. Trailing tapered Verlet scarf ribbon behind the character
    if pose.scarf_points.len() >= 3 {
        draw_scarf_ribbon(
            pixmap,
            glow_buf.as_deref_mut(),
            &pose.scarf_points,
            h * 0.074,
            accent,
            pal.outline,
            out_w * 0.78,
            ink_boil_amp,
            real_time,
            (seed + 11) as u64,
            xform,
            glow_xform,
        );
    }

    // 3. Darkened back leg + back boot & back arm + glove
    draw_capsule_limb(
        pixmap,
        pose.hip,
        pose.knee_l,
        pose.foot_l,
        h * 0.044,
        h * 0.036,
        h * 0.029,
        pal.back_limb,
        pal.boot,
        pal.outline,
        out_w,
        xform,
    );
    draw_boot(
        pixmap,
        pose.foot_l,
        f,
        h * 0.088,
        pal.back_limb,
        pal.boot_sole,
        pal.outline,
        out_w * 0.9,
        ink_boil_amp,
        real_time,
        (seed + 21) as u64,
        xform,
    );
    draw_capsule_limb(
        pixmap,
        pose.shoulder,
        pose.elbow_l,
        pose.hand_l,
        h * 0.036,
        h * 0.030,
        h * 0.024,
        pal.back_limb,
        pal.boot,
        pal.outline,
        out_w,
        xform,
    );
    fill_circle(pixmap, pose.hand_l, h * 0.028 + out_w * 0.8, pal.outline, xform);
    fill_circle(pixmap, pose.hand_l, h * 0.028, pal.back_limb, xform);

    // 4. Layered Jacket / Tunic + collar + chest accent stripe + waist belt + pauldrons
    let spine_dir = pose.shoulder.sub(pose.hip).norm();
    let spine_perp = spine_dir.perp();
    // Ensure `right_v` points in the character's facing direction horizontally
    let right_v = if spine_perp.x * f >= 0.0 {
        spine_perp
    } else {
        spine_perp.scale(-1.0)
    };
    let sh_w = h * 0.118 * pose.squash_x;
    let waist_w = h * 0.086 * pose.squash_x;
    let hem_w = h * 0.148 * pose.squash_x;
    let hem = pose.hip.sub(spine_dir.scale(h * 0.105));
    let waist = pose.hip.add(spine_dir.scale(h * 0.035));

    let coat_poly = [
        pose.shoulder.sub(right_v.scale(sh_w)),
        pose.shoulder.add(right_v.scale(sh_w * 0.92)),
        waist.add(right_v.scale(waist_w)),
        hem.add(right_v.scale(hem_w * 0.86)),
        hem.sub(right_v.scale(hem_w * 1.06)),
        waist.sub(right_v.scale(waist_w)),
    ];
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (
        coat_poly[0].x,
        coat_poly[0].x,
        coat_poly[0].y,
        coat_poly[0].y,
    );
    for p in &coat_poly[1..] {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    let coat_rim = build_rim_shadow_poly(
        min_x,
        min_y,
        max_x,
        max_y,
        (max_x - min_x) * 0.30,
        (max_y - min_y) * 0.24,
    );
    draw_shaded_polygon(
        pixmap,
        scratch_mask,
        &coat_poly,
        pal.coat,
        Some(pal.coat_sh),
        Some(&coat_rim),
        pal.outline,
        hatch_coat,
        false,
        out_w * 1.12,
        seed + 40,
        boil_step,
        cfg,
        xform,
    );

    // Chest accent stripe running down front center of jacket
    let stripe_top = pose.shoulder.add(right_v.scale(sh_w * 0.26));
    let stripe_bot = hem.add(right_v.scale(hem_w * 0.22));
    stroke_line(
        pixmap,
        stripe_top,
        stripe_bot,
        accent,
        (h * 0.030).max(5.0),
        xform,
    );

    // Waist belt + metallic/accent buckle
    let belt_l = waist.sub(right_v.scale(waist_w * 1.06));
    let belt_r = waist.add(right_v.scale(waist_w * 1.04));
    let belt_h = spine_dir.scale(h * 0.022);
    let belt_poly = [
        belt_l.add(belt_h),
        belt_r.add(belt_h),
        belt_r.sub(belt_h),
        belt_l.sub(belt_h),
    ];
    fill_poly(pixmap, &belt_poly, pal.belt, xform);
    stroke_poly(pixmap, &belt_poly, pal.outline, out_w * 0.65, xform);
    let buckle_c = waist.add(right_v.scale(waist_w * 0.36));
    let bk_r = right_v.scale(h * 0.022);
    let bk_u = spine_dir.scale(h * 0.025);
    let buckle_poly = [
        buckle_c.sub(bk_r).add(bk_u),
        buckle_c.add(bk_r).add(bk_u),
        buckle_c.add(bk_r).sub(bk_u),
        buckle_c.sub(bk_r).sub(bk_u),
    ];
    fill_poly(pixmap, &buckle_poly, accent, xform);
    stroke_poly(pixmap, &buckle_poly, pal.outline, out_w * 0.55, xform);

    // StylizedInk armored shoulder pauldrons
    if style == ActorStyle::StylizedInk {
        let p_c = pose.shoulder.sub(right_v.scale(sh_w * 0.58)).add(spine_dir.scale(h * 0.01));
        let pr = right_v.scale(h * 0.068);
        let pu = spine_dir.scale(h * 0.036);
        let pauldron = [
            p_c.sub(pr).sub(pu.scale(0.4)),
            p_c.sub(pr.scale(0.2)).add(pu),
            p_c.add(pr.scale(0.9)).add(pu.scale(0.5)),
            p_c.add(pr.scale(0.7)).sub(pu.scale(0.7)),
        ];
        fill_poly(pixmap, &pauldron, pal.metal, xform);
        stroke_poly(pixmap, &pauldron, pal.outline, out_w * 0.8, xform);
    }

    // 5. Lit front leg + knee pad + sculpted front boot
    draw_capsule_limb(
        pixmap,
        pose.hip,
        pose.knee_r,
        pose.foot_r,
        h * 0.048,
        h * 0.039,
        h * 0.032,
        pal.pants,
        pal.boot,
        pal.outline,
        out_w,
        xform,
    );
    fill_circle(pixmap, pose.knee_r, h * 0.018, accent, xform);
    draw_boot(
        pixmap,
        pose.foot_r,
        f,
        h * 0.095,
        pal.boot,
        pal.boot_sole,
        pal.outline,
        out_w * 0.95,
        ink_boil_amp,
        real_time,
        (seed + 51) as u64,
        xform,
    );

    // 6. Neck + Head + Headgear / Expressive Face
    let neck_top = pose.head.sub(spine_dir.scale(h * 0.055));
    let neck_bot = pose.shoulder.add(spine_dir.scale(h * 0.01));
    let n_hw = h * 0.034;
    let neck_poly = [
        neck_bot.sub(right_v.scale(n_hw)),
        neck_bot.add(right_v.scale(n_hw)),
        neck_top.add(right_v.scale(n_hw * 0.88)),
        neck_top.sub(right_v.scale(n_hw * 0.88)),
    ];
    fill_poly(pixmap, &neck_poly, pal.skin_sh, xform);
    stroke_poly(pixmap, &neck_poly, pal.outline, out_w * 0.75, xform);

    let head_r = h * 0.104;
    let hg = actor.resolved_headgear();
    draw_head_and_headgear(
        pixmap,
        scratch_mask,
        glow_buf.as_deref_mut(),
        pose,
        style,
        hg,
        head_r,
        accent,
        &pal,
        cfg,
        seed + 60,
        boil_step,
        out_w,
        xform,
        glow_xform,
    );

    // 7. Foreground neck scarf wrap over collar (zero seam attachment to Verlet ribbon!)
    let wrap_c = pose.shoulder.lerp(pose.head, 0.30);
    let wr = right_v.scale(h * 0.072);
    let wu = spine_dir.scale(h * 0.028);
    let wrap_poly = [
        wrap_c.sub(wr).add(wu.scale(0.9)),
        wrap_c.add(wr).add(wu.scale(0.75)),
        wrap_c.add(wr.scale(0.92)).sub(wu),
        wrap_c.sub(wr.scale(0.92)).sub(wu.scale(1.1)),
    ];
    fill_poly(pixmap, &wrap_poly, accent, xform);
    stroke_poly(pixmap, &wrap_poly, pal.outline, out_w * 0.85, xform);

    // 8. Lit front arm + forearm cuff + hand + upgraded blade
    draw_capsule_limb(
        pixmap,
        pose.shoulder,
        pose.elbow_r,
        pose.hand_r,
        h * 0.040,
        h * 0.033,
        h * 0.026,
        pal.coat,
        pal.coat_sh,
        pal.outline,
        out_w,
        xform,
    );
    // Forearm cuff/bracer band
    let cuff_pos = pose.elbow_r.lerp(pose.hand_r, 0.72);
    let cuff_dir = pose.hand_r.sub(pose.elbow_r).norm();
    let cuff_perp = cuff_dir.perp().scale(h * 0.030);
    stroke_line(
        pixmap,
        cuff_pos.sub(cuff_perp),
        cuff_pos.add(cuff_perp),
        accent,
        (h * 0.024).max(4.5),
        xform,
    );
    fill_circle(pixmap, pose.hand_r, h * 0.029 + out_w * 0.8, pal.outline, xform);
    fill_circle(pixmap, pose.hand_r, h * 0.029, pal.skin, xform);

    if let Some(tip) = pose.blade_tip {
        draw_upgraded_blade(
            pixmap,
            glow_buf.as_deref_mut(),
            pose.hand_r,
            tip,
            h,
            accent,
            &pal,
            cfg,
            out_w * 0.72,
            ink_boil_amp,
            real_time,
            (seed + 80) as u64,
            xform,
            glow_xform,
        );
    }

    // 9. Multi-layer anime crescent slash smear (or Sakuga elemental ribbon)
    if let Some(ref arc) = pose.slash_arc {
        if arc.element != crate::schema::ElementKind::None || arc.smear_echoes > 0 {
            crate::sakuga::draw_sakuga_slash(
                pixmap,
                glow_buf.as_deref_mut(),
                actor,
                pose,
                arc,
                accent,
                cfg,
                boil_step,
                xform,
                glow_xform,
            );
        } else {
            vfx::draw_multilayer_slash_smear(
                pixmap,
                glow_buf.as_deref_mut(),
                arc,
                accent,
                cfg,
                boil_step,
                xform,
                glow_xform,
            );
        }
    }
}

fn draw_contact_shadow(
    pixmap: &mut Pixmap,
    pose: &ActorPose,
    h: f32,
    cfg: &ThemeConfig,
    xform: Transform,
) {
    let ground_y = pose.root_pos.y + pose.airborne_height;
    let shadow_scale = (1.0 - pose.airborne_height / 420.0).clamp(0.28, 1.0);
    if let Some(r) = Rect::from_xywh(
        pose.root_pos.x - h * 0.27 * shadow_scale,
        ground_y - 9.0 * shadow_scale,
        h * 0.54 * shadow_scale,
        18.0 * shadow_scale,
    ) {
        if let Some(oval) = PathBuilder::from_oval(r) {
            let mut sp = Paint::default();
            let mut sc = cfg.ink;
            sc.set_alpha(0.25 * shadow_scale);
            sp.set_color(sc);
            sp.anti_alias = true;
            pixmap.fill_path(&oval, &sp, FillRule::Winding, xform, None);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_scarf_ribbon(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    pts: &[Vec2],
    base_width: f32,
    accent: Color,
    outline: Color,
    outline_w: f32,
    boil_amp: f32,
    real_time: f32,
    seed: u64,
    xform: Transform,
    glow_xform: Transform,
) {
    let n = pts.len();
    let mut upper = Vec::with_capacity(n);
    let mut lower = Vec::with_capacity(n);
    let mut mid_sh = Vec::with_capacity(n);
    for i in 0..n {
        let u = i as f32 / (n - 1).max(1) as f32;
        let tang = if i == 0 {
            pts[1].sub(pts[0]).norm()
        } else if i == n - 1 {
            pts[n - 1].sub(pts[n - 2]).norm()
        } else {
            pts[i + 1].sub(pts[i - 1]).norm()
        };
        let norm = tang.perp();
        let down_n = if norm.y >= 0.0 { norm } else { norm.scale(-1.0) };
        let half_w = (base_width * 0.5 * (1.0 - u * 0.72)).max(1.8);
        upper.push(pts[i].sub(down_n.scale(half_w)));
        lower.push(pts[i].add(down_n.scale(half_w)));
        mid_sh.push(pts[i].add(down_n.scale(half_w * 0.12)));
    }

    let mut ribbon = upper;
    ribbon.extend(lower.iter().rev().copied());
    fill_poly(pixmap, &ribbon, accent, xform);

    // Subtle darkened underside shadow band
    let mut sh_poly = mid_sh;
    sh_poly.extend(lower.iter().rev().copied());
    fill_poly(pixmap, &sh_poly, Color::from_rgba8(12, 10, 20, 72), xform);

    stroke_poly_boiled(
        pixmap,
        &ribbon,
        outline,
        outline_w,
        boil_amp,
        real_time,
        seed,
        xform,
    );

    if let Some(gb) = glow_buf.as_deref_mut() {
        let mut gc = accent;
        gc.set_alpha(gc.alpha() * 0.58);
        fill_poly(gb, &ribbon, gc, glow_xform);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_capsule_limb(
    pixmap: &mut Pixmap,
    root: Vec2,
    mid: Vec2,
    end: Vec2,
    r_root: f32,
    r_mid: f32,
    r_end: f32,
    fill: Color,
    shade: Color,
    outline: Color,
    outline_w: f32,
    xform: Transform,
) {
    let seg_quad = |a: Vec2, b: Vec2, ra: f32, rb: f32, pad: f32| -> [Vec2; 4] {
        let n = b.sub(a).norm().perp();
        [
            a.add(n.scale(ra + pad)),
            b.add(n.scale(rb + pad)),
            b.sub(n.scale(rb + pad)),
            a.sub(n.scale(ra + pad)),
        ]
    };

    // Pass 1: Unified outline silhouette
    let o1 = seg_quad(root, mid, r_root, r_mid, outline_w);
    let o2 = seg_quad(mid, end, r_mid, r_end, outline_w);
    fill_poly(pixmap, &o1, outline, xform);
    fill_poly(pixmap, &o2, outline, xform);
    fill_circle(pixmap, root, r_root + outline_w, outline, xform);
    fill_circle(pixmap, mid, r_mid + outline_w, outline, xform);
    fill_circle(pixmap, end, r_end + outline_w, outline, xform);

    // Pass 2: Base fill
    let f1 = seg_quad(root, mid, r_root, r_mid, 0.0);
    let f2 = seg_quad(mid, end, r_mid, r_end, 0.0);
    fill_poly(pixmap, &f1, fill, xform);
    fill_poly(pixmap, &f2, fill, xform);
    fill_circle(pixmap, root, r_root, fill, xform);
    fill_circle(pixmap, mid, r_mid, fill, xform);
    fill_circle(pixmap, end, r_end, fill, xform);

    // Pass 3: Subtle bottom-right cel shadow band along lower leg / arm
    let n2 = end.sub(mid).norm().perp();
    let sn = if n2.x * 0.6 + n2.y * 0.8 >= 0.0 {
        n2
    } else {
        n2.scale(-1.0)
    };
    let sh_quad = [
        mid.add(sn.scale(r_mid * 0.16)),
        end.add(sn.scale(r_end * 0.16)),
        end.add(sn.scale(r_end * 0.92)),
        mid.add(sn.scale(r_mid * 0.92)),
    ];
    fill_poly(pixmap, &sh_quad, shade, xform);
}

#[allow(clippy::too_many_arguments)]
fn draw_boot(
    pixmap: &mut Pixmap,
    ankle: Vec2,
    facing: f32,
    boot_len: f32,
    fill: Color,
    sole: Color,
    outline: Color,
    outline_w: f32,
    boil_amp: f32,
    real_time: f32,
    seed: u64,
    xform: Transform,
) {
    let f = facing.signum();
    let h = boot_len * 0.56;
    let boot_poly = [
        Vec2::new(ankle.x - f * boot_len * 0.30, ankle.y - h * 0.72),
        Vec2::new(ankle.x + f * boot_len * 0.24, ankle.y - h * 0.66),
        Vec2::new(ankle.x + f * boot_len * 0.76, ankle.y - h * 0.08),
        Vec2::new(ankle.x + f * boot_len * 0.74, ankle.y + h * 0.24),
        Vec2::new(ankle.x - f * boot_len * 0.34, ankle.y + h * 0.24),
    ];
    fill_poly(pixmap, &boot_poly, fill, xform);
    let sole_poly = [
        Vec2::new(ankle.x - f * boot_len * 0.34, ankle.y + h * 0.08),
        Vec2::new(ankle.x + f * boot_len * 0.74, ankle.y + h * 0.08),
        Vec2::new(ankle.x + f * boot_len * 0.74, ankle.y + h * 0.26),
        Vec2::new(ankle.x - f * boot_len * 0.34, ankle.y + h * 0.26),
    ];
    fill_poly(pixmap, &sole_poly, sole, xform);
    stroke_poly_boiled(
        pixmap,
        &boot_poly,
        outline,
        outline_w,
        boil_amp,
        real_time,
        seed,
        xform,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_head_and_headgear(
    pixmap: &mut Pixmap,
    scratch_mask: &mut Mask,
    mut glow_buf: Option<&mut Pixmap>,
    pose: &ActorPose,
    style: ActorStyle,
    headgear: Headgear,
    head_r: f32,
    accent: Color,
    pal: &CharPalette,
    cfg: &ThemeConfig,
    seed: u32,
    boil_step: u32,
    out_w: f32,
    xform: Transform,
    glow_xform: Transform,
) {
    let f = pose.facing.signum();
    let hc = pose.head;
    let rx = head_r * pose.squash_x;
    let ry = head_r * 1.04 * pose.squash_y;

    let head_poly: Vec<Vec2> = (0..20)
        .map(|i| {
            let a = (i as f32 / 20.0) * PI * 2.0;
            Vec2::new(hc.x + a.cos() * rx, hc.y + a.sin() * ry)
        })
        .collect();
    let rim = build_rim_shadow_poly(
        hc.x - rx,
        hc.y - ry,
        hc.x + rx,
        hc.y + ry,
        rx * 0.56,
        ry * 0.44,
    );
    let hatch_head = match style {
        ActorStyle::Kurzgesagt => 0.0,
        _ => 6.5,
    };
    draw_shaded_polygon(
        pixmap,
        scratch_mask,
        &head_poly,
        pal.skin,
        Some(pal.skin_sh),
        Some(&rim),
        pal.outline,
        hatch_head,
        false,
        out_w,
        seed,
        boil_step,
        cfg,
        xform,
    );

    match headgear {
        Headgear::None => {
            // Expressive 3/4 eyes + animated eyebrows reacting to pose.mood
            let eye_y = hc.y - ry * 0.06;
            let e_near = Vec2::new(hc.x + f * rx * 0.50, eye_y);
            let e_far = Vec2::new(hc.x + f * rx * 0.14, eye_y + ry * 0.02);
            let eye_r = (head_r * 0.145).max(3.2);

            if pose.mood == ActorMood::Braced {
                // Impact squint (`> <` style!)
                for (ex, sgn) in [(e_near.x, f), (e_far.x, -f)] {
                    let s = eye_r * 1.05;
                    stroke_line(
                        pixmap,
                        Vec2::new(ex - sgn * s, eye_y - s * 0.8),
                        Vec2::new(ex + sgn * s, eye_y),
                        pal.outline,
                        2.6,
                        xform,
                    );
                    stroke_line(
                        pixmap,
                        Vec2::new(ex - sgn * s, eye_y + s * 0.8),
                        Vec2::new(ex + sgn * s, eye_y),
                        pal.outline,
                        2.6,
                        xform,
                    );
                }
            } else {
                for (ex, scale_x) in [(e_near.x, 1.0), (e_far.x, 0.82)] {
                    let er = eye_r * scale_x;
                    fill_circle(pixmap, Vec2::new(ex, eye_y), er, pal.visor_bg, xform);
                    fill_circle(
                        pixmap,
                        Vec2::new(ex - f * er * 0.25, eye_y - er * 0.30),
                        er * 0.34,
                        pal.hi,
                        xform,
                    );
                }
            }

            let brow_tilt = match pose.mood {
                ActorMood::Calm => 0.05,
                ActorMood::Focused => 0.28,
                ActorMood::Intense => 0.44,
                ActorMood::Braced => 0.38,
            };
            let by = eye_y - eye_r * 1.85;
            stroke_line(
                pixmap,
                Vec2::new(e_near.x - f * eye_r * 1.2, by + brow_tilt * eye_r),
                Vec2::new(e_near.x + f * eye_r * 1.2, by - brow_tilt * eye_r),
                pal.outline,
                2.6,
                xform,
            );
            stroke_line(
                pixmap,
                Vec2::new(e_far.x - f * eye_r * 1.0, by - brow_tilt * eye_r),
                Vec2::new(e_far.x + f * eye_r * 1.0, by + brow_tilt * eye_r),
                pal.outline,
                2.4,
                xform,
            );
        }
        Headgear::Visor => {
            // Wrap-around dark visor shell + glowing mood-reactive energy band
            let vy = hc.y - ry * 0.14;
            let visor_poly = [
                Vec2::new(hc.x - f * rx * 0.22, vy - ry * 0.24),
                Vec2::new(hc.x + f * rx * 0.96, vy - ry * 0.20),
                Vec2::new(hc.x + f * rx * 0.92, vy + ry * 0.28),
                Vec2::new(hc.x - f * rx * 0.18, vy + ry * 0.24),
            ];
            fill_poly(pixmap, &visor_poly, pal.visor_bg, xform);
            stroke_poly(pixmap, &visor_poly, pal.outline, out_w * 0.85, xform);

            let band_h = match pose.mood {
                ActorMood::Intense => ry * 0.17,
                ActorMood::Braced => ry * 0.08,
                _ => ry * 0.12,
            };
            let band_poly = [
                Vec2::new(hc.x + f * rx * 0.04, vy - band_h * 0.55),
                Vec2::new(hc.x + f * rx * 0.86, vy - band_h * 0.72),
                Vec2::new(hc.x + f * rx * 0.82, vy + band_h * 0.65),
                Vec2::new(hc.x + f * rx * 0.04, vy + band_h * 0.55),
            ];
            fill_poly(pixmap, &band_poly, accent, xform);
            stroke_line(
                pixmap,
                Vec2::new(hc.x + f * rx * 0.18, vy - ry * 0.12),
                Vec2::new(hc.x + f * rx * 0.44, vy - ry * 0.14),
                pal.hi,
                2.2,
                xform,
            );
            if let Some(gb) = glow_buf.as_deref_mut() {
                fill_poly(gb, &band_poly, accent, glow_xform);
            }
        }
        Headgear::Hood => {
            // Sweeping pointed hood cowling framing crown/back + deep shadowed face opening + glowing glint
            let hood_poly = [
                Vec2::new(hc.x - f * rx * 1.48, hc.y - ry * 0.42),
                Vec2::new(hc.x - f * rx * 0.66, hc.y - ry * 1.24),
                Vec2::new(hc.x + f * rx * 0.62, hc.y - ry * 1.18),
                Vec2::new(hc.x + f * rx * 1.04, hc.y - ry * 0.28),
                Vec2::new(hc.x + f * rx * 0.28, hc.y - ry * 0.34),
                Vec2::new(hc.x - f * rx * 0.20, hc.y + ry * 0.82),
                Vec2::new(hc.x - f * rx * 1.08, hc.y + ry * 0.68),
            ];
            fill_poly(pixmap, &hood_poly, pal.pants, xform);
            stroke_poly(pixmap, &hood_poly, pal.outline, out_w * 0.95, xform);

            let cowl_shadow = [
                Vec2::new(hc.x + f * rx * 0.18, hc.y - ry * 0.36),
                Vec2::new(hc.x + f * rx * 0.88, hc.y - ry * 0.30),
                Vec2::new(hc.x + f * rx * 0.86, hc.y + ry * 0.12),
                Vec2::new(hc.x + f * rx * 0.12, hc.y + ry * 0.10),
            ];
            fill_poly(pixmap, &cowl_shadow, pal.visor_bg, xform);
            let glint_a = Vec2::new(hc.x + f * rx * 0.32, hc.y - ry * 0.08);
            let glint_b = Vec2::new(hc.x + f * rx * 0.72, hc.y - ry * 0.12);
            stroke_line(pixmap, glint_a, glint_b, accent, 4.0, xform);
            if let Some(gb) = glow_buf.as_deref_mut() {
                stroke_line(gb, glint_a, glint_b, accent, 6.0, glow_xform);
            }
        }
        Headgear::Helm => {
            // Armored dome with cheek guard, brow crest fin & glowing narrow slit
            let dome_poly = [
                Vec2::new(hc.x - f * rx * 1.12, hc.y + ry * 0.34),
                Vec2::new(hc.x - f * rx * 1.06, hc.y - ry * 0.62),
                Vec2::new(hc.x - f * rx * 0.36, hc.y - ry * 1.18),
                Vec2::new(hc.x + f * rx * 0.68, hc.y - ry * 1.08),
                Vec2::new(hc.x + f * rx * 1.12, hc.y - ry * 0.18),
                Vec2::new(hc.x + f * rx * 0.96, hc.y + ry * 0.56),
                Vec2::new(hc.x + f * rx * 0.22, hc.y + ry * 0.68),
                Vec2::new(hc.x - f * rx * 0.54, hc.y + ry * 0.58),
            ];
            fill_poly(pixmap, &dome_poly, pal.metal, xform);
            stroke_poly(pixmap, &dome_poly, pal.outline, out_w * 0.95, xform);

            // Crest fin
            let fin_poly = [
                Vec2::new(hc.x - f * rx * 0.85, hc.y - ry * 0.82),
                Vec2::new(hc.x - f * rx * 0.12, hc.y - ry * 1.54),
                Vec2::new(hc.x + f * rx * 0.52, hc.y - ry * 1.06),
            ];
            fill_poly(pixmap, &fin_poly, accent, xform);
            stroke_poly(pixmap, &fin_poly, pal.outline, out_w * 0.78, xform);

            // Narrow visor slit
            let slit = [
                Vec2::new(hc.x + f * rx * 0.08, hc.y - ry * 0.22),
                Vec2::new(hc.x + f * rx * 1.02, hc.y - ry * 0.16),
                Vec2::new(hc.x + f * rx * 0.98, hc.y + ry * 0.14),
                Vec2::new(hc.x + f * rx * 0.08, hc.y + ry * 0.10),
            ];
            fill_poly(pixmap, &slit, pal.visor_bg, xform);
            let sa = Vec2::new(hc.x + f * rx * 0.22, hc.y - ry * 0.04);
            let sb = Vec2::new(hc.x + f * rx * 0.88, hc.y - ry * 0.02);
            stroke_line(pixmap, sa, sb, accent, 3.8, xform);
            if let Some(gb) = glow_buf.as_deref_mut() {
                stroke_line(gb, sa, sb, accent, 5.5, glow_xform);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_upgraded_blade(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    hand: Vec2,
    tip: Vec2,
    h: f32,
    accent: Color,
    pal: &CharPalette,
    cfg: &ThemeConfig,
    outline_w: f32,
    boil_amp: f32,
    real_time: f32,
    seed: u64,
    xform: Transform,
    glow_xform: Transform,
) {
    let diff = tip.sub(hand);
    let len = diff.len();
    if len < 8.0 {
        return;
    }
    let dir = diff.scale(1.0 / len);
    let perp = dir.perp();

    // Wrapped hilt behind hand
    let pommel = hand.sub(dir.scale(h * 0.12));
    stroke_line(pixmap, pommel, hand, pal.belt, (h * 0.026).max(4.5), xform);
    fill_circle(pixmap, pommel, h * 0.017, accent, xform);

    // Tapered two-tone steel/energy blade polygon
    let base_hw = (h * 0.024).clamp(4.5, 8.5);
    let guard_pos = hand.add(dir.scale(h * 0.025));
    let blade_fill = match cfg.theme {
        Theme::KurzgesagtVector => Color::from_rgba8(226, 248, 255, 255),
        Theme::Blueprint => cfg.cyan,
        _ => pal.metal,
    };
    let edge_col = match cfg.theme {
        Theme::KurzgesagtVector | Theme::Blueprint => cfg.cyan,
        _ => pal.hi,
    };
    let blade_poly = [
        guard_pos.add(perp.scale(base_hw)),
        guard_pos.lerp(tip, 0.78).add(perp.scale(base_hw * 0.68)),
        tip,
        guard_pos.lerp(tip, 0.78).sub(perp.scale(base_hw * 0.45)),
        guard_pos.sub(perp.scale(base_hw * 0.78)),
    ];
    fill_poly(pixmap, &blade_poly, blade_fill, xform);
    stroke_line(
        pixmap,
        guard_pos.add(perp.scale(base_hw * 0.72)),
        tip,
        edge_col,
        2.8,
        xform,
    );
    stroke_poly_boiled(
        pixmap,
        &blade_poly,
        pal.outline,
        outline_w,
        boil_amp,
        real_time,
        seed,
        xform,
    );

    // Perpendicular crossguard (tsuba)
    let gw = perp.scale(h * 0.052);
    let gt = dir.scale(h * 0.012);
    let guard_poly = [
        guard_pos.sub(gw).sub(gt),
        guard_pos.add(gw).sub(gt),
        guard_pos.add(gw).add(gt),
        guard_pos.sub(gw).add(gt),
    ];
    fill_poly(pixmap, &guard_poly, accent, xform);
    stroke_poly(pixmap, &guard_poly, pal.outline, outline_w, xform);

    if let Some(gb) = glow_buf.as_deref_mut() {
        stroke_line(gb, guard_pos, tip, cfg.cyan, 5.5, glow_xform);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_ink_limb(
    pixmap: &mut Pixmap,
    root: Vec2,
    mid: Vec2,
    end: Vec2,
    thickness: f32,
    color: Color,
    seed: u32,
    boil_step: u32,
    cfg: &ThemeConfig,
    xform: Transform,
) {
    draw_theme_stroke(
        pixmap,
        &[root, mid],
        thickness,
        0.15,
        0.22,
        seed,
        boil_step,
        1.1,
        color,
        cfg,
        xform,
    );
    draw_theme_stroke(
        pixmap,
        &[mid, end],
        thickness * 0.82,
        0.12,
        0.55,
        seed + 1,
        boil_step,
        1.1,
        color,
        cfg,
        xform,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{evaluate_actor_pose, TimelineClock};
    use crate::schema::{AccentColor, ActionEvent, ActionKind, Scene};

    #[test]
    fn all_three_styles_and_headgear_render_without_panic() {
        let combos = [
            (ActorStyle::MinimalInk, Headgear::None),
            (ActorStyle::Kurzgesagt, Headgear::None),
            (ActorStyle::Kurzgesagt, Headgear::Visor),
            (ActorStyle::StylizedInk, Headgear::Hood),
            (ActorStyle::StylizedInk, Headgear::Helm),
        ];
        for (style, hg) in combos {
            let scene = Scene {
                title: "Char Rig Test".to_string(),
                width: 640,
                height: 360,
                fps: 30,
                duration: 2.0,
                theme: Theme::TintedEngraving,
                ground_y: 300.0,
                parallax: true,
                depth_preset: crate::schema::DepthPreset::Auto,
                camera: vec![],
                camera_tracks: crate::schema::CameraTracks::default(),
                schematics: vec![],
                bio_agents: vec![],
                postfx: crate::schema::PostFxSpec::default(),
                lighting: crate::schema::LightingSpec::default(),
                impact_frames: vec![],
                audio_bindings: vec![],
                scenes: vec![],
                base_dir: None,
                actors: vec![ActorSpec {
                    id: "test".to_string(),
                    base_pos: [320.0, 300.0],
                    height: 200.0,
                    facing: 1.0,
                    scarf_len: 140.0,
                    has_blade: true,
                    accent: AccentColor::Crimson,
                    style: Some(style),
                    headgear: Some(hg),
                    meta: crate::schema::LayerMeta::default(),
                    actions: vec![
                        ActionEvent {
                            t_start: 0.0,
                            t_end: 1.0,
                            facing: None,
                            stepped_fps: None,
                            kind: ActionKind::Idle,
                        },
                        ActionEvent {
                            t_start: 1.0,
                            t_end: 2.0,
                            facing: None,
                            stepped_fps: None,
                            kind: ActionKind::Slash {
                                angle_deg: -25.0,
                                radius: 180.0,
                                hitstop_frames: 2,
                                impact_flash_frames: 1,
                                element: crate::schema::ElementKind::None,
                                smear_echoes: 0,
                                trail_dt: None,
                                impact_frame_style: None,
                                impact_spot_color: None,
                            },
                        },
                    ],
                }],
            };
            let clock = TimelineClock::build(&scene);
            let cfg = ThemeConfig::for_theme(Theme::KurzgesagtVector);
            let mut pm = Pixmap::new(640, 360).unwrap();
            let mut mask = Mask::new(640, 360).unwrap();
            let mut glow = Pixmap::new(320, 180).unwrap();
            let at = clock.actor_at_frame(0, 38);
            let scarf = clock.scarf_at_frame(0, 38);
            let pose = evaluate_actor_pose(&scene.actors[0], at, scarf, &scene);
            draw_actor(
                &mut pm,
                &mut mask,
                Some(&mut glow),
                &scene.actors[0],
                &pose,
                0,
                &cfg,
                0,
                38.0 / 30.0,
                Transform::identity(),
                Transform::from_scale(0.5, 0.5),
            );
            assert!(
                pm.data().iter().any(|&b| b != 0),
                "expected drawn pixels for ({:?}, {:?})",
                style,
                hg
            );
        }
    }

    #[test]
    fn ik_locomotion_gait_tiers_and_zero_slip_stance() {
        use crate::physics::{
            eval_kinematic_state_pub, locomotion_stride_len, resolve_gait, ResolvedGait,
        };
        use crate::schema::GaitMode;

        assert_eq!(resolve_gait(GaitMode::Auto, 120.0), ResolvedGait::Walk);
        assert_eq!(resolve_gait(GaitMode::Auto, 180.0), ResolvedGait::Run);
        assert_eq!(resolve_gait(GaitMode::Auto, 520.0), ResolvedGait::Run);
        assert_eq!(resolve_gait(GaitMode::Auto, 650.0), ResolvedGait::FlashStep);
        assert_eq!(resolve_gait(GaitMode::Walk, 800.0), ResolvedGait::Walk);
        assert_eq!(resolve_gait(GaitMode::Run, 60.0), ResolvedGait::Run);
        assert_eq!(resolve_gait(GaitMode::FlashStep, 40.0), ResolvedGait::FlashStep);

        let ground_y = 840.0;
        let h = 260.0;
        for facing in [1.0f32, -1.0f32] {
            let start_x = if facing > 0.0 { 300.0 } else { 900.0 };
            let end_x = start_x + facing * 300.0; // 150 px/s over 2.0s => Walk
            let actor = ActorSpec {
                id: "walker".to_string(),
                base_pos: [start_x, ground_y],
                height: h,
                facing,
                scarf_len: 140.0,
                has_blade: true,
                accent: AccentColor::Cyan,
                style: Some(ActorStyle::StylizedInk),
                headgear: Some(Headgear::Hood),
                meta: crate::schema::LayerMeta::default(),
                actions: vec![ActionEvent {
                    t_start: 0.0,
                    t_end: 2.0,
                    facing: Some(facing),
                    stepped_fps: None,
                    kind: ActionKind::Dash {
                        to: [end_x, ground_y],
                        lean: 0.2,
                        gait: GaitMode::Auto,
                    },
                }],
            };

            let stride = locomotion_stride_len(ResolvedGait::Walk, h);
            let mut prev_r: Option<Vec2> = None;
            for step in 20..80 {
                let t = step as f32 * 0.02;
                let p = eval_kinematic_state_pub(&actor, t, ground_y);
                assert_eq!(p.active_gait, Some(ResolvedGait::Walk));
                // Feet must never sink below ground_y
                assert!(
                    p.foot_l.y <= ground_y + 0.05 && p.foot_r.y <= ground_y + 0.05,
                    "foot sank below floor: l={}, r={}",
                    p.foot_l.y,
                    p.foot_r.y
                );
                // Natural forward knee bend relative to hip->foot line
                for (knee, foot) in [(p.knee_l, p.foot_l), (p.knee_r, p.foot_r)] {
                    let t_mid = (knee.y - p.hip.y) / (foot.y - p.hip.y).max(1.0);
                    let line_x = p.hip.x + (foot.x - p.hip.x) * t_mid;
                    assert!(
                        (knee.x - line_x) * facing >= -0.5,
                        "backward knee bend detected (facing={}): knee={:?}, line_x={}",
                        facing,
                        knee,
                        line_x
                    );
                }
                // Check planted stance foot has zero world X slip
                let dist_x = (p.root_pos.x - start_x).abs();
                let phi = (dist_x / stride).rem_euclid(1.0);
                if (0.05..=0.45).contains(&phi) {
                    assert!(
                        (p.foot_r.y - ground_y).abs() < 0.5,
                        "walk stance foot floated at t={}: foot_r.y={}",
                        t,
                        p.foot_r.y
                    );
                    if let Some(pr) = prev_r {
                        let slip = (p.foot_r.x - pr.x).abs();
                        assert!(
                            slip < 0.5,
                            "walk stance foot slipped {} px at t={} (phi={})",
                            slip,
                            t,
                            phi
                        );
                    }
                    prev_r = Some(p.foot_r);
                } else {
                    prev_r = None;
                }
            }
        }
    }
}
