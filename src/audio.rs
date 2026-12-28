//! Pure-Rust deterministic procedural synth audio & auto-foley generator (`44,100 Hz` stereo 16-bit PCM).
//! Zero external audio/DSP crates; every cue is derived purely from the compiled `Scene` timeline.

use crate::fracture::{build_glass_bottle_polygon, resolve_impact_world, shard_first_bounce_info, slice_polygon_into_shards};
use crate::physics::{
    evaluate_camera, locomotion_inv_progress, locomotion_stride_len, resolve_gait, ResolvedGait,
    Vec2,
};
use crate::schema::{ActionKind, BioAction, BreakMode, ReceptorMode, Scene, SchematicNode};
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
                    hitstop_frames, ..
                } => {
                    let t_whoosh = act.t_start + dur * 0.14 + prior_hitstop_sec;
                    if t_whoosh <= scene.duration {
                        events.push(SfxEvent {
                            time_s: t_whoosh,
                            pan: world_x_to_pan(scene, anchor_pos.x, t_whoosh),
                            gain: 0.56,
                            kind: SfxKind::SlashWhoosh { seed: a_seed },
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
            _ => {}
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

/// Writes a standards-compliant 44-byte RIFF/WAVE 16-bit stereo PCM file.
pub fn write_wav_stereo_16(path: &Path, samples: &[i16], sample_rate: u32) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).ok();
        }
    }
    let data_bytes = (samples.len() * 2) as u32;
    let byte_rate = sample_rate * 2 * 2;
    let block_align = 4u16;
    let mut f =
        File::create(path).map_err(|e| format!("Failed creating WAV '{}': {}", path.display(), e))?;
    f.write_all(b"RIFF")
        .and_then(|_| f.write_all(&(36 + data_bytes).to_le_bytes()))
        .and_then(|_| f.write_all(b"WAVE"))
        .and_then(|_| f.write_all(b"fmt "))
        .and_then(|_| f.write_all(&16u32.to_le_bytes()))
        .and_then(|_| f.write_all(&1u16.to_le_bytes())) // PCM
        .and_then(|_| f.write_all(&2u16.to_le_bytes())) // stereo
        .and_then(|_| f.write_all(&sample_rate.to_le_bytes()))
        .and_then(|_| f.write_all(&byte_rate.to_le_bytes()))
        .and_then(|_| f.write_all(&block_align.to_le_bytes()))
        .and_then(|_| f.write_all(&16u16.to_le_bytes())) // bits per sample
        .and_then(|_| f.write_all(b"data"))
        .and_then(|_| f.write_all(&data_bytes.to_le_bytes()))
        .map_err(|e| format!("Failed writing WAV header '{}': {}", path.display(), e))?;

    let mut raw = Vec::with_capacity(samples.len() * 2);
    for &s in samples {
        raw.extend_from_slice(&s.to_le_bytes());
    }
    f.write_all(&raw)
        .map_err(|e| format!("Failed writing WAV PCM '{}': {}", path.display(), e))?;
    Ok(())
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
}
