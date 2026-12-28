use crate::noise;
use crate::schema::{
    ActionEvent, ActionKind, ActorSpec, CameraBeat, Easing, ElementKind, GaitMode,
    ImpactFrameStyle, Scene,
};
use std::f32::consts::PI;

/// Quantizes continuous time `t` to a stepped animation clock (`on-2s` = 12fps, `on-3s` = 8fps).
#[inline]
pub fn quantize_stepped_time(t: f32, stepped_fps: Option<f32>) -> f32 {
    match stepped_fps {
        Some(fps) if fps.is_finite() && fps > 0.0 => (t.max(0.0) * fps).floor() / fps,
        _ => t,
    }
}

/// Resolves an actor's effective stepped FPS at `continuous_time`.
/// - Active `ActionEvent::stepped_fps` overrides everything.
/// - Otherwise `ActorSpec::meta.stepped_fps` sets the base cadence, boosting `ActionKind::Slash`
///   peak windows (`u` in `0.12..=0.78`) to at least `24.0` fps (`on-1s` sakuga burst).
/// - When both are `None`, returns `12.0` for 100% v1.1 backwards compatibility.
pub fn resolve_actor_stepped_fps(actor: &ActorSpec, continuous_time: f32) -> f32 {
    let active = actor
        .actions
        .iter()
        .find(|a| continuous_time >= a.t_start && continuous_time <= a.t_end);
    if let Some(act) = active {
        if let Some(afps) = act.stepped_fps {
            if afps.is_finite() && afps > 0.0 {
                return afps;
            }
        }
    }
    if let Some(base_fps) = actor.meta.stepped_fps {
        if base_fps.is_finite() && base_fps > 0.0 {
            if let Some(act) = active {
                if matches!(act.kind, ActionKind::Slash { .. }) {
                    let dur = (act.t_end - act.t_start).max(1e-4);
                    let u = ((continuous_time - act.t_start) / dur).clamp(0.0, 1.0);
                    if (0.12..=0.78).contains(&u) {
                        return base_fps.max(24.0);
                    }
                }
            }
            return base_fps;
        }
    }
    12.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedGait {
    Walk,
    Run,
    FlashStep,
}

/// Resolves the locomotion speed tier from an explicit `GaitMode` or segment average speed.
pub fn resolve_gait(mode: GaitMode, avg_speed_px_s: f32) -> ResolvedGait {
    match mode {
        GaitMode::Walk => ResolvedGait::Walk,
        GaitMode::Run => ResolvedGait::Run,
        GaitMode::FlashStep => ResolvedGait::FlashStep,
        GaitMode::Auto => {
            if avg_speed_px_s < 180.0 {
                ResolvedGait::Walk
            } else if avg_speed_px_s <= 520.0 {
                ResolvedGait::Run
            } else {
                ResolvedGait::FlashStep
            }
        }
    }
}

/// Distance traveled per full 2-step stride cycle for a given gait and actor height.
pub fn locomotion_stride_len(gait: ResolvedGait, actor_height: f32) -> f32 {
    match gait {
        ResolvedGait::Walk => actor_height * 0.68,
        ResolvedGait::Run => actor_height * 1.05,
        ResolvedGait::FlashStep => actor_height * 1.40,
    }
}

/// C1 smooth ramp-cruise-ramp easing for Walk/Run (`r = 0.15`), cubic EaseInOut for FlashStep.
/// Returns `(progress, d_progress_du)`.
pub fn locomotion_curve(gait: ResolvedGait, u: f32) -> (f32, f32) {
    let u = u.clamp(0.0, 1.0);
    match gait {
        ResolvedGait::Walk | ResolvedGait::Run => {
            let r = 0.15f32;
            let norm = 1.0 - r;
            if u <= r {
                (u * u / (2.0 * r * norm), u / (r * norm))
            } else if u < norm {
                ((u - 0.5 * r) / norm, 1.0 / norm)
            } else {
                let v = 1.0 - u;
                (1.0 - v * v / (2.0 * r * norm), v / (r * norm))
            }
        }
        ResolvedGait::FlashStep => {
            if u < 0.5 {
                (4.0 * u * u * u, 12.0 * u * u)
            } else {
                let v = 1.0 - u;
                (1.0 - 4.0 * v * v * v, 12.0 * v * v)
            }
        }
    }
}

/// Exact analytical inverse of `locomotion_curve` progress -> normalized time `u`.
pub fn locomotion_inv_progress(gait: ResolvedGait, p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    match gait {
        ResolvedGait::Walk | ResolvedGait::Run => {
            let r = 0.15f32;
            let norm = 1.0 - r;
            let p_ramp = r / (2.0 * norm);
            if p <= p_ramp {
                (p * 2.0 * r * norm).max(0.0).sqrt()
            } else if p < 1.0 - p_ramp {
                p * norm + 0.5 * r
            } else {
                1.0 - ((1.0 - p) * 2.0 * r * norm).max(0.0).sqrt()
            }
        }
        ResolvedGait::FlashStep => {
            if p < 0.5 {
                (p * 0.25).cbrt()
            } else {
                1.0 - ((1.0 - p) * 0.25).cbrt()
            }
        }
    }
}

/// Smart chest-level camera framing helper keeping floor in the lower ~18–22% of frame.
pub fn smart_follow_camera_target(
    actor_pos: Vec2,
    actor_height: f32,
    ground_y: f32,
    frame_h: f32,
    zoom: f32,
) -> Vec2 {
    let z = zoom.max(0.1);
    let chest_y = actor_pos.y - actor_height * 0.62;
    let max_cam_y = ground_y - (0.30 * frame_h) / z;
    let min_cam_y = (frame_h * 0.5) / z;
    let cam_y = chest_y.min(max_cam_y).max(min_cam_y.min(max_cam_y));
    Vec2::new(actor_pos.x, cam_y)
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    pub fn from_arr(a: [f32; 2]) -> Self {
        Self { x: a[0], y: a[1] }
    }
    pub fn add(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x + o.x, self.y + o.y)
    }
    pub fn sub(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x - o.x, self.y - o.y)
    }
    pub fn scale(self, s: f32) -> Vec2 {
        Vec2::new(self.x * s, self.y * s)
    }
    pub fn len_sq(self) -> f32 {
        self.x * self.x + self.y * self.y
    }
    pub fn len(self) -> f32 {
        self.len_sq().sqrt()
    }
    pub fn norm(self) -> Vec2 {
        let l = self.len();
        if l > 1e-5 {
            self.scale(1.0 / l)
        } else {
            Vec2::new(1.0, 0.0)
        }
    }
    pub fn perp(self) -> Vec2 {
        Vec2::new(-self.y, self.x)
    }
    pub fn lerp(self, o: Vec2, t: f32) -> Vec2 {
        Vec2::new(self.x + (o.x - self.x) * t, self.y + (o.y - self.y) * t)
    }
    pub fn from_angle(rad: f32) -> Vec2 {
        Vec2::new(rad.cos(), rad.sin())
    }
}

pub fn eval_easing(e: Easing, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    match e {
        Easing::Linear => t,
        Easing::EaseIn => t * t * t,
        Easing::EaseOut => {
            let u = 1.0 - t;
            1.0 - u * u * u
        }
        Easing::EaseInOut => {
            if t < 0.5 {
                4.0 * t * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
            }
        }
        Easing::Overshoot => {
            let c1 = 1.70158;
            let c3 = c1 + 1.0;
            1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
        }
    }
}

/// Analytical 2-Bone IK solver (Law of Cosines) with safe reach clamping.
/// `bend_dir`: +1.0 or -1.0 controls which side the elbow/knee bends toward.
pub fn solve_ik_2bone(
    root: Vec2,
    target: Vec2,
    len1: f32,
    len2: f32,
    bend_dir: f32,
) -> (Vec2, Vec2) {
    let diff = target.sub(root);
    let raw_dist = diff.len();
    let min_dist = (len1 - len2).abs().max(0.01);
    let max_dist = (len1 + len2) * 0.999;
    let dist = raw_dist.clamp(min_dist, max_dist);

    let dir = if raw_dist > 1e-4 {
        diff.scale(1.0 / raw_dist)
    } else {
        Vec2::new(0.0, 1.0)
    };

    let cos_a = ((len1 * len1 + dist * dist - len2 * len2) / (2.0 * len1 * dist)).clamp(-1.0, 1.0);
    let sin_a = (1.0 - cos_a * cos_a).max(0.0).sqrt();

    let perp = dir.perp().scale(bend_dir.signum());
    let mid = root
        .add(dir.scale(cos_a * len1))
        .add(perp.scale(sin_a * len1));
    let clamped_end = root.add(dir.scale(dist));
    (mid, clamped_end)
}

