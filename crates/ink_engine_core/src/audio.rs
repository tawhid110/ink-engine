//! Pure-Rust deterministic procedural synth audio & auto-foley generator (`44,100 Hz` stereo 16-bit PCM).
//! Zero external audio/DSP crates; every cue is derived purely from the compiled `Scene` timeline.

use crate::fracture::{build_glass_bottle_polygon, resolve_impact_world, shard_first_bounce_info, slice_polygon_into_shards};
use crate::physics::{
    evaluate_camera, locomotion_inv_progress, locomotion_stride_len, resolve_gait, ResolvedGait,
    Vec2,
};
use crate::schema::{
    ActionKind, AudioBand, AudioBinding, AudioSourceKind, BioAction, BreakMode, ElementKind,
    ReceptorMode, Scene, SchematicNode,
};
use std::f32::consts::PI;
use std::fs::File;
use std::io::Write;
use std::path::Path;

pub const SAMPLE_RATE: u32 = 44_100;
const SR_F: f32 = SAMPLE_RATE as f32;

#[derive(Debug, Clone, Copy)]
pub struct AudioStats {
    pub sample_rate: u32,
    #[allow(dead_code)]
    pub frames: usize,
    #[allow(dead_code)]
    pub duration_s: f32,
    pub event_count: usize,
    #[allow(dead_code)]
    pub peak_linear: f32,
    pub peak_dbfs: f32,
    pub rms_dbfs: f32,
}

#[derive(Debug, Clone)]
pub enum SfxKind {
    FootstepWalk { seed: u64 },
    FootstepRun { seed: u64 },
    FlashStepWhoosh { duration: f32, pan_start: f32, pan_end: f32, seed: u64 },
    SlashWhoosh { seed: u64 },
    SlashMetallicRing { is_clash: bool, seed: u64 },
    GlassShatter { shard_count: u8, force: f32, seed: u64 },
    GlassTinkle { size_norm: f32, seed: u64 },
    OrganicRupture { force: f32, seed: u64 },
    BioPulse { seed: u64 },
    BioBindPing { seed: u64 },
    LandSlam { force: f32, seed: u64 },
    NeuronImpulseSnap { duration: f32, seed: u64 },
    ReceptorIonChime { seed: u64 },
    ReceptorBlockThud { seed: u64 },
    DnaUnzipSweep { duration: f32, seed: u64 },
    HudCalloutTick,
    HudWaveformBlip,
    AnimeImpactDrop { force: f32, seed: u64 },
    ElementalSlash { element: ElementKind, seed: u64 },
    ThunderCrack { duration: f32, seed: u64 },
    StormWindBed { duration: f32, storminess: f32, has_rain: bool, seed: u64 },
    PanelSnap { is_shatter: bool, seed: u64 },
    MorphShimmer { duration: f32, seed: u64 },
}

#[derive(Debug, Clone)]
pub struct SfxEvent {
    pub time_s: f32,
    pub pan: f32,
    pub gain: f32,
    pub kind: SfxKind,
}

/// Fast deterministic SplitMix64 PRNG emitting white noise in `[-1.0, 1.0]`.
#[derive(Clone, Copy)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
    }
    #[inline]
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    #[inline]
    fn signed(&mut self) -> f32 {
        let u = ((self.next_u64() >> 40) as u32) as f32 / ((1u32 << 24) - 1) as f32;
        u * 2.0 - 1.0
    }
    #[inline]
    fn unit(&mut self) -> f32 {
        ((self.next_u64() >> 40) as u32) as f32 / ((1u32 << 24) - 1) as f32
    }
}

/// Chamberlin State-Variable Filter (low-pass, band-pass, high-pass).
struct Svf {
    low: f32,
    band: f32,
}

impl Svf {
    fn new() -> Self {
        Self { low: 0.0, band: 0.0 }
    }
    #[inline]
    fn tick(&mut self, input: f32, cutoff_hz: f32, q: f32) -> (f32, f32, f32) {
        let fc = cutoff_hz.clamp(25.0, SR_F * 0.42);
        let f = (2.0 * (PI * fc / SR_F).sin()).min(1.4);
        let damp = (1.0 / q.max(0.5)).min(2.0);
        let high = input - self.low - damp * self.band;
        self.band += f * high;
        self.low += f * self.band;
        // Soft guard against numerical blowup on extreme sweeps
        self.low = self.low.clamp(-4.0, 4.0);
        self.band = self.band.clamp(-4.0, 4.0);
        (self.low, self.band, high)
    }
}

#[inline]
fn pan_gains(pan: f32) -> (f32, f32) {
    // Equal-power panning law over [-1, +1]
    let p = pan.clamp(-1.0, 1.0);
    let ang = (p * 0.5 + 0.5) * (PI * 0.5);
    (ang.cos(), ang.sin())
}

fn world_x_to_pan(scene: &Scene, world_x: f32, time_s: f32) -> f32 {
    let f = (time_s.max(0.0) * scene.fps as f32).round() as u32;
    let cam = evaluate_camera(scene, time_s, f, false);
    let half_w = (scene.width as f32 * 0.5 / cam.zoom.max(0.1)).max(1.0);
    ((world_x - cam.target.x) / half_w).clamp(-0.85, 0.85)
}

#[inline]
fn mix_sample(buf: &mut [f32], idx: usize, sample: f32, gl: f32, gr: f32) {
    let off = idx * 2;
    if off + 1 < buf.len() {
        buf[off] += sample * gl;
        buf[off + 1] += sample * gr;
    }
}

