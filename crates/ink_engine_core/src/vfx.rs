use crate::ink::{boil_hash, draw_tapered_stroke, draw_theme_stroke, ThemeConfig};
use crate::noise;
use crate::physics::{
    locomotion_inv_progress, locomotion_stride_len, resolve_gait, ResolvedGait, SlashArc, Vec2,
};
use crate::schema::{ActionBackdropStyle, ActionKind, ActorSpec, Theme};
use std::f32::consts::PI;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

#[derive(Debug, Clone, Copy)]
pub struct SmokePuff {
    pub center: Vec2,
    pub radius: f32,
    pub alpha: f32,
    pub seed: u32,
    pub lobe_angle: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct GroundShockwave {
    pub origin: Vec2,
    pub rx: f32,
    pub ry: f32,
    pub alpha: f32,
    pub stroke_w: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct DebrisChip {
    pub center: Vec2,
    pub size: f32,
    pub rot: f32,
    pub alpha: f32,
    pub seed: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct GroundCrack {
    pub origin: Vec2,
    pub progress: f32,
    pub alpha: f32,
    pub spread: f32,
    pub seed: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct ImpactSpark {
    pub head: Vec2,
    pub tail: Vec2,
    pub width: f32,
    pub alpha: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct ImpactStar {
    pub center: Vec2,
    pub rx: f32,
    pub ry: f32,
    pub rot: f32,
    pub alpha: f32,
}

#[derive(Debug, Clone, Default)]
pub struct ActorVfxFrame {
    pub smoke_puffs: Vec<SmokePuff>,
    pub shockwaves: Vec<GroundShockwave>,
    pub debris: Vec<DebrisChip>,
    pub cracks: Vec<GroundCrack>,
    pub sparks: Vec<ImpactSpark>,
    pub stars: Vec<ImpactStar>,
}

/// Evaluates all deterministic VFX (smoke puffs, ground shockwaves, debris chips, floor cracks,
/// drag-decelerating sparks, and 4-point impact stars) as a pure function of `real_time`.
/// Tracks `prior_hitstop_sec` identically to `TimelineClock` so contact sheets match MP4 frames.
pub fn evaluate_actor_vfx(
    actor: &ActorSpec,
    actor_idx: u32,
    real_time: f32,
    fps: f32,
    ground_y: f32,
) -> ActorVfxFrame {
    let mut out = ActorVfxFrame::default();
    let fps = fps.max(1.0);
    let base_seed = 7000u32.wrapping_add(actor_idx.wrapping_mul(313));
    let mut anchor_pos = Vec2::from_arr(actor.base_pos);
    let mut prior_hitstop_sec = 0.0f32;
    let mut prior_dist_x = 0.0f32;

    for (act_idx, act) in actor.actions.iter().enumerate() {
        let a_seed = base_seed.wrapping_add((act_idx as u32).wrapping_mul(41));
        match &act.kind {
            ActionKind::JumpArc {
                to, apex_height, ..
            } => {
                // Takeoff foot-dust puffs when launching off the floor
                let dt_takeoff = real_time - (act.t_start + prior_hitstop_sec);
                if anchor_pos.y >= ground_y - 24.0 && (0.0..=0.52).contains(&dt_takeoff) {
                    let u = (dt_takeoff / 0.52).clamp(0.0, 1.0);
                    let burst = 1.0 - (1.0 - u).powf(2.6);
                    let alpha = (1.0 - (u - 0.35).max(0.0) / 0.65).clamp(0.0, 1.0);
                    let size_env = (0.45 + 0.72 * burst) * (1.0 - u * 0.42);
                    for i in 0..8u32 {
                        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                        let r01 = boil_hash(a_seed + 11, i, 0) * 0.5 + 0.5;
                        let spread = 24.0 + r01 * 92.0;
                        let lift = 10.0 + (boil_hash(a_seed + 12, i, 0) * 0.5 + 0.5) * 48.0;
                        let radius = (13.0 + r01 * 16.0) * size_env;
                        let base_x = anchor_pos.x + side * spread * burst;
                        let base_y = ground_y - radius * 0.45 - lift * u.powf(0.75);
                        let pseed = a_seed + i * 7;
                        let [cx, cy] = noise::curl_2d(
                            base_x * 0.012 + dt_takeoff * 1.3,
                            base_y * 0.012 - dt_takeoff * 1.6,
                            pseed as u64,
                        );
                        out.smoke_puffs.push(SmokePuff {
                            center: Vec2::new(
                                base_x + cx * 16.0 * u,
                                base_y + (-cy.abs() * 12.0 + cy * 8.0) * u,
                            ),
                            radius: radius.max(2.0),
                            alpha,
                            seed: pseed,
                            lobe_angle: boil_hash(a_seed + 13, i, 0) * 0.55 + cx * 0.25,
                        });
                    }
                }

                // Lighter landing shockwave & dust puffs if jump terminates near floor
                let target = Vec2::from_arr(*to);
                let dt_land = real_time - (act.t_end + prior_hitstop_sec);
                if target.y >= ground_y - 12.0
                    && *apex_height >= 80.0
                    && (0.0..=0.45).contains(&dt_land)
                {
                    let u = (dt_land / 0.45).clamp(0.0, 1.0);
                    let e = 1.0 - (1.0 - u).powi(3);
                    if dt_land <= 0.30 {
                        let wu = (dt_land / 0.30).clamp(0.0, 1.0);
                        let we = 1.0 - (1.0 - wu).powi(3);
                        let rx = 20.0 + 145.0 * we;
                        out.shockwaves.push(GroundShockwave {
                            origin: Vec2::new(target.x, ground_y + 2.0),
                            rx,
                            ry: rx * 0.20,
                            alpha: (1.0 - wu).powf(1.2),
                            stroke_w: 5.5 * (1.0 - wu * 0.55),
                        });
                    }
                    let alpha = (1.0 - (u - 0.30).max(0.0) / 0.70).clamp(0.0, 1.0);
                    for i in 0..6u32 {
                        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                        let r01 = boil_hash(a_seed + 21, i, 0) * 0.5 + 0.5;
                        let spread = 22.0 + r01 * 88.0;
                        let radius = (12.0 + r01 * 15.0) * (0.48 + 0.65 * e) * (1.0 - u * 0.40);
                        let base_x = target.x + side * spread * e;
                        let base_y = ground_y - radius * 0.45 - 32.0 * u;
                        let pseed = a_seed + 30 + i * 7;
                        let [cx, cy] = noise::curl_2d(
                            base_x * 0.012 + dt_land * 1.3,
                            base_y * 0.012 - dt_land * 1.6,
                            pseed as u64,
                        );
                        out.smoke_puffs.push(SmokePuff {
                            center: Vec2::new(
                                base_x + cx * 16.0 * u,
                                base_y + (-cy.abs() * 12.0 + cy * 8.0) * u,
                            ),
                            radius: radius.max(2.0),
                            alpha,
                            seed: pseed,
                            lobe_angle: boil_hash(a_seed + 23, i, 0) * 0.5 + cx * 0.25,
                        });
                    }
                }
                prior_dist_x += (target.x - anchor_pos.x).abs();
                anchor_pos = target;
            }
            ActionKind::Dash { to, gait, .. } => {
                let target = Vec2::from_arr(*to);
                let dx = target.x - anchor_pos.x;
                let seg_dx = dx.abs();
                let dur = (act.t_end - act.t_start).max(1e-4);
                let avg_speed = seg_dx / dur;
                let tier = resolve_gait(*gait, avg_speed);
                let dash_dir = target.sub(anchor_pos).norm();
                let move_dir = if dx >= 0.0 { 1.0 } else { -1.0 };
                let dt = real_time - (act.t_start + prior_hitstop_sec);
                let base_y = anchor_pos.y.min(ground_y);

                match tier {
                    ResolvedGait::Walk => {
                        // Calm walk suppresses dash sparks and burst dust.
                    }
                    ResolvedGait::Run => {
                        // Analytical foot-strike dust puffs synced to distance-locked run cadence.
                        if anchor_pos.y >= ground_y - 24.0 && seg_dx > 4.0 {
                            let half_stride =
                                (locomotion_stride_len(ResolvedGait::Run, actor.height) * 0.5)
                                    .max(1.0);
                            let k_start = (prior_dist_x / half_stride).ceil() as i32;
                            let k_end = ((prior_dist_x + seg_dx) / half_stride).floor() as i32;
                            for k in k_start..=k_end {
                                let target_e =
                                    ((k as f32 * half_stride - prior_dist_x) / seg_dx).clamp(0.0, 1.0);
                                let u_strike = locomotion_inv_progress(ResolvedGait::Run, target_e);
                                let t_strike = act.t_start + prior_hitstop_sec + u_strike * dur;
                                let dt_s = real_time - t_strike;
                                if (0.0..=0.40).contains(&dt_s) {
                                    let su = (dt_s / 0.40).clamp(0.0, 1.0);
                                    let alpha = (1.0 - (su - 0.25).max(0.0) / 0.75).clamp(0.0, 1.0);
                                    let burst = 1.0 - (1.0 - su).powf(2.4);
                                    let fx = anchor_pos.x + move_dir * seg_dx * target_e;
                                    for i in 0..3u32 {
                                        let pseed = a_seed
                                            .wrapping_add((k.unsigned_abs()).wrapping_mul(29))
                                            .wrapping_add(i * 11);
                                        let r01 = boil_hash(pseed, i, 0) * 0.5 + 0.5;
                                        let radius =
                                            (7.0 + r01 * 8.0) * (0.55 + 0.65 * burst) * (1.0 - su * 0.35);
                                        let base_x = fx - move_dir * (10.0 + r01 * 38.0) * burst;
                                        let base_y = ground_y - radius * 0.42 - (8.0 + r01 * 22.0) * su;
                                        let [cx, cy] = noise::curl_2d(
                                            base_x * 0.012 + dt_s * 1.3,
                                            base_y * 0.012 - dt_s * 1.6,
                                            pseed as u64,
                                        );
                                        out.smoke_puffs.push(SmokePuff {
                                            center: Vec2::new(
                                                base_x + cx * 14.0 * su,
                                                base_y + (-cy.abs() * 10.0 + cy * 6.0) * su,
                                            ),
                                            radius: radius.max(1.8),
                                            alpha: alpha * 0.85,
                                            seed: pseed,
                                            lobe_angle: boil_hash(pseed + 3, i, 0) * 0.5 + cx * 0.25,
                                        });
                                    }
                                }
                            }
                        }
                    }
                    ResolvedGait::FlashStep => {
                        if (0.0..=0.48).contains(&dt) {
                            let u = (dt / 0.48).clamp(0.0, 1.0);
                            let burst = 1.0 - (1.0 - u).powf(2.6);
                            let alpha = (1.0 - (u - 0.32).max(0.0) / 0.68).clamp(0.0, 1.0);
                            let kick = dash_dir.scale(-1.0);
                            for i in 0..7u32 {
                                let r01 = boil_hash(a_seed + 41, i, 0) * 0.5 + 0.5;
                                let dist = (18.0 + r01 * 115.0) * burst;
                                let lift = (6.0 + (boil_hash(a_seed + 42, i, 0) * 0.5 + 0.5) * 38.0) * u;
                                let radius = (12.0 + r01 * 15.0) * (0.45 + 0.70 * burst) * (1.0 - u * 0.44);
                                let base_x = anchor_pos.x + kick.x * dist;
                                let base_y = base_y - radius * 0.42 - lift;
                                let pseed = a_seed + 50 + i * 9;
                                let [cx, cy] = noise::curl_2d(
                                    base_x * 0.012 + dt * 1.3,
                                    base_y * 0.012 - dt * 1.6,
                                    pseed as u64,
                                );
                                out.smoke_puffs.push(SmokePuff {
                                    center: Vec2::new(
                                        base_x + cx * 16.0 * u,
                                        base_y + (-cy.abs() * 12.0 + cy * 8.0) * u,
                                    ),
                                    radius: radius.max(2.0),
                                    alpha,
                                    seed: pseed,
                                    lobe_angle: boil_hash(a_seed + 43, i, 0) * 0.5 + cx * 0.25,
                                });
                            }
                        }

                        if (0.0..=0.28).contains(&dt) {
                            let u = (dt / 0.28).clamp(0.0, 1.0);
                            let back_ang = (-dash_dir.y).atan2(-dash_dir.x);
                            for i in 0..8u32 {
                                let ang = back_ang + boil_hash(a_seed + 61, i, 0) * 0.62;
                                let v0 = 260.0 + (boil_hash(a_seed + 62, i, 0) * 0.5 + 0.5) * 340.0;
                                let drag = 5.5f32;
                                let dist = (v0 / drag) * (1.0 - (-drag * dt).exp());
                                let inst_v = v0 * (-drag * dt).exp();
                                let dir = Vec2::from_angle(ang);
                                let head = Vec2::new(anchor_pos.x, base_y - 18.0).add(dir.scale(dist));
                                let streak = (inst_v * 0.095).clamp(6.0, 42.0);
                                out.sparks.push(ImpactSpark {
                                    head,
                                    tail: head.sub(dir.scale(streak)),
                                    width: (3.8 * (1.0 - u * 0.55)).max(1.2),
                                    alpha: (1.0 - u).powf(0.85),
                                });
                            }
                        }
                    }
                }
                prior_dist_x += seg_dx;
                anchor_pos = target;
            }
            ActionKind::Slash {
                angle_deg,
                radius,
                hitstop_frames,
                ..
            } => {
                let impact_actor_t = act.t_start + (act.t_end - act.t_start) * 0.42;
                let impact_real_t = (impact_actor_t * fps).ceil() / fps + prior_hitstop_sec;
                let dt = real_time - impact_real_t;

                let shoulder = Vec2::new(anchor_pos.x, anchor_pos.y - actor.height * 0.72);
                let strike_ang = angle_deg.to_radians();
                let strike_pos = shoulder.add(Vec2::from_angle(strike_ang).scale(*radius * 0.80));

                // Brief crisp 4-point anime impact star right on hit + post-flash hitstop frames
                if (0.0..=0.16).contains(&dt) {
                    let u = (dt / 0.16).clamp(0.0, 1.0);
                    let pop = if u < 0.25 {
                        0.78 + (u / 0.25) * 0.34
                    } else {
                        1.12 - ((u - 0.25) / 0.75) * 0.55
                    };
                    let alpha = if u < 0.55 {
                        1.0
                    } else {
                        (1.0 - (u - 0.55) / 0.45).clamp(0.0, 1.0)
                    };
                    out.stars.push(ImpactStar {
                        center: strike_pos,
                        rx: 108.0 * pop,
                        ry: 58.0 * pop,
                        rot: strike_ang,
                        alpha,
                    });
                }

                // Tight burst of 20 drag-decelerating tapered impact sparks
                if (0.0..=0.46).contains(&dt) {
                    let u = (dt / 0.46).clamp(0.0, 1.0);
                    let drag = 5.5f32;
                    let gravity = 220.0f32;
                    let decel = (-drag * dt).exp();
                    let travel_factor = (1.0 - decel) / drag;
                    for i in 0..20u32 {
                        let ang = strike_ang + boil_hash(a_seed + 81, i, 0) * 1.65;
                        let v0 = 540.0 + (boil_hash(a_seed + 82, i, 0) * 0.5 + 0.5) * 780.0;
                        let dir = Vec2::from_angle(ang);
                        let head = strike_pos
                            .add(dir.scale(v0 * travel_factor))
                            .add(Vec2::new(0.0, 0.5 * gravity * dt * dt));
                        let vel = dir.scale(v0 * decel).add(Vec2::new(0.0, gravity * dt));
                        let speed = vel.len().max(1.0);
                        let vdir = vel.scale(1.0 / speed);
                        let streak = (speed * 0.095).clamp(10.0, 74.0);
                        out.sparks.push(ImpactSpark {
                            head,
                            tail: head.sub(vdir.scale(streak)),
                            width: (5.2 * (1.0 - u * 0.55)).max(1.4),
                            alpha: (1.0 - u.powf(1.6)).clamp(0.0, 1.0),
                        });
                    }
                }

                prior_hitstop_sec += *hitstop_frames as f32 / fps;
            }
            ActionKind::LandSlam { dust_count, .. } => {
                let dt = real_time - (act.t_start + prior_hitstop_sec);
                let impact_pt = Vec2::new(anchor_pos.x, ground_y);

                // 1. Billowing layered cel/ink smoke puffs (0..0.72s)
                if (0.0..=0.72).contains(&dt) {
                    let u = (dt / 0.72).clamp(0.0, 1.0);
                    let burst = 1.0 - (1.0 - u).powf(2.8);
                    let alpha = (1.0 - (u - 0.36).max(0.0) / 0.64).clamp(0.0, 1.0);
                    let count = (*dust_count).clamp(10, 22);
                    for i in 0..count {
                        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                        let r01 = boil_hash(a_seed + 121, i, 0) * 0.5 + 0.5;
                        let r02 = boil_hash(a_seed + 122, i, 0) * 0.5 + 0.5;
                        let spread = 28.0 + r01 * 230.0;
                        let lift = 18.0 + r02 * 105.0;
                        let billow = (dt * 6.5 + i as f32 * 0.9).sin() * 6.0 * u;
                        let base_r = 18.0 + r02 * 26.0;
                        let radius = base_r * (0.42 + 0.78 * burst) * (1.0 - u * 0.40);
                        let base_x = impact_pt.x + side * spread * burst;
                        let base_y = impact_pt.y - radius * 0.38 - lift * u.powf(0.72) + billow;
                        let pseed = a_seed + 130 + i * 11;
                        let [cx, cy] = noise::curl_2d(
                            base_x * 0.012 + dt * 1.3,
                            base_y * 0.012 - dt * 1.6,
                            pseed as u64,
                        );
                        out.smoke_puffs.push(SmokePuff {
                            center: Vec2::new(
                                base_x + cx * 16.0 * u,
                                base_y + (-cy.abs() * 12.0 + cy * 8.0) * u,
                            ),
                            radius: radius.max(3.0),
                            alpha,
                            seed: pseed,
                            lobe_angle: boil_hash(a_seed + 123, i, 0) * 0.65 + cx * 0.25,
                        });
                    }
                }

                // 2. Foreshortened elliptical ground shockwave ring (0..0.38s)
                if (0.0..=0.38).contains(&dt) {
                    let u = (dt / 0.38).clamp(0.0, 1.0);
                    let e = 1.0 - (1.0 - u).powi(3);
                    let rx = 26.0 + 255.0 * e;
                    out.shockwaves.push(GroundShockwave {
                        origin: Vec2::new(impact_pt.x, ground_y + 3.0),
                        rx,
                        ry: rx * 0.20,
                        alpha: (1.0 - u.powf(1.25)).clamp(0.0, 1.0),
                        stroke_w: (9.5 * (1.0 - u * 0.62)).max(2.0),
                    });
                }

                // 3. Flying debris chips with parabolic arcs + spin + single analytical bounce (0..0.88s)
                if (0.0..=0.88).contains(&dt) {
                    let g = 1180.0f32;
                    let restitution = 0.42f32;
                    let friction = 0.68f32;
                    let alpha = if dt <= 0.64 {
                        1.0
                    } else {
                        (1.0 - (dt - 0.64) / 0.24).clamp(0.0, 1.0)
                    };
                    for i in 0..14u32 {
                        let r01 = boil_hash(a_seed + 141, i, 0);
                        let r02 = boil_hash(a_seed + 142, i, 0) * 0.5 + 0.5;
                        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                        let vx = side * (120.0 + (r01 * 0.5 + 0.5) * 320.0);
                        let vy0 = -(420.0 + r02 * 360.0); // launch cleanly above the smoke cloud
                        let t_hit = (-2.0 * vy0 / g).max(0.05);
                        let x0 = impact_pt.x + side * (12.0 + r02 * 24.0);
                        let (cx, cy) = if dt <= t_hit {
                            let [wx, wy] = noise::curl_2d(
                                (x0 + vx * dt) * 0.01 + dt * 1.5,
                                (ground_y + vy0 * dt) * 0.01,
                                (a_seed + 150 + i * 5) as u64,
                            );
                            (
                                x0 + vx * dt + wx * 10.0 * dt,
                                ground_y + vy0 * dt + 0.5 * g * dt * dt + wy * 6.0 * dt,
                            )
                        } else {
                            let dt2 = dt - t_hit;
                            let x_hit = x0 + vx * t_hit;
                            let vy2 = vy0 * restitution;
                            let t_hit2 = (-2.0 * vy2 / g).max(0.02);
                            let y_off = if dt2 <= t_hit2 {
                                vy2 * dt2 + 0.5 * g * dt2 * dt2
                            } else {
                                0.0
                            };
                            (x_hit + vx * friction * dt2.min(t_hit2 * 1.4), ground_y + y_off)
                        };
                        let rot0 = boil_hash(a_seed + 143, i, 0) * PI;
                        let omega = side * (6.5 + r02 * 10.0);
                        let size = 8.5 + r02 * 10.0;
                        out.debris.push(DebrisChip {
                            center: Vec2::new(cx, cy - size * 0.45),
                            size,
                            rot: rot0 + omega * dt,
                            alpha,
                            seed: a_seed + 150 + i * 5,
                        });
                    }
                }

                // 4. Radiating floor-beam fracture cracks (0..1.15s)
                if (0.0..=1.15).contains(&dt) {
                    let progress = (dt / 0.06).clamp(0.0, 1.0);
                    let alpha = if dt <= 0.68 {
                        1.0
                    } else {
                        (1.0 - (dt - 0.68) / 0.47).clamp(0.0, 1.0)
                    };
                    out.cracks.push(GroundCrack {
                        origin: impact_pt,
                        progress,
                        alpha,
                        spread: 145.0,
                        seed: a_seed + 160,
                    });
                }

                // 5. Touchdown spark burst (0..0.34s) & brief ground flare star (0..0.12s)
                if (0.0..=0.34).contains(&dt) {
                    let u = (dt / 0.34).clamp(0.0, 1.0);
                    let drag = 5.8f32;
                    let decel = (-drag * dt).exp();
                    let tf = (1.0 - decel) / drag;
                    for i in 0..14u32 {
                        let ang = -PI * 0.5 + boil_hash(a_seed + 171, i, 0) * 1.28;
                        let v0 = 260.0 + (boil_hash(a_seed + 172, i, 0) * 0.5 + 0.5) * 460.0;
                        let dir = Vec2::from_angle(ang);
                        let head = impact_pt
                            .add(dir.scale(v0 * tf))
                            .add(Vec2::new(0.0, 0.5 * 360.0 * dt * dt));
                        let vel = dir.scale(v0 * decel).add(Vec2::new(0.0, 360.0 * dt));
                        let speed = vel.len().max(1.0);
                        let vdir = vel.scale(1.0 / speed);
                        let streak = (speed * 0.075).clamp(6.0, 44.0);
                        out.sparks.push(ImpactSpark {
                            head,
                            tail: head.sub(vdir.scale(streak)),
                            width: (3.8 * (1.0 - u * 0.6)).max(1.1),
                            alpha: (1.0 - u.powf(1.4)).clamp(0.0, 1.0),
                        });
                    }
                }
                if (0.0..=0.12).contains(&dt) {
                    let u = (dt / 0.12).clamp(0.0, 1.0);
                    let pop = 1.0 - u * 0.45;
                    out.stars.push(ImpactStar {
                        center: Vec2::new(impact_pt.x, ground_y - 6.0),
                        rx: 92.0 * pop,
                        ry: 32.0 * pop,
                        rot: 0.0,
                        alpha: (1.0 - u).powf(0.8),
                    });
                }
            }
            ActionKind::Idle | ActionKind::Crouch { .. } => {}
        }
    }

    out
}

/// Builds a closed 4-point concave anime cross-flare star polygon (`8` vertices).
pub fn build_impact_star_polygon(
    center: Vec2,
    rx: f32,
    ry: f32,
    inner_r: f32,
    rot_rad: f32,
) -> [Vec2; 8] {
    let cs = rot_rad.cos();
    let sn = rot_rad.sin();
    let rot_pt = |lx: f32, ly: f32| Vec2::new(center.x + lx * cs - ly * sn, center.y + lx * sn + ly * cs);
    let diag = inner_r * 0.70710677;
    [
        rot_pt(rx, 0.0),
        rot_pt(diag, diag),
        rot_pt(0.0, ry),
        rot_pt(-diag, diag),
        rot_pt(-rx, 0.0),
        rot_pt(-diag, -diag),
        rot_pt(0.0, -ry),
        rot_pt(diag, -diag),
    ]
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

fn ellipse_path(center: Vec2, rx: f32, ry: f32) -> Option<tiny_skia::Path> {
    let r = Rect::from_xywh(center.x - rx, center.y - ry, rx * 2.0, ry * 2.0)?;
    PathBuilder::from_oval(r)
}

fn smoke_palette(cfg: &ThemeConfig) -> (Color, Color, Color, Color) {
    // Returns (base_fill, shadow_fill, outline, highlight)
    match cfg.theme {
        Theme::Engraving => (
            Color::from_rgba8(244, 237, 222, 245),
            Color::from_rgba8(204, 190, 166, 245),
            Color::from_rgba8(28, 24, 20, 240),
            Color::from_rgba8(255, 252, 244, 190),
        ),
        Theme::Blueprint => (
            Color::from_rgba8(34, 72, 114, 230),
            Color::from_rgba8(14, 34, 62, 235),
            Color::from_rgba8(116, 212, 255, 225),
            Color::from_rgba8(170, 236, 255, 160),
        ),
        Theme::TintedEngraving => (
            Color::from_rgba8(236, 233, 224, 245),
            Color::from_rgba8(170, 182, 178, 245),
            Color::from_rgba8(30, 38, 40, 240),
            Color::from_rgba8(252, 250, 244, 205),
        ),
        Theme::KurzgesagtVector => (
            Color::from_rgba8(236, 240, 255, 245),
            Color::from_rgba8(168, 176, 224, 245),
            Color::from_rgba8(34, 28, 72, 235),
            Color::from_rgba8(255, 255, 255, 230),
        ),
        Theme::MangaBw => (
            Color::from_rgba8(247, 244, 236, 250),
            Color::from_rgba8(186, 184, 178, 250),
            Color::from_rgba8(10, 10, 13, 255),
            Color::from_rgba8(255, 254, 250, 240),
        ),
    }
}

/// Renders radiating fracture cracks etched onto the top cap of the structural floor beam.
pub fn draw_ground_cracks(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    cracks: &[GroundCrack],
    ground_y: f32,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    if cracks.is_empty() {
        return;
    }
    let crack_col_base = match cfg.theme {
        Theme::Blueprint => cfg.cyan,
        Theme::KurzgesagtVector => Color::from_rgba8(168, 238, 255, 245),
        _ => cfg.ink,
    };
    let max_y = ground_y + 44.0;

    for cr in cracks {
        if cr.alpha <= 0.02 || cr.progress <= 0.02 {
            continue;
        }
        let mut col = crack_col_base;
        col.set_alpha(col.alpha() * cr.alpha);
        let mut paint = Paint::default();
        paint.set_color(col);
        paint.anti_alias = true;

        // Small center impact crater wedge along top edge
        let hw = (26.0 * cr.progress).max(4.0);
        let crater = [
            Vec2::new(cr.origin.x - hw, ground_y + 1.0),
            Vec2::new(cr.origin.x + hw, ground_y + 1.0),
            Vec2::new(cr.origin.x + hw * 0.42, ground_y + 11.0),
            Vec2::new(cr.origin.x - hw * 0.35, ground_y + 13.0),
        ];
        fill_poly(pixmap, &crater, col, xform);

        let mut pb = PathBuilder::new();
        for branch in 0..7u32 {
            let frac = (branch as f32 / 6.0) * 2.0 - 1.0; // -1..1
            let dx_dir = frac * 0.92 + boil_hash(cr.seed + 5, branch, 0) * 0.16;
            let len = (cr.spread * (0.42 + 0.58 * (boil_hash(cr.seed + 9, branch, 0) * 0.5 + 0.5)))
                * cr.progress;
            let segs = 4u32;
            let mut cur = Vec2::new(cr.origin.x + frac * 14.0, ground_y + 3.0);
            pb.move_to(cur.x, cur.y);
            for s in 1..=segs {
                let u = s as f32 / segs as f32;
                let jx = boil_hash(cr.seed + 17, branch * 10 + s, 0) * 14.0;
                let jy = boil_hash(cr.seed + 19, branch * 10 + s, 0) * 5.0;
                let nx = cur.x + dx_dir * (len / segs as f32) + jx * 0.65;
                let ny = (ground_y + 4.0 + u * 34.0 + jy).clamp(ground_y + 1.0, max_y);
                cur = Vec2::new(nx, ny);
                pb.line_to(cur.x, cur.y);
            }
        }
        if let Some(path) = pb.finish() {
            let st = Stroke {
                width: 2.8,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&path, &paint, &st, xform, None);
            if let Some(gb) = glow_buf.as_deref_mut() {
                let gst = Stroke {
                    width: 4.4,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                };
                gb.stroke_path(&path, &paint, &gst, glow_xform, None);
            }
        }
    }
}

/// Renders foreshortened elliptical ground shockwave rings along `ground_y`.
pub fn draw_ground_shockwaves(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    waves: &[GroundShockwave],
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    let main_col = match cfg.theme {
        Theme::Blueprint => cfg.cyan,
        Theme::KurzgesagtVector => Color::from_rgba8(255, 240, 178, 255),
        Theme::TintedEngraving => cfg.amber,
        Theme::Engraving => cfg.ink,
        Theme::MangaBw => cfg.ink,
    };

    for w in waves {
        if w.alpha <= 0.02 || w.rx <= 2.0 || w.ry <= 1.0 {
            continue;
        }
        if let Some(outer) = ellipse_path(w.origin, w.rx, w.ry) {
            let mut p = Paint::default();
            let mut c = main_col;
            c.set_alpha(c.alpha() * w.alpha);
            p.set_color(c);
            p.anti_alias = true;
            let st = Stroke {
                width: w.stroke_w,
                ..Stroke::default()
            };
            pixmap.stroke_path(&outer, &p, &st, xform, None);

            if let Some(gb) = glow_buf.as_deref_mut() {
                let gst = Stroke {
                    width: w.stroke_w * 1.45,
                    ..Stroke::default()
                };
                gb.stroke_path(&outer, &p, &gst, glow_xform, None);
            }
        }
        if let Some(inner) = ellipse_path(w.origin, w.rx * 0.72, w.ry * 0.72) {
            let mut p = Paint::default();
            let mut c = match cfg.theme {
                Theme::Engraving | Theme::TintedEngraving => cfg.ink_soft,
                _ => Color::from_rgba8(255, 255, 255, 220),
            };
            c.set_alpha(c.alpha() * w.alpha * 0.55);
            p.set_color(c);
            p.anti_alias = true;
            let st = Stroke {
                width: (w.stroke_w * 0.48).max(1.2),
                ..Stroke::default()
            };
            pixmap.stroke_path(&inner, &p, &st, xform, None);
        }
    }
}

/// Renders organic 3-lobe shaded cel/ink smoke puffs with unified outer silhouette,
/// bottom-right 2-tone cel shadow crescent, optional engraved shadow ticks, and highlight.
pub fn draw_smoke_puffs(
    pixmap: &mut Pixmap,
    puffs: &[SmokePuff],
    cfg: &ThemeConfig,
    boil_step: u32,
    xform: Transform,
) {
    if puffs.is_empty() {
        return;
    }
    let (base_c, sh_c, out_c, hi_c) = smoke_palette(cfg);
    let outline_w = match cfg.theme {
        Theme::KurzgesagtVector => 2.2,
        _ => 2.6,
    };

    for pf in puffs {
        if pf.alpha <= 0.02 || pf.radius <= 1.5 {
            continue;
        }
        let r = pf.radius;
        let boil_j = match cfg.theme {
            Theme::KurzgesagtVector => 0.0,
            _ => boil_hash(pf.seed, 1, boil_step) * 1.1 * cfg.boil_scale,
        };
        let ca = pf.lobe_angle.cos();
        let sa = pf.lobe_angle.sin();
        let rot = |lx: f32, ly: f32| {
            Vec2::new(
                pf.center.x + lx * ca - ly * sa + boil_j,
                pf.center.y + lx * sa + ly * ca - boil_j * 0.4,
            )
        };

        let lobes = [
            (rot(0.0, -r * 0.14), r * 0.92),
            (rot(-r * 0.56, r * 0.14), r * 0.68),
            (rot(r * 0.56, r * 0.16), r * 0.66),
        ];

        // 1. Unified outer silhouette (no internal seams)
        let mut out_pb = PathBuilder::new();
        for &(lc, lr) in &lobes {
            if let Some(c) = PathBuilder::from_circle(lc.x, lc.y, lr + outline_w) {
                out_pb.push_path(&c);
            }
        }
        if let Some(path) = out_pb.finish() {
            let mut p = Paint::default();
            let mut c = out_c;
            c.set_alpha(c.alpha() * pf.alpha);
            p.set_color(c);
            p.anti_alias = true;
            pixmap.fill_path(&path, &p, FillRule::Winding, xform, None);
        }

        // 2. Base cloud fill
        let mut base_pb = PathBuilder::new();
        for &(lc, lr) in &lobes {
            if let Some(c) = PathBuilder::from_circle(lc.x, lc.y, lr) {
                base_pb.push_path(&c);
            }
        }
        if let Some(path) = base_pb.finish() {
            let mut p = Paint::default();
            let mut c = base_c;
            c.set_alpha(c.alpha() * pf.alpha);
            p.set_color(c);
            p.anti_alias = true;
            pixmap.fill_path(&path, &p, FillRule::Winding, xform, None);
        }

        // 3. Lower-right 2-tone cel shadow crescent (inset inside bottom contour)
        let sh_lobes = [
            (rot(r * 0.12, r * 0.24), r * 0.62),
            (rot(r * 0.50, r * 0.28), r * 0.44),
            (rot(-r * 0.36, r * 0.30), r * 0.44),
        ];
        let mut sh_pb = PathBuilder::new();
        for &(lc, lr) in &sh_lobes {
            if let Some(c) = PathBuilder::from_circle(lc.x, lc.y, lr) {
                sh_pb.push_path(&c);
            }
        }
        if let Some(path) = sh_pb.finish() {
            let mut p = Paint::default();
            let mut c = sh_c;
            c.set_alpha(c.alpha() * pf.alpha);
            p.set_color(c);
            p.anti_alias = true;
            pixmap.fill_path(&path, &p, FillRule::Winding, xform, None);
        }

        // 4. Optional engraved shadow hatch ticks (zero Mask alloc)
        if matches!(cfg.theme, Theme::Engraving | Theme::TintedEngraving) && r >= 12.0 {
            let mut h_pb = PathBuilder::new();
            for t in 0..3u32 {
                let fx = -0.22 + t as f32 * 0.28;
                let a = rot(r * fx, r * 0.42);
                let b = rot(r * (fx + 0.16), r * 0.20);
                h_pb.move_to(a.x, a.y);
                h_pb.line_to(b.x, b.y);
            }
            if let Some(hp) = h_pb.finish() {
                let mut p = Paint::default();
                let mut c = out_c;
                c.set_alpha(c.alpha() * pf.alpha * 0.45);
                p.set_color(c);
                p.anti_alias = true;
                let st = Stroke {
                    width: 1.4,
                    line_cap: LineCap::Round,
                    ..Stroke::default()
                };
                pixmap.stroke_path(&hp, &p, &st, xform, None);
            }
        }

        // 5. Crisp upper-left highlight pill/dot on Kurzgesagt & Tinted Engraving
        if matches!(cfg.theme, Theme::KurzgesagtVector | Theme::TintedEngraving) && r >= 11.0 {
            let hc = rot(-r * 0.26, -r * 0.42);
            if let Some(dot) = PathBuilder::from_circle(hc.x, hc.y, r * 0.26) {
                let mut p = Paint::default();
                let mut c = hi_c;
                c.set_alpha(c.alpha() * pf.alpha * 0.72);
                p.set_color(c);
                p.anti_alias = true;
                pixmap.fill_path(&dot, &p, FillRule::Winding, xform, None);
            }
        }
    }
}

/// Renders spinning jagged stone/concrete debris chips launched from `land_slam`.
pub fn draw_debris_chips(
    pixmap: &mut Pixmap,
    chips: &[DebrisChip],
    cfg: &ThemeConfig,
    xform: Transform,
) {
    if chips.is_empty() {
        return;
    }
    for ch in chips {
        if ch.alpha <= 0.02 || ch.size <= 1.0 {
            continue;
        }
        let cs = ch.rot.cos();
        let sn = ch.rot.sin();
        let mut poly = [Vec2::default(); 5];
        for (i, slot) in poly.iter_mut().enumerate() {
            let a = (i as f32 / 5.0) * PI * 2.0;
            let rad = ch.size * (0.68 + 0.45 * (boil_hash(ch.seed, i as u32, 0) * 0.5 + 0.5));
            let lx = a.cos() * rad;
            let ly = a.sin() * rad * 0.78;
            *slot = Vec2::new(ch.center.x + lx * cs - ly * sn, ch.center.y + lx * sn + ly * cs);
        }
        let mut fill_c = if ch.seed % 2 == 0 {
            cfg.ground_cap
        } else {
            cfg.ground_base
        };
        fill_c.set_alpha(fill_c.alpha() * ch.alpha);
        let mut out_c = cfg.ink;
        out_c.set_alpha(out_c.alpha() * ch.alpha);

        fill_poly(pixmap, &poly, fill_c, xform);
        stroke_poly(pixmap, &poly, out_c, 1.9, xform);
    }
}

/// 3-layer anime slash smear:
/// 1) Wide tapered outer sweep, 2) vibrant accent ribbon + white-hot core ribbon,
/// 3) crisp concentric trailing motion-streak needles.
#[allow(clippy::too_many_arguments)]
pub fn draw_multilayer_slash_smear(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    arc: &SlashArc,
    accent: Color,
    cfg: &ThemeConfig,
    boil_step: u32,
    xform: Transform,
    glow_xform: Transform,
) {
    let steps = 28usize;
    let mut outer = Vec::with_capacity(steps + 1);
    let mut inner = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let u = i as f32 / steps as f32;
        let ang = arc.start_angle + (arc.end_angle - arc.start_angle) * u;
        let dir = Vec2::from_angle(ang);
        let thickness = (u.powf(0.82) * (1.0 - (u - 0.85).max(0.0) * 5.2).max(0.05))
            * arc.radius
            * 0.36
            * arc.intensity;
        outer.push(arc.pivot.add(dir.scale(arc.radius)));
        inner.push(arc.pivot.add(dir.scale((arc.radius - thickness).max(arc.radius * 0.44))));
    }

    let (outer_col, mid_col, hot_col) = match cfg.theme {
        Theme::Blueprint => (
            Color::from_rgba8(18, 128, 198, 235),
            cfg.cyan,
            Color::from_rgba8(248, 253, 255, 255),
        ),
        Theme::KurzgesagtVector => (
            Color::from_rgba8(32, 168, 224, 240),
            cfg.cyan,
            Color::from_rgba8(255, 254, 245, 255),
        ),
        Theme::TintedEngraving => (cfg.ink, accent, Color::from_rgba8(252, 248, 234, 250)),
        Theme::Engraving => (cfg.ink, accent, Color::from_rgba8(252, 246, 230, 245)),
        Theme::MangaBw => (cfg.ink, accent, Color::from_rgba8(247, 244, 236, 255)),
    };

    // Layer 1: Wide outer crescent sweep
    let mut crescent = outer;
    crescent.extend(inner.into_iter().rev());
    fill_poly(pixmap, &crescent, outer_col, xform);

    // Layer 2a: Vibrant mid accent ribbon
    let mid_pts: Vec<Vec2> = (0..=20)
        .map(|i| {
            let u = 0.16 + 0.84 * (i as f32 / 20.0);
            let ang = arc.start_angle + (arc.end_angle - arc.start_angle) * u;
            arc.pivot.add(Vec2::from_angle(ang).scale(arc.radius * 0.90))
        })
        .collect();
    draw_tapered_stroke(
        pixmap,
        &mid_pts,
        22.0 * arc.intensity,
        0.55,
        0.10,
        770,
        boil_step,
        1.1 * cfg.boil_scale,
        mid_col,
        xform,
        None,
    );

    // Layer 2b: Bright incandescent inner core ribbon
    let core_pts: Vec<Vec2> = (0..=18)
        .map(|i| {
            let u = 0.34 + 0.66 * (i as f32 / 18.0);
            let ang = arc.start_angle + (arc.end_angle - arc.start_angle) * u;
            arc.pivot.add(Vec2::from_angle(ang).scale(arc.radius * 0.92))
        })
        .collect();
    draw_tapered_stroke(
        pixmap,
        &core_pts,
        10.5 * arc.intensity,
        0.48,
        0.12,
        777,
        boil_step,
        0.8 * cfg.boil_scale,
        hot_col,
        xform,
        None,
    );

    // Strong bloom push on Blueprint & KurzgesagtVector
    if let Some(gb) = glow_buf.as_deref_mut() {
        draw_tapered_stroke(
            gb,
            &mid_pts,
            26.0 * arc.intensity,
            0.50,
            0.10,
            770,
            boil_step,
            0.5,
            cfg.cyan,
            glow_xform,
            None,
        );
        draw_tapered_stroke(
            gb,
            &core_pts,
            13.0 * arc.intensity,
            0.45,
            0.10,
            777,
            boil_step,
            0.4,
            hot_col,
            glow_xform,
            None,
        );
    }

    // Layer 3: Crisp staggered motion-streak trailing needles
    let streak_radii = [0.68f32, 0.80, 1.04, 1.11];
    for (s, &r_scale) in streak_radii.iter().enumerate() {
        let u_start = 0.08 + s as f32 * 0.09;
        let pts: Vec<Vec2> = (0..=14)
            .map(|i| {
                let u = u_start + (1.0 - u_start) * (i as f32 / 14.0);
                let ang = arc.start_angle + (arc.end_angle - arc.start_angle) * u;
                arc.pivot.add(Vec2::from_angle(ang).scale(arc.radius * r_scale))
            })
            .collect();
        let scol = if s >= 2 { mid_col } else { outer_col };
        draw_theme_stroke(
            pixmap,
            &pts,
            if s == 3 { 2.8 } else { 3.8 },
            0.35,
            0.25,
            900 + s as u32,
            boil_step,
            1.2,
            scol,
            cfg,
            xform,
        );
    }
}

/// Renders elongated tapered 4-point velocity impact sparks.
pub fn draw_impact_sparks(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    sparks: &[ImpactSpark],
    accent: Color,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    if sparks.is_empty() {
        return;
    }
    let body_base = match cfg.theme {
        Theme::KurzgesagtVector | Theme::Blueprint => cfg.amber,
        _ => accent,
    };
    let core_base = Color::from_rgba8(255, 252, 236, 255);

    for sp in sparks {
        if sp.alpha <= 0.02 {
            continue;
        }
        let diff = sp.head.sub(sp.tail);
        let len = diff.len();
        if len < 1.5 {
            continue;
        }
        let dir = diff.scale(1.0 / len);
        let perp = dir.perp();
        let mid = sp.tail.lerp(sp.head, 0.72);
        let hw = sp.width * 0.5;
        let poly = [
            sp.head,
            mid.add(perp.scale(hw)),
            sp.tail,
            mid.sub(perp.scale(hw)),
        ];

        let mut bc = body_base;
        bc.set_alpha(bc.alpha() * sp.alpha);
        fill_poly(pixmap, &poly, bc, xform);

        let core_poly = [
            sp.head,
            mid.add(perp.scale(hw * 0.42)),
            sp.tail.lerp(sp.head, 0.45),
            mid.sub(perp.scale(hw * 0.42)),
        ];
        let mut cc = core_base;
        cc.set_alpha(cc.alpha() * sp.alpha);
        fill_poly(pixmap, &core_poly, cc, xform);

        if let Some(gb) = glow_buf.as_deref_mut() {
            let mut gc = bc;
            gc.set_alpha(gc.alpha() * 0.85);
            fill_poly(gb, &poly, gc, glow_xform);
        }
    }
}

/// Renders crisp 4-point anime impact stars / cross-flares at strike points.
pub fn draw_impact_stars(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    stars: &[ImpactStar],
    accent: Color,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    if stars.is_empty() {
        return;
    }
    let outer_base = match cfg.theme {
        Theme::Blueprint | Theme::KurzgesagtVector => cfg.cyan,
        _ => cfg.ink,
    };
    let mid_base = match cfg.theme {
        Theme::Blueprint | Theme::KurzgesagtVector => cfg.amber,
        _ => accent,
    };
    let core_base = Color::from_rgba8(255, 253, 240, 255);

    for st in stars {
        if st.alpha <= 0.02 {
            continue;
        }
        let inner = (st.rx.min(st.ry) * 0.22).max(6.0);
        let p_outer = build_impact_star_polygon(st.center, st.rx, st.ry, inner, st.rot);
        let p_mid = build_impact_star_polygon(
            st.center,
            st.rx * 0.62,
            st.ry * 0.62,
            inner * 0.68,
            st.rot + PI * 0.25,
        );
        let p_core = build_impact_star_polygon(
            st.center,
            st.rx * 0.42,
            st.ry * 0.42,
            inner * 0.52,
            st.rot,
        );

        let mut oc = outer_base;
        oc.set_alpha(oc.alpha() * st.alpha);
        let mut mc = mid_base;
        mc.set_alpha(mc.alpha() * st.alpha);
        let mut cc = core_base;
        cc.set_alpha(cc.alpha() * st.alpha);

        fill_poly(pixmap, &p_outer, oc, xform);
        fill_poly(pixmap, &p_mid, mc, xform);
        fill_poly(pixmap, &p_core, cc, xform);

        if let Some(gb) = glow_buf.as_deref_mut() {
            fill_poly(gb, &p_outer, oc, glow_xform);
            fill_poly(gb, &p_core, cc, glow_xform);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{AccentColor, ActionEvent};

    fn test_actor() -> ActorSpec {
        ActorSpec {
            id: "vfx_hero".to_string(),
            base_pos: [560.0, 840.0],
            height: 265.0,
            facing: 1.0,
            scarf_len: 185.0,
            has_blade: true,
            accent: AccentColor::Crimson,
            style: None,
            headgear: None,
            meta: crate::schema::LayerMeta::default(),
            actions: vec![
                ActionEvent {
                    t_start: 0.0,
                    t_end: 0.5,
                    facing: None,
                    stepped_fps: None,
                    kind: ActionKind::JumpArc {
                        to: [880.0, 790.0],
                        apex_height: 150.0,
                        squash: 0.34,
                    },
                },
                ActionEvent {
                    t_start: 0.5,
                    t_end: 1.0,
                    facing: None,
                    stepped_fps: None,
                    kind: ActionKind::Slash {
                        angle_deg: -28.0,
                        radius: 230.0,
                        hitstop_frames: 5,
                        impact_flash_frames: 2,
                        element: crate::schema::ElementKind::None,
                        smear_echoes: 0,
                        trail_dt: None,
                        impact_frame_style: None,
                        impact_spot_color: None,
                    },
                },
                ActionEvent {
                    t_start: 1.0,
                    t_end: 1.4,
                    facing: None,
                    stepped_fps: None,
                    kind: ActionKind::Dash {
                        to: [1120.0, 840.0],
                        lean: 0.5,
                        gait: crate::schema::GaitMode::Auto,
                    },
                },
                ActionEvent {
                    t_start: 1.4,
                    t_end: 2.2,
                    facing: None,
                    stepped_fps: None,
                    kind: ActionKind::LandSlam {
                        squash: 0.42,
                        dust_count: 18,
                    },
                },
            ],
        }
    }

    #[test]
    fn vfx_evaluation_is_deterministic() {
        let actor = test_actor();
        let a = evaluate_actor_vfx(&actor, 0, 1.65, 30.0, 840.0);
        let b = evaluate_actor_vfx(&actor, 0, 1.65, 30.0, 840.0);
        assert_eq!(a.smoke_puffs.len(), b.smoke_puffs.len());
        assert_eq!(a.shockwaves.len(), b.shockwaves.len());
        assert_eq!(a.debris.len(), b.debris.len());
        assert_eq!(a.sparks.len(), b.sparks.len());
        assert_eq!(a.stars.len(), b.stars.len());
        for (p1, p2) in a.smoke_puffs.iter().zip(b.smoke_puffs.iter()) {
            assert_eq!(p1.center.x, p2.center.x);
            assert_eq!(p1.center.y, p2.center.y);
            assert_eq!(p1.radius, p2.radius);
        }
    }

    #[test]
    fn slash_and_land_slam_emit_non_empty_vfx() {
        let actor = test_actor();
        // Slash impact triggers at 0.5 + 0.5 * 0.42 = 0.71s -> ceil(21.3)/30 = 0.733s
        let slash_vfx = evaluate_actor_vfx(&actor, 0, 0.76, 30.0, 840.0);
        assert!(!slash_vfx.stars.is_empty(), "expected impact star on slash hit");
        assert!(!slash_vfx.sparks.is_empty(), "expected spark burst on slash hit");

        // LandSlam starts after 5 hitstop frames: 1.4 + 5/30 = 1.567s
        let slam_vfx = evaluate_actor_vfx(&actor, 0, 1.68, 30.0, 840.0);
        assert!(!slam_vfx.smoke_puffs.is_empty(), "expected smoke puffs on land_slam");
        assert!(!slam_vfx.shockwaves.is_empty(), "expected shockwave on land_slam");
        assert!(!slam_vfx.debris.is_empty(), "expected debris chips on land_slam");
        assert!(!slam_vfx.cracks.is_empty(), "expected ground cracks on land_slam");
    }

    #[test]
    fn impact_star_polygon_is_valid() {
        let star = build_impact_star_polygon(Vec2::new(100.0, 200.0), 90.0, 50.0, 12.0, 0.2);
        assert_eq!(star.len(), 8);
        assert!(star.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
    }

    #[test]
    fn action_backdrop_shuchusen_respects_inner_radius_and_boil_quantization() {
        let mut p1 = Pixmap::new(320, 320).unwrap();
        let mut p2 = Pixmap::new(320, 320).unwrap();
        let mut p3 = Pixmap::new(320, 320).unwrap();
        let cfg = ThemeConfig::for_theme(Theme::MangaBw);
        let center = [160.0, 160.0];
        let inner_r = 72.0;

        draw_action_backdrop(
            &mut p1,
            ActionBackdropStyle::Shuchusen,
            center,
            inner_r,
            120,
            7.0,
            0.45,
            12.0,
            0.0,
            0.0,
            36,
            Some("#0A0A0D"),
            None,
            12.0,
            7,
            0.01,
            &cfg,
            Transform::identity(),
        );
        draw_action_backdrop(
            &mut p2,
            ActionBackdropStyle::Shuchusen,
            center,
            inner_r,
            120,
            7.0,
            0.45,
            12.0,
            0.0,
            0.0,
            36,
            Some("#0A0A0D"),
            None,
            12.0,
            7,
            0.05,
            &cfg,
            Transform::identity(),
        );
        draw_action_backdrop(
            &mut p3,
            ActionBackdropStyle::Shuchusen,
            center,
            inner_r,
            120,
            7.0,
            0.45,
            12.0,
            0.0,
            0.0,
            36,
            Some("#0A0A0D"),
            None,
            12.0,
            7,
            0.12,
            &cfg,
            Transform::identity(),
        );

        // At 12 fps, t=0.01 and t=0.05 both map to boil frame 0 -> byte-identical!
        assert_eq!(p1.data(), p2.data(), "12 fps boil must quantize t=0.01 and t=0.05 identically");
        assert_ne!(p1.data(), p3.data(), "boil frame 1 must step distinctly from frame 0");

        // Strictly zero drawn pixels strictly inside inner_radius - 2.0
        let d = p1.data();
        let mut inside_ink = 0usize;
        let mut outside_ink = 0usize;
        for y in 0..320usize {
            for x in 0..320usize {
                let dx = x as f32 + 0.5 - center[0];
                let dy = y as f32 + 0.5 - center[1];
                let r = (dx * dx + dy * dy).sqrt();
                let a = d[(y * 320 + x) * 4 + 3];
                if r < inner_r - 2.0 && a > 0 {
                    inside_ink += 1;
                } else if r > inner_r + 12.0 && a > 0 {
                    outside_ink += 1;
                }
            }
        }
        assert_eq!(inside_ink, 0, "Shuchusen must never intrude inside inner_radius");
        assert!(outside_ink > 500, "Shuchusen must draw crisp radial lines outside inner_radius");
    }
}

#[inline]
fn hash01(seed: u32, a: u32, b: u32) -> f32 {
    let v = boil_hash(seed, a, b);
    v * 0.5 + 0.5
}

/// Renders procedural manga/manhwa action backdrops (`Shuchusen`, `Kokasen`, `BetaFlash`, `SplitToneShock`).
#[allow(clippy::too_many_arguments)]
pub fn draw_action_backdrop(
    pixmap: &mut Pixmap,
    style: ActionBackdropStyle,
    center: [f32; 2],
    inner_radius: f32,
    line_count: u32,
    thickness: f32,
    density_jitter: f32,
    boil_fps: f32,
    angle_deg: f32,
    speed: f32,
    spike_count: u32,
    color_opt: Option<&str>,
    bg_color_opt: Option<&str>,
    divider_width: f32,
    seed: u64,
    t: f32,
    cfg: &ThemeConfig,
    xform: Transform,
) {
    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;
    let diag = (w * w + h * h).sqrt() * 1.15;
    let boil_idx = if boil_fps > 0.0 && boil_fps.is_finite() {
        (t.max(0.0) * boil_fps).floor() as u32
    } else {
        0
    };
    let s32 = (seed as u32).wrapping_add(boil_idx.wrapping_mul(7919));

    let fg = color_opt
        .and_then(|c| crate::vector::resolve_paint_color(c).ok())
        .unwrap_or(cfg.ink);
    let bg_default = match style {
        ActionBackdropStyle::SplitToneShock => cfg.crimson,
        ActionBackdropStyle::BetaFlash => Color::from_rgba8(247, 244, 236, 255),
        _ => Color::from_rgba8(247, 244, 236, 0),
    };
    let bg = bg_color_opt
        .and_then(|c| crate::vector::resolve_paint_color(c).ok())
        .unwrap_or(bg_default);

    let cx = center[0];
    let cy = center[1];
    let inner_r = inner_radius.max(0.0);

    match style {
        ActionBackdropStyle::Shuchusen => {
            if bg_color_opt.is_some() && bg.alpha() > 0.001 {
                let mut bp = Paint::default();
                bp.set_color(bg);
                bp.anti_alias = true;
                if let Some(rect) = Rect::from_xywh(0.0, 0.0, w, h) {
                    pixmap.fill_rect(rect, &bp, Transform::identity(), None);
                }
            }
            let n = line_count.clamp(1, 1000);
            let jit = density_jitter.clamp(0.0, 1.0);
            let mut paint = Paint::default();
            paint.set_color(fg);
            paint.anti_alias = true;
            let mut pb = PathBuilder::new();
            for i in 0..n {
                let base_ang = (i as f32 / n as f32) * 2.0 * PI;
                let step = (2.0 * PI) / n as f32;
                let ang_j = (hash01(s32, i, 1) - 0.5) * step * (0.4 + 1.2 * jit);
                let ang = base_ang + ang_j;
                let dir_x = ang.cos();
                let dir_y = ang.sin();
                let perp_x = -dir_y;
                let perp_y = dir_x;

                let r_extra = hash01(s32, i, 2) * jit * inner_r.max(80.0) * 0.95;
                let r_in = inner_r + r_extra;
                let r_out = diag + inner_r;
                let hw_outer = (thickness * (0.35 + 1.35 * hash01(s32, i, 3))) * 0.5;

                let tip_x = cx + dir_x * r_in;
                let tip_y = cy + dir_y * r_in;
                let bx = cx + dir_x * r_out;
                let by = cy + dir_y * r_out;
                pb.move_to(tip_x, tip_y);
                pb.line_to(bx + perp_x * hw_outer, by + perp_y * hw_outer);
                pb.line_to(bx - perp_x * hw_outer, by - perp_y * hw_outer);
                pb.close();
            }
            if let Some(path) = pb.finish() {
                pixmap.fill_path(&path, &paint, FillRule::Winding, xform, None);
            }
        }
        ActionBackdropStyle::Kokasen => {
            if bg_color_opt.is_some() && bg.alpha() > 0.001 {
                let mut bp = Paint::default();
                bp.set_color(bg);
                if let Some(rect) = Rect::from_xywh(0.0, 0.0, w, h) {
                    pixmap.fill_rect(rect, &bp, Transform::identity(), None);
                }
            }
            let n = line_count.clamp(1, 1000);
            let ang = angle_deg.to_radians();
            let dir_x = ang.cos();
            let dir_y = ang.sin();
            let perp_x = -dir_y;
            let perp_y = dir_x;
            let span = diag;
            let sc_x = w * 0.5;
            let sc_y = h * 0.5;
            let scroll = t * speed;
            let mut paint = Paint::default();
            paint.set_color(fg);
            paint.anti_alias = true;
            let mut pb = PathBuilder::new();
            for i in 0..n {
                let v = ((i as f32 + 0.5) / n as f32 - 0.5) * span * 1.1;
                let v_jit = (hash01(s32, i, 11) - 0.5) * (span / n as f32) * density_jitter;
                let lane = v + v_jit;
                let seg_len = 220.0 + hash01(s32, i, 12) * (span * 0.55);
                let spd_mul = 0.65 + 0.85 * hash01(s32, i, 13);
                let period = span + seg_len;
                let u_raw = hash01(seed as u32, i, 14) * period + scroll * spd_mul;
                let u = u_raw.rem_euclid(period) - period * 0.5;
                let hw = (thickness * (0.28 + 1.1 * hash01(s32, i, 15))) * 0.5;

                let ox = sc_x + perp_x * lane;
                let oy = sc_y + perp_y * lane;
                let u0 = u - seg_len * 0.5;
                let um = u;
                let u1 = u + seg_len * 0.5;

                pb.move_to(ox + dir_x * u0, oy + dir_y * u0);
                pb.line_to(ox + dir_x * um + perp_x * hw, oy + dir_y * um + perp_y * hw);
                pb.line_to(ox + dir_x * u1, oy + dir_y * u1);
                pb.line_to(ox + dir_x * um - perp_x * hw, oy + dir_y * um - perp_y * hw);
                pb.close();
            }
            if let Some(path) = pb.finish() {
                pixmap.fill_path(&path, &paint, FillRule::Winding, xform, None);
            }
        }
        ActionBackdropStyle::BetaFlash => {
            if bg.alpha() > 0.001 {
                let mut bp = Paint::default();
                bp.set_color(bg);
                if let Some(rect) = Rect::from_xywh(0.0, 0.0, w, h) {
                    pixmap.fill_rect(rect, &bp, Transform::identity(), None);
                }
            }
            let spikes = spike_count.clamp(4, 500);
            let total = spikes * 2;
            let mut pb = PathBuilder::new();
            // Outer screen coverage with inner starburst cutout using EvenOdd fill!
            pb.move_to(-diag, -diag);
            pb.line_to(w + diag, -diag);
            pb.line_to(w + diag, h + diag);
            pb.line_to(-diag, h + diag);
            pb.close();

            for i in 0..total {
                let ang = (i as f32 / total as f32) * 2.0 * PI
                    + (hash01(s32, i, 21) - 0.5) * (PI / spikes as f32) * 0.55;
                let r = if i % 2 == 0 {
                    inner_r + hash01(s32, i, 22) * inner_r * 0.35 * density_jitter.max(0.2)
                } else {
                    inner_r + (diag * 0.42).max(160.0) * (0.45 + 0.55 * hash01(s32, i, 23))
                };
                let px = cx + ang.cos() * r;
                let py = cy + ang.sin() * r;
                if i == 0 {
                    pb.move_to(px, py);
                } else {
                    pb.line_to(px, py);
                }
            }
            pb.close();
            if let Some(path) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(fg);
                paint.anti_alias = true;
                pixmap.fill_path(&path, &paint, FillRule::EvenOdd, xform, None);
            }
        }
        ActionBackdropStyle::SplitToneShock => {
            let ang = angle_deg.to_radians();
            let dir_x = ang.cos();
            let dir_y = ang.sin();
            let nx = -dir_y;
            let ny = dir_x;
            let far = diag;

            let draw_half = |pm: &mut Pixmap, side: f32, col: Color| {
                let mut pb = PathBuilder::new();
                pb.move_to(cx - dir_x * far, cy - dir_y * far);
                pb.line_to(cx + dir_x * far, cy + dir_y * far);
                pb.line_to(cx + dir_x * far + nx * far * side, cy + dir_y * far + ny * far * side);
                pb.line_to(cx - dir_x * far + nx * far * side, cy - dir_y * far + ny * far * side);
                pb.close();
                if let Some(p) = pb.finish() {
                    let mut paint = Paint::default();
                    paint.set_color(col);
                    paint.anti_alias = true;
                    pm.fill_path(&p, &paint, FillRule::Winding, xform, None);
                }
            };
            draw_half(pixmap, 1.0, fg);
            draw_half(pixmap, -1.0, bg);

            if divider_width > 0.25 {
                let hw = divider_width * 0.5;
                let mut pb = PathBuilder::new();
                pb.move_to(cx - dir_x * far + nx * hw, cy - dir_y * far + ny * hw);
                pb.line_to(cx + dir_x * far + nx * hw, cy + dir_y * far + ny * hw);
                pb.line_to(cx + dir_x * far - nx * hw, cy + dir_y * far - ny * hw);
                pb.line_to(cx - dir_x * far - nx * hw, cy - dir_y * far - ny * hw);
                pb.close();
                if let Some(p) = pb.finish() {
                    let mut paint = Paint::default();
                    paint.set_color(Color::from_rgba8(247, 244, 236, 255));
                    paint.anti_alias = true;
                    pixmap.fill_path(&p, &paint, FillRule::Winding, xform, None);
                }
            }
        }
    }
}