/// Deterministic Verlet spring chain for scarves, coat tails, or hair whips.
#[derive(Debug, Clone)]
pub struct VerletChain {
    pub points: Vec<Vec2>,
    prev: Vec<Vec2>,
    seg_len: f32,
}

impl VerletChain {
    pub fn new(anchor: Vec2, count: usize, total_len: f32, facing: f32) -> Self {
        let count = count.max(3);
        let seg_len = total_len / (count - 1) as f32;
        let mut points = Vec::with_capacity(count);
        for i in 0..count {
            points.push(Vec2::new(
                anchor.x - facing * seg_len * i as f32,
                anchor.y + (i as f32 * 2.5),
            ));
        }
        Self {
            prev: points.clone(),
            points,
            seg_len,
        }
    }

    pub fn step(
        &mut self,
        anchor: Vec2,
        dt: f32,
        t: f32,
        facing: f32,
        torso_center: Vec2,
        actor_height: f32,
        seed: u64,
    ) {
        let f_sign = if facing >= 0.0 { 1.0 } else { -1.0 };
        let back_dir = -f_sign;
        let damping = 0.88;
        // Directional ambient breeze + gentle gust so scarves flow behind the back
        // in a silky S-curve instead of collapsing forward or turning rigid.
        let gust = 1.0 + 0.34 * (t * 2.5).sin() + 0.18 * (t * 5.8 + 1.1).cos();
        let wind_x = back_dir * 420.0 * gust;
        let gravity_y = 560.0;

        self.points[0] = anchor;
        self.prev[0] = anchor;

        for i in 1..self.points.len() {
            let cur = self.points[i];
            let vel = cur.sub(self.prev[i]).scale(damping);
            self.prev[i] = cur;
            // Flutter wave + divergence-free curl-noise wind eddies toward the tip
            let tip_factor = i as f32 / (self.points.len() - 1) as f32;
            let flutter = ((t * 10.5 - i as f32 * 0.92).sin()) * 340.0 * 0.45 * tip_factor;
            let [cx, cy] = noise::curl_2d(cur.x * 0.008 + t * 0.65, cur.y * 0.008 - t * 0.25, seed);
            let accel = Vec2::new(
                wind_x + cx * 210.0 * tip_factor,
                gravity_y + flutter + cy * 240.0 * tip_factor,
            );
            self.points[i] = cur.add(vel).add(accel.scale(dt * dt));
        }

        let clear_r = actor_height * 0.14;
        for _ in 0..6 {
            self.points[0] = anchor;
            for i in 1..self.points.len() {
                let a = self.points[i - 1];
                let b = self.points[i];
                let diff = b.sub(a);
                let dist = diff.len().max(1e-4);
                let err = (dist - self.seg_len) / dist;
                if i == 1 {
                    self.points[i] = b.sub(diff.scale(err));
                } else {
                    let corr = diff.scale(err * 0.5);
                    self.points[i - 1] = a.add(corr);
                    self.points[i] = b.sub(corr);
                }

                // Soft torso-clearance push prevents forward chest folds during idle/slam recovery
                let pt = &mut self.points[i];
                let min_back_off = (i as f32).min(3.0) * 3.5;
                let fwd_excess = (pt.x - anchor.x) * f_sign + min_back_off;
                if fwd_excess > 0.0 && pt.y >= anchor.y - 12.0 {
                    pt.x -= f_sign * fwd_excess * 0.65;
                }
                let to_pt = pt.sub(torso_center);
                if to_pt.len() < clear_r && (pt.x - torso_center.x) * f_sign > -clear_r * 0.85 {
                    pt.x += back_dir * (clear_r - to_pt.len()) * 0.45;
                }
            }
        }
    }
}

/// Resolves facing sign for an action: explicit `act.facing` wins, else `JumpArc`/`Dash`
/// automatically orient toward significant horizontal movement (`|dx| > 8.0`).
pub fn resolve_action_facing(act: &ActionEvent, anchor_pos: Vec2, prev_facing: f32) -> f32 {
    if let Some(f) = act.facing {
        if f.is_finite() && f != 0.0 {
            return f.signum();
        }
    }
    match &act.kind {
        ActionKind::JumpArc { to, .. } | ActionKind::Dash { to, .. } => {
            let dx = to[0] - anchor_pos.x;
            if dx.abs() > 8.0 {
                dx.signum()
            } else {
                prev_facing
            }
        }
        _ => prev_facing,
    }
}

/// Per-actor frame timing snapshot (isolated hitstop so bystanders never freeze).
#[derive(Debug, Clone, Copy)]
pub struct ActorTiming {
    pub actor_time: f32, // Stepped to 12 FPS ("on twos"), frozen only by this actor's hitstop
    #[allow(dead_code)]
    pub continuous_time: f32, // Smooth 30 FPS clock, frozen only by this actor's hitstop
    #[allow(dead_code)]
    pub in_hitstop: bool,
}

/// Frame timing snapshot for camera/global effects (speed lines, impact flash, shake).
#[derive(Debug, Clone, Copy)]
pub struct FrameTiming {
    #[allow(dead_code)]
    pub frame: u32,
    pub real_time: f32,
    pub in_hitstop: bool,
    pub impact_flash: bool, // True for 2 frames on heavy impact
    pub impact_center: Option<Vec2>,
    pub speed_lines_intensity: f32,
}

/// Hitstop-accurate Kurokoma impact window recorded from `ActionKind::Slash` (Step 7.4).
#[derive(Debug, Clone)]
pub struct KurokomaWindow {
    pub trigger_frame: u32,
    pub frames: u32,
    pub ca_decay_frames: u32,
    pub style: ImpactFrameStyle,
    pub spot_color: Option<String>,
    pub alternating_polarity: bool,
    pub pos: Vec2,
    pub seed: u64,
}

#[derive(Debug, Clone)]
pub struct TimelineClock {
    pub frames: Vec<FrameTiming>,
    pub actor_timings: Vec<Vec<ActorTiming>>, // [actor_idx][frame]
    pub actor_scarves: Vec<Vec<Vec<Vec2>>>,   // [actor_idx][frame][node] pre-baked in O(F)
    pub kurokoma_windows: Vec<KurokomaWindow>,
}