/// Deterministically scans the compiled `Scene` timeline and emits exact-millisecond Foley cues.
pub fn extract_sfx_events(scene: &Scene) -> Vec<SfxEvent> {
    if !scene.scenes.is_empty() {
        let mut all = Vec::new();
        for shot in &scene.scenes {
            let local = shot.as_local_scene(scene);
            let mut shot_evs = extract_sfx_events(&local);
            for ev in &mut shot_evs {
                ev.time_s += shot.t_start;
            }
            all.extend(shot_evs);
        }
        all.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));
        return all;
    }

    let mut events = Vec::new();
    let fps = scene.fps.max(1) as f32;
    let ground_y = scene.ground_y;
    let mut slash_times: Vec<(usize, f32)> = Vec::new();

    // 1. Actor locomotion, whooshes, slashes, and land slams
    for (actor_idx, actor) in scene.actors.iter().enumerate() {
        let base_seed = 10_000u64.wrapping_add((actor_idx as u64).wrapping_mul(1009));
        let mut anchor_pos = Vec2::from_arr(actor.base_pos);
        let mut prior_hitstop_sec = 0.0f32;
        let mut prior_dist_x = 0.0f32;

        for (act_idx, act) in actor.actions.iter().enumerate() {
            let a_seed = base_seed.wrapping_add((act_idx as u64).wrapping_mul(73));
            let dur = (act.t_end - act.t_start).max(1e-4);

            match &act.kind {
                ActionKind::Dash { to, gait, .. } => {
                    let target = Vec2::from_arr(*to);
                    let dx = target.x - anchor_pos.x;
                    let seg_dx = dx.abs();
                    let move_dir = if dx >= 0.0 { 1.0 } else { -1.0 };
                    let avg_speed = seg_dx / dur;
                    let tier = resolve_gait(*gait, avg_speed);

                    match tier {
                        ResolvedGait::Walk | ResolvedGait::Run => {
                            if anchor_pos.y >= ground_y - 24.0 && seg_dx > 4.0 {
                                let half_stride = (locomotion_stride_len(tier, actor.height) * 0.5).max(1.0);
                                let k_start = (prior_dist_x / half_stride).ceil() as i32;
                                let k_end = ((prior_dist_x + seg_dx) / half_stride).floor() as i32;
                                for k in k_start..=k_end {
                                    let target_e = ((k as f32 * half_stride - prior_dist_x) / seg_dx)
                                        .clamp(0.0, 1.0);
                                    let u_strike = locomotion_inv_progress(tier, target_e);
                                    let t_strike = act.t_start + prior_hitstop_sec + u_strike * dur;
                                    if t_strike >= 0.0 && t_strike <= scene.duration {
                                        let fx = anchor_pos.x + move_dir * seg_dx * target_e;
                                        let pan = world_x_to_pan(scene, fx, t_strike);
                                        let seed = a_seed.wrapping_add(k.unsigned_abs() as u64 * 19);
                                        let (kind, gain) = match tier {
                                            ResolvedGait::Walk => (SfxKind::FootstepWalk { seed }, 0.36),
                                            _ => (SfxKind::FootstepRun { seed }, 0.52),
                                        };
                                        events.push(SfxEvent {
                                            time_s: t_strike,
                                            pan,
                                            gain,
                                            kind,
                                        });
                                    }
                                }
                            }
                        }
                        ResolvedGait::FlashStep => {
                            let t_w = act.t_start + prior_hitstop_sec;
                            if t_w >= 0.0 && t_w <= scene.duration {
                                events.push(SfxEvent {
                                    time_s: t_w,
                                    pan: world_x_to_pan(scene, (anchor_pos.x + target.x) * 0.5, t_w),
                                    gain: 0.58,
                                    kind: SfxKind::FlashStepWhoosh {
                                        duration: (dur * 0.95).clamp(0.18, 0.55),
                                        pan_start: world_x_to_pan(scene, anchor_pos.x, t_w),
                                        pan_end: world_x_to_pan(scene, target.x, (t_w + dur).min(scene.duration)),
                                        seed: a_seed,
                                    },
                                });
                            }
                        }
                    }

                    prior_dist_x += seg_dx;
                    anchor_pos = target;
                }
                ActionKind::JumpArc { to, .. } => {
                    let target = Vec2::from_arr(*to);
                    let t_take = act.t_start + prior_hitstop_sec;
                    if anchor_pos.y >= ground_y - 24.0 && t_take <= scene.duration {
                        events.push(SfxEvent {
                            time_s: t_take,
                            pan: world_x_to_pan(scene, anchor_pos.x, t_take),
                            gain: 0.32,
                            kind: SfxKind::FootstepRun { seed: a_seed ^ 0x11 },
                        });
                    }
                    let t_land = act.t_end + prior_hitstop_sec;
                    if target.y >= ground_y - 12.0 && t_land <= scene.duration {
                        events.push(SfxEvent {
                            time_s: t_land,
                            pan: world_x_to_pan(scene, target.x, t_land),
                            gain: 0.42,
                            kind: SfxKind::FootstepRun { seed: a_seed ^ 0x22 },
                        });
                    }
                    prior_dist_x += (target.x - anchor_pos.x).abs();
                    anchor_pos = target;
                }
                ActionKind::Slash {
                    hitstop_frames,
                    element,
                    ..
                } => {
                    let t_whoosh = act.t_start + dur * 0.14 + prior_hitstop_sec;
                    if t_whoosh <= scene.duration {
                        events.push(SfxEvent {
                            time_s: t_whoosh,
                            pan: world_x_to_pan(scene, anchor_pos.x, t_whoosh),
                            gain: 0.56,
                            kind: if *element != ElementKind::None {
                                SfxKind::ElementalSlash {
                                    element: *element,
                                    seed: a_seed ^ 0xE1E3,
                                }
                            } else {
                                SfxKind::SlashWhoosh { seed: a_seed }
                            },
                        });
                    }
                    let impact_actor_t = act.t_start + dur * 0.42;
                    let t_imp = (impact_actor_t * fps).ceil() / fps + prior_hitstop_sec;
                    if t_imp <= scene.duration {
                        let ev_idx = events.len();
                        let is_clash = slash_times.iter().any(|&(_, st)| (st - t_imp).abs() < 0.06);
                        if is_clash {
                            for &(prev_i, st) in &slash_times {
                                if (st - t_imp).abs() < 0.06 {
                                    if let SfxKind::SlashMetallicRing { is_clash: ref mut c, .. } =
                                        events[prev_i].kind
                                    {
                                        *c = true;
                                    }
                                }
                            }
                        }
                        events.push(SfxEvent {
                            time_s: t_imp,
                            pan: world_x_to_pan(scene, anchor_pos.x, t_imp),
                            gain: if is_clash { 0.78 } else { 0.62 },
                            kind: SfxKind::SlashMetallicRing {
                                is_clash,
                                seed: a_seed ^ 0x555,
                            },
                        });
                        slash_times.push((ev_idx, t_imp));
                    }
                    prior_hitstop_sec += *hitstop_frames as f32 / fps;
                }
                ActionKind::LandSlam { squash, .. } => {
                    let t_slam = act.t_start + prior_hitstop_sec;
                    if t_slam <= scene.duration {
                        events.push(SfxEvent {
                            time_s: t_slam,
                            pan: world_x_to_pan(scene, anchor_pos.x, t_slam),
                            gain: 0.78,
                            kind: SfxKind::LandSlam {
                                force: (*squash / 0.35).clamp(0.7, 1.5),
                                seed: a_seed,
                            },
                        });
                    }
                }
                ActionKind::Idle | ActionKind::Crouch { .. } => {}
            }
        }
    }

    // 2. Breakable schematic props (modal glass shatter + analytical shard bounce tinkles) & HUD cues
    for (idx, node) in scene.schematics.iter().enumerate() {
        let s_seed = 40_000u64.wrapping_add((idx as u64).wrapping_mul(131));
        match node {
            SchematicNode::GlassBottle {
                center,
                width,
                height,
                break_event: Some(be),
                ..
            } => {
                let c = Vec2::from_arr(*center);
                let force = be.force.unwrap_or(1.0);
                let count = be.shard_count.unwrap_or(12);
                let b_seed = be.seed.unwrap_or(s_seed);
                if be.break_at <= scene.duration {
                    events.push(SfxEvent {
                        time_s: be.break_at,
                        pan: world_x_to_pan(scene, c.x, be.break_at),
                        gain: 0.76,
                        kind: SfxKind::GlassShatter {
                            shard_count: count,
                            force,
                            seed: b_seed,
                        },
                    });
                }
                // Schedule delicate glass tinkles at the analytical first-bounce of the 5 largest shards
                let poly = build_glass_bottle_polygon(c, *width, *height);
                let impact = resolve_impact_world(&poly, be.impact_point);
                let templates = slice_polygon_into_shards(&poly, impact, count as usize, b_seed);
                let mut bounces: Vec<(f32, f32, f32, u64)> = templates
                    .iter()
                    .map(|tpl| {
                        let (t_hit, x_hit, area) = shard_first_bounce_info(tpl, force, ground_y);
                        (be.break_at + t_hit, x_hit, area, tpl.seed as u64)
                    })
                    .filter(|b| b.0 <= scene.duration)
                    .collect();
                bounces.sort_by(|a, b| b.2.total_cmp(&a.2));
                let max_area = bounces.first().map(|b| b.2.max(1.0)).unwrap_or(1.0);
                for (t_b, x_b, area, sh_seed) in bounces.into_iter().take(5) {
                    events.push(SfxEvent {
                        time_s: t_b,
                        pan: world_x_to_pan(scene, x_b, t_b),
                        gain: 0.24 * (0.55 + 0.45 * (area / max_area)),
                        kind: SfxKind::GlassTinkle {
                            size_norm: (area / max_area).clamp(0.2, 1.0),
                            seed: sh_seed,
                        },
                    });
                }
            }
            SchematicNode::Chamber {
                center,
                width,
                height,
                break_event: Some(be),
                ..
            } => {
                let c = Vec2::from_arr(*center);
                let force = be.force.unwrap_or(1.0);
                let count = be.shard_count.unwrap_or(12);
                let b_seed = be.seed.unwrap_or(s_seed);
                if be.break_at <= scene.duration {
                    events.push(SfxEvent {
                        time_s: be.break_at,
                        pan: world_x_to_pan(scene, c.x, be.break_at),
                        gain: 0.72,
                        kind: SfxKind::GlassShatter {
                            shard_count: count,
                            force,
                            seed: b_seed,
                        },
                    });
                }
                let hw = width * 0.5;
                let hh = height * 0.5;
                let poly = vec![
                    Vec2::new(c.x - hw, c.y - hh),
                    Vec2::new(c.x + hw, c.y - hh),
                    Vec2::new(c.x + hw, c.y + hh),
                    Vec2::new(c.x - hw, c.y + hh),
                ];
                let impact = resolve_impact_world(&poly, be.impact_point);
                let templates = slice_polygon_into_shards(&poly, impact, count as usize, b_seed);
                let mut bounces: Vec<(f32, f32, f32, u64)> = templates
                    .iter()
                    .map(|tpl| {
                        let (t_hit, x_hit, area) = shard_first_bounce_info(tpl, force, ground_y);
                        (be.break_at + t_hit, x_hit, area, tpl.seed as u64)
                    })
                    .filter(|b| b.0 <= scene.duration)
                    .collect();
                bounces.sort_by(|a, b| b.2.total_cmp(&a.2));
                let max_area = bounces.first().map(|b| b.2.max(1.0)).unwrap_or(1.0);
                for (t_b, x_b, area, sh_seed) in bounces.into_iter().take(4) {
                    events.push(SfxEvent {
                        time_s: t_b,
                        pan: world_x_to_pan(scene, x_b, t_b),
                        gain: 0.20 * (0.55 + 0.45 * (area / max_area)),
                        kind: SfxKind::GlassTinkle {
                            size_norm: (area / max_area).clamp(0.2, 1.0),
                            seed: sh_seed,
                        },
                    });
                }
            }
            SchematicNode::MembraneOrb {
                center,
                break_event: Some(be),
                ..
            } => {
                if be.break_at <= scene.duration {
                    events.push(SfxEvent {
                        time_s: be.break_at,
                        pan: world_x_to_pan(scene, center[0], be.break_at),
                        gain: 0.68,
                        kind: SfxKind::OrganicRupture {
                            force: be.force.unwrap_or(1.0),
                            seed: be.seed.unwrap_or(s_seed),
                        },
                    });
                }
            }
            SchematicNode::CalloutBox {
                t_start: Some(ts), ..
            } => {
                if *ts <= scene.duration {
                    events.push(SfxEvent {
                        time_s: *ts,
                        pan: -0.25,
                        gain: 0.16, // ~ -16 dB micro-foley tick
                        kind: SfxKind::HudCalloutTick,
                    });
                }
            }
            SchematicNode::Waveform {
                spike_at, spikes, ..
            } => {
                let mut merged = Vec::with_capacity(spikes.len() + 1);
                if let Some(t0) = *spike_at {
                    merged.push(t0);
                }
                for &ts in spikes {
                    if !merged.iter().any(|&ex| (ex - ts).abs() < 0.02) {
                        merged.push(ts);
                    }
                }
                for t_sp in merged {
                    if t_sp >= 0.0 && t_sp <= scene.duration {
                        events.push(SfxEvent {
                            time_s: t_sp,
                            pan: 0.35,
                            gain: 0.15, // subtle UI blip (-16 dB)
                            kind: SfxKind::HudWaveformBlip,
                        });
                    }
                }
            }
            SchematicNode::Neuron {
                soma,
                axon_end,
                impulse_times,
                impulse_duration,
                ..
            } => {
                let mid_x = (soma[0] + axon_end[0]) * 0.5;
                for (ti, &t0) in impulse_times.iter().enumerate() {
                    if t0 >= 0.0 && t0 <= scene.duration {
                        events.push(SfxEvent {
                            time_s: t0,
                            pan: world_x_to_pan(scene, mid_x, t0),
                            gain: 0.56,
                            kind: SfxKind::NeuronImpulseSnap {
                                duration: (*impulse_duration).clamp(0.18, 1.2),
                                seed: s_seed.wrapping_add(ti as u64 * 29),
                            },
                        });
                    }
                }
            }
            SchematicNode::SynapseReceptor {
                center,
                mode,
                dock_at: Some(da),
                ..
            } => {
                if *da >= 0.0 && *da <= scene.duration {
                    let pan = world_x_to_pan(scene, center[0], *da);
                    events.push(SfxEvent {
                        time_s: *da,
                        pan,
                        gain: 0.42,
                        kind: SfxKind::BioBindPing {
                            seed: s_seed ^ 0xA5A5,
                        },
                    });
                    let follow_t = (*da + 0.08).min(scene.duration);
                    match mode {
                        ReceptorMode::Agonist => events.push(SfxEvent {
                            time_s: follow_t,
                            pan,
                            gain: 0.40,
                            kind: SfxKind::ReceptorIonChime {
                                seed: s_seed ^ 0x1011,
                            },
                        }),
                        ReceptorMode::Antagonist => events.push(SfxEvent {
                            time_s: follow_t,
                            pan,
                            gain: 0.48,
                            kind: SfxKind::ReceptorBlockThud {
                                seed: s_seed ^ 0xB10C,
                            },
                        }),
                    }
                }
            }
            SchematicNode::DnaHelix {
                from,
                to,
                unzip_at: Some(ua),
                unzip_duration,
                ..
            } => {
                if *ua >= 0.0 && *ua <= scene.duration {
                    events.push(SfxEvent {
                        time_s: *ua,
                        pan: world_x_to_pan(scene, (from[0] + to[0]) * 0.5, *ua),
                        gain: 0.42,
                        kind: SfxKind::DnaUnzipSweep {
                            duration: (*unzip_duration).clamp(0.35, 2.2),
                            seed: s_seed ^ 0xDA4A,
                        },
                    });
                }
            }
            SchematicNode::ImpactBurst {
                at,
                t_trigger,
                force,
                seed,
                ..
            } => {
                if *t_trigger >= 0.0 && *t_trigger <= scene.duration {
                    events.push(SfxEvent {
                        time_s: *t_trigger,
                        pan: world_x_to_pan(scene, at[0], *t_trigger),
                        gain: 0.72,
                        kind: SfxKind::AnimeImpactDrop {
                            force: force.clamp(0.5, 2.2),
                            seed: *seed ^ s_seed,
                        },
                    });
                }
            }
            SchematicNode::Lightning {
                from,
                strike_at,
                seed,
                ..
            } => {
                for (li, &ts) in strike_at.iter().enumerate() {
                    if ts >= 0.0 && ts <= scene.duration {
                        events.push(SfxEvent {
                            time_s: ts,
                            pan: world_x_to_pan(scene, from[0], ts),
                            gain: 0.74,
                            kind: SfxKind::ThunderCrack {
                                duration: (scene.duration - ts).clamp(0.8, 3.2),
                                seed: (*seed ^ s_seed).wrapping_add(li as u64 * 53),
                            },
                        });
                    }
                }
            }
            SchematicNode::StormClouds { storminess, seed, .. } => {
                let has_rain = scene
                    .schematics
                    .iter()
                    .any(|n| matches!(n, SchematicNode::Rain { .. }));
                events.push(SfxEvent {
                    time_s: 0.0,
                    pan: 0.0,
                    gain: 0.16,
                    kind: SfxKind::StormWindBed {
                        duration: scene.duration.max(0.25),
                        storminess: storminess.clamp(0.1, 1.0),
                        has_rain,
                        seed: *seed ^ s_seed,
                    },
                });
            }
            SchematicNode::Panel {
                polygon,
                shatter_at,
                shatter_force,
                seed,
                meta,
                ..
            } => {
                let cx = if polygon.is_empty() {
                    scene.width as f32 * 0.5
                } else {
                    polygon.iter().map(|p| p[0]).sum::<f32>() / polygon.len() as f32
                };
                if let Some(tin) = meta.t_in {
                    if tin >= 0.0 && tin <= scene.duration {
                        events.push(SfxEvent {
                            time_s: tin,
                            pan: world_x_to_pan(scene, cx, tin),
                            gain: 0.42,
                            kind: SfxKind::PanelSnap {
                                is_shatter: false,
                                seed: *seed ^ s_seed,
                            },
                        });
                    }
                }
                if let Some(sat) = shatter_at {
                    if *sat >= 0.0 && *sat <= scene.duration {
                        events.push(SfxEvent {
                            time_s: *sat,
                            pan: world_x_to_pan(scene, cx, *sat),
                            gain: 0.72,
                            kind: SfxKind::GlassShatter {
                                shard_count: 14,
                                force: shatter_force.clamp(0.5, 2.5),
                                seed: *seed ^ 0x99,
                            },
                        });
                        events.push(SfxEvent {
                            time_s: *sat,
                            pan: world_x_to_pan(scene, cx, *sat),
                            gain: 0.55,
                            kind: SfxKind::PanelSnap {
                                is_shatter: true,
                                seed: *seed ^ 0xAA,
                            },
                        });
                    }
                }
            }
            SchematicNode::SfxText {
                at, seed, meta, ..
            } => {
                let tin = meta.t_in.unwrap_or(0.0);
                if tin > 0.0 && tin <= scene.duration {
                    events.push(SfxEvent {
                        time_s: tin,
                        pan: world_x_to_pan(scene, at[0], tin),
                        gain: 0.46,
                        kind: SfxKind::PanelSnap {
                            is_shatter: false,
                            seed: *seed ^ s_seed,
                        },
                    });
                }
            }
            SchematicNode::VectorPath {
                at,
                trim_end,
                morph_t,
                ..
            } => {
                let anim_t = trim_end
                    .keys
                    .first()
                    .or_else(|| morph_t.keys.first())
                    .map(|k| k.t);
                if let Some(ts) = anim_t {
                    if ts >= 0.0 && ts <= scene.duration {
                        events.push(SfxEvent {
                            time_s: ts,
                            pan: world_x_to_pan(scene, at[0], ts),
                            gain: 0.30,
                            kind: SfxKind::MorphShimmer {
                                duration: 0.9,
                                seed: s_seed ^ 0x3030,
                            },
                        });
                    }
                }
            }
            SchematicNode::AttractorSwarm { center, meta, .. } => {
                let ts = meta.t_in.unwrap_or(0.0);
                if ts >= 0.0 && ts <= scene.duration {
                    events.push(SfxEvent {
                        time_s: ts,
                        pan: world_x_to_pan(scene, center[0], ts),
                        gain: 0.28,
                        kind: SfxKind::MorphShimmer {
                            duration: 1.4,
                            seed: s_seed ^ 0xA77A,
                        },
                    });
                }
            }
            _ => {}
        }
    }

    // 2b. Standalone Kurokoma impact frames -> sub-bass anime drop
    for (ii, ev) in scene.impact_frames.iter().enumerate() {
        if ev.t >= 0.0 && ev.t <= scene.duration {
            let pan = ev
                .center
                .map(|c| world_x_to_pan(scene, c[0], ev.t))
                .unwrap_or(0.0);
            events.push(SfxEvent {
                time_s: ev.t,
                pan,
                gain: 0.78,
                kind: SfxKind::AnimeImpactDrop {
                    force: 1.3,
                    seed: ev.seed.wrapping_add(ii as u64 * 17),
                },
            });
        }
    }

    // 3. Bio agents (lysis rupture, bind lock-on ping, engulf/degranulate organic pulse)
    for (idx, agent) in scene.bio_agents.iter().enumerate() {
        let b_seed = 70_000u64.wrapping_add(agent.seed).wrapping_add(idx as u64 * 97);
        if let Some(ref be) = agent.break_event {
            if be.break_at <= scene.duration {
                let pan = world_x_to_pan(scene, agent.pos[0], be.break_at);
                let kind = match be.mode {
                    BreakMode::Rupture => SfxKind::OrganicRupture {
                        force: be.force.unwrap_or(1.0),
                        seed: be.seed.unwrap_or(b_seed),
                    },
                    BreakMode::Shatter => SfxKind::GlassShatter {
                        shard_count: be.shard_count.unwrap_or(10),
                        force: be.force.unwrap_or(1.0),
                        seed: be.seed.unwrap_or(b_seed),
                    },
                };
                events.push(SfxEvent {
                    time_s: be.break_at,
                    pan,
                    gain: 0.72,
                    kind,
                });
            }
        }
        for (ai, act) in agent.actions.iter().enumerate() {
            let a_seed = b_seed.wrapping_add((ai as u64).wrapping_mul(43));
            match act {
                BioAction::Bind { t_start, t_end, .. } => {
                    let t_ping = t_start + (t_end - t_start) * 0.45;
                    if t_ping <= scene.duration {
                        events.push(SfxEvent {
                            time_s: t_ping,
                            pan: world_x_to_pan(scene, agent.pos[0], t_ping),
                            gain: 0.34,
                            kind: SfxKind::BioBindPing { seed: a_seed },
                        });
                    }
                }
                BioAction::Engulf { t_start, .. } | BioAction::Degranulate { t_start, .. } => {
                    if *t_start <= scene.duration {
                        events.push(SfxEvent {
                            time_s: *t_start,
                            pan: world_x_to_pan(scene, agent.pos[0], *t_start),
                            gain: 0.36,
                            kind: SfxKind::BioPulse { seed: a_seed },
                        });
                    }
                }
                _ => {}
            }
        }
    }

    events.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));
    events
}