impl TimelineClock {
    pub fn build(scene: &Scene) -> Self {
        let total = (scene.duration * scene.fps as f32).ceil().max(1.0) as u32;
        let fps = scene.fps as f32;
        let dt = 1.0 / fps;

        struct ImpactWindow {
            trigger_frame: u32,
            hitstop: u32,
            flash: u32,
            pos: Vec2,
        }
        let mut windows = Vec::new();
        let mut kurokoma_windows = Vec::new();
        let mut actor_timings = Vec::with_capacity(scene.actors.len());
        let mut actor_scarves = Vec::with_capacity(scene.actors.len());

        // Single linear O(F) forward pass per actor:
        // - Tracks per-actor hitstop so bystanders never freeze (fixes BUG-02).
        // - Triggers each slash's ImpactWindow from the actor's own continuous_time so
        //   cumulative hitstop never drifts subsequent slash timings (fixes BUG-02).
        // - Pre-bakes each Verlet scarf in lockstep with the actor's neck pose and freezes
        //   it during hitstop so scarves never detach (fixes BUG-01 & O(F^2) blowup).
        for (actor_idx, actor) in scene.actors.iter().enumerate() {
            let scarf_seed = (actor_idx as u64).wrapping_mul(997).wrapping_add(17);
            struct SlashEvent {
                impact_actor_t: f32,
                hitstop: u32,
                flash: u32,
                pos: Vec2,
                impact_frame_style: Option<ImpactFrameStyle>,
                impact_spot_color: Option<String>,
                seed: u64,
            }
            let mut slash_events = Vec::new();
            let mut cur_pos = Vec2::from_arr(actor.base_pos);
            let mut cur_facing = actor.facing.signum();
            for act in &actor.actions {
                cur_facing = resolve_action_facing(act, cur_pos, cur_facing);
                match &act.kind {
                    ActionKind::JumpArc { to, .. } | ActionKind::Dash { to, .. } => {
                        cur_pos = Vec2::from_arr(*to);
                    }
                    ActionKind::Slash {
                        hitstop_frames,
                        impact_flash_frames,
                        impact_frame_style,
                        impact_spot_color,
                        ..
                    } => {
                        let impact_actor_t = act.t_start + (act.t_end - act.t_start) * 0.42;
                        slash_events.push(SlashEvent {
                            impact_actor_t,
                            hitstop: *hitstop_frames,
                            flash: *impact_flash_frames,
                            pos: Vec2::new(
                                cur_pos.x + cur_facing * actor.height * 0.35,
                                cur_pos.y - actor.height * 0.55,
                            ),
                            impact_frame_style: *impact_frame_style,
                            impact_spot_color: impact_spot_color.clone(),
                            seed: ((impact_actor_t * 1000.0).round() as u64)
                                .wrapping_add((actor_idx as u64 + 1) * 7919),
                        });
                    }
                    _ => {}
                }
            }
            slash_events.sort_by(|a, b| a.impact_actor_t.total_cmp(&b.impact_actor_t));

            let has_scarf = actor.scarf_len > 10.0;
            let mut chain = if has_scarf {
                let start_pose = eval_kinematic_state(actor, 0.0, scene.ground_y);
                let neck = start_pose.shoulder.lerp(start_pose.head, 0.32);
                Some(VerletChain::new(neck, 11, actor.scarf_len, start_pose.facing))
            } else {
                None
            };

            let mut timings = Vec::with_capacity(total as usize);
            let mut scarves = Vec::with_capacity(total as usize);
            let mut actor_step: u32 = 0;
            let mut remaining_hitstop: u32 = 0;
            let mut next_slash_idx: usize = 0;
            let mut last_scarf_actor_time: f32 = f32::NAN;

            for f in 0..total {
                let continuous_time = actor_step as f32 / fps;
                let eff_fps = resolve_actor_stepped_fps(actor, continuous_time);
                let actor_time = quantize_stepped_time(continuous_time, Some(eff_fps));

                if remaining_hitstop == 0 && next_slash_idx < slash_events.len() {
                    let ev = &slash_events[next_slash_idx];
                    if continuous_time >= ev.impact_actor_t {
                        windows.push(ImpactWindow {
                            trigger_frame: f,
                            hitstop: ev.hitstop,
                            flash: ev.flash,
                            pos: ev.pos,
                        });
                        if let Some(style) = ev.impact_frame_style {
                            kurokoma_windows.push(KurokomaWindow {
                                trigger_frame: f,
                                frames: ev.flash.max(2),
                                ca_decay_frames: 2,
                                style,
                                spot_color: ev.impact_spot_color.clone(),
                                alternating_polarity: true,
                                pos: ev.pos,
                                seed: ev.seed,
                            });
                        }
                        remaining_hitstop = ev.hitstop;
                        next_slash_idx += 1;
                    }
                }

                let in_hitstop = remaining_hitstop > 0;
                timings.push(ActorTiming {
                    actor_time,
                    continuous_time,
                    in_hitstop,
                });

                if let Some(ref mut ch) = chain {
                    let pose_changed = (actor_time - last_scarf_actor_time).abs() > 1e-6;
                    if !in_hitstop || f == 0 || pose_changed {
                        let p_sim = eval_kinematic_state(actor, actor_time, scene.ground_y);
                        let neck = p_sim.shoulder.lerp(p_sim.head, 0.32);
                        let torso_center = p_sim.hip.lerp(p_sim.shoulder, 0.5);
                        ch.step(
                            neck,
                            dt,
                            continuous_time,
                            p_sim.facing,
                            torso_center,
                            actor.height,
                            scarf_seed,
                        );
                        last_scarf_actor_time = actor_time;
                    }
                    scarves.push(ch.points.clone());
                } else {
                    scarves.push(Vec::new());
                }

                if remaining_hitstop > 0 {
                    remaining_hitstop -= 1;
                    if remaining_hitstop == 0 {
                        actor_step += 1;
                    }
                } else {
                    actor_step += 1;
                }
            }

            actor_timings.push(timings);
            actor_scarves.push(scarves);
        }

        // Build global frame timing (camera shake punch, impact flash, dominant speed-line center)
        let mut frames = Vec::with_capacity(total as usize);
        for f in 0..total {
            let real_time = f as f32 / fps;
            let mut in_hitstop = false;
            let mut impact_flash = false;
            let mut impact_center = None;
            let mut speed_lines_intensity = 0.0f32;

            for w in &windows {
                if f >= w.trigger_frame && f < w.trigger_frame + w.hitstop {
                    in_hitstop = true;
                    if 1.0 >= speed_lines_intensity {
                        speed_lines_intensity = 1.0;
                        impact_center = Some(w.pos);
                    }
                }
                if f >= w.trigger_frame && f < w.trigger_frame + w.flash {
                    impact_flash = true;
                    if impact_center.is_none() {
                        impact_center = Some(w.pos);
                    }
                }
                // Trailing anime speed lines fade out for 10 frames after hitstop ends
                if f >= w.trigger_frame && f < w.trigger_frame + w.hitstop + 10 {
                    let decay = 1.0
                        - ((f.saturating_sub(w.trigger_frame)) as f32
                            / (w.hitstop + 10).max(1) as f32);
                    let intensity = decay * 0.9;
                    if intensity > speed_lines_intensity {
                        speed_lines_intensity = intensity;
                        impact_center = Some(w.pos);
                    }
                }
            }

            frames.push(FrameTiming {
                frame: f,
                real_time,
                in_hitstop,
                impact_flash,
                impact_center,
                speed_lines_intensity,
            });
        }

        Self {
            frames,
            actor_timings,
            actor_scarves,
            kurokoma_windows,
        }
    }

    pub fn at_frame(&self, frame: u32) -> FrameTiming {
        let idx = (frame as usize).min(self.frames.len().saturating_sub(1));
        self.frames[idx]
    }

    pub fn actor_at_frame(&self, actor_idx: usize, frame: u32) -> ActorTiming {
        let row = &self.actor_timings[actor_idx];
        let idx = (frame as usize).min(row.len().saturating_sub(1));
        row[idx]
    }

    pub fn scarf_at_frame(&self, actor_idx: usize, frame: u32) -> &[Vec2] {
        let row = &self.actor_scarves[actor_idx];
        let idx = (frame as usize).min(row.len().saturating_sub(1));
        &row[idx]
    }
}

#[derive(Debug, Clone)]
pub struct SlashArc {
    pub pivot: Vec2,
    pub radius: f32,
    pub start_angle: f32,
    pub end_angle: f32,
    pub intensity: f32,
    pub element: ElementKind,
    pub smear_echoes: u8,
    pub trail_dt: f32,
    pub u: f32,
    pub facing: f32,
    pub seed: u32,
}

/// Facial / visor expression mood driven automatically by the active action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorMood {
    Calm,
    Focused,
    Intense,
    Braced,
}

#[derive(Debug, Clone)]
pub struct ActorPose {
    pub root_pos: Vec2,
    pub hip: Vec2,
    pub shoulder: Vec2,
    pub head: Vec2,
    pub knee_l: Vec2,
    pub foot_l: Vec2,
    pub knee_r: Vec2,
    pub foot_r: Vec2,
    pub elbow_l: Vec2,
    pub hand_l: Vec2,
    pub elbow_r: Vec2,
    pub hand_r: Vec2,
    pub blade_tip: Option<Vec2>,
    pub scarf_points: Vec<Vec2>,
    pub squash_x: f32,
    pub squash_y: f32,
    pub facing: f32,
    pub mood: ActorMood,
    pub slash_arc: Option<SlashArc>,
    pub airborne_height: f32,
    pub active_gait: Option<ResolvedGait>,
    pub motion_speed_x: f32,
    pub active_dash_start: Option<f32>,
}

#[derive(Debug, Clone, Copy)]
pub struct CameraState {
    pub target: Vec2,
    pub zoom: f32,
    pub shake_offset: Vec2,
    pub roll_rad: f32,
    pub fov_deg: f32,
    pub cam_z: f32,
    pub tilt_deg: f32,
    pub focus_z: f32,
    pub aperture: f32,
    pub d_ref: f32,
}

/// Computes camera focal length in pixels for a vertical `fov_deg` and scene height.
#[inline]
pub fn focal_length_px(fov_deg: f32, scene_h: f32) -> f32 {
    let f = fov_deg.clamp(10.0, 140.0).to_radians() * 0.5;
    (scene_h * 0.5) / f.tan().max(1e-4)
}

/// Computes perspective projection scale for a layer at depth `layer_z`
/// (positive `z` = further away, negative `z` = closer to lens).
/// Returns exact `1.0` when `cam.fov_deg <= 1e-3` (orthographic 2D mode).
#[inline]
pub fn perspective_layer_scale(cam: &CameraState, layer_z: f32, scene_h: f32) -> f32 {
    if cam.fov_deg <= 1e-3 {
        return 1.0;
    }
    let f = focal_length_px(cam.fov_deg, scene_h);
    let base_d = if cam.d_ref > 1e-3 { cam.d_ref } else { f };
    let min_near = (f * 0.12).max(24.0);
    (f / (base_d + layer_z - cam.cam_z).max(min_near)).clamp(0.05, 8.0)
}