fn render_event(buf: &mut [f32], ev: &SfxEvent) {
    let total_frames = buf.len() / 2;
    let start_f = (ev.time_s.max(0.0) * SR_F).round() as usize;
    if start_f >= total_frames {
        return;
    }
    let (gl, gr) = pan_gains(ev.pan);
    let g = ev.gain;

    match ev.kind {
        SfxKind::FootstepWalk { seed } => {
            let mut rng = Rng::new(seed);
            let mut svf = Svf::new();
            let frames = (0.095 * SR_F) as usize;
            let mut phase = 0.0f32;
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let t = i as f32 / SR_F;
                let freq = 58.0 + 52.0 * (-t * 42.0).exp();
                phase += 2.0 * PI * freq / SR_F;
                let thud = phase.sin() * (-t * 36.0).exp() * (1.0 - (-t * 420.0).exp());
                let (_, bp, _) = svf.tick(rng.signed(), 750.0, 2.2);
                let grit = bp * (-t * 68.0).exp() * 0.25;
                mix_sample(buf, idx, (thud * 0.85 + grit) * g, gl, gr);
            }
        }
        SfxKind::FootstepRun { seed } => {
            let mut rng = Rng::new(seed);
            let mut svf = Svf::new();
            let frames = (0.115 * SR_F) as usize;
            let mut phase = 0.0f32;
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let t = i as f32 / SR_F;
                let freq = 52.0 + 93.0 * (-t * 48.0).exp();
                phase += 2.0 * PI * freq / SR_F;
                let thud = phase.sin() * (-t * 30.0).exp() * (1.0 - (-t * 500.0).exp());
                let (_, bp, _) = svf.tick(rng.signed(), 1600.0, 1.8);
                let grit = bp * (-t * 55.0).exp() * 0.42;
                mix_sample(buf, idx, (thud * 0.92 + grit) * g, gl, gr);
            }
        }
        SfxKind::FlashStepWhoosh {
            duration,
            pan_start,
            pan_end,
            seed,
        } => {
            let mut rng = Rng::new(seed);
            let mut svf = Svf::new();
            let frames = (duration.clamp(0.14, 0.7) * SR_F) as usize;
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let u = i as f32 / frames.max(1) as f32;
                let env = (u * PI).sin().powf(1.35);
                let cutoff = if u < 0.35 {
                    320.0 + (u / 0.35) * 2080.0
                } else {
                    2400.0 - ((u - 0.35) / 0.65) * 1950.0
                };
                let (_, bp, _) = svf.tick(rng.signed(), cutoff, 2.4);
                let p = pan_start + (pan_end - pan_start) * u;
                let (pl, pr) = pan_gains(p);
                mix_sample(buf, idx, bp * env * 1.15 * g, pl, pr);
            }
        }
        SfxKind::SlashWhoosh { seed } => {
            let mut rng = Rng::new(seed);
            let mut svf = Svf::new();
            let frames = (0.24 * SR_F) as usize;
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let u = i as f32 / frames.max(1) as f32;
                let env = (u * PI).sin().powf(1.1);
                let cutoff = 1100.0 + 2100.0 * (1.0 - (u * 1.6 - 0.6).abs()).clamp(0.0, 1.0);
                let (_, bp, hp) = svf.tick(rng.signed(), cutoff, 1.6);
                mix_sample(buf, idx, (bp * 0.75 + hp * 0.25) * env * g, gl, gr);
            }
        }
        SfxKind::SlashMetallicRing { is_clash, seed } => {
            let mut rng = Rng::new(seed);
            let mut svf = Svf::new();
            let dur = if is_clash { 0.72 } else { 0.48 };
            let frames = (dur * SR_F) as usize;
            let base_f = (if is_clash { 680.0 } else { 920.0 }) + rng.signed() * 55.0;
            let mut c1 = 0.0f32;
            let mut m1 = 0.0f32;
            let mut c2 = 0.0f32;
            let mut m2 = 0.0f32;
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let t = i as f32 / SR_F;
                // Crisp initial steel bite
                let (_, _, hp) = svf.tick(rng.signed(), 3200.0, 1.4);
                let click = hp * (-t * 140.0).exp() * 0.65;
                // Inharmonic FM pairs (1 : 2.756 and 1 : 5.404)
                m1 += 2.0 * PI * (base_f * 2.756) / SR_F;
                c1 += 2.0 * PI * base_f / SR_F;
                let fm1 = (c1 + m1.sin() * 2.4 * (-t * 14.0).exp()).sin() * (-t * 8.2).exp();

                m2 += 2.0 * PI * (base_f * 5.404) / SR_F;
                c2 += 2.0 * PI * (base_f * 1.42) / SR_F;
                let fm2 = (c2 + m2.sin() * 1.8 * (-t * 20.0).exp()).sin() * (-t * 11.5).exp();

                let body = (click + fm1 * 0.55 + fm2 * 0.35) * (1.0 - (-t * 900.0).exp());
                if is_clash {
                    // Slight stereo detune shimmer on duel clash
                    let shimmer = (2.0 * PI * (base_f * 2.03) * t).sin() * (-t * 6.5).exp() * 0.25;
                    let off = idx * 2;
                    if off + 1 < buf.len() {
                        buf[off] += (body + shimmer) * g * gl;
                        buf[off + 1] += (body - shimmer * 0.8) * g * gr;
                    }
                } else {
                    mix_sample(buf, idx, body * g, gl, gr);
                }
            }
        }
        SfxKind::GlassShatter {
            shard_count,
            force,
            seed,
        } => {
            let mut rng = Rng::new(seed);
            let mut svf = Svf::new();
            // 1. Crisp >3.2 kHz brittle break transient
            let tr_frames = (0.095 * SR_F) as usize;
            for i in 0..tr_frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let t = i as f32 / SR_F;
                let (_, _, hp) = svf.tick(rng.signed(), 3200.0, 1.3);
                let env = (-t * 62.0).exp() * (1.0 - (-t * 1400.0).exp());
                mix_sample(buf, idx, hp * env * 0.95 * force.clamp(0.7, 1.4) * g, gl, gr);
            }
            // 2. 12-partial inharmonic high-Q modal resonator bank (1.8 kHz .. 7.5 kHz)
            let partials = (shard_count as usize).clamp(10, 14);
            for p in 0..partials {
                let onset_f = start_f + (rng.unit() * 0.018 * SR_F) as usize;
                let freq = 1800.0 + (p as f32 / partials as f32) * 4800.0 + rng.signed() * 480.0;
                let freq = freq.clamp(1800.0, 7500.0);
                let decay = 10.5 + rng.unit() * 14.0;
                let amp = (0.20 + rng.unit() * 0.14) / (partials as f32 * 0.24);
                let dur_f = (0.48 * SR_F) as usize;
                let p_pan = (ev.pan + rng.signed() * 0.35).clamp(-0.92, 0.92);
                let (pl, pr) = pan_gains(p_pan);
                let mut ph = rng.unit() * 2.0 * PI;
                let dph = 2.0 * PI * freq / SR_F;
                for i in 0..dur_f {
                    let idx = onset_f + i;
                    if idx >= total_frames {
                        break;
                    }
                    let t = i as f32 / SR_F;
                    ph += dph;
                    let s = ph.sin() * (-t * decay).exp() * (1.0 - (-t * 1800.0).exp());
                    mix_sample(buf, idx, s * amp * g, pl, pr);
                }
            }
        }
        SfxKind::GlassTinkle { size_norm, seed } => {
            let mut rng = Rng::new(seed);
            let base = 3400.0 + (1.0 - size_norm) * 2600.0 + rng.signed() * 280.0;
            let ratios = [1.0f32, 1.58, 2.13, 2.74];
            let dur_f = (0.26 * SR_F) as usize;
            for (k, &ratio) in ratios.iter().enumerate() {
                let freq = (base * ratio).min(7800.0);
                let decay = 16.0 + k as f32 * 6.5;
                let amp = 0.28 / (k as f32 + 1.0);
                let mut ph = rng.unit() * 2.0 * PI;
                let dph = 2.0 * PI * freq / SR_F;
                for i in 0..dur_f {
                    let idx = start_f + i;
                    if idx >= total_frames {
                        break;
                    }
                    let t = i as f32 / SR_F;
                    ph += dph;
                    let s = ph.sin() * (-t * decay).exp() * (1.0 - (-t * 1600.0).exp());
                    mix_sample(buf, idx, s * amp * g, gl, gr);
                }
            }
        }
        SfxKind::OrganicRupture { force, seed } => {
            let mut rng = Rng::new(seed);
            let mut svf = Svf::new();
            // 1. Wet pitch-dropping resonant LP membrane pop (260 -> 70 Hz)
            let pop_frames = (0.24 * SR_F) as usize;
            let mut ph = 0.0f32;
            for i in 0..pop_frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let t = i as f32 / SR_F;
                let f = 70.0 + 190.0 * (-t * 28.0).exp();
                ph += 2.0 * PI * f / SR_F;
                let pop = ph.sin() * (-t * 17.0).exp() * (1.0 - (-t * 360.0).exp());
                let (lp, _, hp) = svf.tick(rng.signed(), 2200.0 - t * 4200.0, 2.0);
                let fizz = (hp * 0.55 + lp * 0.25) * (-t * 26.0).exp() * 0.42;
                mix_sample(buf, idx, (pop * 0.90 + fizz) * force.clamp(0.7, 1.4) * g, gl, gr);
            }
            // 2. 7 tiny pitch-rising micro-bubbles (500 -> 1400 Hz)
            for b in 0..7u32 {
                let onset_f = start_f + ((0.02 + rng.unit() * 0.16) * SR_F) as usize;
                let b_dur = (0.045 * SR_F) as usize;
                let f0 = 500.0 + rng.unit() * 480.0;
                let f1 = (f0 + 380.0 + rng.unit() * 320.0).min(1550.0);
                let mut bph = 0.0f32;
                for i in 0..b_dur {
                    let idx = onset_f + i;
                    if idx >= total_frames {
                        break;
                    }
                    let u = i as f32 / b_dur.max(1) as f32;
                    let freq = f0 + (f1 - f0) * u * u;
                    bph += 2.0 * PI * freq / SR_F;
                    let env = (u * PI).sin().powf(1.2) * (1.0 - u * 0.4);
                    mix_sample(buf, idx, bph.sin() * env * 0.18 * g, gl, gr);
                }
                let _ = b;
            }
        }
        SfxKind::BioPulse { seed } => {
            let mut rng = Rng::new(seed);
            let det = rng.signed() * 8.0;
            let frames = (0.28 * SR_F) as usize;
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let u = i as f32 / frames.max(1) as f32;
                let t = i as f32 / SR_F;
                let env = (u * PI).sin().powf(1.3);
                let s = (2.0 * PI * (140.0 + det) * t).sin() * 0.65
                    + (2.0 * PI * (210.0 + det * 1.5) * t).sin() * 0.35;
                mix_sample(buf, idx, s * env * g, gl, gr);
            }
        }
        SfxKind::BioBindPing { seed } => {
            let mut rng = Rng::new(seed);
            let f0 = 880.0 + rng.signed() * 25.0;
            let frames = (0.19 * SR_F) as usize;
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let t = i as f32 / SR_F;
                let env = (-t * 24.0).exp() * (1.0 - (-t * 950.0).exp());
                let s = (2.0 * PI * f0 * t).sin() * 0.68
                    + (2.0 * PI * (f0 * 1.5) * t).sin() * 0.32;
                mix_sample(buf, idx, s * env * g, gl, gr);
            }
        }
        SfxKind::LandSlam { force, seed } => {
            let mut rng = Rng::new(seed);
            let mut svf = Svf::new();
            let frames = (0.48 * SR_F) as usize;
            let mut ph = 0.0f32;
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let t = i as f32 / SR_F;
                // Sub-bass pitch sweep 115 -> 36 Hz
                let freq = 36.0 + 79.0 * (-t * 20.0).exp();
                ph += 2.0 * PI * freq / SR_F;
                let sub = ph.sin() * (-t * 7.5).exp() * (1.0 - (-t * 500.0).exp());
                // Damped metallic beam rattle modes
                let modes = (2.0 * PI * 195.0 * t).sin() * 0.16
                    + (2.0 * PI * 312.0 * t).sin() * 0.11
                    + (2.0 * PI * 478.0 * t).sin() * 0.08;
                let rattle = modes * (-t * 14.0).exp();
                let (_, bp, _) = svf.tick(rng.signed(), 520.0, 1.4);
                let debris = bp * (-t * 18.0).exp() * 0.38;
                mix_sample(buf, idx, (sub * 0.90 + rattle + debris) * force * g, gl, gr);
            }
        }
        SfxKind::NeuronImpulseSnap { duration, seed } => {
            let mut rng = Rng::new(seed);
            let mut svf = Svf::new();
            let frames = (duration.clamp(0.18, 1.2) * SR_F) as usize;
            let mut ph = 0.0f32;
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let u = i as f32 / frames.max(1) as f32;
                let t = i as f32 / SR_F;
                // Crisp initial electric bio-snap
                let (_, bp, hp) = svf.tick(rng.signed(), 2800.0 - u * 1200.0, 2.4);
                let snap = hp * (-t * 120.0).exp() * 0.72;
                // Rapid saltatory pulse crackles along axon
                let hop_gate = ((u * 5.0 * PI).sin().abs()).powf(8.0);
                let f = 1350.0 + u * 900.0;
                ph += 2.0 * PI * f / SR_F;
                let zap = (ph.sin() * 0.38 + bp * 0.30) * hop_gate * (1.0 - u * 0.45);
                mix_sample(buf, idx, (snap + zap) * g, gl, gr);
            }
        }
        SfxKind::ReceptorIonChime { seed } => {
            let mut rng = Rng::new(seed);
            let freqs = [1046.5f32, 1318.5, 1568.0, 2093.0];
            for (k, &f) in freqs.iter().enumerate() {
                let onset_f = start_f + (k as f32 * 0.065 * SR_F) as usize;
                let d_frames = (0.38 * SR_F) as usize;
                let det = rng.signed() * 14.0;
                let mut ph = 0.0f32;
                for i in 0..d_frames {
                    let idx = onset_f + i;
                    if idx >= total_frames {
                        break;
                    }
                    let t = i as f32 / SR_F;
                    ph += 2.0 * PI * (f + det) / SR_F;
                    let env = (-t * 9.5).exp() * (1.0 - (-t * 600.0).exp());
                    mix_sample(buf, idx, ph.sin() * env * 0.34 * g, gl, gr);
                }
            }
        }
        SfxKind::ReceptorBlockThud { seed } => {
            let mut rng = Rng::new(seed);
            let mut svf = Svf::new();
            let frames = (0.22 * SR_F) as usize;
            let mut ph = 0.0f32;
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let t = i as f32 / SR_F;
                let f = 92.0 + 75.0 * (-t * 32.0).exp();
                ph += 2.0 * PI * f / SR_F;
                let thud = ph.sin() * (-t * 20.0).exp() * (1.0 - (-t * 480.0).exp());
                let (lp, _, _) = svf.tick(rng.signed(), 420.0, 1.5);
                mix_sample(buf, idx, (thud * 0.85 + lp * (-t * 28.0).exp() * 0.35) * g, gl, gr);
            }
        }
        SfxKind::DnaUnzipSweep { duration, seed } => {
            let mut rng = Rng::new(seed);
            let mut svf = Svf::new();
            let ticks = 14usize;
            let step_s = duration.clamp(0.35, 2.2) / ticks as f32;
            for k in 0..ticks {
                let onset_f = start_f + (k as f32 * step_s * SR_F) as usize;
                let t_frames = (0.042 * SR_F) as usize;
                let u = k as f32 / ticks as f32;
                let f = 1400.0 + u * 2600.0 + rng.signed() * 140.0;
                let mut ph = 0.0f32;
                for i in 0..t_frames {
                    let idx = onset_f + i;
                    if idx >= total_frames {
                        break;
                    }
                    let t = i as f32 / SR_F;
                    ph += 2.0 * PI * f / SR_F;
                    let (_, bp, _) = svf.tick(rng.signed(), f * 1.15, 2.8);
                    let env = (-t * 105.0).exp() * (1.0 - (-t * 2000.0).exp());
                    mix_sample(buf, idx, (ph.sin() * 0.42 + bp * 0.36) * env * g, gl, gr);
                }
            }
        }
        SfxKind::HudCalloutTick => {
            let frames = (0.022 * SR_F) as usize;
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let t = i as f32 / SR_F;
                let env = (-t * 190.0).exp() * (1.0 - (-t * 2400.0).exp());
                let s = (2.0 * PI * 1450.0 * t).sin() * 0.65
                    + (2.0 * PI * 2900.0 * t).sin() * 0.35;
                mix_sample(buf, idx, s * env * g, gl, gr);
            }
        }
        SfxKind::HudWaveformBlip => {
            let frames = (0.036 * SR_F) as usize;
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let t = i as f32 / SR_F;
                let env = (-t * 110.0).exp() * (1.0 - (-t * 2000.0).exp());
                let s = (2.0 * PI * 1760.0 * t).sin();
                mix_sample(buf, idx, s * env * g, gl, gr);
            }
        }
        SfxKind::AnimeImpactDrop { force, seed } => {
            let frames = (0.58 * SR_F) as usize;
            let mut rng = Rng::new(seed);
            let mut ph = 0.0f32;
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let t = i as f32 / SR_F;
                let u = (t / 0.58).clamp(0.0, 1.0);
                // Pitch-swept sub-bass 120 Hz -> 32 Hz + saturated punch + transient click
                let freq = 32.0 + 88.0 * (-t * 14.0).exp();
                ph += 2.0 * PI * freq / SR_F;
                let sub = (ph.sin() * 1.4).tanh();
                let trans = rng.signed() * (-t * 95.0).exp() * 0.55;
                let env = (1.0 - (-t * 500.0).exp()) * (1.0 - u).powf(1.6);
                mix_sample(buf, idx, (sub * 0.78 + trans) * env * g * force.clamp(0.6, 1.5), gl, gr);
            }
        }
        SfxKind::ElementalSlash { element, seed } => {
            let frames = (0.52 * SR_F) as usize;
            let mut rng = Rng::new(seed);
            let mut svf = Svf::new();
            let mut ph = 0.0f32;
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let t = i as f32 / SR_F;
                let u = t / 0.52;
                let n = rng.signed();
                let (cutoff, q, metal_f, metal_mix) = match element {
                    ElementKind::Water => (750.0 + 1800.0 * (u * PI).sin(), 2.4, 2400.0, 0.25),
                    ElementKind::Fire => (380.0 + 620.0 * (-t * 4.0).exp(), 1.1, 1850.0, 0.20),
                    ElementKind::Lightning => (2800.0 + 1600.0 * rng.unit(), 3.2, 3400.0, 0.42),
                    ElementKind::Shadow => (220.0 + 340.0 * (u * PI).sin(), 1.8, 1280.0, 0.28),
                    ElementKind::None => (1200.0, 1.5, 2200.0, 0.30),
                };
                let (_, bp, _) = svf.tick(n, cutoff, q);
                ph += 2.0 * PI * (metal_f + 420.0 * (-t * 18.0).exp()) / SR_F;
                let shing = (ph.sin() * 0.6 + (ph * 2.71).sin() * 0.4) * (-t * 11.0).exp();
                let env = (1.0 - (-t * 180.0).exp()) * (-t * 5.2).exp();
                mix_sample(buf, idx, (bp * 0.85 + shing * metal_mix) * env * g, gl, gr);
            }
        }
        SfxKind::ThunderCrack { duration, seed } => {
            let frames = (duration.clamp(0.8, 3.6) * SR_F) as usize;
            let mut rng = Rng::new(seed);
            let mut lp_l = Svf::new();
            let mut lp_r = Svf::new();
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let t = i as f32 / SR_F;
                let crack = rng.signed() * (-t * 42.0).exp() * 0.85;
                let mod_env = (0.55 + 0.45 * (t * 7.5).sin().abs()) * (-t * 1.15).exp();
                let (rl, _, _) = lp_l.tick(rng.signed(), 145.0 + 260.0 * (-t * 2.5).exp(), 0.8);
                let (rr, _, _) = lp_r.tick(rng.signed(), 132.0 + 240.0 * (-t * 2.2).exp(), 0.8);
                let sl = (crack + rl * mod_env * 0.95) * g;
                let sr = (crack * 0.92 + rr * mod_env * 0.95) * g;
                let off = idx * 2;
                if off + 1 < buf.len() {
                    buf[off] += sl;
                    buf[off + 1] += sr;
                }
            }
        }
        SfxKind::StormWindBed {
            duration,
            storminess,
            has_rain,
            seed,
        } => {
            let frames = (duration.clamp(0.2, 60.0) * SR_F) as usize;
            let mut rng = Rng::new(seed);
            let mut svf_w = Svf::new();
            let mut svf_r = Svf::new();
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let t = i as f32 / SR_F;
                let fade = (t / 0.15).min(1.0).min(((duration - t) / 0.25).max(0.0));
                let gust = 220.0 + 180.0 * (t * 0.7).sin().abs() * storminess;
                let (_, wind, _) = svf_w.tick(rng.signed(), gust, 1.8);
                let rain = if has_rain {
                    let (_, rbp, _) = svf_r.tick(rng.signed(), 2600.0, 0.75);
                    rbp * 0.42
                } else {
                    0.0
                };
                mix_sample(buf, idx, (wind * 0.72 + rain) * fade * g, gl, gr);
            }
        }
        SfxKind::PanelSnap { is_shatter, seed } => {
            let frames = (if is_shatter { 0.22 } else { 0.12 } * SR_F) as usize;
            let mut rng = Rng::new(seed);
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let t = i as f32 / SR_F;
                let thud = (2.0 * PI * (185.0 * (-t * 28.0).exp() + 65.0) * t).sin() * (-t * 36.0).exp();
                let snap = rng.signed() * (-t * (if is_shatter { 55.0 } else { 110.0 })).exp();
                mix_sample(buf, idx, (thud * 0.65 + snap * 0.45) * g, gl, gr);
            }
        }
        SfxKind::MorphShimmer { duration, seed } => {
            let frames = (duration.clamp(0.3, 2.2) * SR_F) as usize;
            let mut rng = Rng::new(seed);
            let mut ph1 = 0.0f32;
            let mut ph2 = 0.0f32;
            for i in 0..frames {
                let idx = start_f + i;
                if idx >= total_frames {
                    break;
                }
                let t = i as f32 / SR_F;
                let u = (t / duration.max(0.1)).clamp(0.0, 1.0);
                let f1 = 523.25 * (1.0 + u * 0.5) + rng.signed() * 1.5;
                let f2 = f1 * 1.498;
                ph1 += 2.0 * PI * f1 / SR_F;
                ph2 += 2.0 * PI * f2 / SR_F;
                let env = (u * PI).sin() * (-t * 1.6).exp();
                mix_sample(buf, idx, (ph1.sin() * 0.55 + ph2.sin() * 0.35) * env * g, gl, gr);
            }
        }
    }
}

/// Synthesizes a deterministic 44.1 kHz stereo 16-bit PCM Foley track for `scene`.
/// Smooth `tanh` soft-clip limiter guarantees zero clipping and finite bounds `[-0.98, 0.98]`.
pub fn synthesize_scene_audio(scene: &Scene, gain_db: f32) -> (Vec<i16>, AudioStats) {
    let events = extract_sfx_events(scene);
    let frames = (scene.duration.max(0.05) * SR_F).ceil().max(1.0) as usize;
    let mut mix = vec![0.0f32; frames * 2];

    for ev in &events {
        render_event(&mut mix, ev);
    }

    let gain_lin = 10.0f32.powf(gain_db / 20.0);
    let mut out = Vec::with_capacity(frames * 2);
    let mut peak = 0.0f32;
    let mut sum_sq = 0.0f64;

    for &raw in &mix {
        let x = if raw.is_finite() { raw * gain_lin } else { 0.0 };
        let limited = (x.tanh() * 0.97).clamp(-0.98, 0.98);
        peak = peak.max(limited.abs());
        sum_sq += (limited as f64) * (limited as f64);
        out.push((limited * 32767.0).round() as i16);
    }

    let rms = (sum_sq / (frames * 2).max(1) as f64).sqrt() as f32;
    let peak_dbfs = if peak > 1e-6 { 20.0 * peak.log10() } else { -120.0 };
    let rms_dbfs = if rms > 1e-6 { 20.0 * rms.log10() } else { -120.0 };

    let stats = AudioStats {
        sample_rate: SAMPLE_RATE,
        frames,
        duration_s: frames as f32 / SR_F,
        event_count: events.len(),
        peak_linear: peak,
        peak_dbfs,
        rms_dbfs,
    };
    (out, stats)
}