pub fn evaluate_camera(scene: &Scene, real_time: f32, _frame: u32, in_hitstop: bool) -> CameraState {
    let cam_seed = noise::seed_from_str(&scene.title);
    let scene_h = scene.height as f32;
    let default_target = Vec2::new(scene.width as f32 * 0.5, scene_h * 0.5);
    if scene.camera.is_empty() && scene.camera_tracks.is_empty() {
        let drift_x = noise::fbm_1d(real_time * 0.42, 2, cam_seed ^ 0x4444) * 1.5;
        let drift_y = noise::fbm_1d(real_time * 0.37 + 19.3, 2, cam_seed ^ 0x5555) * 1.5;
        return CameraState {
            target: default_target,
            zoom: 1.0,
            shake_offset: Vec2::new(drift_x, drift_y),
            roll_rad: 0.0,
            fov_deg: 0.0,
            cam_z: 0.0,
            tilt_deg: 0.0,
            focus_z: 0.0,
            aperture: 0.0,
            d_ref: 0.0,
        };
    }

    let (
        mut prev_target,
        mut prev_zoom,
        mut prev_fov,
        mut prev_cam_z,
        mut prev_tilt,
        mut prev_focus_z,
        mut prev_aperture,
    ) = if let Some(first) = scene.camera.first() {
        (
            Vec2::from_arr(first.target),
            first.zoom,
            first.fov_deg,
            first.cam_z,
            first.tilt_deg,
            first.focus_z,
            first.aperture,
        )
    } else {
        (default_target, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0)
    };
    let mut active: Option<&CameraBeat> = None;

    for beat in &scene.camera {
        if real_time >= beat.t_start && real_time <= beat.t_end {
            active = Some(beat);
            break;
        }
        if real_time > beat.t_end {
            prev_target = Vec2::from_arr(beat.target);
            prev_zoom = beat.zoom;
            prev_fov = beat.fov_deg;
            prev_cam_z = beat.cam_z;
            prev_tilt = beat.tilt_deg;
            prev_focus_z = beat.focus_z;
            prev_aperture = beat.aperture;
        }
    }

    let (mut target, zoom, shake_mag, mut fov_deg, mut cam_z, tilt_deg, focus_z, aperture, mut d_ref) =
        if let Some(b) = active {
            let dur = (b.t_end - b.t_start).max(1e-4);
            let u = ((real_time - b.t_start) / dur).clamp(0.0, 1.0);
            let u_move = match b.transition {
                Some(tr) if tr > 0.0 => ((real_time - b.t_start) / tr.min(dur)).clamp(0.0, 1.0),
                _ => u,
            };
            let e = match b.curve {
                Some(c) => crate::timeline::eval_curve(c, u_move, b.transition.unwrap_or(dur).min(dur)),
                None => eval_easing(b.easing, u_move),
            };
            let z = prev_zoom + (b.zoom - prev_zoom) * e;
            let goal_target = if let Some(ref aid) = b.follow_actor {
                if let Some(actor) = scene.actors.iter().find(|a| a.id == *aid) {
                    let live_pos = eval_kinematic_state(actor, real_time, scene.ground_y).root_pos;
                    smart_follow_camera_target(
                        live_pos,
                        actor.height,
                        scene.ground_y,
                        scene_h,
                        z,
                    )
                } else {
                    Vec2::from_arr(b.target)
                }
            } else {
                Vec2::from_arr(b.target)
            };
            let mut t = prev_target.lerp(goal_target, e);
            let mut cz = prev_cam_z + (b.cam_z - prev_cam_z) * e;
            let fz = prev_focus_z + (b.focus_z - prev_focus_z) * e;
            let ap = prev_aperture + (b.aperture - prev_aperture) * e;
            let td = prev_tilt + (b.tilt_deg - prev_tilt) * e;

            if let Some(ref spline) = b.path {
                if !spline.is_empty() {
                    let p3 = spline.eval_catmull_rom(real_time, [t.x, t.y, cz]);
                    t = Vec2::new(p3[0], p3[1]);
                    cz = p3[2];
                }
            }

            let (fov, dref) = if b.dolly_zoom {
                let base_fov = if prev_fov > 1e-3 {
                    prev_fov
                } else if b.fov_deg > 1e-3 {
                    b.fov_deg
                } else {
                    50.0
                };
                let fixed_d = focal_length_px(base_fov, scene_h);
                let f_cur = (fixed_d + fz - cz).max(40.0);
                let solved_fov = (2.0 * ((scene_h * 0.5) / f_cur).atan().to_degrees()).clamp(10.0, 140.0);
                (solved_fov, fixed_d)
            } else {
                (prev_fov + (b.fov_deg - prev_fov) * e, 0.0)
            };

            let shake_env = (1.0 - u).powf(1.5);
            (t, z, b.shake * shake_env, fov, cz, td, fz, ap, dref)
        } else {
            (
                prev_target,
                prev_zoom,
                0.0,
                prev_fov,
                prev_cam_z,
                prev_tilt,
                prev_focus_z,
                prev_aperture,
                0.0,
            )
        };

    let total_shake = if in_hitstop {
        shake_mag.max(18.0)
    } else {
        shake_mag
    };

    let (target, zoom, total_shake, tilt_deg, focus_z, aperture) = if !scene.camera_tracks.is_empty() {
        if !scene.camera_tracks.path.is_empty() {
            let p3 = scene
                .camera_tracks
                .path
                .eval_catmull_rom(real_time, [target.x, target.y, cam_z]);
            target = Vec2::new(p3[0], p3[1]);
            cam_z = p3[2];
        }
        let t_ovr = if !scene.camera_tracks.target.is_empty() {
            Vec2::from_arr(scene.camera_tracks.target.eval(real_time, [target.x, target.y]))
        } else {
            target
        };
        let z_ovr = if !scene.camera_tracks.zoom.is_empty() {
            scene.camera_tracks.zoom.eval(real_time, zoom).clamp(0.1, 10.0)
        } else {
            zoom
        };
        let s_ovr = if !scene.camera_tracks.shake.is_empty() {
            let ks = scene.camera_tracks.shake.eval(real_time, total_shake).max(0.0);
            if in_hitstop { ks.max(18.0) } else { ks }
        } else {
            total_shake
        };
        if !scene.camera_tracks.fov_deg.is_empty() {
            fov_deg = scene.camera_tracks.fov_deg.eval(real_time, fov_deg);
            d_ref = 0.0;
        }
        if !scene.camera_tracks.cam_z.is_empty() {
            cam_z = scene.camera_tracks.cam_z.eval(real_time, cam_z);
        }
        let tilt_ovr = scene.camera_tracks.tilt_deg.eval(real_time, tilt_deg);
        let fz_ovr = scene.camera_tracks.focus_z.eval(real_time, focus_z);
        let ap_ovr = scene.camera_tracks.aperture.eval(real_time, aperture).max(0.0);
        (t_ovr, z_ovr, s_ovr, tilt_ovr, fz_ovr, ap_ovr)
    } else {
        (target, zoom, total_shake, tilt_deg, focus_z, aperture)
    };

    // Subtle handheld breathing drift during calm/wide shots (~1.5 px)
    let drift_x = noise::fbm_1d(real_time * 0.42, 2, cam_seed ^ 0x4444) * 1.5;
    let drift_y = noise::fbm_1d(real_time * 0.37 + 19.3, 2, cam_seed ^ 0x5555) * 1.5;

    let (shake_x, shake_y, roll_rad) = if total_shake > 0.2 {
        let trauma = (total_shake / 20.0).clamp(0.0, 1.5);
        let trauma_sq = trauma * trauma;
        (
            trauma_sq * noise::fbm_1d(real_time * 14.0, 3, cam_seed ^ 0x1111) * 22.0,
            trauma_sq * noise::fbm_1d(real_time * 14.0 + 37.0, 3, cam_seed ^ 0x2222) * 22.0,
            trauma_sq * noise::fbm_1d(real_time * 9.5, 3, cam_seed ^ 0x3333) * 0.016,
        )
    } else {
        (0.0, 0.0, 0.0)
    };

    CameraState {
        target,
        zoom,
        shake_offset: Vec2::new(drift_x + shake_x, drift_y + shake_y),
        roll_rad,
        fov_deg,
        cam_z,
        tilt_deg,
        focus_z,
        aperture,
        d_ref,
    }
}

/// Public analytical pose sampler (stateless, safe for `rayon` & FlashStep afterimages).
pub fn eval_kinematic_state_pub(actor: &ActorSpec, t: f32, ground_y: f32) -> ActorPose {
    eval_kinematic_state(actor, t, ground_y)
}