/// Encodes 16-bit stereo PCM samples into an in-memory RIFF/WAVE byte buffer.
pub fn write_wav_stereo_16_bytes(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let byte_rate = sample_rate * 2 * 2;
    let block_align = 4u16;
    let mut raw = Vec::with_capacity(44 + data_bytes as usize);
    raw.extend_from_slice(b"RIFF");
    raw.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    raw.extend_from_slice(b"WAVE");
    raw.extend_from_slice(b"fmt ");
    raw.extend_from_slice(&16u32.to_le_bytes());
    raw.extend_from_slice(&1u16.to_le_bytes());
    raw.extend_from_slice(&2u16.to_le_bytes());
    raw.extend_from_slice(&sample_rate.to_le_bytes());
    raw.extend_from_slice(&byte_rate.to_le_bytes());
    raw.extend_from_slice(&block_align.to_le_bytes());
    raw.extend_from_slice(&16u16.to_le_bytes());
    raw.extend_from_slice(b"data");
    raw.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        raw.extend_from_slice(&s.to_le_bytes());
    }
    raw
}

/// Writes a standards-compliant 44-byte RIFF/WAVE 16-bit stereo PCM file.
pub fn write_wav_stereo_16(path: &Path, samples: &[i16], sample_rate: u32) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).ok();
        }
    }
    let raw = write_wav_stereo_16_bytes(samples, sample_rate);
    let mut f =
        File::create(path).map_err(|e| format!("Failed creating WAV '{}': {}", path.display(), e))?;
    f.write_all(&raw)
        .map_err(|e| format!("Failed writing WAV '{}': {}", path.display(), e))?;
    Ok(())
}

/// Pure-Rust RIFF/WAVE loader supporting 16-bit PCM and 32-bit IEEE float (mono or stereo),
/// linearly resampled to `44,100 Hz` interleaved stereo `Vec<f32>` in `[-1.0, 1.0]`.
pub fn read_wav_stereo_44100(path: &Path) -> Result<Vec<f32>, String> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("Failed reading WAV '{}': {}", path.display(), e))?;
    read_wav_bytes_stereo_44100(&bytes)
        .map_err(|e| format!("WAV '{}': {}", path.display(), e))
}

pub fn read_wav_bytes_stereo_44100(bytes: &[u8]) -> Result<Vec<f32>, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a RIFF/WAVE file".to_string());
    }
    let mut pos = 12usize;
    let mut audio_format = 0u16;
    let mut channels = 0u16;
    let mut src_sr = 0u32;
    let mut bits = 0u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let tag = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        pos += 8;
        let end = pos.saturating_add(size).min(bytes.len());
        if tag == b"fmt " && end - pos >= 16 {
            audio_format = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
            channels = u16::from_le_bytes([bytes[pos + 2], bytes[pos + 3]]);
            src_sr = u32::from_le_bytes([
                bytes[pos + 4],
                bytes[pos + 5],
                bytes[pos + 6],
                bytes[pos + 7],
            ]);
            bits = u16::from_le_bytes([bytes[pos + 14], bytes[pos + 15]]);
        } else if tag == b"data" {
            data_slice = Some(&bytes[pos..end]);
        }
        pos = end + (size & 1);
    }

    let data = data_slice.ok_or_else(|| "missing data chunk".to_string())?;
    if channels != 1 && channels != 2 {
        return Err(format!("unsupported channel count {} (expected 1 or 2)", channels));
    }
    if src_sr == 0 {
        return Err("invalid sample rate 0".to_string());
    }
    let bps = (bits / 8) as usize;
    let frame_bytes = bps * channels as usize;
    if frame_bytes == 0 {
        return Err("invalid bits per sample".to_string());
    }
    let src_frames = data.len() / frame_bytes;
    let mut stereo = Vec::with_capacity(src_frames * 2);

    match (audio_format, bits) {
        (1, 16) => {
            for f in 0..src_frames {
                let off = f * frame_bytes;
                let l = i16::from_le_bytes([data[off], data[off + 1]]) as f32 / 32768.0;
                let r = if channels == 2 {
                    i16::from_le_bytes([data[off + 2], data[off + 3]]) as f32 / 32768.0
                } else {
                    l
                };
                stereo.push(l);
                stereo.push(r);
            }
        }
        (3, 32) => {
            for f in 0..src_frames {
                let off = f * frame_bytes;
                let l = f32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]);
                let r = if channels == 2 {
                    f32::from_le_bytes([data[off + 4], data[off + 5], data[off + 6], data[off + 7]])
                } else {
                    l
                };
                stereo.push(if l.is_finite() { l.clamp(-1.0, 1.0) } else { 0.0 });
                stereo.push(if r.is_finite() { r.clamp(-1.0, 1.0) } else { 0.0 });
            }
        }
        _ => {
            return Err(format!(
                "unsupported WAV format tag={} bits={}",
                audio_format, bits
            ));
        }
    }

    if src_sr == SAMPLE_RATE || src_frames <= 1 {
        return Ok(stereo);
    }
    let out_frames = ((src_frames as f64) * (SAMPLE_RATE as f64 / src_sr as f64)).round() as usize;
    let mut resampled = Vec::with_capacity(out_frames * 2);
    let ratio = (src_frames - 1) as f64 / (out_frames.saturating_sub(1).max(1)) as f64;
    for i in 0..out_frames {
        let idx_f = i as f64 * ratio;
        let i0 = (idx_f.floor() as usize).min(src_frames - 1);
        let i1 = (i0 + 1).min(src_frames - 1);
        let frac = (idx_f - i0 as f64) as f32;
        let l = stereo[i0 * 2] + (stereo[i1 * 2] - stereo[i0 * 2]) * frac;
        let r = stereo[i0 * 2 + 1] + (stereo[i1 * 2 + 1] - stereo[i0 * 2 + 1]) * frac;
        resampled.push(l);
        resampled.push(r);
    }
    Ok(resampled)
}

/// Deterministic 3-track stereo mixer (`VO + BGM + SFX`) with automatic BGM sidechain ducking
/// (`attack ~60ms`, `release ~350ms`), seamless looping with `1.0s` crossfade, cosine fade-out,
/// and soft-knee limiting guaranteeing peak `<= 0.955` (`<= -0.4 dBFS`, zero clipping).
#[allow(clippy::too_many_arguments)]
pub fn mix_three_tracks_with_ducking(
    vo: Option<&[f32]>,
    bgm: Option<&[f32]>,
    sfx: Option<&[f32]>,
    duration_s: f32,
    bgm_gain_db: f32,
    bgm_duck_db: f32,
    bgm_fade_out_s: f32,
    sfx_gain_db: f32,
) -> (Vec<i16>, AudioStats) {
    let frames = (duration_s.max(0.05) * SR_F).ceil().max(1.0) as usize;
    let bgm_base_lin = 10.0f32.powf(bgm_gain_db / 20.0);
    let duck_lin = 10.0f32.powf(-bgm_duck_db.abs() / 20.0);
    let sfx_lin = 10.0f32.powf(sfx_gain_db / 20.0);
    let fade_frames = (bgm_fade_out_s.max(0.0) * SR_F).round() as usize;

    // Attack ~60ms, release ~350ms exponential envelope coefficients
    let att_coeff = (-1.0 / (0.060 * SR_F)).exp();
    let rel_coeff = (-1.0 / (0.350 * SR_F)).exp();
    let vo_att = (-1.0 / (0.015 * SR_F)).exp();
    let vo_rel = (-1.0 / (0.140 * SR_F)).exp();
    let speech_thresh = 0.020f32;

    let mut vo_env = 0.0f32;
    let mut duck_gain = 1.0f32;

    let bgm_frames = bgm.map(|b| b.len() / 2).unwrap_or(0);
    let xfade_frames = (SR_F * 1.0) as usize;

    let mut out = Vec::with_capacity(frames * 2);
    let mut peak = 0.0f32;
    let mut sum_sq = 0.0f64;

    for f in 0..frames {
        let (vl, vr) = if let Some(v) = vo {
            let off = f * 2;
            if off + 1 < v.len() {
                (v[off], v[off + 1])
            } else {
                (0.0, 0.0)
            }
        } else {
            (0.0, 0.0)
        };

        // Update VO sidechain detector & smooth BGM ducking gain
        let vo_abs = vl.abs().max(vr.abs());
        let vc = if vo_abs > vo_env { vo_att } else { vo_rel };
        vo_env = vc * vo_env + (1.0 - vc) * vo_abs;
        let target_duck = if vo.is_some() && vo_env > speech_thresh {
            duck_lin
        } else {
            1.0
        };
        let dc = if target_duck < duck_gain {
            att_coeff
        } else {
            rel_coeff
        };
        duck_gain = dc * duck_gain + (1.0 - dc) * target_duck;

        let (bl, br) = if let Some(b) = bgm {
            if bgm_frames > 0 {
                let eff_xf = if bgm_frames > xfade_frames * 2 {
                    xfade_frames
                } else {
                    0
                };
                let period = bgm_frames.saturating_sub(eff_xf).max(1);
                let pos = f % period;
                let mut l = b[pos * 2];
                let mut r = b[pos * 2 + 1];
                if eff_xf > 0 && f >= period && pos < eff_xf {
                    let u = pos as f32 / eff_xf as f32;
                    let fade_in = (u * PI * 0.5).sin();
                    let fade_out = (u * PI * 0.5).cos();
                    let tail_pos = period + pos;
                    if tail_pos < bgm_frames {
                        l = l * fade_in + b[tail_pos * 2] * fade_out;
                        r = r * fade_in + b[tail_pos * 2 + 1] * fade_out;
                    }
                }
                let end_fade = if fade_frames > 0 && f + fade_frames >= frames {
                    let rem = frames.saturating_sub(f) as f32 / fade_frames as f32;
                    (rem.clamp(0.0, 1.0) * PI * 0.5).sin()
                } else {
                    1.0
                };
                let g = bgm_base_lin * duck_gain * end_fade;
                (l * g, r * g)
            } else {
                (0.0, 0.0)
            }
        } else {
            (0.0, 0.0)
        };

        let (sl, sr) = if let Some(s) = sfx {
            let off = f * 2;
            if off + 1 < s.len() {
                (s[off] * sfx_lin, s[off + 1] * sfx_lin)
            } else {
                (0.0, 0.0)
            }
        } else {
            (0.0, 0.0)
        };

        // Soft limiter guaranteeing peak <= 0.955 (<= -0.4 dBFS)
        for raw in [vl + bl + sl, vr + br + sr] {
            let x = if raw.is_finite() { raw } else { 0.0 };
            let lim = if x.abs() > 0.75 {
                x.signum() * (0.75 + 0.205 * ((x.abs() - 0.75) / 0.45).tanh())
            } else {
                x
            }
            .clamp(-0.955, 0.955);
            peak = peak.max(lim.abs());
            sum_sq += (lim as f64) * (lim as f64);
            out.push((lim * 32767.0).round() as i16);
        }
    }

    let rms = (sum_sq / (frames * 2).max(1) as f64).sqrt() as f32;
    let peak_dbfs = if peak > 1e-6 { 20.0 * peak.log10() } else { -120.0 };
    let rms_dbfs = if rms > 1e-6 { 20.0 * rms.log10() } else { -120.0 };
    let stats = AudioStats {
        sample_rate: SAMPLE_RATE,
        frames,
        duration_s: frames as f32 / SR_F,
        event_count: 0,
        peak_linear: peak,
        peak_dbfs,
        rms_dbfs,
    };
    (out, stats)
}