/// Computes the puppet's kinematic anchor (neck/shoulder + core pose) at an arbitrary time `t`.
fn eval_kinematic_state(actor: &ActorSpec, t: f32, ground_y: f32) -> ActorPose {
    let h = actor.height;
    let mut facing = actor.facing.signum();
    let leg_u = h * 0.24;
    let leg_l = h * 0.24;
    let arm_u = h * 0.19;
    let arm_l = h * 0.19;
    let torso_h = h * 0.30;

    // Walk timeline to track root position, prior horizontal distance, dynamic facing & active action
    let mut anchor_pos = Vec2::from_arr(actor.base_pos);
    let mut root_pos = anchor_pos;
    let mut prior_dist_x = 0.0f32;
    let mut crouch = 0.0f32;
    let mut hip_bob = 0.0f32;
    let mut lean = 0.08 * facing;
    let mut squash_x = 1.0f32;
    let mut squash_y = 1.0f32;
    let mut airborne = false;
    let mut mood = ActorMood::Calm;
    let mut slash_progress: Option<(f32, f32, f32, ElementKind, u8, f32, u32)> = None;
    let mut active_gait: Option<ResolvedGait> = None;
    let mut motion_speed_x = 0.0f32;
    let mut active_dash_start: Option<f32> = None;
    let mut gait_pose: Option<(ResolvedGait, f32, f32, f32)> = None; // (tier, phi, move_dir, blend)

    for act in &actor.actions {
        if t < act.t_start {
            break;
        }
        facing = resolve_action_facing(act, anchor_pos, facing);
        lean = 0.08 * facing;
        let dur = (act.t_end - act.t_start).max(1e-4);
        let u = ((t - act.t_start) / dur).clamp(0.0, 1.0);
        if t <= act.t_end {
            match &act.kind {
                ActionKind::Idle => {
                    mood = ActorMood::Calm;
                    let breath = (t * 4.2).sin() * 0.03;
                    crouch = 0.06 + breath;
                    squash_y = 1.0 - breath * 0.6;
                    squash_x = 1.0 + breath * 0.4;
                }
                ActionKind::Crouch { depth } => {
                    mood = ActorMood::Focused;
                    let e = eval_easing(Easing::EaseInOut, u);
                    crouch = *depth * e;
                    lean = facing * (0.12 + 0.38 * e);
                    squash_x = 1.0 + 0.26 * e;
                    squash_y = 1.0 - 0.22 * e;
                }
                ActionKind::JumpArc {
                    to,
                    apex_height,
                    squash,
                } => {
                    mood = ActorMood::Focused;
                    let target = Vec2::from_arr(*to);
                    let horiz = eval_easing(Easing::EaseOut, u);
                    let arc = 4.0 * u * (1.0 - u) * apex_height;
                    root_pos = Vec2::new(
                        anchor_pos.x + (target.x - anchor_pos.x) * horiz,
                        anchor_pos.y + (target.y - anchor_pos.y) * horiz - arc,
                    );
                    airborne = true;
                    lean = facing * (0.42 - 0.25 * u);
                    // Stretch sharply during takeoff, soften near apex
                    let stretch = (1.0 - (2.0 * u - 1.0).abs()) * squash;
                    squash_y = 1.0 + stretch;
                    squash_x = 1.0 / squash_y.sqrt();
                }
                ActionKind::Dash { to, lean: l, gait } => {
                    let target = Vec2::from_arr(*to);
                    let dx = target.x - anchor_pos.x;
                    let seg_dx = dx.abs();
                    let avg_speed = seg_dx / dur;
                    let tier = resolve_gait(*gait, avg_speed);
                    let (e, de_du) = locomotion_curve(tier, u);
                    root_pos = anchor_pos.lerp(target, e);
                    airborne = (ground_y - root_pos.y) > 8.0;
                    active_gait = Some(tier);
                    active_dash_start = Some(act.t_start);
                    motion_speed_x = (seg_dx * de_du) / dur;

                    if !airborne && seg_dx > 4.0 {
                        let move_dir = if dx >= 0.0 { 1.0 } else { -1.0 };
                        let stride_len = locomotion_stride_len(tier, h).max(1.0);
                        let dist_x_t = prior_dist_x + seg_dx * e;
                        let phi = dist_x_t / stride_len;
                        let blend = if u < 0.06 {
                            let s = u / 0.06;
                            s * s * (3.0 - 2.0 * s)
                        } else if u > 0.94 {
                            let s = (1.0 - u) / 0.06;
                            s * s * (3.0 - 2.0 * s)
                        } else {
                            1.0
                        };
                        match tier {
                            ResolvedGait::Walk => {
                                mood = ActorMood::Calm;
                                lean = facing * 0.10;
                                crouch = 0.03;
                                squash_x = 1.0;
                                squash_y = 1.0;
                                hip_bob = (phi * 4.0 * PI).cos() * (h * 0.018) * blend;
                            }
                            ResolvedGait::Run => {
                                mood = ActorMood::Focused;
                                lean = facing * (0.35 + 0.05 * (phi * 4.0 * PI).sin().abs());
                                crouch = 0.08;
                                squash_x = 1.08;
                                squash_y = 0.94;
                                hip_bob =
                                    (((phi - 0.18) * 4.0 * PI).cos() * (h * 0.044) - h * 0.012)
                                        * blend;
                            }
                            ResolvedGait::FlashStep => {
                                mood = ActorMood::Intense;
                                lean = facing * (*l).max(0.58);
                                crouch = 0.12;
                                squash_x = 1.28;
                                squash_y = 0.82;
                                hip_bob = 0.0;
                            }
                        }
                        gait_pose = Some((tier, phi, move_dir, blend));
                    } else {
                        mood = ActorMood::Focused;
                        lean = facing * *l;
                        squash_x = 1.24;
                        squash_y = 0.84;
                    }
                }
                ActionKind::Slash {
                    angle_deg,
                    radius,
                    element,
                    smear_echoes,
                    trail_dt,
                    ..
                } => {
                    mood = ActorMood::Intense;
                    root_pos = anchor_pos;
                    airborne = (ground_y - root_pos.y) > 8.0;
                    // Explosive snap forward
                    let snap = eval_easing(Easing::Overshoot, (u * 1.6).min(1.0));
                    lean = facing * (-0.25 + 0.85 * snap);
                    squash_x = 1.18;
                    squash_y = 0.90;
                    let eff_trail_dt = trail_dt.unwrap_or_else(|| {
                        if *element != ElementKind::None || *smear_echoes > 0 {
                            0.11
                        } else {
                            0.0
                        }
                    });
                    let seed = (act.t_start * 1000.0).round() as u32 ^ actor.id.len() as u32;
                    slash_progress = Some((u, *angle_deg, *radius, *element, *smear_echoes, eff_trail_dt, seed));
                }
                ActionKind::LandSlam { squash, .. } => {
                    mood = ActorMood::Braced;
                    root_pos = anchor_pos;
                    // Hard initial impact squash with damped spring recovery
                    let bounce = (-u * 6.5).exp() * (u * PI * 3.0).cos();
                    let impact = (1.0 - u).powf(2.0);
                    crouch = 0.42 * impact;
                    squash_x = 1.0 + squash * impact + 0.08 * bounce;
                    squash_y = 1.0 - squash * 0.8 * impact - 0.06 * bounce;
                    lean = facing * (0.35 * impact + 0.08);
                }
            }
            break;
        } else {
            // Action completed before time `t`; carry forward position & accumulated horizontal distance
            match &act.kind {
                ActionKind::JumpArc { to, .. } | ActionKind::Dash { to, .. } => {
                    prior_dist_x += (to[0] - anchor_pos.x).abs();
                    anchor_pos = Vec2::from_arr(*to);
                    root_pos = anchor_pos;
                }
                _ => {
                    root_pos = anchor_pos;
                }
            }
        }
    }

    let stand_hip_y = root_pos.y - (leg_u + leg_l) * 0.93;
    let hip = Vec2::new(
        root_pos.x,
        stand_hip_y + crouch * (leg_u + leg_l) * 0.52 + hip_bob,
    );
    let shoulder = Vec2::new(
        hip.x + lean * torso_h * squash_x,
        hip.y - torso_h * squash_y,
    );
    let head = Vec2::new(
        shoulder.x + lean * h * 0.07,
        shoulder.y - h * 0.14 * squash_y,
    );

    // Target foot placements (analytical distance-locked gait vs idle/airborne)
    let stance = h * (0.16 + crouch * 0.14);
    let idle_foot_l = Vec2::new(root_pos.x - facing * stance, root_pos.y);
    let idle_foot_r = Vec2::new(root_pos.x + facing * stance * 1.15, root_pos.y);

    let (foot_l_t, foot_r_t) = if airborne {
        // Dynamic mid-air anime tuck: front knee tucked high, back leg trailing
        (
            Vec2::new(hip.x - facing * h * 0.24, hip.y + h * 0.34),
            Vec2::new(hip.x + facing * h * 0.18, hip.y + h * 0.22),
        )
    } else if let Some((tier, phi, move_dir, blend)) = gait_pose {
        let stride_len = locomotion_stride_len(tier, h);
        let sample_foot = |phase_raw: f32, duty: f32, lift_h: f32| -> Vec2 {
            let p = phase_raw.rem_euclid(1.0);
            let half_duty = duty * 0.5;
            let (off_x, off_y) = if p < duty {
                // Stance phase: exact constant world X, planted strictly on ground_y (zero slip).
                ((half_duty - p) * stride_len * move_dir, 0.0)
            } else {
                let s = (p - duty) / (1.0 - duty);
                let sm = s * s * (3.0 - 2.0 * s);
                let ox = (-half_duty + duty * sm) * stride_len * move_dir;
                let oy = -(s * PI).sin().powf(0.85) * lift_h;
                (ox, oy)
            };
            Vec2::new(root_pos.x + off_x, (root_pos.y + off_y).min(ground_y))
        };

        let (raw_l, raw_r) = match tier {
            ResolvedGait::Walk => (
                sample_foot(phi + 0.5, 0.5, h * 0.105),
                sample_foot(phi, 0.5, h * 0.105),
            ),
            ResolvedGait::Run => (
                sample_foot(phi + 0.5, 0.36, h * 0.21),
                sample_foot(phi, 0.36, h * 0.21),
            ),
            ResolvedGait::FlashStep => (
                Vec2::new(root_pos.x - facing * h * 0.30, (ground_y - h * 0.03).min(ground_y)),
                Vec2::new(root_pos.x + facing * h * 0.22, (ground_y - h * 0.06).min(ground_y)),
            ),
        };
        let fl = idle_foot_l.lerp(raw_l, blend);
        let fr = idle_foot_r.lerp(raw_r, blend);
        (
            Vec2::new(fl.x, fl.y.min(ground_y)),
            Vec2::new(fr.x, fr.y.min(ground_y)),
        )
    } else {
        // Wide athletic stance planted cleanly on ground
        (idle_foot_l, idle_foot_r)
    };

    // Keep hip low enough for grounded legs to stay reachable without floating off ground_y
    let max_reach = (leg_u + leg_l) * 0.992;
    let mut hip_adj = hip;
    if !airborne {
        for ft in [foot_l_t, foot_r_t] {
            let dx = (ft.x - hip_adj.x).abs();
            if dx < max_reach {
                let max_dy = (max_reach * max_reach - dx * dx).max(0.0).sqrt();
                let min_hip_y = ft.y - max_dy;
                if hip_adj.y < min_hip_y {
                    hip_adj.y = min_hip_y;
                }
            }
        }
    }
    let hip = hip_adj;
    let hip_drop = hip.y - (stand_hip_y + crouch * (leg_u + leg_l) * 0.52 + hip_bob);
    let shoulder = Vec2::new(shoulder.x, shoulder.y + hip_drop);
    let head = Vec2::new(head.x, head.y + hip_drop);

    let (knee_l, foot_l) = solve_ik_2bone(hip, foot_l_t, leg_u, leg_l, -facing);
    let (knee_r, foot_r) = solve_ik_2bone(hip, foot_r_t, leg_u, leg_l, -facing);

    // Arm targets + blade sweep
    let (hand_l_t, hand_r_t, blade_tip, slash_arc) =
        if let Some((u, angle_deg, radius, element, smear_echoes, trail_dt, seed)) = slash_progress
        {
            let base_ang = angle_deg.to_radians();
            let sweep = eval_easing(Easing::EaseOut, (u * 1.45).min(1.0));
            let start_a = base_ang - facing * 1.95;
            let end_a = base_ang + facing * 1.25;
            let cur_a = start_a + (end_a - start_a) * sweep;

            let hand_r_pos = shoulder.add(Vec2::from_angle(cur_a).scale((arm_u + arm_l) * 0.92));
            let hand_l_pos = shoulder.add(Vec2::new(-facing * h * 0.24, h * 0.08));
            let tip = if actor.has_blade {
                Some(hand_r_pos.add(Vec2::from_angle(cur_a).scale(radius * 0.72)))
            } else {
                None
            };

            let arc = if u > 0.10 && u < 0.88 {
                Some(SlashArc {
                    pivot: shoulder,
                    radius,
                    start_angle: start_a,
                    end_angle: cur_a,
                    intensity: (1.0 - (u - 0.38).abs() * 1.8).clamp(0.15, 1.0),
                    element,
                    smear_echoes,
                    trail_dt,
                    u,
                    facing,
                    seed,
                })
            } else {
                None
            };
            (hand_l_pos, hand_r_pos, tip, arc)
        } else if airborne {
        let hl = shoulder.add(Vec2::new(-facing * h * 0.28, -h * 0.06));
        let hr = shoulder.add(Vec2::new(facing * h * 0.26, -h * 0.14));
        let tip = if actor.has_blade {
            Some(hr.add(Vec2::new(-facing * h * 0.45, -h * 0.32)))
        } else {
            None
        };
        (hl, hr, tip, None)
    } else if let Some((tier, phi, _move_dir, blend)) = gait_pose {
        let swing = (phi * 2.0 * PI).sin() * blend;
        match tier {
            ResolvedGait::Walk => {
                // Counter-swinging off-hand and blade hand synced to stride phase
                let hl = shoulder.add(Vec2::new(
                    facing * (h * 0.04 + swing * h * 0.13),
                    h * (0.31 - swing.abs() * 0.04),
                ));
                let hr = shoulder.add(Vec2::new(
                    facing * (h * 0.12 - swing * h * 0.11),
                    h * (0.24 - swing.abs() * 0.03),
                ));
                let tip = if actor.has_blade {
                    Some(hr.add(Vec2::new(-facing * h * 0.44, h * (0.12 + swing * 0.06))))
                } else {
                    None
                };
                (hl, hr, tip, None)
            }
            ResolvedGait::Run => {
                let hl = shoulder.add(Vec2::new(
                    facing * (h * 0.04 + swing * h * 0.16),
                    h * (0.22 - swing.max(0.0) * 0.10),
                ));
                let hr = shoulder.add(Vec2::new(
                    facing * (h * 0.02 - swing * h * 0.16),
                    h * (0.20 - (-swing).max(0.0) * 0.08),
                ));
                let tip = if actor.has_blade {
                    Some(hr.add(Vec2::new(-facing * h * 0.50, -h * 0.04)))
                } else {
                    None
                };
                (hl, hr, tip, None)
            }
            ResolvedGait::FlashStep => {
                let hl = shoulder.add(Vec2::new(facing * h * 0.24, h * 0.06));
                let hr = shoulder.add(Vec2::new(-facing * h * 0.26, h * 0.14));
                let tip = if actor.has_blade {
                    Some(hr.add(Vec2::new(-facing * h * 0.56, h * 0.04)))
                } else {
                    None
                };
                (hl, hr, tip, None)
            }
        }
    } else {
        let hl = shoulder.add(Vec2::new(-facing * h * 0.08, h * (0.31 - crouch * 0.08)));
        let hr = shoulder.add(Vec2::new(facing * h * 0.22, h * (0.16 - crouch * 0.15)));
        let tip = if actor.has_blade {
            Some(hr.add(Vec2::new(-facing * h * 0.48, h * 0.14)))
        } else {
            None
        };
        (hl, hr, tip, None)
    };

    let (elbow_l, hand_l) = solve_ik_2bone(shoulder, hand_l_t, arm_u, arm_l, facing);
    let (elbow_r, hand_r) = solve_ik_2bone(shoulder, hand_r_t, arm_u, arm_l, facing);

    ActorPose {
        root_pos,
        hip,
        shoulder,
        head,
        knee_l,
        foot_l,
        knee_r,
        foot_r,
        elbow_l,
        hand_l,
        elbow_r,
        hand_r,
        blade_tip,
        scarf_points: Vec::new(),
        squash_x,
        squash_y,
        facing,
        mood,
        slash_arc,
        airborne_height: (ground_y - root_pos.y).max(0.0),
        active_gait,
        motion_speed_x,
        active_dash_start,
    }
}