// ============================================================================
// Step 9.2 — Immutable Multi-Band Audio Envelopes for Reactive Bindings & Lip-Sync
// ============================================================================

/// Read-only per-frame audio loudness & 3-band energy envelopes (`Arc`-safe for `rayon`).
#[derive(Debug, Clone, Default)]
pub struct AudioEnvelope {
    pub fps: f32,
    pub rms: Vec<f32>,
    pub low: Vec<f32>,
    pub mid: Vec<f32>,
    pub high: Vec<f32>,
}

/// Optional VO + BGM envelopes precomputed once before rendering.
#[derive(Debug, Clone, Default)]
pub struct AudioEnvelopes {
    pub vo: Option<AudioEnvelope>,
    pub bgm: Option<AudioEnvelope>,
}

impl AudioEnvelope {
    /// Extracts Hann-windowed `rms`, `low` (`<160 Hz`), `mid` (`160..2400 Hz`), and
    /// `high` (`>2400 Hz`) per-frame energies normalized to `[0.0, 1.0]` with a silence floor.
    pub fn from_stereo_pcm(stereo: &[f32], sample_rate: u32, fps: f32) -> Self {
        let fps = fps.max(1.0);
        let sr = sample_rate.max(1) as f32;
        let total_samples = stereo.len() / 2;
        if total_samples == 0 {
            return Self {
                fps,
                ..Default::default()
            };
        }
        let spf = (sr / fps).round().max(1.0) as usize;
        let num_frames = (total_samples + spf - 1) / spf;

        // 3-band SVF filter bank (low < 160 Hz, mid = lp(2400) - lp(160), high = x - lp(2400))
        let mut lp_low = Svf::new();
        let mut lp_mid = Svf::new();
        let mut rms = Vec::with_capacity(num_frames);
        let mut low = Vec::with_capacity(num_frames);
        let mut mid = Vec::with_capacity(num_frames);
        let mut high = Vec::with_capacity(num_frames);

        for fi in 0..num_frames {
            let s0 = fi * spf;
            let s1 = (s0 + spf).min(total_samples);
            let win_len = (s1 - s0).max(1) as f32;
            let mut sum_r = 0.0f64;
            let mut sum_l = 0.0f64;
            let mut sum_m = 0.0f64;
            let mut sum_h = 0.0f64;
            let mut w_sum = 0.0f64;
            for k in s0..s1 {
                let mono = 0.5 * (stereo[k * 2] + stereo[k * 2 + 1]);
                let (l_band, _, _) = lp_low.tick(mono, 160.0, 0.707);
                let (lm_band, _, _) = lp_mid.tick(mono, 2400.0, 0.707);
                let m_band = lm_band - l_band;
                let h_band = mono - lm_band;
                let u = (k - s0) as f32 / win_len;
                let hann = (0.5 - 0.5 * (2.0 * PI * u).cos()) as f64;
                sum_r += (mono as f64) * (mono as f64) * hann;
                sum_l += (l_band as f64) * (l_band as f64) * hann;
                sum_m += (m_band as f64) * (m_band as f64) * hann;
                sum_h += (h_band as f64) * (h_band as f64) * hann;
                w_sum += hann;
            }
            let norm = w_sum.max(1e-6);
            rms.push((sum_r / norm).sqrt() as f32);
            low.push((sum_l / norm).sqrt() as f32);
            mid.push((sum_m / norm).sqrt() as f32);
            high.push((sum_h / norm).sqrt() as f32);
        }

        // Normalize each band by its peak (clamped above silence floor 0.02 so pure silence -> 0.0)
        let peak_rms = rms.iter().copied().fold(0.0f32, f32::max);
        let max_band = peak_rms.max(0.02);
        let scale_vec = |v: &mut Vec<f32>, floor_peak: f32| {
            let p = v.iter().copied().fold(0.0f32, f32::max);
            if p < 0.008 {
                v.fill(0.0);
            } else {
                let denom = floor_peak.max(p * 0.85).max(0.02);
                for x in v.iter_mut() {
                    *x = (*x / denom).clamp(0.0, 1.0);
                }
            }
        };
        scale_vec(&mut rms, max_band);
        scale_vec(&mut low, max_band);
        scale_vec(&mut mid, max_band);
        scale_vec(&mut high, max_band);

        Self {
            fps,
            rms,
            low,
            mid,
            high,
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn sample_raw(&self, band: AudioBand, t: f32) -> f32 {
        let vec = match band {
            AudioBand::Rms => &self.rms,
            AudioBand::Low => &self.low,
            AudioBand::Mid => &self.mid,
            AudioBand::High => &self.high,
        };
        if vec.is_empty() {
            return 0.0;
        }
        let idx = ((t.max(0.0) * self.fps).floor() as usize).min(vec.len() - 1);
        vec[idx]
    }

    /// Causal exponential moving average over recent frames within `smooth_ms`.
    pub fn sample_smoothed(&self, band: AudioBand, t: f32, smooth_ms: f32) -> f32 {
        let vec = match band {
            AudioBand::Rms => &self.rms,
            AudioBand::Low => &self.low,
            AudioBand::Mid => &self.mid,
            AudioBand::High => &self.high,
        };
        if vec.is_empty() {
            return 0.0;
        }
        let cur = ((t.max(0.0) * self.fps).floor() as usize).min(vec.len() - 1);
        if smooth_ms <= 1.0 {
            return vec[cur];
        }
        let win = ((smooth_ms * 0.001 * self.fps).ceil() as usize).clamp(1, 16);
        let start = cur.saturating_sub(win);
        let mut acc = 0.0f32;
        let mut wsum = 0.0f32;
        for (k, i) in (start..=cur).enumerate() {
            let w = (k + 1) as f32;
            acc += vec[i] * w;
            wsum += w;
        }
        (acc / wsum.max(1e-5)).clamp(0.0, 1.0)
    }
}

impl AudioEnvelopes {
    pub fn eval_binding(&self, b: &AudioBinding, t: f32) -> Option<f32> {
        let env = match b.source {
            AudioSourceKind::Vo => self.vo.as_ref()?,
            AudioSourceKind::Bgm => self.bgm.as_ref()?,
        };
        let e = env.sample_smoothed(b.band, t, b.smooth_ms);
        Some(b.min + (b.max - b.min) * e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsl;

    fn test_audio_scene() -> Scene {
        let yaml = r#"
title: "Audio Unit Test"
theme: kurzgesagt_vector
duration: 5.0
environment:
  - kind: glass_bottle
    id: vial
    at: [1100, 768]
    width: 78
    height: 140
  - kind: waveform
    id: wf
    at: [1450, 68]
    size: [360, 108]
    label: "SENSOR"
cast:
  - type: bio
    id: bac
    kind: bacterium
    at: [1400, 520]
    radius: 36
beats:
  - label: "WAIT"
    duration: 0.6
    verbs: []
  - label: "WALK"
    duration: 1.4
    verbs:
      - verb: enter
        actor: hero
        at: [300, 840]
        to: [500, 840]
        height: 260
  - label: "SLASH"
    duration: 1.2
    verbs:
      - verb: slash
        actor: hero
        target: "@vial"
        hitstop_frames: 3
      - verb: shatter_prop
        target: vial
        crack_lead: 0.2
        shard_count: 12
        seed: 77
  - label: "LYSE"
    duration: 1.3
    verbs:
      - verb: lyse
        target: bac
        crack_lead: 0.2
        seed: 55
"#;
        let sheet: dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        dsl::compile_beatsheet(&sheet).unwrap()
    }

    fn window_rms(samples: &[i16], t_center: f32, half_win_s: f32) -> f32 {
        let total_f = samples.len() / 2;
        let f0 = ((t_center - half_win_s).max(0.0) * SR_F) as usize;
        let f1 = (((t_center + half_win_s) * SR_F) as usize).min(total_f);
        if f1 <= f0 {
            return 0.0;
        }
        let mut sq = 0.0f64;
        for f in f0..f1 {
            let l = samples[f * 2] as f64 / 32767.0;
            let r = samples[f * 2 + 1] as f64 / 32767.0;
            sq += l * l + r * r;
        }
        (sq / ((f1 - f0) * 2) as f64).sqrt() as f32
    }

    #[test]
    fn audio_synthesis_is_deterministic_and_zero_clip() {
        let scene = test_audio_scene();
        let (a, sa) = synthesize_scene_audio(&scene, -2.0);
        let (b, sb) = synthesize_scene_audio(&scene, -2.0);
        assert_eq!(a, b, "auto-sfx must be 100% deterministic");
        assert_eq!(sa.event_count, sb.event_count);
        assert!(sa.event_count >= 5);
        assert!(sa.peak_linear.is_finite() && sa.peak_linear <= 0.985);
        assert!(sa.peak_dbfs.is_finite() && sa.rms_dbfs.is_finite());
    }

    #[test]
    fn audio_energy_aligns_with_scheduled_events_and_silent_lead_in() {
        let scene = test_audio_scene();
        let events = extract_sfx_events(&scene);
        let (samples, _) = synthesize_scene_audio(&scene, -2.0);

        // Truly silent lead-in (0.0..0.5s before first walk beat at 0.6s)
        let lead_rms = window_rms(&samples, 0.25, 0.15);
        assert!(lead_rms < 0.002, "expected silent lead-in, got rms={}", lead_rms);

        // Verify energy bursts occur within ±25ms of walk, slash, shatter, and lyse cues
        for kind_check in ["walk", "slash", "shatter", "lyse"] {
            let ev = events
                .iter()
                .find(|e| match (kind_check, &e.kind) {
                    ("walk", SfxKind::FootstepWalk { .. }) => true,
                    ("slash", SfxKind::SlashMetallicRing { .. }) => true,
                    ("shatter", SfxKind::GlassShatter { .. }) => true,
                    ("lyse", SfxKind::OrganicRupture { .. }) => true,
                    _ => false,
                })
                .unwrap_or_else(|| panic!("missing {} event", kind_check));
            let rms = window_rms(&samples, ev.time_s, 0.025);
            assert!(
                rms > 0.015,
                "expected energy burst at {} ({:.3}s), got rms={}",
                kind_check,
                ev.time_s,
                rms
            );
        }
    }

    #[test]
    fn wav_header_and_sample_count_are_valid() {
        let scene = test_audio_scene();
        let (samples, stats) = synthesize_scene_audio(&scene, -4.0);
        let tmp = std::env::temp_dir().join("ink_engine_audio_unit_test.wav");
        write_wav_stereo_16(&tmp, &samples, SAMPLE_RATE).unwrap();
        let bytes = std::fs::read(&tmp).unwrap();
        let _ = std::fs::remove_file(&tmp);

        let expected_frames = (scene.duration * SAMPLE_RATE as f32).ceil() as usize;
        assert_eq!(stats.frames, expected_frames);
        assert_eq!(bytes.len(), 44 + expected_frames * 4);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(&bytes[12..16], b"fmt ");
        assert_eq!(&bytes[36..40], b"data");
        let sr = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
        assert_eq!(sr, SAMPLE_RATE);
    }

    #[test]
    fn neuro_pharma_dna_audio_events_and_energy() {
        let yaml = r#"
title: "Neuro Audio Test"
aspect: shorts
environment:
  - kind: neuron
    id: n1
    soma: [200, 580]
    axon_end: [880, 580]
  - kind: synapse_receptor
    id: r1
    at: [540, 960]
    mode: agonist
  - kind: synapse_receptor
    id: r2
    at: [540, 1140]
    mode: antagonist
  - kind: dna_helix
    id: d1
    from: [220, 1340]
    to: [860, 1340]
beats:
  - label: "FIRE"
    duration: 1.0
    verbs:
      - verb: fire_impulse
        target: n1
  - label: "AGO"
    duration: 1.0
    verbs:
      - verb: dock_ligand
        target: r1
        mode: agonist
  - label: "ANT"
    duration: 1.0
    verbs:
      - verb: dock_ligand
        target: r2
        mode: antagonist
  - label: "DNA"
    duration: 1.2
    verbs:
      - verb: unzip_dna
        target: d1
"#;
        let sheet: dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = dsl::compile_beatsheet(&sheet).unwrap();
        let events = extract_sfx_events(&scene);
        let (samples, stats) = synthesize_scene_audio(&scene, -2.0);
        assert!(stats.peak_linear <= 0.985);
        assert!(events.iter().any(|e| matches!(e.kind, SfxKind::NeuronImpulseSnap { .. })));
        assert!(events.iter().any(|e| matches!(e.kind, SfxKind::ReceptorIonChime { .. })));
        assert!(events.iter().any(|e| matches!(e.kind, SfxKind::ReceptorBlockThud { .. })));
        assert!(events.iter().any(|e| matches!(e.kind, SfxKind::DnaUnzipSweep { .. })));
        for ev in &events {
            let rms = window_rms(&samples, ev.time_s + 0.02, 0.03);
            assert!(rms > 0.004, "expected non-silent cue at {:.3}s ({:?}), got {}", ev.time_s, ev.kind, rms);
        }
    }

    #[test]
    fn wav_roundtrip_pcm16_and_ducking_attenuates_bgm_during_speech() {
        let dur = 4.0f32;
        let frames = (dur * SR_F) as usize;
        // VO: silent [0..1s), 1kHz speech [1..2.5s), silent [2.5..4s)
        let mut vo_f = vec![0.0f32; frames * 2];
        let mut vo_i16 = vec![0i16; frames * 2];
        let mut bgm = vec![0.0f32; frames * 2];
        for f in 0..frames {
            let t = f as f32 / SR_F;
            let vs = if (1.0..2.5).contains(&t) {
                (2.0 * PI * 1000.0 * t).sin() * 0.55
            } else {
                0.0
            };
            let bs = (2.0 * PI * 220.0 * t).sin() * 0.50;
            vo_f[f * 2] = vs;
            vo_f[f * 2 + 1] = vs;
            vo_i16[f * 2] = (vs * 32767.0).round() as i16;
            vo_i16[f * 2 + 1] = (vs * 32767.0).round() as i16;
            bgm[f * 2] = bs;
            bgm[f * 2 + 1] = bs;
        }
        // In-memory WAV roundtrip
        let wav_bytes = write_wav_stereo_16_bytes(&vo_i16, SAMPLE_RATE);
        let decoded = read_wav_bytes_stereo_44100(&wav_bytes).unwrap();
        assert_eq!(decoded.len(), vo_f.len());
        let max_err = decoded
            .iter()
            .zip(vo_f.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(max_err < 1e-3, "WAV PCM16 roundtrip error too high: {}", max_err);

        // Compare unducked BGM-only vs VO-ducked BGM contribution (subtract VO from mix)
        let (mixed, stats) =
            mix_three_tracks_with_ducking(Some(&vo_f), Some(&bgm), None, dur, -6.0, 12.0, 0.0, -6.0);
        assert!(stats.peak_dbfs <= -0.35, "expected zero clipping (<= -0.4 dBFS), got {:.2}", stats.peak_dbfs);

        let bgm_only_rms = |start_s: f32, win_s: f32| -> f32 {
            let i0 = (start_s * SR_F) as usize;
            let len = (win_s * SR_F) as usize;
            let mut sum_sq = 0.0f64;
            for f in i0..(i0 + len).min(frames) {
                let s = (mixed[f * 2] as f32 / 32767.0) - vo_f[f * 2];
                sum_sq += (s as f64) * (s as f64);
            }
            (sum_sq / len.max(1) as f64).sqrt() as f32
        };
        let rms_before = bgm_only_rms(0.3, 0.4);
        let rms_during = bgm_only_rms(1.5, 0.6);
        let rms_after = bgm_only_rms(3.3, 0.5);
        assert!(
            rms_during < rms_before * 0.45,
            "BGM did not duck during speech: before={} during={}",
            rms_before,
            rms_during
        );
        assert!(
            rms_after > rms_during * 1.8,
            "BGM did not recover after speech: during={} after={}",
            rms_during,
            rms_after
        );
    }

    #[test]
    fn audio_envelope_separates_low_mid_high_bands_and_silence_is_zero() {
        let make_sine = |freq_hz: f32, amp: f32, dur_s: f32| -> Vec<f32> {
            let n = (dur_s * SR_F) as usize;
            let mut v = Vec::with_capacity(n * 2);
            for i in 0..n {
                let s = (2.0 * PI * freq_hz * (i as f32 / SR_F)).sin() * amp;
                v.push(s);
                v.push(s);
            }
            v
        };
        let sil = AudioEnvelope::from_stereo_pcm(&vec![0.0; SAMPLE_RATE as usize * 2], SAMPLE_RATE, 30.0);
        assert_eq!(sil.sample_raw(AudioBand::Rms, 0.5), 0.0);
        assert_eq!(sil.sample_raw(AudioBand::Low, 0.5), 0.0);
        assert_eq!(sil.sample_raw(AudioBand::Mid, 0.5), 0.0);
        assert_eq!(sil.sample_raw(AudioBand::High, 0.5), 0.0);

        let e_low = AudioEnvelope::from_stereo_pcm(&make_sine(60.0, 0.7, 0.6), SAMPLE_RATE, 30.0);
        let e_mid = AudioEnvelope::from_stereo_pcm(&make_sine(1000.0, 0.7, 0.6), SAMPLE_RATE, 30.0);
        let e_high = AudioEnvelope::from_stereo_pcm(&make_sine(6000.0, 0.7, 0.6), SAMPLE_RATE, 30.0);

        assert!(
            e_low.sample_raw(AudioBand::Low, 0.35) > e_low.sample_raw(AudioBand::High, 0.35) * 3.0,
            "60 Hz sine must dominate low band"
        );
        assert!(
            e_mid.sample_raw(AudioBand::Mid, 0.35) > e_mid.sample_raw(AudioBand::Low, 0.35) * 2.5,
            "1 kHz sine must dominate mid band"
        );
        assert!(
            e_high.sample_raw(AudioBand::High, 0.35) > e_high.sample_raw(AudioBand::Low, 0.35) * 3.0,
            "6 kHz sine must dominate high band"
        );
    }

    #[test]
    fn anime_manhwa_foley_pack_deterministic_finite_zero_dc() {
        let yaml = r#"
version: 2
title: "Foley Pack Test"
theme: manga_bw
duration: 4.0
environment:
  - { kind: storm_clouds, id: sky, storminess: 0.85 }
  - { kind: rain, id: rain1, intensity: 0.8 }
  - { kind: lightning, id: l1, from: [540, 100], to: [540, 900], strike_at: [0.8] }
  - { kind: panel, id: p1, polygon: [[100,100],[500,100],[500,400],[100,400]], t_in: 0.2, shatter_at: 2.2 }
  - { kind: sfx_text, id: sfx1, at: [400, 300], text: "BOOM", t_in: 1.2 }
  - { kind: attractor_swarm, id: att1, at: [600, 400], attractor: lorenz, count: 16, trail_len: 12, t_in: 0.4 }
cast:
  - { type: actor, id: hero, at: [400, 840], height: 240, has_blade: true }
beats:
  - label: "FIRE SLASH"
    at: 0.5
    duration: 0.8
    verbs:
      - { verb: slash, actor: hero, element: fire, impact_style: bw_invert }
  - label: "BURST"
    at: 1.5
    duration: 0.8
    verbs:
      - { verb: impact_burst, at: [600, 820], style: both, force: 1.2, count: 12 }
"#;
        let sheet: dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = dsl::compile_beatsheet(&sheet).unwrap();
        let events = extract_sfx_events(&scene);
        assert!(events.iter().any(|e| matches!(e.kind, SfxKind::AnimeImpactDrop { .. })));
        assert!(events.iter().any(|e| matches!(e.kind, SfxKind::ElementalSlash { .. })));
        assert!(events.iter().any(|e| matches!(e.kind, SfxKind::ThunderCrack { .. })));
        assert!(events.iter().any(|e| matches!(e.kind, SfxKind::StormWindBed { .. })));
        assert!(events.iter().any(|e| matches!(e.kind, SfxKind::PanelSnap { .. })));
        assert!(events.iter().any(|e| matches!(e.kind, SfxKind::MorphShimmer { .. })));

        let (a, stats) = synthesize_scene_audio(&scene, -2.0);
        let (b, _) = synthesize_scene_audio(&scene, -2.0);
        assert_eq!(a, b, "audio synthesis must be bit-identical");
        assert!(stats.peak_linear <= 0.985);
        let mean: f64 = a.iter().map(|&v| v as f64 / 32768.0).sum::<f64>() / a.len().max(1) as f64;
        assert!(mean.abs() < 0.01, "DC offset too high: {}", mean);
    }
}