/// Evaluates full actor pose in O(1) using per-actor hitstop timing and pre-baked Verlet scarf.
pub fn evaluate_actor_pose(
    actor: &ActorSpec,
    actor_timing: ActorTiming,
    prebaked_scarf: &[Vec2],
    scene: &Scene,
) -> ActorPose {
    let mut pose = eval_kinematic_state(actor, actor_timing.actor_time, scene.ground_y);
    if !prebaked_scarf.is_empty() {
        pose.scarf_points = prebaked_scarf.to_vec();
    }
    pose
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{AccentColor, ActionEvent, Theme};

    fn two_actor_hitstop_scene() -> Scene {
        Scene {
            title: "Hitstop & Scarf Sync Test".to_string(),
            width: 1920,
            height: 1080,
            fps: 30,
            duration: 5.0,
            theme: Theme::Engraving,
            ground_y: 840.0,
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
            actors: vec![
                ActorSpec {
                    id: "slasher".to_string(),
                    base_pos: [400.0, 840.0],
                    height: 280.0,
                    facing: 1.0,
                    scarf_len: 200.0,
                    has_blade: true,
                    accent: AccentColor::Crimson,
                    style: None,
                    headgear: None,
                    meta: crate::schema::LayerMeta::default(),
                    actions: vec![
                        ActionEvent {
                            t_start: 0.0,
                            t_end: 1.0,
                            facing: None,
                            stepped_fps: None,
                            kind: ActionKind::Slash {
                                angle_deg: -25.0,
                                radius: 220.0,
                                hitstop_frames: 6,
                                impact_flash_frames: 2,
                                element: ElementKind::None,
                                smear_echoes: 0,
                                trail_dt: None,
                                impact_frame_style: None,
                                impact_spot_color: None,
                            },
                        },
                        ActionEvent {
                            t_start: 1.0,
                            t_end: 2.0,
                            facing: None,
                            stepped_fps: None,
                            kind: ActionKind::Dash {
                                to: [1100.0, 840.0],
                                lean: 0.5,
                                gait: GaitMode::Auto,
                            },
                        },
                        ActionEvent {
                            t_start: 2.0,
                            t_end: 3.0,
                            facing: None,
                            stepped_fps: None,
                            kind: ActionKind::Slash {
                                angle_deg: 20.0,
                                radius: 220.0,
                                hitstop_frames: 5,
                                impact_flash_frames: 2,
                                element: ElementKind::None,
                                smear_echoes: 0,
                                trail_dt: None,
                                impact_frame_style: None,
                                impact_spot_color: None,
                            },
                        },
                        ActionEvent {
                            t_start: 3.0,
                            t_end: 5.0,
                            facing: None,
                            stepped_fps: None,
                            kind: ActionKind::Idle,
                        },
                    ],
                },
                ActorSpec {
                    id: "bystander".to_string(),
                    base_pos: [1500.0, 840.0],
                    height: 260.0,
                    facing: -1.0,
                    scarf_len: 180.0,
                    has_blade: false,
                    accent: AccentColor::Cyan,
                    style: None,
                    headgear: None,
                    meta: crate::schema::LayerMeta::default(),
                    actions: vec![ActionEvent {
                        t_start: 0.0,
                        t_end: 5.0,
                        facing: None,
                        stepped_fps: None,
                        kind: ActionKind::Dash {
                            to: [1200.0, 840.0],
                            lean: 0.3,
                            gait: GaitMode::Auto,
                        },
                    }],
                },
            ],
        }
    }

    #[test]
    fn hitstop_is_scoped_per_actor_and_scarf_stays_attached() {
        let scene = two_actor_hitstop_scene();
        let clock = TimelineClock::build(&scene);
        let total = clock.frames.len() as u32;

        let mut slasher_hitstop_frames = 0u32;
        let mut bystander_hitstop_frames = 0u32;
        let mut flash_frames = Vec::new();

        for f in 0..total {
            let st = clock.actor_at_frame(0, f);
            let bt = clock.actor_at_frame(1, f);
            if st.in_hitstop {
                slasher_hitstop_frames += 1;
            }
            if bt.in_hitstop {
                bystander_hitstop_frames += 1;
            }
            if clock.at_frame(f).impact_flash {
                flash_frames.push(f);
            }

            // Bystander continuous_time must advance steadily at real_time (never frozen by slasher)
            let expected_bt = f as f32 / 30.0;
            assert!(
                (bt.continuous_time - expected_bt).abs() < 1e-4,
                "bystander froze at frame {}: got {}, expected {}",
                f,
                bt.continuous_time,
                expected_bt
            );

            // Scarf anchor [0] must stay glued to actor's drawn neck on EVERY frame (BUG-01 fix)
            for (idx, actor) in scene.actors.iter().enumerate() {
                let at = clock.actor_at_frame(idx, f);
                let scarf = clock.scarf_at_frame(idx, f);
                assert_eq!(scarf.len(), 11);
                let pose = evaluate_actor_pose(actor, at, scarf, &scene);
                let neck = pose.shoulder.lerp(pose.head, 0.32);
                let dist = scarf[0].sub(neck).len();
                assert!(
                    dist < 1e-3,
                    "actor '{}' scarf detached at frame {}: dist = {}",
                    actor.id,
                    f,
                    dist
                );
            }
        }

        // Exact hitstop counts: 6 + 5 = 11 frames for slasher, 0 for bystander
        assert_eq!(slasher_hitstop_frames, 11);
        assert_eq!(bystander_hitstop_frames, 0);

        // Two impact flashes (2 frames each = 4 frames total)
        assert_eq!(flash_frames.len(), 4);
        // Second slash (impact_actor_t = 2.42s) must be shifted forward by the 6-frame first hitstop!
        // Frame of 2.42s without hitstop would be ~73; with 6-frame shift it must be >= 78.
        let second_flash_start = flash_frames[2];
        assert!(
            second_flash_start >= 78 && second_flash_start <= 80,
            "second slash flash drifted: expected ~79, got {}",
            second_flash_start
        );
    }

    #[test]
    fn dynamic_facing_flips_on_reverse_dash_and_override() {
        let actor = ActorSpec {
            id: "flipper".to_string(),
            base_pos: [500.0, 840.0],
            height: 260.0,
            facing: 1.0,
            scarf_len: 180.0,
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
                        to: [900.0, 840.0],
                        apex_height: 120.0,
                        squash: 0.3,
                    },
                },
                ActionEvent {
                    t_start: 0.5,
                    t_end: 1.0,
                    facing: None,
                    stepped_fps: None,
                    kind: ActionKind::Dash {
                        to: [560.0, 840.0],
                        lean: 0.5,
                        gait: GaitMode::Auto,
                    },
                },
                ActionEvent {
                    t_start: 1.0,
                    t_end: 1.5,
                    facing: None,
                    stepped_fps: None,
                    kind: ActionKind::Idle,
                },
                ActionEvent {
                    t_start: 1.5,
                    t_end: 2.0,
                    facing: Some(1.0),
                    stepped_fps: None,
                    kind: ActionKind::Idle,
                },
            ],
        };
        assert_eq!(eval_kinematic_state(&actor, 0.25, 840.0).facing, 1.0);
        assert_eq!(eval_kinematic_state(&actor, 0.75, 840.0).facing, -1.0);
        assert_eq!(eval_kinematic_state(&actor, 1.25, 840.0).facing, -1.0);
        assert_eq!(eval_kinematic_state(&actor, 1.75, 840.0).facing, 1.0);
    }

    #[test]
    fn scarf_rests_behind_torso_in_idle() {
        let scene = Scene {
            title: "Scarf Rest Test".to_string(),
            width: 1920,
            height: 1080,
            fps: 30,
            duration: 4.0,
            theme: Theme::KurzgesagtVector,
            ground_y: 840.0,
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
                id: "hero".to_string(),
                base_pos: [600.0, 840.0],
                height: 265.0,
                facing: 1.0,
                scarf_len: 195.0,
                has_blade: true,
                accent: AccentColor::Crimson,
                style: None,
                headgear: None,
                meta: crate::schema::LayerMeta::default(),
                actions: vec![
                    ActionEvent {
                        t_start: 0.0,
                        t_end: 0.8,
                        facing: None,
                        stepped_fps: None,
                        kind: ActionKind::Dash {
                            to: [1000.0, 840.0],
                            lean: 0.55,
                            gait: GaitMode::Auto,
                        },
                    },
                    ActionEvent {
                        t_start: 0.8,
                        t_end: 1.6,
                        facing: None,
                        stepped_fps: None,
                        kind: ActionKind::LandSlam {
                            squash: 0.4,
                            dust_count: 14,
                        },
                    },
                    ActionEvent {
                        t_start: 1.6,
                        t_end: 4.0,
                        facing: None,
                        stepped_fps: None,
                        kind: ActionKind::Idle,
                    },
                ],
            }],
        };
        let clock = TimelineClock::build(&scene);
        // Check resting idle frames (t = 2.8s..3.9s -> frames 84..117)
        for f in 84..118u32 {
            let at = clock.actor_at_frame(0, f);
            let scarf = clock.scarf_at_frame(0, f);
            let pose = evaluate_actor_pose(&scene.actors[0], at, scarf, &scene);
            let neck = pose.shoulder.lerp(pose.head, 0.32);
            for (i, pt) in scarf.iter().enumerate().skip(2) {
                let dx_fwd = (pt.x - neck.x) * pose.facing;
                assert!(
                    dx_fwd <= 1.0,
                    "scarf node {} folded forward across chest at frame {}: dx_fwd={}",
                    i,
                    f,
                    dx_fwd
                );
            }
        }
    }

    #[test]
    fn perspective_camera_orthographic_near_clamp_and_dolly_zoom() {
        let mut scene = two_actor_hitstop_scene();
        scene.camera = vec![CameraBeat {
            t_start: 0.0,
            t_end: 2.0,
            target: [960.0, 540.0],
            zoom: 1.0,
            shake: 0.0,
            easing: crate::schema::Easing::Linear,
            curve: None,
            transition: None,
            follow_actor: None,
            fov_deg: 0.0,
            cam_z: 0.0,
            tilt_deg: 0.0,
            focus_z: 0.0,
            aperture: 0.0,
            path: None,
            dolly_zoom: false,
        }];
        let ortho = evaluate_camera(&scene, 1.0, 30, false);
        assert_eq!(perspective_layer_scale(&ortho, -200.0, 1080.0), 1.0);
        assert_eq!(perspective_layer_scale(&ortho, 500.0, 1080.0), 1.0);

        let mut persp = ortho;
        persp.fov_deg = 50.0;
        persp.cam_z = -100.0;
        let near = perspective_layer_scale(&persp, -5000.0, 1080.0);
        assert!(near.is_finite() && near > 0.0 && near <= 8.0);

        scene.camera = vec![
            CameraBeat {
                t_start: 0.0,
                t_end: 1.0,
                target: [960.0, 540.0],
                zoom: 1.0,
                shake: 0.0,
                easing: crate::schema::Easing::Linear,
                curve: None,
                transition: None,
                follow_actor: None,
                fov_deg: 50.0,
                cam_z: 0.0,
                tilt_deg: 0.0,
                focus_z: 0.0,
                aperture: 0.0,
                path: None,
                dolly_zoom: false,
            },
            CameraBeat {
                t_start: 1.0,
                t_end: 3.0,
                target: [960.0, 540.0],
                zoom: 1.0,
                shake: 0.0,
                easing: crate::schema::Easing::Linear,
                curve: None,
                transition: None,
                follow_actor: None,
                fov_deg: 50.0,
                cam_z: -320.0,
                tilt_deg: 0.0,
                focus_z: 0.0,
                aperture: 0.0,
                path: None,
                dolly_zoom: true,
            },
        ];
        let dz_start = evaluate_camera(&scene, 1.0, 30, false);
        let dz_end = evaluate_camera(&scene, 3.0, 90, false);
        let s_focus_end = perspective_layer_scale(&dz_end, 0.0, 1080.0);
        assert!(
            ((s_focus_end - 1.0) * 400.0).abs() < 0.5,
            "subject scale drifted: {}",
            s_focus_end
        );
        let s_bg_start = perspective_layer_scale(&dz_start, 450.0, 1080.0);
        let s_bg_end = perspective_layer_scale(&dz_end, 450.0, 1080.0);
        assert!(
            (s_bg_end - s_bg_start).abs() > 0.04,
            "dolly_zoom must visibly warp background ({} vs {})",
            s_bg_start,
            s_bg_end
        );
    }

    #[test]
    fn stepped_fps_quantization_holds_and_steps() {
        assert!((quantize_stepped_time(0.0, Some(12.0)) - 0.0).abs() < 1e-6);
        assert!((quantize_stepped_time(1.0 / 30.0, Some(12.0)) - 0.0).abs() < 1e-6);
        assert!((quantize_stepped_time(2.0 / 30.0, Some(12.0)) - 0.0).abs() < 1e-6);
        assert!((quantize_stepped_time(3.0 / 30.0, Some(12.0)) - (1.0 / 12.0)).abs() < 1e-5);

        // On-3s (8 fps): 0.000, 0.033, 0.066, 0.100 all hold 0.0; 0.133 steps to 0.125
        let h0 = quantize_stepped_time(0.0, Some(8.0));
        let h1 = quantize_stepped_time(1.0 / 30.0, Some(8.0));
        let h2 = quantize_stepped_time(2.0 / 30.0, Some(8.0));
        let h3 = quantize_stepped_time(3.0 / 30.0, Some(8.0));
        let h4 = quantize_stepped_time(4.0 / 30.0, Some(8.0));
        assert_eq!(h0, h1);
        assert_eq!(h1, h2);
        assert_eq!(h2, h3);
        assert!((h4 - 0.125).abs() < 1e-5);
        assert_eq!(quantize_stepped_time(0.1234, None), 0.1234);
    }

    #[test]
    fn slash_peak_boosts_to_on_1s_while_idle_steps() {
        let mut meta = crate::schema::LayerMeta::default();
        meta.stepped_fps = Some(8.0);
        let scene = Scene {
            title: "Stepped Clock Test".to_string(),
            width: 1920,
            height: 1080,
            fps: 30,
            duration: 2.0,
            theme: Theme::KurzgesagtVector,
            ground_y: 840.0,
            parallax: false,
            depth_preset: crate::schema::DepthPreset::Auto,
            camera: vec![
                CameraBeat {
                    t_start: 0.0,
                    t_end: 2.0,
                    target: [960.0, 540.0],
                    zoom: 1.0,
                    shake: 0.0,
                    easing: Easing::Linear,
                    curve: None,
                    transition: None,
                    follow_actor: None,
                    fov_deg: 0.0,
                    cam_z: 0.0,
                    tilt_deg: 0.0,
                    focus_z: 0.0,
                    aperture: 0.0,
                    path: None,
                    dolly_zoom: false,
                },
            ],
            camera_tracks: crate::schema::CameraTracks {
                zoom: crate::timeline::Track {
                    keys: vec![
                        crate::timeline::Keyframe {
                            t: 0.0,
                            value: 1.0,
                            curve: crate::timeline::CurveKind::Linear,
                        },
                        crate::timeline::Keyframe {
                            t: 2.0,
                            value: 1.4,
                            curve: crate::timeline::CurveKind::Linear,
                        },
                    ],
                },
                ..Default::default()
            },
            schematics: vec![],
            bio_agents: vec![],
            postfx: crate::schema::PostFxSpec::default(),
            lighting: crate::schema::LightingSpec::default(),
            impact_frames: vec![],
            audio_bindings: vec![],
            scenes: vec![],
            base_dir: None,
            actors: vec![ActorSpec {
                id: "sakuga_hero".to_string(),
                base_pos: [640.0, 840.0],
                height: 260.0,
                facing: 1.0,
                scarf_len: 0.0,
                has_blade: true,
                accent: AccentColor::Crimson,
                style: None,
                headgear: None,
                meta,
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
                            angle_deg: -20.0,
                            radius: 220.0,
                            hitstop_frames: 0,
                            impact_flash_frames: 0,
                            element: ElementKind::None,
                            smear_echoes: 0,
                            trail_dt: None,
                            impact_frame_style: None,
                            impact_spot_color: None,
                        },
                    },
                ],
            }],
        };

        assert_eq!(resolve_actor_stepped_fps(&scene.actors[0], 0.25), 8.0);
        assert!(resolve_actor_stepped_fps(&scene.actors[0], 1.45) >= 24.0);

        let clock = TimelineClock::build(&scene);
        // Idle frames 0..3 hold actor_time at 0.0 while camera zooms smoothly each frame
        assert_eq!(clock.actor_at_frame(0, 0).actor_time, clock.actor_at_frame(0, 1).actor_time);
        assert_eq!(clock.actor_at_frame(0, 1).actor_time, clock.actor_at_frame(0, 2).actor_time);
        let c0 = evaluate_camera(&scene, 0.0, 0, false);
        let c1 = evaluate_camera(&scene, 1.0 / 30.0, 1, false);
        let c2 = evaluate_camera(&scene, 2.0 / 30.0, 2, false);
        assert!(c1.zoom > c0.zoom && c2.zoom > c1.zoom);
    }
}
