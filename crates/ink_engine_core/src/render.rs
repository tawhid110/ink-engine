use crate::assets::{self, AssetCache};
use crate::backdrop;
use crate::bio;
use crate::character;
use crate::fracture;
use crate::ink::{
    apply_impact_flash, build_rim_shadow_poly, draw_shaded_polygon,
    draw_shaded_polygon_with_path, draw_speed_lines, draw_theme_stroke, BackdropCache,
    GlowScratch, ThemeConfig,
};
use crate::manhwa;
use crate::particles::{self, ParticleBakeCache};
use crate::physics::{
    eval_easing, eval_kinematic_state_pub, evaluate_actor_pose, evaluate_camera, CameraState,
    FrameTiming, ResolvedGait, TimelineClock, Vec2,
};
use crate::postfx::PostFxScratch;
use crate::schema::{BlendMode2D, Easing, LayerMeta, Scene, SchematicNode, Theme};
use crate::subtitles::{draw_subtitles, SubtitleTrack};
use crate::text::{FontStyle, TextRenderer};
use crate::transition;
use crate::vector::{self, VectorPathCache};
use crate::vfx;
use crate::weather;
#[cfg(feature = "parallel")]
use rayon::prelude::*;
use std::f32::consts::PI;
use std::sync::Arc;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Rect,
    Stroke, Transform,
};

/// Precomputed per-shot immutable assets for zero-overhead multi-scene cuts & transitions.
pub struct PreparedShot {
    pub shot_scene: Scene,
    pub clock: TimelineClock,
    pub theme: Theme,
    pub backdrop: Arc<BackdropCache>,
    pub particle_bakes: Arc<ParticleBakeCache>,
    pub vector_paths: Arc<VectorPathCache>,
    pub rig_bakes: Arc<crate::rig::RigBakeCache>,
    pub t_start: f32,
    pub t_end: f32,
    pub transition_in: crate::schema::TransitionSpec,
}

impl PreparedShot {
    pub fn build_all(
        scene: &Scene,
        out_w: u32,
        out_h: u32,
        theme_override: Option<Theme>,
    ) -> Arc<Vec<PreparedShot>> {
        if scene.scenes.is_empty() {
            return Arc::new(Vec::new());
        }
        let mut out = Vec::with_capacity(scene.scenes.len());
        for shot in &scene.scenes {
            let local = shot.as_local_scene(scene);
            let theme = theme_override.unwrap_or(local.theme);
            let cfg = ThemeConfig::for_theme(theme);
            let preset = local.resolved_depth_preset(theme);
            let backdrop = Arc::new(BackdropCache::new_with_depth(out_w, out_h, &cfg, preset));
            let particle_bakes = Arc::new(ParticleBakeCache::prebake_for_scene(&local));
            let vector_paths = Arc::new(VectorPathCache::preparse_for_scene(&local));
            let rig_bakes = Arc::new(crate::rig::RigBakeCache::prebake_for_scene(&local));
            let clock = TimelineClock::build(&local);
            out.push(PreparedShot {
                shot_scene: local,
                clock,
                theme,
                backdrop,
                particle_bakes,
                vector_paths,
                rig_bakes,
                t_start: shot.t_start,
                t_end: shot.t_end,
                transition_in: shot.transition_in.clone(),
            });
        }
        Arc::new(out)
    }
}

/// Shared per-worker scratch buffers for multi-core `rayon` frame rendering.
/// Reuses one `Arc<BackdropCache>` across all threads and allocates zero per-thread `Pixmap`s.
pub struct WorkerScratch {
    pub cfg: ThemeConfig,
    pub backdrop: Arc<BackdropCache>,
    pub assets: Arc<AssetCache>,
    pub particle_bakes: Arc<ParticleBakeCache>,
    pub vector_paths: Arc<VectorPathCache>,
    pub rig_bakes: Arc<crate::rig::RigBakeCache>,
    pub audio_envelopes: Arc<crate::audio::AudioEnvelopes>,
    pub prepared_shots: Arc<Vec<PreparedShot>>,
    pub hatch_mask: Mask,
    pub glow: Option<GlowScratch>,
    pub postfx: Option<PostFxScratch>,
    pub layer_scratch: Option<Pixmap>,
    pub sprite_scratch: Option<Pixmap>,
    pub panel_scratch: Option<Pixmap>,
    pub shot_scratch_a: Option<Pixmap>,
    pub shot_scratch_b: Option<Pixmap>,
    pub shadow_cache: std::collections::HashMap<(String, String, u32), (Pixmap, u32)>,
    pub text: TextRenderer,
}

impl WorkerScratch {
    pub fn new_with_shots(
        out_w: u32,
        out_h: u32,
        theme: Theme,
        backdrop: Arc<BackdropCache>,
        assets: Arc<AssetCache>,
        particle_bakes: Arc<ParticleBakeCache>,
        vector_paths: Arc<VectorPathCache>,
        rig_bakes: Arc<crate::rig::RigBakeCache>,
        prepared_shots: Arc<Vec<PreparedShot>>,
    ) -> Self {
        let cfg = ThemeConfig::for_theme(theme);
        let hatch_mask = Mask::new(out_w, out_h).expect("valid hatch mask resolution");
        let any_shot_glow = prepared_shots
            .iter()
            .any(|s| ThemeConfig::for_theme(s.theme).glow_gain.is_some());
        let glow = if cfg.glow_gain.is_some() || any_shot_glow {
            Some(GlowScratch::new((out_w / 2).max(1), (out_h / 2).max(1)))
        } else {
            None
        };
        let text = TextRenderer::new();
        Self {
            cfg,
            backdrop,
            assets,
            particle_bakes,
            vector_paths,
            rig_bakes,
            audio_envelopes: Arc::new(crate::audio::AudioEnvelopes::default()),
            prepared_shots,
            hatch_mask,
            glow,
            postfx: None,
            layer_scratch: None,
            sprite_scratch: None,
            panel_scratch: None,
            shot_scratch_a: None,
            shot_scratch_b: None,
            shadow_cache: std::collections::HashMap::new(),
            text,
        }
    }

    fn apply_shot_context(&mut self, shot: &PreparedShot, out_w: u32, out_h: u32) {
        self.cfg = ThemeConfig::for_theme(shot.theme);
        self.backdrop = Arc::clone(&shot.backdrop);
        self.particle_bakes = Arc::clone(&shot.particle_bakes);
        self.vector_paths = Arc::clone(&shot.vector_paths);
        self.rig_bakes = Arc::clone(&shot.rig_bakes);
        if self.cfg.glow_gain.is_some() && self.glow.is_none() {
            self.glow = Some(GlowScratch::new((out_w / 2).max(1), (out_h / 2).max(1)));
        }
    }
}

/// Evaluates an entity's optional `TransformTrack` (`pos`, `scale`, `rot_deg`) around `origin`.
fn entity_local_transform(meta: &LayerMeta, origin: [f32; 2], t: f32) -> Transform {
    if !meta.keyframes.has_spatial_transform() {
        return Transform::identity();
    }
    let pos = meta.keyframes.pos.eval(t, origin);
    let scale = meta.keyframes.scale.eval(t, [1.0, 1.0]);
    let rot_deg = meta.keyframes.rot_deg.eval(t, 0.0);
    let dx = pos[0] - origin[0];
    let dy = pos[1] - origin[1];
    if dx.abs() < 1e-4
        && dy.abs() < 1e-4
        && (scale[0] - 1.0).abs() < 1e-4
        && (scale[1] - 1.0).abs() < 1e-4
        && rot_deg.abs() < 1e-4
    {
        return Transform::identity();
    }
    Transform::from_translate(pos[0], pos[1])
        .pre_rotate(rot_deg)
        .pre_scale(scale[0], scale[1])
        .pre_translate(-origin[0], -origin[1])
}

/// Composites a single draw item directly (fast path) or through a reusable offscreen scratch
/// `Pixmap` when `blend_mode != Normal` or `alpha < 0.999`.
fn draw_with_layer_meta<F>(
    pixmap: &mut Pixmap,
    scratch: &mut WorkerScratch,
    alpha: f32,
    blend_mode: BlendMode2D,
    draw_fn: F,
) where
    F: FnOnce(&mut Pixmap, &mut WorkerScratch, bool),
{
    draw_with_layer_fx(pixmap, scratch, alpha, blend_mode, None, 0.0, 1.0, draw_fn);
}

fn draw_with_layer_fx<F>(
    pixmap: &mut Pixmap,
    scratch: &mut WorkerScratch,
    alpha: f32,
    blend_mode: BlendMode2D,
    lighting: Option<&crate::schema::LightingSpec>,
    dof_blur_px: f32,
    res_scale: f32,
    draw_fn: F,
) where
    F: FnOnce(&mut Pixmap, &mut WorkerScratch, bool),
{
    let apply_light = lighting.is_some_and(|l| l.enabled);
    let apply_dof = dof_blur_px >= 0.75;
    if !apply_light && !apply_dof && blend_mode == BlendMode2D::Normal && alpha >= 0.999 {
        draw_fn(pixmap, scratch, true);
        return;
    }
    let w = pixmap.width();
    let h = pixmap.height();
    let mut layer_pix = match scratch.layer_scratch.take() {
        Some(p) if p.width() == w && p.height() == h => p,
        _ => Pixmap::new(w, h).expect("valid layer scratch pixmap dims"),
    };
    layer_pix.data_mut().fill(0);
    draw_fn(&mut layer_pix, scratch, alpha > 0.5);
    if let Some(lspec) = lighting.filter(|l| l.enabled) {
        let mut pf = scratch.postfx.take();
        crate::lighting::apply_layer_cel_lighting(&mut layer_pix, pf.as_mut(), lspec, res_scale);
        scratch.postfx = pf;
    }
    if apply_dof {
        crate::postfx::blur_premul_pixmap(&mut layer_pix, dof_blur_px);
    }
    let paint = PixmapPaint {
        opacity: alpha.clamp(0.0, 1.0),
        blend_mode: blend_mode.to_skia(),
        quality: tiny_skia::FilterQuality::Nearest,
    };
    pixmap.draw_pixmap(0, 0, layer_pix.as_ref(), &paint, Transform::identity(), None);
    scratch.layer_scratch = Some(layer_pix);
}

#[derive(Clone, Copy)]
enum WorldDrawKind {
    Schematic(usize),
    GroundShockwaves,
    BioAgent(usize),
    Actor(usize),
}

#[derive(Clone, Copy)]
struct WorldDrawItem {
    z_index: i32,
    stage: u8,
    order: usize,
    kind: WorldDrawKind,
}

/// Reusable per-session render scratch buffers (eliminates per-frame backdrop, mask, glow & pixmap churn).
pub struct RenderContext {
    pub scratch: WorkerScratch,
    pub pixmap: Pixmap,
}

impl RenderContext {
    pub fn new(scene: &Scene, out_w: u32, out_h: u32, theme_override: Option<Theme>) -> Self {
        let assets = Arc::new(AssetCache::preload_for_scene(scene).unwrap_or_else(|e| {
            eprintln!("Warning: sprite preload failed: {}", e);
            AssetCache::new()
        }));
        Self::new_with_assets(scene, out_w, out_h, theme_override, assets)
    }

    pub fn new_with_assets(
        scene: &Scene,
        out_w: u32,
        out_h: u32,
        theme_override: Option<Theme>,
        assets: Arc<AssetCache>,
    ) -> Self {
        let theme = theme_override.unwrap_or(scene.theme);
        let cfg = ThemeConfig::for_theme(theme);
        let preset = scene.resolved_depth_preset(theme);
        let backdrop = Arc::new(BackdropCache::new_with_depth(out_w, out_h, &cfg, preset));
        let particle_bakes = Arc::new(ParticleBakeCache::prebake_for_scene(scene));
        let vector_paths = Arc::new(VectorPathCache::preparse_for_scene(scene));
        let rig_bakes = Arc::new(crate::rig::RigBakeCache::prebake_for_scene(scene));
        let prepared_shots = PreparedShot::build_all(scene, out_w, out_h, theme_override);
        let scratch = WorkerScratch::new_with_shots(
            out_w,
            out_h,
            theme,
            backdrop,
            assets,
            particle_bakes,
            vector_paths,
            rig_bakes,
            prepared_shots,
        );
        let pixmap = Pixmap::new(out_w, out_h).expect("valid output resolution");
        Self { scratch, pixmap }
    }
}

fn is_hud_widget(node: &SchematicNode) -> bool {
    matches!(
        node,
        SchematicNode::CalloutBox { .. }
            | SchematicNode::Waveform { .. }
            | SchematicNode::Bracket { .. }
            | SchematicNode::CutawayLens { .. }
    )
}

#[allow(dead_code)]
pub fn render_frame_into(
    ctx: &mut RenderContext,
    scene: &Scene,
    clock: &TimelineClock,
    frame: u32,
) {
    render_frame_into_pixmap(
        &mut ctx.pixmap,
        &mut ctx.scratch,
        scene,
        clock,
        frame,
        None,
    );
}

pub fn render_frame_into_with_subtitles(
    ctx: &mut RenderContext,
    scene: &Scene,
    clock: &TimelineClock,
    frame: u32,
    subtitles: Option<&SubtitleTrack>,
) {
    render_frame_into_pixmap(
        &mut ctx.pixmap,
        &mut ctx.scratch,
        scene,
        clock,
        frame,
        subtitles,
    );
}

pub fn render_frame_into_pixmap(
    pixmap: &mut Pixmap,
    scratch: &mut WorkerScratch,
    scene: &Scene,
    clock: &TimelineClock,
    frame: u32,
    subtitles: Option<&SubtitleTrack>,
) {
    if !scratch.prepared_shots.is_empty() {
        let out_w = pixmap.width();
        let out_h = pixmap.height();
        let fps = scene.fps.max(1) as f32;
        let global_t = (frame as f32 / fps).clamp(0.0, scene.duration);
        let shots = Arc::clone(&scratch.prepared_shots);

        // Save base theme/backdrop/bakes so repeated calls stay completely deterministic.
        let prev_cfg = scratch.cfg.clone();
        let prev_backdrop = Arc::clone(&scratch.backdrop);
        let prev_bakes = Arc::clone(&scratch.particle_bakes);
        let prev_vectors = Arc::clone(&scratch.vector_paths);
        let prev_rigs = Arc::clone(&scratch.rig_bakes);

        // Check if global_t falls inside any transition window between shot[i-1] and shot[i].
        let mut active_transition: Option<(usize, f32)> = None;
        for i in 1..shots.len() {
            let d = shots[i].transition_in.duration();
            if d <= 1e-4 {
                continue;
            }
            let cut_t = shots[i].t_start;
            let win_start = cut_t - d * 0.5;
            let win_end = cut_t + d * 0.5;
            if global_t > win_start && global_t < win_end {
                let p = ((global_t - win_start) / d).clamp(0.0, 1.0);
                active_transition = Some((i, p));
                break;
            }
        }

        if let Some((idx, p)) = active_transition {
            let shot_a = &shots[idx - 1];
            let shot_b = &shots[idx];
            let local_a_t = (global_t - shot_a.t_start).clamp(0.0, shot_a.shot_scene.duration);
            let local_b_t = (global_t - shot_b.t_start).clamp(0.0, shot_b.shot_scene.duration);
            let fa = (local_a_t * fps).round() as u32;
            let fb = (local_b_t * fps).round() as u32;

            let mut buf_a = match scratch.shot_scratch_a.take() {
                Some(pm) if pm.width() == out_w && pm.height() == out_h => pm,
                _ => Pixmap::new(out_w, out_h).expect("valid shot scratch A dims"),
            };
            let mut buf_b = match scratch.shot_scratch_b.take() {
                Some(pm) if pm.width() == out_w && pm.height() == out_h => pm,
                _ => Pixmap::new(out_w, out_h).expect("valid shot scratch B dims"),
            };

            scratch.apply_shot_context(shot_a, out_w, out_h);
            render_single_scene_into_pixmap(
                &mut buf_a,
                scratch,
                &shot_a.shot_scene,
                &shot_a.clock,
                fa,
                None,
            );

            scratch.apply_shot_context(shot_b, out_w, out_h);
            render_single_scene_into_pixmap(
                &mut buf_b,
                scratch,
                &shot_b.shot_scene,
                &shot_b.clock,
                fb,
                None,
            );

            transition::composite(&buf_a, &buf_b, pixmap, p, &shot_b.transition_in);
            scratch.shot_scratch_a = Some(buf_a);
            scratch.shot_scratch_b = Some(buf_b);

            if let Some(track) = subtitles {
                draw_subtitles(pixmap, &mut scratch.text, track, global_t, &prev_cfg);
            }
        } else {
            // Outside transition windows: render only the active shot (zero overhead!).
            let mut active_idx = shots.len() - 1;
            for (i, sh) in shots.iter().enumerate() {
                if global_t < sh.t_end || i + 1 == shots.len() {
                    active_idx = i;
                    break;
                }
            }
            let shot = &shots[active_idx];
            let local_t = (global_t - shot.t_start).clamp(0.0, shot.shot_scene.duration);
            let local_f = (local_t * fps).round() as u32;
            scratch.apply_shot_context(shot, out_w, out_h);
            render_single_scene_into_pixmap(
                pixmap,
                scratch,
                &shot.shot_scene,
                &shot.clock,
                local_f,
                None,
            );
            if let Some(track) = subtitles {
                draw_subtitles(pixmap, &mut scratch.text, track, global_t, &scratch.cfg);
            }
        }

        scratch.cfg = prev_cfg;
        scratch.backdrop = prev_backdrop;
        scratch.particle_bakes = prev_bakes;
        scratch.vector_paths = prev_vectors;
        scratch.rig_bakes = prev_rigs;
        return;
    }

    render_single_scene_into_pixmap(pixmap, scratch, scene, clock, frame, subtitles);
}

fn render_single_scene_into_pixmap(
    pixmap: &mut Pixmap,
    scratch: &mut WorkerScratch,
    scene: &Scene,
    clock: &TimelineClock,
    frame: u32,
    subtitles: Option<&SubtitleTrack>,
) {
    let out_w = pixmap.width();
    let out_h = pixmap.height();
    let cfg = &scratch.cfg;
    let theme = cfg.theme;
    let timing = clock.at_frame(frame);
    let boil_step = (timing.real_time * 12.0).floor() as u32; // 12 FPS ("on twos") hand-drawn line boil

    // Camera transform mapping scene world coordinates -> output pixels
    let mut cam = evaluate_camera(scene, timing.real_time, frame, timing.in_hitstop);
    let mut audio_bloom_override: Option<f32> = None;
    for ab in &scene.audio_bindings {
        let Some(val) = scratch.audio_envelopes.eval_binding(ab, timing.real_time) else {
            continue;
        };
        if ab.target == "camera" {
            match ab.prop {
                crate::schema::AudioReactiveProp::CameraZoom => {
                    cam.zoom = (cam.zoom * val).clamp(0.1, 10.0);
                }
                crate::schema::AudioReactiveProp::CameraShake => {
                    let sx = crate::noise::fbm_1d(timing.real_time * 18.0, 2, 0x92A1) * val;
                    let sy = crate::noise::fbm_1d(timing.real_time * 18.0 + 13.7, 2, 0x92A2) * val;
                    cam.shake_offset = Vec2::new(cam.shake_offset.x + sx, cam.shake_offset.y + sy);
                }
                _ => {}
            }
        } else if ab.target == "postfx" && ab.prop == crate::schema::AudioReactiveProp::BloomIntensity {
            audio_bloom_override = Some(val.max(0.0));
        }
    }
    let shared_audio_eval = Arc::clone(&scratch.audio_envelopes);
    let audio_entity_prop = |eid: &str, prop: crate::schema::AudioReactiveProp| -> Option<f32> {
        let mut hit = None;
        for ab in &scene.audio_bindings {
            if ab.target == eid && ab.prop == prop {
                if let Some(v) = shared_audio_eval.eval_binding(ab, timing.real_time) {
                    hit = Some(v);
                }
            }
        }
        hit
    };
    let res_scale_x = out_w as f32 / scene.width as f32;
    let res_scale_y = out_h as f32 / scene.height as f32;
    let res_scale = res_scale_x.min(res_scale_y);

    // 1. Blit cached static backdrop + horizontally seamless 0.35x far parallax layer
    scratch.backdrop.apply_to_with_camera(
        pixmap,
        cam,
        scene.width as f32,
        scene.height as f32,
        res_scale,
    );

    // 2. Clear reusable half-res glow buffer (Blueprint / Kurzgesagt)
    if let Some(ref mut g) = scratch.glow {
        g.clear();
    }

    let scene_h_f = scene.height as f32;
    let cam_xform_for_z = |layer_z: f32| -> Transform {
        let p_scale = crate::physics::perspective_layer_scale(&cam, layer_z, scene_h_f);
        let mut xf = Transform::from_translate(
            out_w as f32 * 0.5 + cam.shake_offset.x * res_scale * p_scale,
            out_h as f32 * 0.5 + cam.shake_offset.y * res_scale * p_scale,
        );
        let total_roll = cam.roll_rad.to_degrees() + cam.tilt_deg;
        if total_roll.abs() > 1e-5 {
            xf = xf.pre_rotate(total_roll);
        }
        xf.pre_scale(cam.zoom * res_scale * p_scale, cam.zoom * res_scale * p_scale)
            .pre_translate(-cam.target.x, -cam.target.y)
    };
    let cam_xform = cam_xform_for_z(0.0);
    let glow_xform = Transform::from_scale(0.5, 0.5).pre_concat(cam_xform);

    // 2a. Resolve active Kurokoma impact / post-impact chromatic decay window (Step 7.4)
    let active_kurokoma = crate::sakuga::resolve_active_impact_frame(
        scene, clock, frame, cam_xform, out_w, out_h,
    );
    let kurokoma_ca_active = matches!(
        active_kurokoma,
        Some(crate::sakuga::ActiveImpactFrame::ChromaticDecay { .. })
    );

    // 2b. Lazily initialize & clear multi-pass HDR bloom emissive buffer when active
    let bloom_intensity = audio_bloom_override
        .unwrap_or_else(|| scene.postfx.effective_bloom_intensity(timing.real_time));
    let has_sakuga_emissive = scene.actors.iter().any(|a| {
        a.meta.effective_alpha(timing.real_time) > 1e-4
            && a.actions.iter().any(|act| {
                matches!(
                    act.kind,
                    crate::schema::ActionKind::Slash { element, .. }
                        if element != crate::schema::ElementKind::None
                )
            })
    });
    let has_rig_emissive = scene.schematics.iter().any(|n| {
        matches!(
            n,
            SchematicNode::BoneRig { verlet_chains, face_rig, .. }
                if verlet_chains.iter().any(|c| c.emissive_rim) || face_rig.is_some()
        )
    });
    let has_audio_emissive = scene.audio_bindings.iter().any(|ab| {
        ab.prop == crate::schema::AudioReactiveProp::Emissive
            || ab.prop == crate::schema::AudioReactiveProp::BloomIntensity
    });
    let has_emissive = has_sakuga_emissive
        || has_rig_emissive
        || has_audio_emissive
        || scene
            .schematics
            .iter()
            .any(|n| n.meta().effective_emissive(timing.real_time) > 1e-3)
        || scene
            .actors
            .iter()
            .any(|a| a.meta.effective_emissive(timing.real_time) > 1e-3)
        || scene
            .bio_agents
            .iter()
            .any(|b| b.meta.effective_emissive(timing.real_time) > 1e-3);
    let bloom_active = bloom_intensity > 1e-4 && (scene.postfx.bloom.enabled || has_emissive);
    let cinema_active = scene.postfx.has_cinema_fx(timing.real_time);
    if bloom_active || cinema_active || kurokoma_ca_active {
        let pf = match &mut scratch.postfx {
            Some(p) if p.matches_size(out_w, out_h) => p,
            slot => {
                *slot = Some(PostFxScratch::new(out_w, out_h));
                slot.as_mut().unwrap()
            }
        };
        pf.clear_emissive();
    }

    // Pre-evaluate deterministic actor VFX once per frame (pure function of scene/real_time)
    let actor_vfx: Vec<vfx::ActorVfxFrame> = scene
        .actors
        .iter()
        .enumerate()
        .map(|(idx, actor)| {
            vfx::evaluate_actor_vfx(actor, idx as u32, timing.real_time, scene.fps as f32, scene.ground_y)
        })
        .collect();

    // 3. Layered structural floor beam (camera-adaptive wide-zoom bounds — fixes BUG-04)
    draw_ground_plane(
        pixmap,
        scene,
        cfg,
        boil_step,
        cam,
        res_scale,
        out_w,
        cam_xform,
    );

    // 4. Ground fracture cracks etched directly onto the top cap of the floor beam
    for vf in &actor_vfx {
        vfx::draw_ground_cracks(
            pixmap,
            scratch.glow.as_mut().map(|g| &mut g.glow_buf),
            &vf.cracks,
            scene.ground_y,
            cfg,
            cam_xform,
            glow_xform,
        );
    }

    // 5-7. Z-sorted world draw pass (schematics, ground shockwaves, bio_agents, actors)
    //      Preserves exact v1.1 order when all z_index == 0; applies LayerMeta alpha, blend & keyframes.
    //      Children owned by an active `SchematicNode::Panel` are skipped here so they draw once inside/over the panel.
    let mut panel_owned_ids: Vec<String> = Vec::new();
    for node in &scene.schematics {
        if let SchematicNode::Panel {
            clip_children,
            popout_children,
            meta,
            ..
        } = node
        {
            if meta.effective_alpha(timing.real_time) > 1e-4 {
                for cid in clip_children.iter().chain(popout_children.iter()) {
                    panel_owned_ids.push(cid.clone());
                }
            }
        }
    }
    let is_panel_owned = |eid: &str| -> bool {
        panel_owned_ids.iter().any(|cid| {
            eid == cid || eid.starts_with(&format!("{}#", cid))
        })
    };

    let mut world_items: Vec<WorldDrawItem> = Vec::with_capacity(
        scene.schematics.len() + scene.bio_agents.len() + scene.actors.len() + 1,
    );
    for (idx, node) in scene.schematics.iter().enumerate() {
        if !is_hud_widget(node)
            && !is_panel_owned(node.id())
            && node.meta().effective_alpha(timing.real_time) > 1e-4
        {
            world_items.push(WorldDrawItem {
                z_index: node.meta().z_index,
                stage: 0,
                order: idx,
                kind: WorldDrawKind::Schematic(idx),
            });
        }
    }
    world_items.push(WorldDrawItem {
        z_index: 0,
        stage: 1,
        order: 0,
        kind: WorldDrawKind::GroundShockwaves,
    });
    for (idx, agent) in scene.bio_agents.iter().enumerate() {
        if !is_panel_owned(&agent.id) && agent.meta.effective_alpha(timing.real_time) > 1e-4 {
            world_items.push(WorldDrawItem {
                z_index: agent.meta.z_index,
                stage: 2,
                order: idx,
                kind: WorldDrawKind::BioAgent(idx),
            });
        }
    }
    for (idx, actor) in scene.actors.iter().enumerate() {
        if !is_panel_owned(&actor.id) && actor.meta.effective_alpha(timing.real_time) > 1e-4 {
            world_items.push(WorldDrawItem {
                z_index: actor.meta.z_index,
                stage: 3,
                order: idx,
                kind: WorldDrawKind::Actor(idx),
            });
        }
    }
    world_items.sort_by_key(|it| (it.z_index, it.stage, it.order));

    let ground_y = scene.ground_y;
    let scene_duration = scene.duration;
    let scene_dims = (scene.width as f32, scene.height as f32);
    let scene_fps = scene.fps as f32;
    let shared_assets = Arc::clone(&scratch.assets);
    let shared_bakes = Arc::clone(&scratch.particle_bakes);
    let shared_vectors = Arc::clone(&scratch.vector_paths);
    let shared_rig_bakes = Arc::clone(&scratch.rig_bakes);
    let shared_audio = Arc::clone(&scratch.audio_envelopes);
    for item in world_items {
        match item.kind {
            WorldDrawKind::Schematic(idx) => {
                let node = &scene.schematics[idx];
                if let SchematicNode::Panel {
                    polygon,
                    border_width,
                    border_color,
                    gutter_color,
                    bg_color,
                    screentone,
                    clip_children,
                    popout_children,
                    scroll_offset,
                    shatter_at,
                    shatter_force,
                    seed,
                    meta,
                    ..
                } = node
                {
                    let entity_t = meta.quantize_time(timing.real_time);
                    let alpha = meta.effective_alpha(timing.real_time);
                    let local_xf = entity_local_transform(meta, node.anchor_origin(), entity_t);
                    let z_cam = cam_xform_for_z(meta.z);
                    let ixf = z_cam.pre_concat(local_xf);
                    let igxf = Transform::from_scale(0.5, 0.5).pre_concat(ixf);

                    let draw_panel_child = |dst: &mut Pixmap, sc: &mut WorkerScratch, cid: &str, base_cam: Transform| {
                        let base_glow = Transform::from_scale(0.5, 0.5).pre_concat(base_cam);
                        // Matching schematic(s) including SVG `<id>#` members
                        for (cidx, cnode) in scene.schematics.iter().enumerate() {
                            if matches!(cnode, SchematicNode::Panel { .. }) {
                                continue;
                            }
                            if cnode.id() == cid || cnode.id().starts_with(&format!("{}#", cid)) {
                                let cm = cnode.meta();
                                if cm.effective_alpha(timing.real_time) > 1e-4 {
                                    let ct = cm.quantize_time(timing.real_time);
                                    let c_local = entity_local_transform(cm, cnode.anchor_origin(), ct);
                                    let cxf = base_cam.pre_concat(c_local);
                                    let cgxf = base_glow.pre_concat(c_local);
                                    draw_schematic_node(
                                        dst,
                                        &mut sc.hatch_mask,
                                        sc.glow.as_mut().map(|g| &mut g.glow_buf),
                                        &mut sc.text,
                                        &shared_assets,
                                        &shared_bakes,
                                        &shared_vectors,
                                        &shared_rig_bakes,
                                        &shared_audio,
                                        scene,
                                        &mut sc.sprite_scratch,
                                        &mut sc.shadow_cache,
                                        cnode,
                                        cidx as u32,
                                        timing,
                                        ground_y,
                                        scene_duration,
                                        scene_dims,
                                        scene_fps,
                                        &sc.cfg,
                                        boil_step,
                                        cam,
                                        base_cam,
                                        cxf,
                                        cgxf,
                                    );
                                }
                            }
                        }
                        if let Some((bidx, bagent)) = scene.bio_agents.iter().enumerate().find(|(_, b)| b.id == cid) {
                            if bagent.meta.effective_alpha(timing.real_time) > 1e-4 {
                                let bt = bagent.meta.quantize_time(timing.real_time);
                                let b_local = entity_local_transform(&bagent.meta, bagent.pos, bt);
                                bio::draw_bio_agent(
                                    dst,
                                    sc.glow.as_mut().map(|g| &mut g.glow_buf),
                                    bagent,
                                    bidx as u32,
                                    bt,
                                    ground_y,
                                    &sc.cfg,
                                    base_cam.pre_concat(b_local),
                                    base_glow.pre_concat(b_local),
                                );
                            }
                        }
                        if let Some((aidx, actor)) = scene.actors.iter().enumerate().find(|(_, a)| a.id == cid) {
                            if actor.meta.effective_alpha(timing.real_time) > 1e-4 {
                                let at = clock.actor_at_frame(aidx, frame);
                                let scarf = clock.scarf_at_frame(aidx, frame);
                                let pose = evaluate_actor_pose(actor, at, scarf, scene);
                                let act_t = actor.meta.quantize_time(timing.real_time);
                                let a_local = entity_local_transform(&actor.meta, actor.base_pos, act_t);
                                character::draw_actor(
                                    dst,
                                    &mut sc.hatch_mask,
                                    sc.glow.as_mut().map(|g| &mut g.glow_buf),
                                    actor,
                                    &pose,
                                    aidx as u32,
                                    &sc.cfg,
                                    boil_step,
                                    timing.real_time,
                                    base_cam.pre_concat(a_local),
                                    base_glow.pre_concat(a_local),
                                );
                            }
                        }
                    };

                    if shatter_at.is_some_and(|st| entity_t >= st) {
                        manhwa::draw_panel_shattered(
                            pixmap,
                            scratch.glow.as_mut().map(|g| &mut g.glow_buf),
                            polygon,
                            bg_color.as_deref(),
                            border_color,
                            shatter_at.unwrap_or(0.0),
                            *shatter_force,
                            *seed,
                            entity_t,
                            ground_y,
                            &scratch.cfg,
                            ixf,
                            igxf,
                        );
                    } else {
                        // Pass 1: Clipped interior (bg + optional screentone + scroll-offset clip_children)
                        let mut p_scr = match scratch.panel_scratch.take() {
                            Some(p) if p.width() == out_w && p.height() == out_h => p,
                            _ => Pixmap::new(out_w, out_h).expect("valid panel scratch dims"),
                        };
                        p_scr.data_mut().fill(0);
                        manhwa::draw_panel_interior_bg(
                            &mut p_scr,
                            polygon,
                            bg_color.as_deref(),
                            screentone.as_ref(),
                            &scratch.cfg,
                            ixf,
                        );
                        let scroll = scroll_offset.eval(entity_t, [0.0, 0.0]);
                        let child_cam = z_cam.pre_translate(-scroll[0], -scroll[1]);
                        for cid in clip_children {
                            draw_panel_child(&mut p_scr, scratch, cid, child_cam);
                        }
                        if let Some(panel_path) = manhwa::build_panel_path(polygon) {
                            if let Some(mut mask) = Mask::new(out_w, out_h) {
                                mask.fill_path(&panel_path, FillRule::Winding, true, ixf);
                                let paint = PixmapPaint {
                                    opacity: alpha.clamp(0.0, 1.0),
                                    blend_mode: meta.blend_mode.to_skia(),
                                    quality: tiny_skia::FilterQuality::Nearest,
                                };
                                pixmap.draw_pixmap(
                                    0,
                                    0,
                                    p_scr.as_ref(),
                                    &paint,
                                    Transform::identity(),
                                    Some(&mask),
                                );
                            }
                        }
                        scratch.panel_scratch = Some(p_scr);

                        // Pass 2: Crisp inked panel frame border + optional pre-shatter stress cracks
                        manhwa::draw_panel_border(
                            pixmap,
                            polygon,
                            *border_width,
                            border_color,
                            gutter_color.as_deref(),
                            ixf,
                        );
                        if let Some(sat) = shatter_at {
                            if entity_t >= (sat - 0.18).max(0.0) && entity_t < *sat {
                                let poly_v: Vec<Vec2> = polygon.iter().map(|p| Vec2::from_arr(*p)).collect();
                                let cx = poly_v.iter().map(|p| p.x).sum::<f32>() / poly_v.len().max(1) as f32;
                                let cy = poly_v.iter().map(|p| p.y).sum::<f32>() / poly_v.len().max(1) as f32;
                                let prog = ((entity_t - (sat - 0.18).max(0.0)) / 0.18).clamp(0.0, 1.0);
                                crate::fracture::draw_stress_cracks(
                                    pixmap,
                                    scratch.glow.as_mut().map(|g| &mut g.glow_buf),
                                    &poly_v,
                                    Vec2::new(cx, cy),
                                    prog,
                                    *seed as u32,
                                    scratch.cfg.cyan,
                                    &scratch.cfg,
                                    ixf,
                                    igxf,
                                );
                            }
                        }
                    }

                    // Pass 3: Unclipped pop-out children rendered boldly over the panel border/gutter!
                    for cid in popout_children {
                        draw_panel_child(pixmap, scratch, cid, z_cam);
                    }
                    continue;
                }
                let meta = node.meta();
                let mut alpha = meta.effective_alpha(timing.real_time);
                let mut emissive = meta.effective_emissive(timing.real_time);
                if let Some(op_m) = audio_entity_prop(node.id(), crate::schema::AudioReactiveProp::Opacity) {
                    alpha = (alpha * op_m).clamp(0.0, 1.0);
                }
                if let Some(em_v) = audio_entity_prop(node.id(), crate::schema::AudioReactiveProp::Emissive) {
                    emissive = em_v.max(0.0);
                }
                let entity_t = meta.quantize_time(timing.real_time);
                let audio_sc = audio_entity_prop(node.id(), crate::schema::AudioReactiveProp::Scale).unwrap_or(1.0);
                let origin = node.anchor_origin();
                let base_local = entity_local_transform(meta, origin, entity_t);
                let local_xf = if (audio_sc - 1.0).abs() > 1e-4 {
                    base_local
                        .pre_translate(origin[0], origin[1])
                        .pre_scale(audio_sc, audio_sc)
                        .pre_translate(-origin[0], -origin[1])
                } else {
                    base_local
                };
                let z_cam = cam_xform_for_z(meta.z);
                let z_glow = Transform::from_scale(0.5, 0.5).pre_concat(z_cam);
                let ixf = z_cam.pre_concat(local_xf);
                let igxf = z_glow.pre_concat(local_xf);
                let suppress_legacy_glow = bloom_active && emissive > 1e-3;
                let node_light = if scene.lighting.enabled
                    && !matches!(
                        node,
                        SchematicNode::ActionBackdrop { .. }
                            | SchematicNode::StormClouds { .. }
                            | SchematicNode::Rain { .. }
                            | SchematicNode::Sakura { .. }
                            | SchematicNode::Lightning { .. }
                            | SchematicNode::ParticleEmitter { .. }
                            | SchematicNode::AttractorSwarm { .. }
                            | SchematicNode::SpeechBubble { .. }
                            | SchematicNode::SfxText { .. }
                            | SchematicNode::ImpactBurst { .. }
                    ) {
                    Some(&scene.lighting)
                } else {
                    None
                };
                let node_dof = if scene.postfx.dof.enabled
                    && cam.aperture > 1e-4
                    && !matches!(
                        node,
                        SchematicNode::ActionBackdrop { .. }
                            | SchematicNode::SpeechBubble { .. }
                            | SchematicNode::SfxText { .. }
                            | SchematicNode::ImpactBurst { .. }
                    ) {
                    crate::postfx::compute_coc_blur_px(
                        meta.z,
                        cam.focus_z,
                        cam.aperture,
                        scene.postfx.dof.max_blur_px,
                    ) * res_scale
                } else {
                    0.0
                };
                let used_layer_scratch = node_light.is_some()
                    || node_dof >= 0.75
                    || meta.blend_mode != BlendMode2D::Normal
                    || alpha < 0.999;
                draw_with_layer_fx(pixmap, scratch, alpha, meta.blend_mode, node_light, node_dof, res_scale, |dst, sc, allow_glow| {
                    draw_schematic_node(
                        dst,
                        &mut sc.hatch_mask,
                        if allow_glow && !suppress_legacy_glow {
                            sc.glow.as_mut().map(|g| &mut g.glow_buf)
                        } else {
                            None
                        },
                        &mut sc.text,
                        &shared_assets,
                        &shared_bakes,
                        &shared_vectors,
                        &shared_rig_bakes,
                        &shared_audio,
                        scene,
                        &mut sc.sprite_scratch,
                        &mut sc.shadow_cache,
                        node,
                        idx as u32,
                        timing,
                        ground_y,
                        scene_duration,
                        scene_dims,
                        scene_fps,
                        &sc.cfg,
                        boil_step,
                        cam,
                        z_cam,
                        ixf,
                        igxf,
                    );
                });
                if bloom_active && emissive > 1e-3 {
                    if let Some(mut pf) = scratch.postfx.take() {
                        if used_layer_scratch {
                            if let Some(ref layer_pix) = scratch.layer_scratch {
                                pf.accumulate_emissive_from_fullres(layer_pix, emissive * alpha);
                            }
                        } else {
                            let e_pm = pf.begin_emissive_item();
                            draw_schematic_node(
                                e_pm,
                                &mut scratch.hatch_mask,
                                None,
                                &mut scratch.text,
                                &shared_assets,
                                &shared_bakes,
                                &shared_vectors,
                                &shared_rig_bakes,
                                &shared_audio,
                                scene,
                                &mut scratch.sprite_scratch,
                                &mut scratch.shadow_cache,
                                node,
                                idx as u32,
                                timing,
                                ground_y,
                                scene_duration,
                                scene_dims,
                                scene_fps,
                                &scratch.cfg,
                                boil_step,
                                cam,
                                glow_xform,
                                igxf,
                                igxf,
                            );
                            pf.accumulate_emissive_item(emissive * alpha);
                        }
                        scratch.postfx = Some(pf);
                    }
                } else if bloom_active {
                    if let SchematicNode::BoneRig {
                        id,
                        at,
                        scale,
                        rot_deg,
                        bones,
                        ik_constraints,
                        verlet_chains,
                        face_rig,
                        meta,
                        ..
                    } = node
                    {
                        let has_chain_em = verlet_chains.iter().any(|c| c.emissive_rim);
                        if has_chain_em || face_rig.is_some() {
                            if let Some(mut pf) = scratch.postfx.take() {
                                let e_pm = pf.begin_emissive_item();
                                let et = meta.quantize_time(timing.real_time);
                                if has_chain_em {
                                    crate::rig::draw_bone_rig_emissive(
                                        e_pm,
                                        &shared_rig_bakes,
                                        id,
                                        verlet_chains,
                                        et,
                                        &scratch.cfg,
                                        igxf,
                                    );
                                }
                                if let Some(fr) = face_rig {
                                    crate::rig::draw_face_glint_emissive(
                                        e_pm,
                                        bones,
                                        ik_constraints,
                                        *at,
                                        *scale,
                                        *rot_deg,
                                        fr,
                                        shared_audio.vo.as_ref(),
                                        et,
                                        meta.stepped_fps,
                                        igxf,
                                    );
                                }
                                pf.accumulate_emissive_item(1.1 * alpha);
                                scratch.postfx = Some(pf);
                            }
                        }
                    }
                }
            }
            WorldDrawKind::GroundShockwaves => {
                for vf in &actor_vfx {
                    vfx::draw_ground_shockwaves(
                        pixmap,
                        scratch.glow.as_mut().map(|g| &mut g.glow_buf),
                        &vf.shockwaves,
                        &scratch.cfg,
                        cam_xform,
                        glow_xform,
                    );
                }
            }
            WorldDrawKind::BioAgent(idx) => {
                let agent = &scene.bio_agents[idx];
                let alpha = agent.meta.effective_alpha(timing.real_time);
                let emissive = agent.meta.effective_emissive(timing.real_time);
                let bio_t = agent.meta.quantize_time(timing.real_time);
                let local_xf = entity_local_transform(&agent.meta, agent.pos, bio_t);
                let z_cam = cam_xform_for_z(agent.meta.z);
                let z_glow = Transform::from_scale(0.5, 0.5).pre_concat(z_cam);
                let ixf = z_cam.pre_concat(local_xf);
                let igxf = z_glow.pre_concat(local_xf);
                let bio_light = if scene.lighting.enabled {
                    Some(&scene.lighting)
                } else {
                    None
                };
                let bio_dof = if scene.postfx.dof.enabled && cam.aperture > 1e-4 {
                    crate::postfx::compute_coc_blur_px(
                        agent.meta.z,
                        cam.focus_z,
                        cam.aperture,
                        scene.postfx.dof.max_blur_px,
                    ) * res_scale
                } else {
                    0.0
                };
                draw_with_layer_fx(
                    pixmap,
                    scratch,
                    alpha,
                    agent.meta.blend_mode,
                    bio_light,
                    bio_dof,
                    res_scale,
                    |dst, sc, allow_glow| {
                        bio::draw_bio_agent(
                            dst,
                            if allow_glow {
                                sc.glow.as_mut().map(|g| &mut g.glow_buf)
                            } else {
                                None
                            },
                            agent,
                            idx as u32,
                            bio_t,
                            ground_y,
                            &sc.cfg,
                            ixf,
                            igxf,
                        );
                    },
                );
                if bloom_active && emissive > 1e-3 {
                    let used_layer_scratch =
                        agent.meta.blend_mode != BlendMode2D::Normal || alpha < 0.999;
                    if let Some(mut pf) = scratch.postfx.take() {
                        if used_layer_scratch {
                            if let Some(ref layer_pix) = scratch.layer_scratch {
                                pf.accumulate_emissive_from_fullres(layer_pix, emissive * alpha);
                            }
                        } else {
                            let e_pm = pf.begin_emissive_item();
                            bio::draw_bio_agent(
                                e_pm,
                                None,
                                agent,
                                idx as u32,
                                bio_t,
                                ground_y,
                                &scratch.cfg,
                                igxf,
                                igxf,
                            );
                            pf.accumulate_emissive_item(emissive * alpha);
                        }
                        scratch.postfx = Some(pf);
                    }
                }
            }
            WorldDrawKind::Actor(idx) => {
                let actor = &scene.actors[idx];
                let actor_timing = clock.actor_at_frame(idx, frame);
                let scarf = clock.scarf_at_frame(idx, frame);
                let pose = evaluate_actor_pose(actor, actor_timing, scarf, scene);
                let alpha = actor.meta.effective_alpha(timing.real_time);
                let emissive = actor.meta.effective_emissive(timing.real_time);
                let actor_t = actor.meta.quantize_time(timing.real_time);
                let local_xf =
                    entity_local_transform(&actor.meta, actor.base_pos, actor_t);
                let z_cam = cam_xform_for_z(actor.meta.z);
                let z_glow = Transform::from_scale(0.5, 0.5).pre_concat(z_cam);
                let ixf = z_cam.pre_concat(local_xf);
                let igxf = z_glow.pre_concat(local_xf);
                let actor_light = if scene.lighting.enabled {
                    Some(&scene.lighting)
                } else {
                    None
                };
                let actor_dof = if scene.postfx.dof.enabled && cam.aperture > 1e-4 {
                    crate::postfx::compute_coc_blur_px(
                        actor.meta.z,
                        cam.focus_z,
                        cam.aperture,
                        scene.postfx.dof.max_blur_px,
                    ) * res_scale
                } else {
                    0.0
                };
                draw_with_layer_fx(
                    pixmap,
                    scratch,
                    alpha,
                    actor.meta.blend_mode,
                    actor_light,
                    actor_dof,
                    res_scale,
                    |dst, sc, allow_glow| {
                        if pose.active_gait == Some(ResolvedGait::FlashStep) {
                            let min_t = pose.active_dash_start.unwrap_or(0.0);
                            let mut ghosts = Vec::with_capacity(3);
                            for lag in [0.09f32, 0.06, 0.03] {
                                let gt = actor_timing.actor_time - lag;
                                if gt >= min_t {
                                    ghosts.push(eval_kinematic_state_pub(actor, gt, ground_y));
                                }
                            }
                            character::draw_flash_step_afterimages(
                                dst,
                                if allow_glow {
                                    sc.glow.as_mut().map(|g| &mut g.glow_buf)
                                } else {
                                    None
                                },
                                actor,
                                &pose,
                                &ghosts,
                                &sc.cfg,
                                ixf,
                                igxf,
                            );
                        }
                        character::draw_actor(
                            dst,
                            &mut sc.hatch_mask,
                            if allow_glow {
                                sc.glow.as_mut().map(|g| &mut g.glow_buf)
                            } else {
                                None
                            },
                            actor,
                            &pose,
                            idx as u32,
                            &sc.cfg,
                            boil_step,
                            timing.real_time,
                            ixf,
                            igxf,
                        );
                    },
                );
                if bloom_active && emissive > 1e-3 {
                    let used_layer_scratch = actor_light.is_some()
                        || actor_dof >= 0.75
                        || actor.meta.blend_mode != BlendMode2D::Normal
                        || alpha < 0.999;
                    if let Some(mut pf) = scratch.postfx.take() {
                        if used_layer_scratch {
                            if let Some(ref layer_pix) = scratch.layer_scratch {
                                pf.accumulate_emissive_from_fullres(layer_pix, emissive * alpha);
                            }
                        } else {
                            let e_pm = pf.begin_emissive_item();
                            character::draw_actor(
                                e_pm,
                                &mut scratch.hatch_mask,
                                None,
                                actor,
                                &pose,
                                idx as u32,
                                &scratch.cfg,
                                boil_step,
                                timing.real_time,
                                igxf,
                                igxf,
                            );
                            pf.accumulate_emissive_item(emissive * alpha);
                        }
                        scratch.postfx = Some(pf);
                    }
                } else if bloom_active {
                    if let Some(ref arc) = pose.slash_arc {
                        if arc.element != crate::schema::ElementKind::None {
                            if let Some(mut pf) = scratch.postfx.take() {
                                let e_pm = pf.begin_emissive_item();
                                crate::sakuga::draw_sakuga_slash_emissive(
                                    e_pm,
                                    arc,
                                    &scratch.cfg,
                                    boil_step,
                                    igxf,
                                );
                                pf.accumulate_emissive_item(1.15 * alpha);
                                scratch.postfx = Some(pf);
                            }
                        }
                    }
                }
            }
        }
    }

    let cfg = &scratch.cfg;

    // 8. Layered deterministic actor VFX foreground (smoke puffs, debris, sparks, impact stars)
    for (idx, vf) in actor_vfx.iter().enumerate() {
        if scene.actors[idx].meta.effective_alpha(timing.real_time) <= 1e-4 {
            continue;
        }
        let accent = cfg.accent(scene.actors[idx].accent);
        vfx::draw_smoke_puffs(pixmap, &vf.smoke_puffs, cfg, boil_step, cam_xform);
        vfx::draw_debris_chips(pixmap, &vf.debris, cfg, cam_xform);
        vfx::draw_impact_sparks(
            pixmap,
            scratch.glow.as_mut().map(|g| &mut g.glow_buf),
            &vf.sparks,
            accent,
            cfg,
            cam_xform,
            glow_xform,
        );
        vfx::draw_impact_stars(
            pixmap,
            scratch.glow.as_mut().map(|g| &mut g.glow_buf),
            &vf.stars,
            accent,
            cfg,
            cam_xform,
            glow_xform,
        );
    }

    // 9. Radial anime speed lines on heavy impact beats (BEHIND HUD widgets!)
    if let Some(impact_world) = timing.impact_center {
        if timing.speed_lines_intensity > 0.05 {
            let sx = (impact_world.x - cam.target.x) * cam.zoom * res_scale
                + out_w as f32 * 0.5
                + cam.shake_offset.x * res_scale;
            let sy = (impact_world.y - cam.target.y) * cam.zoom * res_scale
                + out_h as f32 * 0.5
                + cam.shake_offset.y * res_scale;
            let speed_col = match theme {
                Theme::KurzgesagtVector => Color::from_rgba8(236, 242, 255, 220),
                _ => cfg.ink,
            };
            draw_speed_lines(
                pixmap,
                Vec2::new(sx, sy),
                timing.speed_lines_intensity,
                speed_col,
                frame,
            );
        }
    }

    // 9b. Analytical 1.25x foreground depth plane (drifting motes & far-edge silhouettes; zero extra Pixmap RAM)
    backdrop::draw_foreground_depth_plane(
        pixmap,
        scratch.backdrop.preset(),
        cfg,
        cam,
        timing.real_time,
        scene.width as f32,
        scene.height as f32,
        res_scale,
    );

    // 10. HUD / diagram widgets rendered ON TOP of speed lines so UI labels stay razor-sharp.
    //     Respects LayerMeta effective_alpha, z_index, blend_mode, and TransformTrack.
    let mut hud_indices: Vec<(i32, u8, usize)> = Vec::new();
    for (idx, node) in scene.schematics.iter().enumerate() {
        if is_hud_widget(node) && node.meta().effective_alpha(timing.real_time) > 1e-4 {
            let group = if matches!(node, SchematicNode::CutawayLens { .. }) {
                0u8
            } else {
                1u8
            };
            hud_indices.push((node.meta().z_index, group, idx));
        }
    }
    hud_indices.sort_by_key(|&(z, g, idx)| (g, z, idx));

    let hud_xform = Transform::from_scale(res_scale, res_scale);
    let hud_glow_xform = Transform::from_scale(0.5 * res_scale, 0.5 * res_scale);
    for (_z, _g, idx) in hud_indices {
        let node = &scene.schematics[idx];
        let meta = node.meta();
        let meta_alpha = meta.effective_alpha(timing.real_time);
        let local_xf = entity_local_transform(meta, node.anchor_origin(), timing.real_time);
        if let SchematicNode::CalloutBox {
            id,
            rect,
            title,
            lines,
            leader_to,
            active_color,
            t_start,
            t_end,
            target_id,
            ..
        } = node
        {
            let (world_leader, break_at) = resolve_callout_target(
                scene,
                target_id.as_deref(),
                timing.real_time,
                *leader_to,
            );
            let (wipe_e, anim_alpha) =
                evaluate_callout_anim(timing.real_time, *t_start, *t_end, break_at);
            let combined_alpha = anim_alpha * meta_alpha;
            if combined_alpha <= 0.01 {
                continue;
            }
            let mapped_leader = world_leader.map(|lt| {
                let s_pt = world_to_screen(Vec2::from_arr(lt), cam_xform);
                let inv_s = 1.0 / res_scale.max(1e-4);
                [s_pt.x * inv_s, s_pt.y * inv_s]
            });
            let ixf = hud_xform.pre_concat(local_xf);
            let igxf = hud_glow_xform.pre_concat(local_xf);
            draw_with_layer_meta(
                pixmap,
                scratch,
                meta_alpha,
                meta.blend_mode,
                |dst, sc, allow_glow| {
                    draw_callout_box_animated(
                        dst,
                        if allow_glow {
                            sc.glow.as_mut().map(|g| &mut g.glow_buf)
                        } else {
                            None
                        },
                        &mut sc.text,
                        id,
                        *rect,
                        title.as_deref(),
                        lines,
                        mapped_leader,
                        *active_color,
                        wipe_e,
                        anim_alpha,
                        &sc.cfg,
                        ixf,
                        igxf,
                    );
                },
            );
            continue;
        }
        let is_screen_pinned = matches!(node, SchematicNode::Waveform { .. });
        let (base_nx, base_ngx) = if is_screen_pinned {
            (hud_xform, hud_glow_xform)
        } else {
            (cam_xform, glow_xform)
        };
        let ixf = base_nx.pre_concat(local_xf);
        let igxf = base_ngx.pre_concat(local_xf);
        draw_with_layer_meta(
            pixmap,
            scratch,
            meta_alpha,
            meta.blend_mode,
            |dst, sc, allow_glow| {
                draw_schematic_node(
                    dst,
                    &mut sc.hatch_mask,
                    if allow_glow {
                        sc.glow.as_mut().map(|g| &mut g.glow_buf)
                    } else {
                        None
                    },
                    &mut sc.text,
                    &shared_assets,
                    &shared_bakes,
                    &shared_vectors,
                    &shared_rig_bakes,
                    &shared_audio,
                    scene,
                    &mut sc.sprite_scratch,
                    &mut sc.shadow_cache,
                    node,
                    idx as u32,
                    timing,
                    ground_y,
                    scene_duration,
                    scene_dims,
                    scene_fps,
                    &sc.cfg,
                    boil_step,
                    cam,
                    base_nx,
                    ixf,
                    igxf,
                );
            },
        );
    }

    // 10b. Volumetric god-rays (Step 4.4) drawn behind glow/bloom so shafts feel atmospheric
    if scene.lighting.enabled {
        if let Some(ref gr) = scene.lighting.god_rays {
            crate::lighting::draw_god_rays(
                pixmap,
                gr,
                timing.real_time,
                scene.width as f32,
                scene.height as f32,
                res_scale,
            );
        }
    }

    let cfg = &scratch.cfg;

    // 11. Separable-blur glow composite with soft-clamp (Blueprint & Kurzgesagt)
    if let (Some(ref mut g), Some(gain)) = (scratch.glow.as_mut(), cfg.glow_gain) {
        g.composite_onto(pixmap, gain);
    }

    // 11a. Multi-pass HDR dual-pyramid bloom (1/2 -> 1/4 -> 1/8) + emissive buffer
    if bloom_active {
        if let Some(ref mut pf) = scratch.postfx {
            pf.apply_bloom(
                pixmap,
                &scene.postfx.bloom,
                bloom_intensity,
                scene.postfx.bloom.enabled,
            );
        }
    }

    // 11a'. Synchronized lightning ambient screen flash (applied post-bloom so only bolts bloom)
    if let Some((rgb, strength)) = weather::compute_scene_lightning_flash(scene, timing.real_time) {
        weather::apply_lightning_ambient_flash(pixmap, rgb, strength);
    }

    // 11a''. Cinema post-FX: zoom blur, RGB split, anamorphic flare, grade + vignette + grain (Step 5.2)
    if cinema_active {
        if let Some(ref mut pf) = scratch.postfx {
            let zb = scene.postfx.effective_zoom_blur(timing.real_time);
            pf.apply_zoom_blur(pixmap, zb, scene.postfx.zoom_blur_focal);
            let ca = scene.postfx.effective_ca(timing.real_time) * res_scale;
            pf.apply_chromatic_aberration(pixmap, ca);
            let flare = scene.postfx.effective_lens_flare(timing.real_time);
            pf.apply_anamorphic_flare(
                pixmap,
                flare,
                scene.postfx.lens_flare_anchor,
                scene.postfx.lens_flare_color.as_deref(),
            );
            let vig = scene.postfx.effective_vignette(timing.real_time);
            let grain = scene.postfx.effective_film_grain(timing.real_time);
            PostFxScratch::apply_color_grade_vignette_grain(
                pixmap,
                &scene.postfx.color_grade,
                vig,
                grain,
                frame,
            );
        }
    }
    if let Some(crate::sakuga::ActiveImpactFrame::ChromaticDecay { amount_px }) = active_kurokoma {
        if let Some(ref mut pf) = scratch.postfx {
            pf.apply_chromatic_aberration(pixmap, amount_px * res_scale);
        }
    }

    // 11a'''. Subtle analog paper-tooth grain (MangaBw theme)
    crate::screentone::apply_paper_tooth(pixmap, theme);

    // 11b. Optional bilingual Bangla + English SRT subtitle pill (on top of scene + HUD + glow)
    if let Some(track) = subtitles {
        draw_subtitles(pixmap, &mut scratch.text, track, timing.real_time, cfg);
    }

    // 12. Clip entire scene cleanly inside inner picture-frame border & draw double border (fixes BUG-03)
    scratch.backdrop.clip_and_draw_frame_border(pixmap, cfg);

    // 13. Kurokoma impact frames (Step 7.4) or legacy 2-frame anime impact flash
    if let Some(crate::sakuga::ActiveImpactFrame::Impact {
        style,
        invert_polarity,
        spot_color,
        center_px,
        seed,
    }) = active_kurokoma
    {
        crate::sakuga::apply_kurokoma_impact_frame(
            pixmap,
            style,
            invert_polarity,
            spot_color,
            center_px,
            seed,
            theme,
            res_scale,
        );
    } else if timing.impact_flash {
        apply_impact_flash(pixmap, theme);
    }
}

/// Returns the segment normal pointing toward the screen-space bottom-right shadow side
/// (opposite consistent top-left illumination), regardless of polyline direction.
pub fn pipe_shadow_normal(seg_dir: Vec2) -> Vec2 {
    const SHADOW_DIR: Vec2 = Vec2::new(0.65, 0.76);
    let n = seg_dir.perp();
    if n.x * SHADOW_DIR.x + n.y * SHADOW_DIR.y >= 0.0 {
        n
    } else {
        n.scale(-1.0)
    }
}

fn push_cw_quad(pb: &mut PathBuilder, p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2) {
    // Ensure positive signed area in Y-down screen space so FillRule::Winding unions cleanly.
    let area2 = (p1.x - p0.x) * (p2.y - p0.y) - (p1.y - p0.y) * (p2.x - p0.x);
    if area2 >= 0.0 {
        pb.move_to(p0.x, p0.y);
        pb.line_to(p1.x, p1.y);
        pb.line_to(p2.x, p2.y);
        pb.line_to(p3.x, p3.y);
    } else {
        pb.move_to(p0.x, p0.y);
        pb.line_to(p3.x, p3.y);
        pb.line_to(p2.x, p2.y);
        pb.line_to(p1.x, p1.y);
    }
    pb.close();
}

/// Builds a unified screen-space bottom/right shadow `Path` for every pipe segment
/// so vertical, horizontal, and angled legs all obey consistent top-left lighting.
pub fn build_pipe_shadow_path(pts: &[Vec2], radius: f32) -> Option<Path> {
    if pts.len() < 2 {
        return None;
    }
    let n_seg = pts.len() - 1;
    let mut dirs = Vec::with_capacity(n_seg);
    let mut snorms = Vec::with_capacity(n_seg);
    for w in pts.windows(2) {
        let dir = w[1].sub(w[0]).norm();
        dirs.push(dir);
        snorms.push(pipe_shadow_normal(dir));
    }

    let mut pb = PathBuilder::new();
    for i in 0..n_seg {
        let d = dirs[i];
        let sn = snorms[i];
        let ext_start = if i == 0 {
            0.0
        } else {
            let dot = snorms[i - 1].x * sn.x + snorms[i - 1].y * sn.y;
            if dot > 0.25 {
                radius * 1.05
            } else {
                radius * 0.42
            }
        };
        let ext_end = if i == n_seg - 1 {
            0.0
        } else {
            let dot = snorms[i + 1].x * sn.x + snorms[i + 1].y * sn.y;
            if dot > 0.25 {
                radius * 1.05
            } else {
                radius * 0.42
            }
        };

        let a = pts[i].sub(d.scale(ext_start));
        let b = pts[i + 1].add(d.scale(ext_end));
        let inner_off = sn.scale(radius * 0.08);
        let outer_off = sn.scale(radius * 1.18);
        push_cw_quad(
            &mut pb,
            a.add(inner_off),
            b.add(inner_off),
            b.add(outer_off),
            a.add(outer_off),
        );
    }
    pb.finish()
}

/// Mechanical collar flange placement along a pipe polyline.
#[derive(Debug, Clone, Copy)]
pub struct PipeFlange {
    pub center: Vec2,
    pub dir: Vec2,
    pub half_width: f32,
    pub half_thick: f32,
}

/// Computes collar flanges near interior bends and spaced evenly along long straight spans.
pub fn compute_pipe_flanges(pts: &[Vec2], radius: f32) -> Vec<PipeFlange> {
    if pts.len() < 2 {
        return Vec::new();
    }
    let hw = radius * 1.22;
    let ht = (radius * 0.24).clamp(4.5, 9.0);
    let mut flanges = Vec::new();
    let n_seg = pts.len() - 1;

    for i in 0..n_seg {
        let a = pts[i];
        let b = pts[i + 1];
        let diff = b.sub(a);
        let len = diff.len();
        if len < 1e-3 {
            continue;
        }
        let dir = diff.scale(1.0 / len);

        let has_prev = i > 0;
        let has_next = i + 1 < n_seg;
        let bend_offset = radius * 1.25;

        let mut start_clear = radius * 1.4;
        let mut end_clear = radius * 1.4;

        if has_prev && len >= radius * 3.0 {
            flanges.push(PipeFlange {
                center: a.add(dir.scale(bend_offset)),
                dir,
                half_width: hw,
                half_thick: ht,
            });
            start_clear = bend_offset + radius * 2.2;
        }
        if has_next && len >= radius * 3.0 {
            flanges.push(PipeFlange {
                center: b.sub(dir.scale(bend_offset)),
                dir,
                half_width: hw,
                half_thick: ht,
            });
            end_clear = bend_offset + radius * 2.2;
        }

        // Evenly spaced mid-span collars on long straight segments
        let avail = len - start_clear - end_clear;
        if avail >= 60.0 {
            let count = (avail / 230.0).floor().max(0.0) as usize + 1;
            let step = avail / (count + 1) as f32;
            for k in 1..=count {
                let d = start_clear + step * k as f32;
                flanges.push(PipeFlange {
                    center: a.add(dir.scale(d)),
                    dir,
                    half_width: hw,
                    half_thick: ht,
                });
            }
        }
    }

    flanges
}

/// Procedural meshing gear description inside a mechanical chamber.
#[derive(Debug, Clone, Copy)]
pub struct GearSpec {
    pub center: Vec2,
    pub pitch_r: f32,
    pub teeth: u32,
    pub angle_rad: f32,
}

/// Builds a closed trapezoidal-tooth gear polygon (`4 * teeth` vertices).
pub fn build_gear_polygon(center: Vec2, pitch_r: f32, teeth: u32, angle_rad: f32) -> Vec<Vec2> {
    let teeth = teeth.max(6);
    let root_r = pitch_r * 0.86;
    let outer_r = pitch_r * 1.14;
    let step = (PI * 2.0) / teeth as f32;
    let mut poly = Vec::with_capacity(teeth as usize * 4);
    for i in 0..teeth {
        let base = angle_rad + i as f32 * step;
        let a0 = base;
        let a1 = base + step * 0.16;
        let a2 = base + step * 0.42;
        let a3 = base + step * 0.58;
        poly.push(center.add(Vec2::from_angle(a0).scale(root_r)));
        poly.push(center.add(Vec2::from_angle(a1).scale(outer_r)));
        poly.push(center.add(Vec2::from_angle(a2).scale(outer_r)));
        poly.push(center.add(Vec2::from_angle(a3).scale(root_r)));
    }
    poly
}

/// Computes `1..=4` meshing gears sized cleanly to fit inside a chamber's recessed bezel.
/// Adjacent gears share identical tooth module (`r / teeth`) and exact pitch-circle contact
/// (`distance == r1 + r2`) with counter-rotating meshing phase.
pub fn compute_chamber_gears(
    center: Vec2,
    inner_hw: f32,
    inner_hh: f32,
    count: u8,
    time: f32,
    pulse_hz: f32,
) -> Vec<GearSpec> {
    let count = count.min(4);
    if count == 0 {
        return Vec::new();
    }
    let speed = (pulse_hz.abs().max(0.35)) * 0.85;
    let a0 = time * speed;
    let min_dim = inner_hw.min(inner_hh);

    let r1 = (min_dim * 0.50).max(16.0);
    let t1 = 10u32;
    let module = r1 / t1 as f32;
    let t2 = 8u32;
    let r2 = module * t2 as f32;

    if count == 1 {
        return vec![GearSpec {
            center: Vec2::new(center.x - inner_hw * 0.36, center.y),
            pitch_r: r1,
            teeth: t1,
            angle_rad: a0,
        }];
    }

    // Primary gear anchored on lower-left inside bezel; secondary gear meshes across upper-right
    let c1 = Vec2::new(
        (center.x - inner_hw * 0.48).min(center.x - r1 * 0.65),
        center.y + inner_hh * 0.14,
    );
    let theta12 = (-0.34f32).clamp(-0.6, 0.6);
    let dist12 = r1 + r2;
    let c2 = c1.add(Vec2::from_angle(theta12).scale(dist12));
    let a2 = theta12 + PI - (a0 - theta12) * (t1 as f32 / t2 as f32) + PI / t2 as f32;

    let mut out = vec![
        GearSpec {
            center: c1,
            pitch_r: r1,
            teeth: t1,
            angle_rad: a0,
        },
        GearSpec {
            center: c2,
            pitch_r: r2,
            teeth: t2,
            angle_rad: a2,
        },
    ];

    if count >= 3 {
        let t3 = 8u32;
        let r3 = module * t3 as f32;
        let theta23 = 0.45f32;
        let c3 = c2.add(Vec2::from_angle(theta23).scale(r2 + r3));
        let a3 = theta23 + PI - (a2 - theta23) * (t2 as f32 / t3 as f32) + PI / t3 as f32;
        out.push(GearSpec {
            center: c3,
            pitch_r: r3,
            teeth: t3,
            angle_rad: a3,
        });
    }

    if count >= 4 {
        let t4 = 6u32;
        let r4 = module * t4 as f32;
        let theta14 = -1.15f32;
        let c4 = c1.add(Vec2::from_angle(theta14).scale(r1 + r4));
        let a4 = theta14 + PI - (a0 - theta14) * (t1 as f32 / t4 as f32) + PI / t4 as f32;
        out.push(GearSpec {
            center: c4,
            pitch_r: r4,
            teeth: t4,
            angle_rad: a4,
        });
    }

    out
}

/// Evaluates CalloutBox entrance wipe (`0.18s` ease-out), exit fade (`0.18s`), and
/// post-break target fade (`0.45s` after `break_at`). Returns `(wipe_e, alpha)`.
pub fn evaluate_callout_anim(
    real_time: f32,
    t_start: Option<f32>,
    t_end: Option<f32>,
    break_at: Option<f32>,
) -> (f32, f32) {
    let wipe_e = if let Some(ts) = t_start {
        if real_time < ts {
            return (0.0, 0.0);
        }
        let u = ((real_time - ts) / 0.18).clamp(0.0, 1.0);
        eval_easing(Easing::EaseOut, u)
    } else {
        1.0
    };
    let exit_a = if let Some(te) = t_end {
        if real_time >= te {
            return (0.0, 0.0);
        }
        let u = ((te - real_time) / 0.18).clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    } else {
        1.0
    };
    let break_fade = match break_at {
        Some(ba) if real_time >= ba => (1.0 - (real_time - ba) / 0.45).clamp(0.0, 1.0),
        _ => 1.0,
    };
    let alpha = (wipe_e * exit_a * break_fade).clamp(0.0, 1.0);
    (wipe_e, alpha)
}

/// Resolves a CalloutBox's live or frozen-post-break leader endpoint and optional `break_at`.
pub fn resolve_callout_target(
    scene: &Scene,
    target_id: Option<&str>,
    real_time: f32,
    fallback_leader: Option<[f32; 2]>,
) -> (Option<[f32; 2]>, Option<f32>) {
    let Some(tid) = target_id else {
        return (fallback_leader, None);
    };
    if let Some(agent) = scene.bio_agents.iter().find(|a| a.id == tid) {
        if let Some(be) = &agent.break_event {
            if real_time >= be.break_at {
                let frozen = bio::evaluate_bio_state(agent, be.break_at).pos;
                return (Some([frozen.x, frozen.y]), Some(be.break_at));
            }
            let live = bio::evaluate_bio_state(agent, real_time).pos;
            return (Some([live.x, live.y]), Some(be.break_at));
        }
        let live = bio::evaluate_bio_state(agent, real_time).pos;
        return (Some([live.x, live.y]), None);
    }
    for node in &scene.schematics {
        match node {
            SchematicNode::GlassBottle {
                id,
                center,
                break_event,
                ..
            }
            | SchematicNode::Chamber {
                id,
                center,
                break_event,
                ..
            }
            | SchematicNode::MembraneOrb {
                id,
                center,
                break_event,
                ..
            } if id == tid => {
                let ba = break_event.as_ref().map(|b| b.break_at);
                return (Some(fallback_leader.unwrap_or(*center)), ba);
            }
            _ => {}
        }
    }
    (fallback_leader, None)
}

#[inline]
fn with_alpha(mut c: Color, mul: f32) -> Color {
    c.set_alpha((c.alpha() * mul).clamp(0.0, 1.0));
    c
}

/// Draws a crisp zero-boil filled + rim-shadowed + stroked HUD panel box.
#[allow(clippy::too_many_arguments)]
fn draw_crisp_panel_box(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rim_w: f32,
    rim_h: f32,
    fill: Color,
    shadow: Color,
    border: Color,
    border_w: f32,
    xform: Transform,
) {
    let Some(rect) = Rect::from_xywh(x, y, w.max(1.0), h.max(1.0)) else {
        return;
    };
    let path = PathBuilder::from_rect(rect);
    let mut fp = Paint::default();
    fp.set_color(fill);
    fp.anti_alias = true;
    pixmap.fill_path(&path, &fp, FillRule::Winding, xform, None);

    let rw = rim_w.clamp(1.0, w);
    let rh = rim_h.clamp(1.0, h);
    let mut sp = Paint::default();
    sp.set_color(shadow);
    sp.anti_alias = true;
    if let Some(rr) = Rect::from_xywh(x + w - rw, y, rw, h) {
        pixmap.fill_path(&PathBuilder::from_rect(rr), &sp, FillRule::Winding, xform, None);
    }
    if let Some(br) = Rect::from_xywh(x, y + h - rh, w, rh) {
        pixmap.fill_path(&PathBuilder::from_rect(br), &sp, FillRule::Winding, xform, None);
    }

    let mut bp = Paint::default();
    bp.set_color(border);
    bp.anti_alias = true;
    let st = Stroke {
        width: border_w,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, &bp, &st, xform, None);
}

/// Renders a zero-boil `CalloutBox` with smooth horizontal wipe entrance and alpha fade.
#[allow(clippy::too_many_arguments)]
fn draw_callout_box_animated(
    pixmap: &mut Pixmap,
    mut glow_buf: Option<&mut Pixmap>,
    text: &mut TextRenderer,
    id: &str,
    rect: [f32; 4],
    title: Option<&str>,
    lines: &[String],
    leader_to: Option<[f32; 2]>,
    active_color: crate::schema::AccentColor,
    wipe_e: f32,
    alpha: f32,
    cfg: &ThemeConfig,
    xform: Transform,
    glow_xform: Transform,
) {
    let [x, y, w, h] = rect;
    let accent = with_alpha(cfg.accent(active_color), alpha);
    let vis_w = (w * (0.12 + 0.88 * wipe_e)).max(12.0);
    let vis_h = (h * (0.94 + 0.06 * wipe_e)).max(12.0);
    let vis_y = y + (h - vis_h) * 0.5;

    // Leader line rendered crisply with zero line boil
    if let Some(lt) = leader_to {
        let target = Vec2::from_arr(lt);
        let anchor_left = target.x < x + vis_w * 0.5;
        let attach = Vec2::new(if anchor_left { x } else { x + vis_w }, vis_y + vis_h * 0.5);
        let elbow = Vec2::new(
            if anchor_left { x - 34.0 } else { x + vis_w + 34.0 },
            vis_y + vis_h * 0.5,
        );
        let mut lpb = PathBuilder::new();
        lpb.move_to(attach.x, attach.y);
        lpb.line_to(elbow.x, elbow.y);
        lpb.line_to(target.x, target.y);
        if let Some(lp) = lpb.finish() {
            let mut lpaint = Paint::default();
            lpaint.set_color(accent);
            lpaint.anti_alias = true;
            let lst = Stroke {
                width: 2.6,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(&lp, &lpaint, &lst, xform, None);
        }
        if let Some(ring) = PathBuilder::from_circle(target.x, target.y, 9.5) {
            let mut rp = Paint::default();
            rp.set_color(with_alpha(cfg.panel_fill, alpha));
            rp.anti_alias = true;
            pixmap.fill_path(&ring, &rp, FillRule::Winding, xform, None);
            let mut sp = Paint::default();
            sp.set_color(accent);
            sp.anti_alias = true;
            let st = Stroke {
                width: 2.6,
                ..Stroke::default()
            };
            pixmap.stroke_path(&ring, &sp, &st, xform, None);
        }
        if let Some(dot) = PathBuilder::from_circle(target.x, target.y, 4.4) {
            let mut p = Paint::default();
            p.set_color(accent);
            p.anti_alias = true;
            pixmap.fill_path(&dot, &p, FillRule::Winding, xform, None);
            if let Some(gb) = glow_buf.as_deref_mut() {
                gb.fill_path(&dot, &p, FillRule::Winding, glow_xform, None);
            }
        }
    }

    draw_crisp_panel_box(
        pixmap,
        x,
        vis_y,
        vis_w,
        vis_h,
        (vis_w * 0.16).min(36.0),
        (vis_h * 0.18).min(24.0),
        with_alpha(cfg.panel_fill, alpha),
        with_alpha(cfg.panel_shadow, alpha),
        with_alpha(cfg.ink_soft, alpha),
        2.6,
        xform,
    );

    // Top accent header strip
    let header_h = (vis_h * 0.30).clamp(20.0, 36.0);
    if let Some(hr) = Rect::from_xywh(x + 1.5, vis_y + 1.5, (vis_w - 3.0).max(1.0), header_h) {
        let mut hp = Paint::default();
        hp.set_color(accent);
        hp.anti_alias = true;
        pixmap.fill_path(&PathBuilder::from_rect(hr), &hp, FillRule::Winding, xform, None);
    }
    let mut div_pb = PathBuilder::new();
    div_pb.move_to(x, vis_y + header_h + 1.5);
    div_pb.line_to(x + vis_w, vis_y + header_h + 1.5);
    if let Some(dp) = div_pb.finish() {
        let mut dpaint = Paint::default();
        dpaint.set_color(with_alpha(cfg.ink, alpha));
        dpaint.anti_alias = true;
        pixmap.stroke_path(
            &dp,
            &dpaint,
            &Stroke {
                width: 1.8,
                ..Stroke::default()
            },
            xform,
            None,
        );
    }

    if wipe_e < 0.25 {
        return;
    }

    let scale = xform.sx.max(0.05);
    let max_x = world_to_screen(Vec2::new(x + vis_w - 10.0, vis_y), xform).x;
    let title_text = title
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| id.replace('_', " ").to_uppercase());
    let title_px = (header_h * 0.56 * scale).clamp(9.0, 48.0);
    let title_pos = world_to_screen(Vec2::new(x + 14.0, vis_y + 1.5 + header_h * 0.72), xform);
    text.draw_text(
        pixmap,
        FontStyle::Bold,
        &title_text,
        title_pos.x,
        title_pos.y,
        title_px,
        with_alpha(contrast_text_on(cfg.accent(active_color)), alpha),
        Some(max_x),
    );

    if !lines.is_empty() {
        let body_top = vis_y + header_h + 10.0;
        let body_h = (vis_h - header_h - 16.0).max(18.0);
        let line_step = (body_h / lines.len().max(1) as f32).clamp(18.0, 32.0);
        let body_px = (line_step * 0.62 * scale).clamp(8.5, 36.0);
        let body_col = with_alpha(panel_text_color(cfg), alpha);
        for (row, line) in lines.iter().enumerate() {
            let ly = body_top + line_step * (row as f32 + 0.68);
            if ly > vis_y + vis_h - 4.0 {
                break;
            }
            if vis_w > 40.0 {
                if let Some(pip) = PathBuilder::from_circle(x + 16.0, ly - line_step * 0.22, 3.0) {
                    let mut pp = Paint::default();
                    pp.set_color(accent);
                    pp.anti_alias = true;
                    pixmap.fill_path(&pip, &pp, FillRule::Winding, xform, None);
                }
            }
            let lpos = world_to_screen(Vec2::new(x + 28.0, ly), xform);
            text.draw_text(
                pixmap,
                FontStyle::Regular,
                line,
                lpos.x,
                lpos.y,
                body_px,
                body_col,
                Some(max_x),
            );
        }
    }
}

/// Evaluates a normalized oscilloscope sample in `[-1.0, 1.0]` at horizontal coordinate `u` (`0..=1`).
/// Sums localized Gaussian ringing shockwaves across all event timestamps in `spikes`.
pub fn evaluate_waveform_sample_multi(u: f32, time: f32, freq_hz: f32, spikes: &[f32]) -> f32 {
    let base = (u * freq_hz * PI * 2.0 - time * (freq_hz * 1.6 + 2.0)).sin() * 0.27
        + (u * freq_hz * PI * 4.7 - time * 7.5 + 1.1).sin() * 0.08;

    let mut spike = 0.0f32;
    for &t0 in spikes {
        let dt = time - t0;
        if (-0.05..=1.25).contains(&dt) {
            let env = if dt < 0.0 {
                ((dt + 0.05) / 0.05).clamp(0.0, 1.0).powi(2)
            } else {
                (-dt * 3.1).exp()
            };
            let packet_center = (0.5 + dt * 0.42).clamp(0.18, 0.88);
            let du = u - packet_center;
            let gauss = (-(du * du) / (2.0 * 0.14 * 0.14)).exp();
            let ring = (u * freq_hz * PI * 7.2 - dt * 36.0).sin();
            spike += env * gauss * ring * 0.92;
        }
    }

    (base + spike).clamp(-0.98, 0.98)
}

/// Evaluates a normalized oscilloscope sample in `[-1.0, 1.0]` at horizontal coordinate `u` (`0..=1`).
/// Legacy single-spike wrapper delegating to `evaluate_waveform_sample_multi`.
#[allow(dead_code)]
pub fn evaluate_waveform_sample(u: f32, time: f32, freq_hz: f32, spike_at: Option<f32>) -> f32 {
    match spike_at {
        Some(t0) => evaluate_waveform_sample_multi(u, time, freq_hz, &[t0]),
        None => evaluate_waveform_sample_multi(u, time, freq_hz, &[]),
    }
}

fn color_lum(c: Color) -> f32 {
    0.299 * c.red() + 0.587 * c.green() + 0.114 * c.blue()
}

fn contrast_text_on(bg: Color) -> Color {
    if color_lum(bg) > 0.50 {
        Color::from_rgba8(20, 22, 26, 255)
    } else {
        Color::from_rgba8(248, 251, 255, 255)
    }
}

fn panel_text_color(cfg: &ThemeConfig) -> Color {
    match cfg.theme {
        Theme::Blueprint | Theme::KurzgesagtVector => Color::from_rgba8(232, 242, 255, 255),
        Theme::Engraving | Theme::TintedEngraving | Theme::MangaBw => cfg.ink,
    }
}

fn world_to_screen(p: Vec2, xform: Transform) -> Vec2 {
    Vec2::new(
        xform.sx * p.x + xform.kx * p.y + xform.tx,
        xform.ky * p.x + xform.sy * p.y + xform.ty,
    )
}

fn pipe_highlight_color(cfg: &ThemeConfig) -> Color {
    match cfg.theme {
        Theme::Engraving => Color::from_rgba8(255, 252, 244, 215),
        Theme::Blueprint => Color::from_rgba8(160, 232, 255, 195),
        Theme::TintedEngraving => Color::from_rgba8(232, 240, 238, 195),
        Theme::KurzgesagtVector => Color::from_rgba8(190, 252, 255, 220),
        Theme::MangaBw => Color::from_rgba8(247, 244, 236, 240),
    }
}

fn build_beveled_rect_poly(center: Vec2, hw: f32, hh: f32, bevel: f32) -> [Vec2; 8] {
    [
        Vec2::new(center.x - hw + bevel, center.y - hh),
        Vec2::new(center.x + hw - bevel, center.y - hh),
        Vec2::new(center.x + hw, center.y - hh + bevel),
        Vec2::new(center.x + hw, center.y + hh - bevel),
        Vec2::new(center.x + hw - bevel, center.y + hh),
        Vec2::new(center.x - hw + bevel, center.y + hh),
        Vec2::new(center.x - hw, center.y + hh - bevel),
        Vec2::new(center.x - hw, center.y - hh + bevel),
    ]
}

fn draw_poly_fill(pixmap: &mut Pixmap, poly: &[Vec2], color: Color, xform: Transform) {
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

fn draw_poly_stroke(
    pixmap: &mut Pixmap,
    poly: &[Vec2],
    color: Color,
    width: f32,
    xform: Transform,
) {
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

fn draw_bolt(
    pixmap: &mut Pixmap,
    center: Vec2,
    radius: f32,
    fill: Color,
    ink: Color,
    xform: Transform,
) {
    if let Some(circle) = PathBuilder::from_circle(center.x, center.y, radius) {
        let mut fp = Paint::default();
        fp.set_color(fill);
        fp.anti_alias = true;
        pixmap.fill_path(&circle, &fp, FillRule::Winding, xform, None);

        let mut sp = Paint::default();
        sp.set_color(ink);
        sp.anti_alias = true;
        let st = Stroke {
            width: 1.4,
            ..Stroke::default()
        };
        pixmap.stroke_path(&circle, &sp, &st, xform, None);
    }
    let d = radius * 0.65;
    let mut slot = PathBuilder::new();
    slot.move_to(center.x - d, center.y - d * 0.6);
    slot.line_to(center.x + d, center.y + d * 0.6);
    if let Some(p) = slot.finish() {
        let mut sp = Paint::default();
        let mut sc = ink;
        sc.set_alpha(sc.alpha() * 0.72);
        sp.set_color(sc);
        sp.anti_alias = true;
        let st = Stroke {
            width: 1.2,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&p, &sp, &st, xform, None);
    }
}

fn draw_arc_segment(
    pixmap: &mut Pixmap,
    center: Vec2,
    radius: f32,
    a_start: f32,
    a_end: f32,
    color: Color,
    width: f32,
    xform: Transform,
) {
    let steps = 10usize;
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let u = i as f32 / steps as f32;
        let a = a_start + (a_end - a_start) * u;
        let p = center.add(Vec2::from_angle(a).scale(radius));
        if i == 0 {
            pb.move_to(p.x, p.y);
        } else {
            pb.line_to(p.x, p.y);
        }
    }
    if let Some(path) = pb.finish() {
        let mut p = Paint::default();
        p.set_color(color);
        p.anti_alias = true;
        let st = Stroke {
            width,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &p, &st, xform, None);
    }
}
/// Computes uniform-width pipe outer polygon and lower 2-tone shadow band polygon
/// with mitered inner corners and chamfered outer elbows (fixes BUG-05).
pub fn build_pipe_geometry(pts: &[Vec2], radius: f32) -> (Vec<Vec2>, Vec<Vec2>) {
    if pts.len() < 2 {
        return (Vec::new(), Vec::new());
    }
    let n_seg = pts.len() - 1;
    let mut dirs = Vec::with_capacity(n_seg);
    let mut lens = Vec::with_capacity(n_seg);
    let mut norms = Vec::with_capacity(n_seg);
    for w in pts.windows(2) {
        let diff = w[1].sub(w[0]);
        let len = diff.len().max(1e-4);
        let dir = diff.scale(1.0 / len);
        dirs.push(dir);
        lens.push(len);
        norms.push(dir.perp());
    }

    let pos_wall = offset_pipe_side(pts, &dirs, &lens, &norms, radius);
    let neg_wall = offset_pipe_side(pts, &dirs, &lens, &norms, -radius);
    let mid_wall = offset_pipe_side(pts, &dirs, &lens, &norms, radius * 0.08);

    let mut outer_poly = pos_wall.clone();
    outer_poly.extend(neg_wall.iter().rev().copied());

    let mut shadow_poly = pos_wall;
    shadow_poly.extend(mid_wall.iter().rev().copied());

    (outer_poly, shadow_poly)
}

fn offset_pipe_side(
    pts: &[Vec2],
    dirs: &[Vec2],
    lens: &[f32],
    norms: &[Vec2],
    signed_offset: f32,
) -> Vec<Vec2> {
    let mut out = Vec::with_capacity(pts.len() + 2);
    let r_abs = signed_offset.abs();
    let sign = if signed_offset >= 0.0 { 1.0 } else { -1.0 };

    // Start endpoint
    out.push(pts[0].add(norms[0].scale(signed_offset)));

    for i in 1..pts.len() - 1 {
        let d0 = dirs[i - 1];
        let d1 = dirs[i];
        let n0 = norms[i - 1];
        let n1 = norms[i];
        let p = pts[i];

        if r_abs < 1e-4 {
            out.push(p);
            continue;
        }

        let m_sum = n0.add(n1);
        if m_sum.len() < 1e-4 {
            // 180-degree reversal fallback: bevel cleanly
            out.push(p.add(n0.scale(signed_offset)));
            out.push(p.add(n1.scale(signed_offset)));
            continue;
        }

        let m = m_sum.norm();
        let cos_half = (m.x * n0.x + m.y * n0.y).max(0.25);
        let max_miter = r_abs * 2.2;
        let miter_len = (r_abs / cos_half).min(max_miter);
        let miter_pt = p.add(m.scale(sign * miter_len));

        // In Y-down screen space: turn > 0 means +n is inner corner, -n is outer corner
        let turn = d0.x * d1.y - d0.y * d1.x;
        let is_outer = (turn > 0.0 && sign < 0.0) || (turn < 0.0 && sign > 0.0);

        if is_outer && cos_half < 0.85 {
            // Crisp beveled industrial elbow on outer corner while preserving exact 2r leg width
            let min_leg = lens[i - 1].min(lens[i]);
            let bevel = (r_abs * 0.42).min(min_leg * 0.35);
            out.push(miter_pt.sub(d0.scale(bevel)));
            out.push(miter_pt.add(d1.scale(bevel)));
        } else {
            out.push(miter_pt);
        }
    }

    // End endpoint
    let last_seg = norms.len() - 1;
    out.push(pts[pts.len() - 1].add(norms[last_seg].scale(signed_offset)));
    out
}

/// Renders the layered structural floor beam dynamically across the entire active camera viewport (BUG-04).
#[allow(clippy::too_many_arguments)]
fn draw_ground_plane(
    pixmap: &mut Pixmap,
    scene: &Scene,
    cfg: &ThemeConfig,
    boil_step: u32,
    cam: CameraState,
    res_scale: f32,
    out_w: u32,
    xform: Transform,
) {
    let scale = (cam.zoom * res_scale).max(0.05);
    let half_vis_w = (out_w as f32 * 0.5 + cam.shake_offset.x.abs() * res_scale) / scale;
    let x_min = cam.target.x - half_vis_w - 240.0;
    let x_max = cam.target.x + half_vis_w + 240.0;
    let beam_w = (x_max - x_min).max(1.0);

    let y = scene.ground_y;
    let cap_h = 9.0;
    let beam_h = 52.0;

    // 1. Beam body base fill
    if let Some(body_r) = Rect::from_xywh(x_min, y, beam_w, beam_h) {
        let mut p = Paint::default();
        p.set_color(cfg.ground_base);
        p.anti_alias = false;
        pixmap.fill_path(&PathBuilder::from_rect(body_r), &p, FillRule::Winding, xform, None);
    }

    // 2. 2-tone underside shadow band
    if let Some(sh_r) = Rect::from_xywh(x_min, y + beam_h * 0.56, beam_w, beam_h * 0.44) {
        let mut p = Paint::default();
        p.set_color(cfg.ground_shadow);
        p.anti_alias = false;
        pixmap.fill_path(&PathBuilder::from_rect(sh_r), &p, FillRule::Winding, xform, None);
    }

    // 3. Top highlight cap rail
    if let Some(cap_r) = Rect::from_xywh(x_min, y, beam_w, cap_h) {
        let mut p = Paint::default();
        p.set_color(cfg.ground_cap);
        p.anti_alias = false;
        pixmap.fill_path(&PathBuilder::from_rect(cap_r), &p, FillRule::Winding, xform, None);
    }

    // 4. World-locked structural seams, truss ribs & rivets (batched for speed)
    let step = 72.0;
    let start_x = (x_min / step).floor() * step;
    let mut seam_pb = PathBuilder::new();
    let mut truss_pb = PathBuilder::new();
    let mut rivet_pb = PathBuilder::new();

    let mut x = start_x;
    let mut idx = 0i32;
    while x <= x_max {
        // Vertical bay seam
        seam_pb.move_to(x, y + cap_h);
        seam_pb.line_to(x, y + beam_h);

        // Alternating V-truss struts or clean angled notches inside bay
        let next_x = x + step;
        if cfg.theme == Theme::KurzgesagtVector {
            // Subtle modern diagonal stripe accent
            truss_pb.move_to(x + 14.0, y + beam_h - 4.0);
            truss_pb.line_to(x + 36.0, y + cap_h + 4.0);
            truss_pb.move_to(x + 42.0, y + beam_h - 4.0);
            truss_pb.line_to(x + 60.0, y + cap_h + 4.0);
        } else {
            let flip = idx.rem_euclid(2) == 0;
            if flip {
                truss_pb.move_to(x, y + cap_h);
                truss_pb.line_to(next_x, y + beam_h);
            } else {
                truss_pb.move_to(x, y + beam_h);
                truss_pb.line_to(next_x, y + cap_h);
            }
        }

        // Rivet ticks along top cap rail
        for rx in [x + 14.0, next_x - 14.0] {
            if let Some(c) = PathBuilder::from_circle(rx, y + cap_h * 0.5, 2.2) {
                rivet_pb.push_path(&c);
            }
        }

        x += step;
        idx += 1;
    }

    if let Some(truss_path) = truss_pb.finish() {
        let mut tp = Paint::default();
        let mut tc = cfg.ink_soft;
        tc.set_alpha(match cfg.theme {
            Theme::KurzgesagtVector => 0.22,
            Theme::Blueprint => 0.45,
            _ => 0.38,
        });
        tp.set_color(tc);
        tp.anti_alias = true;
        let ts = Stroke {
            width: if cfg.theme == Theme::KurzgesagtVector { 3.0 } else { 1.6 },
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&truss_path, &tp, &ts, xform, None);
    }

    if let Some(seam_path) = seam_pb.finish() {
        let mut sp = Paint::default();
        let mut sc = cfg.ink_soft;
        sc.set_alpha(0.55);
        sp.set_color(sc);
        sp.anti_alias = true;
        let ss = Stroke {
            width: 1.8,
            ..Stroke::default()
        };
        pixmap.stroke_path(&seam_path, &sp, &ss, xform, None);
    }

    if let Some(rivet_path) = rivet_pb.finish() {
        let mut rp = Paint::default();
        let mut rc = cfg.ink_soft;
        rc.set_alpha(0.65);
        rp.set_color(rc);
        rp.anti_alias = true;
        pixmap.fill_path(&rivet_path, &rp, FillRule::Winding, xform, None);
    }

    // 5. Crisp top edge, sub-cap flange seam & lower girder edge
    let top_pts = [Vec2::new(x_min, y), Vec2::new(x_max, y)];
    let sub_pts = [Vec2::new(x_min, y + cap_h), Vec2::new(x_max, y + cap_h)];
    let bot_pts = [Vec2::new(x_min, y + beam_h), Vec2::new(x_max, y + beam_h)];

    let top_ink = match cfg.theme {
        Theme::KurzgesagtVector => Color::from_rgba8(186, 174, 255, 255),
        _ => cfg.ink,
    };
    draw_theme_stroke(
        pixmap, &top_pts, 4.2, 0.02, 0.02, 101, boil_step, 0.7, top_ink, cfg, xform,
    );
    draw_theme_stroke(
        pixmap, &sub_pts, 2.0, 0.02, 0.02, 103, boil_step, 0.5, cfg.ink_soft, cfg, xform,
    );
    draw_theme_stroke(
        pixmap, &bot_pts, 2.8, 0.02, 0.02, 105, boil_step, 0.6, cfg.ink, cfg, xform,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_schematic_node(
    pixmap: &mut Pixmap,
    scratch_mask: &mut Mask,
    mut glow_buf: Option<&mut Pixmap>,
    text: &mut TextRenderer,
    assets: &AssetCache,
    particle_bakes: &ParticleBakeCache,
    vector_paths: &VectorPathCache,
    rig_bakes: &crate::rig::RigBakeCache,
    audio_envelopes: &crate::audio::AudioEnvelopes,
    scene: &Scene,
    sprite_scratch: &mut Option<Pixmap>,
    shadow_cache: &mut std::collections::HashMap<(String, String, u32), (Pixmap, u32)>,
    node: &SchematicNode,
    idx: u32,
    timing: FrameTiming,
    ground_y: f32,
    scene_duration: f32,
    scene_dims: (f32, f32),
    scene_fps: f32,
    cfg: &ThemeConfig,
    boil_step: u32,
    cam: CameraState,
    cam_xform: Transform,
    xform: Transform,
    glow_xform: Transform,
) {
    match node {
        SchematicNode::Pipe {
            points,
            radius,
            flow_speed,
            active_color,
            hatch,
            ..
        } => {
            if points.len() < 2 {
                return;
            }
            let pts: Vec<Vec2> = points.iter().map(|p| Vec2::from_arr(*p)).collect();
            let accent = cfg.accent(*active_color);

            // 1. Uniform-width mitered/beveled pipe geometry (BUG-05) + consistent screen-space
            //    bottom/right shadow quads (top-left illumination regardless of polyline direction).
            let (poly, _legacy_shadow) = build_pipe_geometry(&pts, *radius);
            let shadow_path = build_pipe_shadow_path(&pts, *radius);
            draw_shaded_polygon_with_path(
                pixmap,
                scratch_mask,
                &poly,
                cfg.pipe_fill,
                Some(cfg.pipe_shadow),
                shadow_path.as_ref(),
                cfg.ink_soft,
                if *hatch { 12.0 } else { 0.0 },
                false,
                3.2,
                1000 + idx * 17,
                boil_step,
                cfg,
                xform,
            );

            // 2. Crisp thin specular highlight line along the top-left lit edge of each segment
            let hi_col = pipe_highlight_color(cfg);
            let hi_w = (*radius * 0.13).clamp(1.8, 3.6);
            let n_seg = pts.len() - 1;
            let mut hi_pb = PathBuilder::new();
            for i in 0..n_seg {
                let a = pts[i];
                let b = pts[i + 1];
                let diff = b.sub(a);
                let len = diff.len();
                if len < *radius * 1.4 {
                    continue;
                }
                let dir = diff.scale(1.0 / len);
                let lit_n = pipe_shadow_normal(dir).scale(-1.0);
                let trim_a = if i == 0 { *radius * 0.25 } else { *radius * 0.50 };
                let trim_b = if i + 1 == n_seg {
                    *radius * 0.25
                } else {
                    *radius * 0.50
                };
                let p0 = a.add(dir.scale(trim_a)).add(lit_n.scale(*radius * 0.66));
                let p1 = b.sub(dir.scale(trim_b)).add(lit_n.scale(*radius * 0.66));
                if p1.sub(p0).len() > 2.0 {
                    hi_pb.move_to(p0.x, p0.y);
                    hi_pb.line_to(p1.x, p1.y);
                }
            }
            if let Some(hi_path) = hi_pb.finish() {
                let mut hp = Paint::default();
                hp.set_color(hi_col);
                hp.anti_alias = true;
                let hs = Stroke {
                    width: hi_w,
                    line_cap: LineCap::Round,
                    ..Stroke::default()
                };
                pixmap.stroke_path(&hi_path, &hp, &hs, xform, None);
            }

            // 3. Mechanical collar flanges with rivets/bolts at bends and along straight spans
            let flanges = compute_pipe_flanges(&pts, *radius);
            let bolt_r = (*radius * 0.105).clamp(2.2, 3.6);
            for fl in &flanges {
                let sn = pipe_shadow_normal(fl.dir);
                let half_t = fl.dir.scale(fl.half_thick);
                let half_w = sn.scale(fl.half_width);
                let c = fl.center;

                let collar = [
                    c.sub(half_t).sub(half_w),
                    c.add(half_t).sub(half_w),
                    c.add(half_t).add(half_w),
                    c.sub(half_t).add(half_w),
                ];
                let sh_band = [
                    c.sub(half_t).add(sn.scale(fl.half_width * 0.08)),
                    c.add(half_t).add(sn.scale(fl.half_width * 0.08)),
                    c.add(half_t).add(half_w),
                    c.sub(half_t).add(half_w),
                ];
                draw_poly_fill(pixmap, &collar, cfg.pipe_fill, xform);
                draw_poly_fill(pixmap, &sh_band, cfg.pipe_shadow, xform);
                draw_poly_stroke(pixmap, &collar, cfg.ink, 2.0, xform);

                // Tiny bolt/rivet ticks on the two outer flange ears
                for side in [-1.0f32, 1.0f32] {
                    let bp = c.add(sn.scale(side * fl.half_width * 0.72));
                    if let Some(dot) = PathBuilder::from_circle(bp.x, bp.y, bolt_r) {
                        let mut bp_paint = Paint::default();
                        bp_paint.set_color(cfg.ink);
                        bp_paint.anti_alias = true;
                        pixmap.fill_path(&dot, &bp_paint, FillRule::Winding, xform, None);
                    }
                }
            }

            // 4. Animated glowing flow orbs / energy beads with soft curved tails
            if flow_speed.abs() > 0.1 {
                let mut total_dist = 0.0f32;
                let mut seg_lens = Vec::with_capacity(pts.len() - 1);
                for w in pts.windows(2) {
                    let l = w[1].sub(w[0]).len();
                    seg_lens.push(l);
                    total_dist += l;
                }
                let spacing = 88.0f32;
                let flow_sign = flow_speed.signum();
                let phase = (timing.real_time * *flow_speed).rem_euclid(spacing);
                let orb_r = (*radius * 0.34).clamp(4.8, 11.5);
                let tail_len = (*radius * 1.65).clamp(24.0, 50.0);

                let mut halo_col = accent;
                halo_col.set_alpha(halo_col.alpha() * 0.26);
                let mut tail_col = accent;
                tail_col.set_alpha(tail_col.alpha() * 0.45);
                let core_col = Color::from_rgba8(255, 253, 246, 255);

                let mut d = phase;
                while d < total_dist {
                    let head = sample_polyline(&pts, &seg_lens, d);

                    // Curved comet tail trailing behind the orb along the polyline
                    let mut tail_pb = PathBuilder::new();
                    for step in 0..=4u32 {
                        let u = step as f32 / 4.0;
                        let td = (d - flow_sign * tail_len * u).clamp(0.0, total_dist);
                        let tp = sample_polyline(&pts, &seg_lens, td);
                        if step == 0 {
                            tail_pb.move_to(tp.x, tp.y);
                        } else {
                            tail_pb.line_to(tp.x, tp.y);
                        }
                    }
                    if let Some(tail_path) = tail_pb.finish() {
                        let mut tp = Paint::default();
                        tp.set_color(tail_col);
                        tp.anti_alias = true;
                        let ts = Stroke {
                            width: orb_r * 0.95,
                            line_cap: LineCap::Round,
                            line_join: LineJoin::Round,
                            ..Stroke::default()
                        };
                        pixmap.stroke_path(&tail_path, &tp, &ts, xform, None);
                        if let Some(gb) = glow_buf.as_deref_mut() {
                            let gs = Stroke {
                                width: orb_r * 1.35,
                                line_cap: LineCap::Round,
                                line_join: LineJoin::Round,
                                ..Stroke::default()
                            };
                            gb.stroke_path(&tail_path, &tp, &gs, glow_xform, None);
                        }
                    }

                    // Soft outer halo
                    if let Some(halo) = PathBuilder::from_circle(head.x, head.y, orb_r * 1.85) {
                        let mut hp = Paint::default();
                        hp.set_color(halo_col);
                        hp.anti_alias = true;
                        pixmap.fill_path(&halo, &hp, FillRule::Winding, xform, None);
                    }
                    // Main energy bead
                    if let Some(bead) = PathBuilder::from_circle(head.x, head.y, orb_r) {
                        let mut bp = Paint::default();
                        bp.set_color(accent);
                        bp.anti_alias = true;
                        pixmap.fill_path(&bead, &bp, FillRule::Winding, xform, None);
                        if matches!(cfg.theme, Theme::Engraving | Theme::TintedEngraving) {
                            let mut rp = Paint::default();
                            rp.set_color(cfg.ink);
                            rp.anti_alias = true;
                            let rs = Stroke {
                                width: 1.4,
                                ..Stroke::default()
                            };
                            pixmap.stroke_path(&bead, &rp, &rs, xform, None);
                        }
                    }
                    // Bright top-left specular core
                    if let Some(core) = PathBuilder::from_circle(
                        head.x - orb_r * 0.16,
                        head.y - orb_r * 0.16,
                        orb_r * 0.44,
                    ) {
                        let mut cp = Paint::default();
                        cp.set_color(core_col);
                        cp.anti_alias = true;
                        pixmap.fill_path(&core, &cp, FillRule::Winding, xform, None);
                    }
                    if let Some(gb) = glow_buf.as_deref_mut() {
                        if let Some(g_orb) = PathBuilder::from_circle(head.x, head.y, orb_r * 2.0) {
                            let mut gp = Paint::default();
                            gp.set_color(accent);
                            gp.anti_alias = true;
                            gb.fill_path(&g_orb, &gp, FillRule::Winding, glow_xform, None);
                        }
                    }

                    d += spacing;
                }
            }
        }
        SchematicNode::Chamber {
            center,
            width,
            height,
            pulse_hz,
            gears,
            active_color,
            break_event,
            ..
        } => {
            let accent = cfg.accent(*active_color);
            let phase = fracture::evaluate_break_phase(break_event.as_ref(), timing.real_time);
            let c_base = Vec2::from_arr(*center);
            let pulse_sin = (timing.real_time * *pulse_hz * PI * 2.0).sin();
            let pulse = 1.0 + pulse_sin * 0.045;
            let hw = width * 0.5 * pulse;
            let hh = height * 0.5 * pulse;
            let bevel = hw.min(hh) * 0.22;

            let c = match phase {
                fracture::BreakPhase::Stress { progress } => {
                    let s = break_event
                        .as_ref()
                        .and_then(|b| b.seed)
                        .map(|v| v as u32)
                        .unwrap_or(2000 + idx * 13);
                    c_base.add(fracture::stress_tremor(timing.real_time, progress, s))
                }
                _ => c_base,
            };
            let poly = build_beveled_rect_poly(c, hw, hh, bevel);

            if let fracture::BreakPhase::Broken { dt } = phase {
                let Some(be) = break_event.as_ref() else {
                    return;
                };
                let impact = fracture::resolve_impact_world(&poly, be.impact_point);
                fracture::draw_shattered_polygon(
                    pixmap,
                    glow_buf.as_deref_mut(),
                    &poly,
                    impact,
                    dt,
                    be,
                    cfg.chamber_fill,
                    cfg.chamber_shadow,
                    false,
                    None,
                    ground_y,
                    accent,
                    cfg,
                    xform,
                    glow_xform,
                );
                return;
            }

            // Crisp ~18-20% bottom-and-right rim shadow drawn strictly underneath internal details
            let rim_shadow = build_rim_shadow_poly(
                c.x - hw,
                c.y - hh,
                c.x + hw,
                c.y + hh,
                width * 0.18,
                height * 0.20,
            );
            draw_shaded_polygon(
                pixmap,
                scratch_mask,
                &poly,
                cfg.chamber_fill,
                Some(cfg.chamber_shadow),
                Some(&rim_shadow),
                cfg.ink,
                10.0,
                false,
                4.0,
                2000 + idx * 13,
                boil_step,
                cfg,
                xform,
            );

            // Recessed inner bezel frame
            let inset = (hw.min(hh) * 0.16).clamp(10.0, 22.0);
            let inner_hw = (hw - inset).max(16.0);
            let inner_hh = (hh - inset).max(16.0);
            let inner_bevel = (bevel * 0.72).max(4.0);
            let inner_poly = build_beveled_rect_poly(c, inner_hw, inner_hh, inner_bevel);
            let mut recess_col = cfg.chamber_shadow;
            recess_col.set_alpha(match cfg.theme {
                Theme::Blueprint | Theme::KurzgesagtVector => 0.72,
                _ => 0.45,
            });
            draw_poly_fill(pixmap, &inner_poly, recess_col, xform);
            // Subtle inner top-left rim bevel stroke
            let mut bevel_pb = PathBuilder::new();
            bevel_pb.move_to(inner_poly[6].x, inner_poly[6].y);
            bevel_pb.line_to(inner_poly[7].x, inner_poly[7].y);
            bevel_pb.line_to(inner_poly[0].x, inner_poly[0].y);
            bevel_pb.line_to(inner_poly[1].x, inner_poly[1].y);
            if let Some(bp) = bevel_pb.finish() {
                let mut bp_paint = Paint::default();
                let mut hc = pipe_highlight_color(cfg);
                hc.set_alpha(0.35);
                bp_paint.set_color(hc);
                bp_paint.anti_alias = true;
                let bs = Stroke {
                    width: 1.8,
                    line_cap: LineCap::Round,
                    ..Stroke::default()
                };
                pixmap.stroke_path(&bp, &bp_paint, &bs, xform, None);
            }
            draw_poly_stroke(pixmap, &inner_poly, cfg.ink_soft, 2.0, xform);

            // 4 corner bolts / rivets on outer flange
            let bolt_r = (inset * 0.30).clamp(3.6, 6.2);
            let bx_off = hw - inset * 0.62;
            let by_off = hh - inset * 0.62;
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                draw_bolt(
                    pixmap,
                    Vec2::new(c.x + sx * bx_off, c.y + sy * by_off),
                    bolt_r,
                    cfg.pipe_fill,
                    cfg.ink,
                    xform,
                );
            }

            // Optional meshing rotating procedural gears inside recessed bezel
            if *gears > 0 {
                let gear_specs =
                    compute_chamber_gears(c, inner_hw, inner_hh, *gears, timing.real_time, *pulse_hz);
                let gear_fill = match cfg.theme {
                    Theme::KurzgesagtVector => Color::from_rgba8(242, 162, 42, 255),
                    Theme::Blueprint => Color::from_rgba8(32, 78, 128, 240),
                    Theme::TintedEngraving => Color::from_rgba8(146, 160, 164, 255),
                    Theme::Engraving => Color::from_rgba8(204, 192, 166, 255),
                    Theme::MangaBw => Color::from_rgba8(186, 184, 178, 255),
                };
                for g in &gear_specs {
                    let gpoly = build_gear_polygon(g.center, g.pitch_r, g.teeth, g.angle_rad);
                    draw_poly_fill(pixmap, &gpoly, gear_fill, xform);
                    draw_poly_stroke(pixmap, &gpoly, cfg.ink, 1.8, xform);
                    if let Some(hub) = PathBuilder::from_circle(g.center.x, g.center.y, g.pitch_r * 0.42) {
                        let mut hp = Paint::default();
                        hp.set_color(cfg.chamber_shadow);
                        hp.anti_alias = true;
                        pixmap.fill_path(&hub, &hp, FillRule::Winding, xform, None);
                        let mut sp = Paint::default();
                        sp.set_color(cfg.ink);
                        sp.anti_alias = true;
                        let st = Stroke {
                            width: 1.5,
                            ..Stroke::default()
                        };
                        pixmap.stroke_path(&hub, &sp, &st, xform, None);
                    }
                    if let Some(axle) = PathBuilder::from_circle(g.center.x, g.center.y, g.pitch_r * 0.16) {
                        let mut ap = Paint::default();
                        ap.set_color(cfg.ink);
                        ap.anti_alias = true;
                        pixmap.fill_path(&axle, &ap, FillRule::Winding, xform, None);
                    }
                }
            }

            // Multi-ring pulsing energy core (shifted right when gears are mounted on left)
            let accent = cfg.accent(*active_color);
            let core_center = if *gears >= 2 {
                Vec2::new(c.x + inner_hw * 0.44, c.y)
            } else {
                c
            };
            let max_r = if *gears >= 2 {
                inner_hh.min(inner_hw * 0.46)
            } else {
                inner_hw.min(inner_hh)
            };
            let r_core = max_r * 0.48 * (1.0 + 0.06 * pulse_sin);

            // Outer rotating segmented technical ring
            let rot = timing.real_time * (*pulse_hz).max(0.4) * 0.9;
            let mut seg_col = accent;
            seg_col.set_alpha(seg_col.alpha() * 0.72);
            for s in 0..4u32 {
                let a0 = rot + s as f32 * (PI * 0.5) + 0.18;
                let a1 = a0 + 0.96;
                draw_arc_segment(pixmap, core_center, r_core * 1.32, a0, a1, seg_col, 2.4, xform);
            }

            // Soft translucent inner core fill
            if let Some(inner_c) = PathBuilder::from_circle(core_center.x, core_center.y, r_core * 0.92) {
                let mut fp = Paint::default();
                let mut fc = accent;
                fc.set_alpha(fc.alpha() * 0.24);
                fp.set_color(fc);
                fp.anti_alias = true;
                pixmap.fill_path(&inner_c, &fp, FillRule::Winding, xform, None);
            }

            // Main pulsing accent ring
            if let Some(circle) = PathBuilder::from_circle(core_center.x, core_center.y, r_core) {
                let mut paint = Paint::default();
                paint.set_color(accent);
                paint.anti_alias = true;
                let stroke = Stroke {
                    width: match cfg.theme {
                        Theme::Blueprint | Theme::KurzgesagtVector => 4.0,
                        _ => 3.2,
                    },
                    ..Stroke::default()
                };
                pixmap.stroke_path(&circle, &paint, &stroke, xform, None);
                if let Some(gb) = glow_buf.as_deref_mut() {
                    let g_stroke = Stroke {
                        width: 7.5,
                        ..Stroke::default()
                    };
                    gb.stroke_path(&circle, &paint, &g_stroke, glow_xform, None);
                }
            }

            // Inner concentric ring + bright pip
            if let Some(pip) = PathBuilder::from_circle(core_center.x, core_center.y, r_core * 0.34) {
                let mut pp = Paint::default();
                pp.set_color(accent);
                pp.anti_alias = true;
                pixmap.fill_path(&pip, &pp, FillRule::Winding, xform, None);
                if let Some(hot) = PathBuilder::from_circle(
                    core_center.x - r_core * 0.08,
                    core_center.y - r_core * 0.08,
                    r_core * 0.14,
                ) {
                    let mut hp = Paint::default();
                    hp.set_color(Color::from_rgba8(255, 252, 240, 245));
                    hp.anti_alias = true;
                    pixmap.fill_path(&hot, &hp, FillRule::Winding, xform, None);
                }
                if let Some(gb) = glow_buf.as_deref_mut() {
                    gb.fill_path(&pip, &pp, FillRule::Winding, glow_xform, None);
                }
            }

            if let fracture::BreakPhase::Stress { progress } = phase {
                let impact = fracture::resolve_impact_world(
                    &poly,
                    break_event.as_ref().and_then(|b| b.impact_point),
                );
                let s = break_event
                    .as_ref()
                    .and_then(|b| b.seed)
                    .map(|v| v as u32)
                    .unwrap_or(2000 + idx * 13);
                fracture::draw_stress_cracks(
                    pixmap,
                    glow_buf.as_deref_mut(),
                    &poly,
                    impact,
                    progress,
                    s,
                    accent,
                    cfg,
                    xform,
                    glow_xform,
                );
            }
        }
        SchematicNode::GlassBottle {
            center,
            width,
            height,
            active_color,
            fill_level,
            break_event,
            ..
        } => {
            let accent = cfg.accent(*active_color);
            fracture::draw_glass_bottle(
                pixmap,
                glow_buf.as_deref_mut(),
                Vec2::from_arr(*center),
                *width,
                *height,
                *fill_level,
                accent,
                break_event.as_ref(),
                timing.real_time,
                ground_y,
                idx,
                cfg,
                xform,
                glow_xform,
            );
        }
        SchematicNode::MembraneOrb {
            center,
            radius,
            active_color,
            wobble_hz,
            break_event,
            ..
        } => {
            let accent = cfg.accent(*active_color);
            fracture::draw_membrane_orb(
                pixmap,
                glow_buf.as_deref_mut(),
                Vec2::from_arr(*center),
                *radius,
                *wobble_hz,
                accent,
                break_event.as_ref(),
                timing.real_time,
                ground_y,
                idx,
                cfg,
                xform,
                glow_xform,
            );
        }
        SchematicNode::Vessel {
            points,
            radius,
            active_color,
            flow_speed,
            ..
        } => {
            bio::draw_vessel(
                pixmap,
                glow_buf.as_deref_mut(),
                points,
                *radius,
                active_color,
                *flow_speed,
                timing.real_time,
                idx,
                cfg,
                xform,
                glow_xform,
            );
        }
        SchematicNode::TissueLayer {
            rect,
            rows,
            active_color,
            breach_x,
            breach_width,
            ..
        } => {
            bio::draw_tissue_layer(
                pixmap,
                glow_buf.as_deref_mut(),
                *rect,
                *rows,
                active_color,
                *breach_x,
                *breach_width,
                idx,
                cfg,
                xform,
                glow_xform,
            );
        }
        SchematicNode::CutawayLens {
            center,
            radius,
            label,
            active_color,
            ..
        } => {
            bio::draw_cutaway_lens(
                pixmap,
                glow_buf.as_deref_mut(),
                text,
                Vec2::from_arr(*center),
                *radius,
                label,
                active_color,
                cfg,
                xform,
                glow_xform,
            );
        }
        SchematicNode::Neuron {
            soma,
            axon_end,
            radius,
            myelin_segments,
            active_color,
            impulse_times,
            impulse_duration,
            ..
        } => {
            bio::draw_neuron(
                pixmap,
                glow_buf.as_deref_mut(),
                Vec2::from_arr(*soma),
                Vec2::from_arr(*axon_end),
                *radius,
                *myelin_segments,
                active_color,
                impulse_times,
                *impulse_duration,
                timing.real_time,
                idx,
                cfg,
                xform,
                glow_xform,
            );
        }
        SchematicNode::SynapseReceptor {
            center,
            width,
            active_color,
            ligand_color,
            mode,
            dock_at,
            open_duration,
            ..
        } => {
            bio::draw_synapse_receptor(
                pixmap,
                glow_buf.as_deref_mut(),
                Vec2::from_arr(*center),
                *width,
                active_color,
                ligand_color.as_deref(),
                *mode,
                *dock_at,
                *open_duration,
                timing.real_time,
                idx,
                cfg,
                xform,
                glow_xform,
            );
        }
        SchematicNode::DnaHelix {
            from,
            to,
            width,
            turns,
            active_color,
            spin_hz,
            unzip_at,
            unzip_duration,
            ..
        } => {
            bio::draw_dna_helix(
                pixmap,
                glow_buf.as_deref_mut(),
                Vec2::from_arr(*from),
                Vec2::from_arr(*to),
                *width,
                *turns,
                active_color,
                *spin_hz,
                *unzip_at,
                *unzip_duration,
                timing.real_time,
                idx,
                cfg,
                xform,
                glow_xform,
            );
        }
        SchematicNode::Arrow {
            from,
            to,
            pulse,
            active_color,
            ..
        } => {
            let a = Vec2::from_arr(*from);
            let b = Vec2::from_arr(*to);
            let shift = if *pulse {
                (timing.real_time * 6.0).sin() * 8.0
            } else {
                0.0
            };
            let dir = b.sub(a).norm();
            let perp = dir.perp();
            let p0 = a.add(dir.scale(shift));
            let p1 = b.add(dir.scale(shift));
            let accent = cfg.accent(*active_color);

            draw_theme_stroke(
                pixmap,
                &[p0, p1],
                4.4,
                0.15,
                0.05,
                3000 + idx,
                boil_step,
                0.9,
                accent,
                cfg,
                xform,
            );
            let head = [
                p1.sub(dir.scale(22.0)).add(perp.scale(13.0)),
                p1,
                p1.sub(dir.scale(22.0)).sub(perp.scale(13.0)),
            ];
            draw_theme_stroke(
                pixmap,
                &head,
                4.2,
                0.2,
                0.2,
                3050 + idx,
                boil_step,
                0.7,
                accent,
                cfg,
                xform,
            );
            if let Some(gb) = glow_buf.as_deref_mut() {
                draw_theme_stroke(
                    gb,
                    &[p0, p1],
                    7.5,
                    0.15,
                    0.05,
                    3000 + idx,
                    boil_step,
                    0.6,
                    accent,
                    cfg,
                    glow_xform,
                );
            }
        }
        SchematicNode::CalloutBox {
            id,
            rect,
            title,
            lines,
            leader_to,
            active_color,
            t_start,
            t_end,
            ..
        } => {
            let (wipe_e, alpha) = evaluate_callout_anim(timing.real_time, *t_start, *t_end, None);
            if alpha > 0.01 {
                draw_callout_box_animated(
                    pixmap,
                    glow_buf,
                    text,
                    id,
                    *rect,
                    title.as_deref(),
                    lines,
                    *leader_to,
                    *active_color,
                    wipe_e,
                    alpha,
                    cfg,
                    xform,
                    glow_xform,
                );
            }
        }
        SchematicNode::Waveform {
            rect,
            freq_hz,
            label,
            active_color,
            spike_at,
            spikes,
            ..
        } => {
            let [x, y, w, h] = *rect;
            let accent = cfg.accent(*active_color);
            draw_crisp_panel_box(
                pixmap,
                x,
                y,
                w,
                h,
                (w * 0.14).min(30.0),
                (h * 0.16).min(22.0),
                cfg.panel_fill,
                cfg.panel_shadow,
                cfg.ink_soft,
                2.6,
                xform,
            );

            // Merge legacy `spike_at` and multi-spike `spikes` deduplicated within 0.02s
            let mut merged_spikes: Vec<f32> = Vec::with_capacity(spikes.len() + 1);
            if let Some(t0) = *spike_at {
                merged_spikes.push(t0);
            }
            for &ts in spikes {
                if !merged_spikes.iter().any(|&ex| (ex - ts).abs() < 0.02) {
                    merged_spikes.push(ts);
                }
            }

            let top_bar_h = (h * 0.22).clamp(22.0, 30.0);
            let plot_x = x + 14.0;
            let plot_y = y + top_bar_h + 6.0;
            let plot_w = (w - 28.0).max(20.0);
            let plot_h = (h - top_bar_h - 18.0).max(20.0);
            let mid_y = plot_y + plot_h * 0.5;

            // Oscilloscope subtle grid lines
            let mut grid_pb = PathBuilder::new();
            for frac in [0.25f32, 0.5, 0.75] {
                let gy = plot_y + plot_h * frac;
                grid_pb.move_to(plot_x, gy);
                grid_pb.line_to(plot_x + plot_w, gy);
            }
            for col in 1..6u32 {
                let gx = plot_x + plot_w * (col as f32 / 6.0);
                grid_pb.move_to(gx, plot_y);
                grid_pb.line_to(gx, plot_y + plot_h);
            }
            if let Some(gp) = grid_pb.finish() {
                let mut gpaint = Paint::default();
                let mut gc = cfg.ink_soft;
                gc.set_alpha(0.24);
                gpaint.set_color(gc);
                gpaint.anti_alias = true;
                let gs = Stroke {
                    width: 1.0,
                    ..Stroke::default()
                };
                pixmap.stroke_path(&gp, &gpaint, &gs, xform, None);
            }

            // Tiny history tick markers along bottom edge for every registered spike event
            if merged_spikes.len() > 1 {
                let max_t = merged_spikes
                    .iter()
                    .copied()
                    .fold(timing.real_time.max(1.0), f32::max)
                    + 0.8;
                for &st in &merged_spikes {
                    let tx = plot_x + (st / max_t).clamp(0.03, 0.97) * plot_w;
                    let mut tpb = PathBuilder::new();
                    tpb.move_to(tx, plot_y + plot_h);
                    tpb.line_to(tx, plot_y + plot_h - 7.0);
                    if let Some(tp) = tpb.finish() {
                        let mut tpaint = Paint::default();
                        tpaint.set_color(if timing.real_time >= st - 0.04 {
                            cfg.crimson
                        } else {
                            cfg.ink_soft
                        });
                        tpaint.anti_alias = true;
                        pixmap.stroke_path(
                            &tp,
                            &tpaint,
                            &Stroke {
                                width: 2.2,
                                line_cap: LineCap::Round,
                                ..Stroke::default()
                            },
                            xform,
                            None,
                        );
                    }
                }
            }

            // Live status indicator + monospace label
            let is_spiking = merged_spikes
                .iter()
                .any(|&t0| timing.real_time >= t0 - 0.04 && timing.real_time <= t0 + 0.55);
            let dot_col = if is_spiking { cfg.crimson } else { accent };
            if let Some(dot) = PathBuilder::from_circle(x + 18.0, y + top_bar_h * 0.56, 4.5) {
                let mut dp = Paint::default();
                dp.set_color(dot_col);
                dp.anti_alias = true;
                pixmap.fill_path(&dot, &dp, FillRule::Winding, xform, None);
                if let Some(gb) = glow_buf.as_deref_mut() {
                    gb.fill_path(&dot, &dp, FillRule::Winding, glow_xform, None);
                }
            }
            let scale = xform.sx.max(0.05);
            let lbl = label.as_deref().unwrap_or("SIGNAL TRACE");
            let lpos = world_to_screen(Vec2::new(x + 30.0, y + top_bar_h * 0.76), xform);
            let lmax_x = world_to_screen(Vec2::new(x + w - 12.0, y), xform).x;
            text.draw_text(
                pixmap,
                FontStyle::Mono,
                lbl,
                lpos.x,
                lpos.y,
                (14.5 * scale).clamp(8.5, 28.0),
                panel_text_color(cfg),
                Some(lmax_x),
            );

            // Sample 96-point animated signal wave
            const SAMPLES: usize = 96;
            let amp = plot_h * 0.44;
            let mut wave_pb = PathBuilder::new();
            let mut area_pb = PathBuilder::new();
            let mut peak_pt = Vec2::new(plot_x, mid_y);
            let mut peak_abs = 0.0f32;
            for i in 0..=SAMPLES {
                let u = i as f32 / SAMPLES as f32;
                let s =
                    evaluate_waveform_sample_multi(u, timing.real_time, *freq_hz, &merged_spikes);
                let px = plot_x + u * plot_w;
                let py = mid_y - s * amp;
                if s.abs() > peak_abs {
                    peak_abs = s.abs();
                    peak_pt = Vec2::new(px, py);
                }
                if i == 0 {
                    wave_pb.move_to(px, py);
                    area_pb.move_to(px, mid_y);
                    area_pb.line_to(px, py);
                } else {
                    wave_pb.line_to(px, py);
                    area_pb.line_to(px, py);
                }
            }
            area_pb.line_to(plot_x + plot_w, mid_y);
            area_pb.close();

            if let Some(area_path) = area_pb.finish() {
                let mut ap = Paint::default();
                let mut ac = accent;
                ac.set_alpha(ac.alpha() * 0.16);
                ap.set_color(ac);
                ap.anti_alias = true;
                pixmap.fill_path(&area_path, &ap, FillRule::Winding, xform, None);
            }

            if let Some(wave_path) = wave_pb.finish() {
                let mut wp = Paint::default();
                wp.set_color(accent);
                wp.anti_alias = true;
                let ws = Stroke {
                    width: if is_spiking { 3.8 } else { 2.8 },
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                };
                pixmap.stroke_path(&wave_path, &wp, &ws, xform, None);
                if let Some(gb) = glow_buf.as_deref_mut() {
                    let gs = Stroke {
                        width: if is_spiking { 6.5 } else { 4.8 },
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                        ..Stroke::default()
                    };
                    gb.stroke_path(&wave_path, &wp, &gs, glow_xform, None);
                }
            }

            // Highlight peak sample pip (especially vivid during slash impact spike)
            if is_spiking {
                if let Some(pk) = PathBuilder::from_circle(peak_pt.x, peak_pt.y, 5.2) {
                    let mut pkp = Paint::default();
                    pkp.set_color(Color::from_rgba8(255, 250, 232, 255));
                    pkp.anti_alias = true;
                    pixmap.fill_path(&pk, &pkp, FillRule::Winding, xform, None);
                }
            }
        }
        SchematicNode::Bracket {
            from,
            to,
            offset,
            label,
            active_color,
            ..
        } => {
            let a = Vec2::from_arr(*from);
            let b = Vec2::from_arr(*to);
            let diff = b.sub(a);
            let span = diff.len();
            if span <= 1.0 {
                return;
            }
            let dir = diff.scale(1.0 / span);
            let perp = dir.perp();
            let accent = cfg.accent(*active_color);

            let off_sign = if *offset >= 0.0 { 1.0 } else { -1.0 };
            let gap = 5.0 * off_sign;
            let over = 7.0 * off_sign;
            let a_bar = a.add(perp.scale(*offset));
            let b_bar = b.add(perp.scale(*offset));

            // Extension / witness lines + main dimension bar + end ticks
            let mut br_pb = PathBuilder::new();
            br_pb.move_to(a.x + perp.x * gap, a.y + perp.y * gap);
            br_pb.line_to(a_bar.x + perp.x * over, a_bar.y + perp.y * over);
            br_pb.move_to(b.x + perp.x * gap, b.y + perp.y * gap);
            br_pb.line_to(b_bar.x + perp.x * over, b_bar.y + perp.y * over);
            br_pb.move_to(a_bar.x, a_bar.y);
            br_pb.line_to(b_bar.x, b_bar.y);

            // Architectural 45° end tick marks
            let tick = dir.add(perp).norm().scale(8.5);
            br_pb.move_to(a_bar.x - tick.x, a_bar.y - tick.y);
            br_pb.line_to(a_bar.x + tick.x, a_bar.y + tick.y);
            br_pb.move_to(b_bar.x - tick.x, b_bar.y - tick.y);
            br_pb.line_to(b_bar.x + tick.x, b_bar.y + tick.y);

            if let Some(bp) = br_pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(accent);
                paint.anti_alias = true;
                let st = Stroke {
                    width: 2.3,
                    line_cap: LineCap::Round,
                    ..Stroke::default()
                };
                pixmap.stroke_path(&bp, &paint, &st, xform, None);
                if let Some(gb) = glow_buf.as_deref_mut() {
                    let gst = Stroke {
                        width: 4.0,
                        line_cap: LineCap::Round,
                        ..Stroke::default()
                    };
                    gb.stroke_path(&bp, &paint, &gst, glow_xform, None);
                }
            }

            // Centered pill badge + crisp monospace measurement text
            if let Some(txt) = label.as_deref().filter(|s| !s.trim().is_empty()) {
                let scale = xform.sx.max(0.05);
                let px = (15.0 * scale).clamp(8.5, 28.0);
                let (tw_screen, th_screen) = text.measure_text(FontStyle::Mono, txt, px);
                let pill_w = tw_screen / scale + 22.0;
                let pill_h = (th_screen / scale + 10.0).max(24.0);
                let mid = a_bar.lerp(b_bar, 0.5);

                if let Some(pr) = Rect::from_xywh(
                    mid.x - pill_w * 0.5,
                    mid.y - pill_h * 0.5,
                    pill_w,
                    pill_h,
                ) {
                    let rect_path = PathBuilder::from_rect(pr);
                    let mut fp = Paint::default();
                    fp.set_color(cfg.panel_fill);
                    fp.anti_alias = true;
                    pixmap.fill_path(&rect_path, &fp, FillRule::Winding, xform, None);

                    let mut sp = Paint::default();
                    sp.set_color(accent);
                    sp.anti_alias = true;
                    let st = Stroke {
                        width: 1.8,
                        ..Stroke::default()
                    };
                    pixmap.stroke_path(&rect_path, &sp, &st, xform, None);
                }

                let mc = world_to_screen(mid, xform);
                text.draw_text_centered(
                    pixmap,
                    FontStyle::Mono,
                    txt,
                    mc.x,
                    mc.y,
                    px,
                    panel_text_color(cfg),
                );
            }
        }
        SchematicNode::Sprite {
            src,
            center,
            size,
            pivot,
            flip_x,
            flip_y,
            rot_deg,
            tint,
            tint_amount,
            shadow,
            ken_burns,
            filter_quality,
            meta,
            ..
        } => {
            let Some(src_pix) = assets.get(src) else {
                return;
            };
            let sw = src_pix.width();
            let sh = src_pix.height();
            let sprite_xf = assets::compute_sprite_transform(
                sw as f32,
                sh as f32,
                *center,
                *size,
                *pivot,
                *flip_x,
                *flip_y,
                *rot_deg,
                ken_burns.as_ref(),
                meta,
                timing.real_time,
                scene_duration,
            );
            let draw_xf = xform.pre_concat(sprite_xf);
            let fq = filter_quality.to_skia();

            // Optional cached pre-blurred drop shadow pass (1 blit instead of 17 taps/frame)
            if let Some(sh_spec) = shadow {
                if let Ok(sh_col) = crate::subtitles::parse_subtitle_color(&sh_spec.color) {
                    if sh_col.alpha() > 0.01 {
                        let key = (src.clone(), sh_spec.color.clone(), sh_spec.blur.to_bits());
                        let (sh_pix, pad) = shadow_cache
                            .entry(key)
                            .or_insert_with(|| {
                                assets::build_blurred_shadow_pixmap(src_pix, sh_col, sh_spec.blur)
                            });
                        let pad_f = *pad as f32;
                        let sh_xf = xform
                            .pre_concat(Transform::from_translate(
                                sh_spec.offset[0],
                                sh_spec.offset[1],
                            ))
                            .pre_concat(sprite_xf)
                            .pre_concat(Transform::from_translate(-pad_f, -pad_f));
                        let sh_paint = PixmapPaint {
                            opacity: 1.0,
                            blend_mode: tiny_skia::BlendMode::SourceOver,
                            quality: fq,
                        };
                        pixmap.draw_pixmap(0, 0, sh_pix.as_ref(), &sh_paint, sh_xf, None);
                    }
                }
            }

            // Main sprite pass (zero-copy when untinted)
            let eff_tint = meta
                .keyframes
                .tint_amount
                .eval(timing.real_time, *tint_amount)
                .clamp(0.0, 1.0);
            let main_paint = PixmapPaint {
                opacity: 1.0,
                blend_mode: tiny_skia::BlendMode::SourceOver,
                quality: fq,
            };
            if eff_tint > 1e-3 {
                let tint_col = tint
                    .as_deref()
                    .and_then(|s| crate::subtitles::parse_subtitle_color(s).ok())
                    .unwrap_or_else(|| Color::from_rgba8(255, 255, 255, 255));
                let buf = match &mut *sprite_scratch {
                    Some(p) if p.width() == sw && p.height() == sh => p,
                    slot => {
                        *slot = Pixmap::new(sw, sh);
                        slot.as_mut().unwrap()
                    }
                };
                assets::apply_tint_premul(src_pix, tint_col, eff_tint, buf);
                pixmap.draw_pixmap(0, 0, buf.as_ref(), &main_paint, draw_xf, None);
            } else {
                pixmap.draw_pixmap(0, 0, (**src_pix).as_ref(), &main_paint, draw_xf, None);
            }

            // Gentle emissive contribution into half-res glow buffer on glow-enabled themes
            let eff_emissive = meta.effective_emissive(timing.real_time);
            if eff_emissive > 0.05 {
                if let Some(gb) = glow_buf.as_deref_mut() {
                    let g_paint = PixmapPaint {
                        opacity: (eff_emissive * 0.45).clamp(0.0, 1.0),
                        blend_mode: tiny_skia::BlendMode::SourceOver,
                        quality: tiny_skia::FilterQuality::Bilinear,
                    };
                    let g_xf = glow_xform.pre_concat(sprite_xf);
                    gb.draw_pixmap(0, 0, (**src_pix).as_ref(), &g_paint, g_xf, None);
                }
            }
        }
        SchematicNode::ParticleEmitter {
            id,
            center,
            shape,
            motion,
            draw_shape,
            count,
            lifetime,
            size,
            color_stops,
            color_ramp,
            seed,
            meta,
        } => {
            particles::draw_particle_emitter(
                pixmap,
                assets,
                particle_bakes,
                id,
                *center,
                shape,
                motion,
                draw_shape,
                *count,
                *lifetime,
                *size,
                color_stops,
                *color_ramp,
                *seed,
                meta,
                timing.real_time,
                xform,
            );
        }
        SchematicNode::AttractorSwarm {
            id,
            center,
            scale,
            trail_len,
            line_width,
            color_ramp,
            custom_stops,
            yaw_deg,
            yaw_deg_per_s,
            pitch_deg,
            fov_deg,
            meta,
            ..
        } => {
            particles::draw_attractor_swarm(
                pixmap,
                particle_bakes,
                id,
                *center,
                *scale,
                *trail_len,
                *line_width,
                *color_ramp,
                custom_stops,
                *yaw_deg,
                *yaw_deg_per_s,
                *pitch_deg,
                *fov_deg,
                meta,
                timing.real_time,
                xform,
            );
        }
        SchematicNode::StormClouds {
            id,
            storminess,
            storminess_track,
            wind_speed,
            coverage,
            sky_height,
            layers,
            seed,
            ..
        } => {
            let mut eff_storminess = storminess_track.eval(timing.real_time, *storminess);
            for ab in &scene.audio_bindings {
                if ab.target == *id && ab.prop == crate::schema::AudioReactiveProp::Storminess {
                    if let Some(v) = audio_envelopes.eval_binding(ab, timing.real_time) {
                        eff_storminess = v.clamp(0.0, 1.0);
                    }
                }
            }
            weather::draw_storm_clouds(
                pixmap,
                scene_dims.0,
                scene_dims.1,
                eff_storminess,
                *wind_speed,
                *coverage,
                *sky_height,
                *layers,
                *seed,
                timing.real_time,
                cfg,
                xform,
            );
        }
        SchematicNode::Lightning {
            from,
            to,
            color,
            strike_at,
            flash_frames,
            duration,
            branch_depth,
            jaggedness,
            width,
            seed,
            ..
        } => {
            weather::draw_lightning(
                pixmap,
                *from,
                *to,
                color,
                strike_at,
                *flash_frames,
                *duration,
                *branch_depth,
                *jaggedness,
                *width,
                *seed,
                timing.real_time,
                scene_fps,
                xform,
            );
        }
        SchematicNode::Rain {
            intensity,
            angle_deg,
            ground_y: rain_ground_y,
            color,
            splash_ripples,
            seed,
            ..
        } => {
            weather::draw_rain(
                pixmap,
                scene_dims.0,
                scene_dims.1,
                rain_ground_y.unwrap_or(ground_y),
                *intensity,
                *angle_deg,
                color,
                *splash_ripples,
                *seed,
                timing.real_time,
                xform,
            );
        }
        SchematicNode::Sakura {
            style,
            count,
            wind_x,
            fall_speed,
            size,
            color,
            secondary_color,
            dof_foreground,
            seed,
            ..
        } => {
            weather::draw_sakura_drift(
                pixmap,
                scene_dims.0,
                scene_dims.1,
                *style,
                *count,
                *wind_x,
                *fall_speed,
                *size,
                color,
                secondary_color.as_deref(),
                *dof_foreground,
                *seed,
                timing.real_time,
                xform,
            );
        }
        SchematicNode::VectorPath {
            id,
            at,
            scale,
            rot_deg,
            fill,
            stroke,
            clip_to,
            fill_rule,
            trim_start,
            trim_end,
            pen_tip_color,
            pen_tip_radius,
            morph_t,
            screentone,
            ..
        } => {
            vector::draw_vector_path(
                pixmap,
                scratch_mask,
                vector_paths,
                scene,
                id,
                *at,
                *scale,
                *rot_deg,
                fill.as_ref(),
                stroke.as_ref(),
                clip_to.as_deref(),
                *fill_rule,
                trim_start,
                trim_end,
                pen_tip_color.as_deref(),
                *pen_tip_radius,
                morph_t,
                screentone.as_ref(),
                timing.real_time,
                cam_xform,
                xform,
            );
        }
        SchematicNode::SpeechBubble {
            at,
            size,
            text: body_text,
            variant,
            tail_to,
            tail_target_id,
            tail_offset,
            style_color,
            bg_color,
            font_size,
            meta,
            ..
        } => {
            let off = tail_offset.unwrap_or([0.0, 0.0]);
            let live_tail = if let Some(tid) = tail_target_id {
                let actor_pt = scene
                    .actors
                    .iter()
                    .find(|a| a.id == *tid)
                    .map(|a| {
                        let pose = eval_kinematic_state_pub(a, timing.real_time, ground_y);
                        [pose.head.x + off[0], pose.head.y + off[1]]
                    });
                let bio_pt = actor_pt.or_else(|| {
                    scene.bio_agents.iter().find(|b| b.id == *tid).map(|b| {
                        let st = bio::evaluate_bio_state(b, timing.real_time);
                        [st.pos.x + off[0], st.pos.y + off[1]]
                    })
                });
                let prop_pt = bio_pt.or_else(|| {
                    scene.schematics.iter().find(|n| n.id() == tid).map(|n| {
                        let base = n.anchor_origin();
                        let pos = n.meta().keyframes.pos.eval(timing.real_time, base);
                        [pos[0] + off[0], pos[1] + off[1]]
                    })
                });
                prop_pt.or(*tail_to)
            } else {
                *tail_to
            };
            manhwa::draw_speech_bubble(
                pixmap,
                text,
                *at,
                *size,
                body_text,
                *variant,
                live_tail,
                style_color.as_deref(),
                bg_color.as_deref(),
                *font_size,
                meta,
                idx as u64 + 101,
                timing.real_time,
                cfg,
                xform,
            );
        }
        SchematicNode::ActionBackdrop {
            style,
            center,
            center_target_id,
            center_offset,
            inner_radius,
            line_count,
            thickness,
            density_jitter,
            boil_fps,
            angle_deg,
            speed,
            spike_count,
            color,
            bg_color,
            divider_width,
            seed,
            ..
        } => {
            let off = center_offset.unwrap_or([0.0, 0.0]);
            let live_center = if let Some(tid) = center_target_id {
                let actor_pt = scene
                    .actors
                    .iter()
                    .find(|a| a.id == *tid)
                    .map(|a| {
                        let pose = eval_kinematic_state_pub(a, timing.real_time, ground_y);
                        [pose.head.x + off[0], pose.head.y + off[1]]
                    });
                let bio_pt = actor_pt.or_else(|| {
                    scene.bio_agents.iter().find(|b| b.id == *tid).map(|b| {
                        let st = bio::evaluate_bio_state(b, timing.real_time);
                        [st.pos.x + off[0], st.pos.y + off[1]]
                    })
                });
                let prop_pt = bio_pt.or_else(|| {
                    scene.schematics.iter().find(|n| n.id() == tid).map(|n| {
                        let base = n.anchor_origin();
                        let pos = n.meta().keyframes.pos.eval(timing.real_time, base);
                        [pos[0] + off[0], pos[1] + off[1]]
                    })
                });
                prop_pt.unwrap_or(*center)
            } else {
                *center
            };
            vfx::draw_action_backdrop(
                pixmap,
                *style,
                live_center,
                *inner_radius,
                *line_count,
                *thickness,
                *density_jitter,
                *boil_fps,
                *angle_deg,
                *speed,
                *spike_count,
                color.as_deref(),
                bg_color.as_deref(),
                *divider_width,
                *seed,
                timing.real_time,
                cfg,
                xform,
            );
        }
        SchematicNode::SfxText {
            at,
            text: body_text,
            font_size,
            tilt_deg,
            arc_bend,
            fill_color,
            fill_color_bottom,
            outline_color,
            inner_outline_color,
            jitter,
            shake_amp,
            scale_pop,
            seed,
            meta,
            ..
        } => {
            manhwa::draw_sfx_text(
                pixmap,
                text,
                *at,
                body_text,
                *font_size,
                *tilt_deg,
                *arc_bend,
                fill_color,
                fill_color_bottom.as_deref(),
                outline_color,
                inner_outline_color.as_deref(),
                *jitter,
                *shake_amp,
                *scale_pop,
                meta,
                *seed ^ (idx as u64 + 17),
                timing.real_time,
                xform,
            );
        }
        SchematicNode::ImpactBurst {
            at,
            t_trigger,
            style,
            force,
            count,
            seed,
            ground_y: burst_ground_y,
            meta,
            ..
        } => {
            let entity_t = meta.quantize_time(timing.real_time);
            let dt = entity_t - *t_trigger;
            crate::sakuga::draw_impact_burst(
                pixmap,
                *at,
                dt,
                *style,
                *force,
                *count,
                *seed ^ (idx as u64 + 31),
                burst_ground_y.unwrap_or(ground_y),
                cam,
                scene.lighting.light_angle_deg,
                cfg,
                xform,
            );
        }
        SchematicNode::Panel { .. } => {
            // Rendered directly in the top-level world_items loop for clean clip/popout/child access.
        }
        SchematicNode::BoneRig {
            id,
            at,
            scale,
            rot_deg,
            bones,
            ik_constraints,
            attachments,
            verlet_chains,
            face_rig,
            meta,
            ..
        } => {
            let entity_t = meta.quantize_time(timing.real_time);
            crate::rig::draw_bone_rig(
                pixmap,
                assets,
                rig_bakes,
                id,
                bones,
                ik_constraints,
                attachments,
                verlet_chains,
                face_rig.as_ref(),
                audio_envelopes.vo.as_ref(),
                meta.stepped_fps,
                *at,
                *scale,
                *rot_deg,
                entity_t,
                cfg,
                xform,
            );
        }
    }
}

fn sample_polyline(pts: &[Vec2], lens: &[f32], mut dist: f32) -> Vec2 {
    let Some(&last) = pts.last() else {
        return Vec2::default();
    };
    if pts.len() < 2 || lens.is_empty() {
        return last;
    }
    for (i, &l) in lens.iter().enumerate() {
        if dist <= l || i == lens.len() - 1 {
            let u = (dist / l.max(1e-4)).clamp(0.0, 1.0);
            return pts[i].lerp(pts[i + 1], u);
        }
        dist -= l;
    }
    last
}

/// Renders `[start_f, end_f)` sequentially (1T) or via bounded-batch `rayon` parallelism (MT),
/// delivering frames strictly in order `start_f..end_f` to `sink`.
#[cfg_attr(not(test), allow(dead_code))]
#[allow(clippy::too_many_arguments)]
pub fn render_frames<F>(
    scene: &Scene,
    clock: &TimelineClock,
    theme_override: Option<Theme>,
    start_f: u32,
    end_f: u32,
    num_threads: usize,
    subtitles: Option<&SubtitleTrack>,
    sink: F,
) -> Result<(), String>
where
    F: FnMut(u32, &Pixmap) -> Result<(), String>,
{
    let shared_assets = Arc::new(AssetCache::preload_for_scene(scene)?);
    render_frames_with_assets(
        scene,
        clock,
        theme_override,
        start_f,
        end_f,
        num_threads,
        subtitles,
        shared_assets,
        sink,
    )
}

/// Same as `render_frames`, using a caller-provided `Arc<AssetCache>` (for tests / WASM).
/// Renders frames `[start_f, end_f)` in parallel with optional audio envelopes.
#[allow(clippy::too_many_arguments)]
pub fn render_frames_with_audio<F>(
    scene: &Scene,
    clock: &TimelineClock,
    theme_override: Option<Theme>,
    start_f: u32,
    end_f: u32,
    num_threads: usize,
    subtitles: Option<&SubtitleTrack>,
    audio_envelopes: Arc<crate::audio::AudioEnvelopes>,
    sink: F,
) -> Result<(), String>
where
    F: FnMut(u32, &Pixmap) -> Result<(), String>,
{
    let assets = Arc::new(AssetCache::preload_for_scene(scene)?);
    render_frames_with_assets_and_audio(
        scene,
        clock,
        theme_override,
        start_f,
        end_f,
        num_threads,
        subtitles,
        assets,
        audio_envelopes,
        sink,
    )
}

#[cfg_attr(not(test), allow(dead_code))]
#[allow(clippy::too_many_arguments)]
pub fn render_frames_with_assets<F>(
    scene: &Scene,
    clock: &TimelineClock,
    theme_override: Option<Theme>,
    start_f: u32,
    end_f: u32,
    num_threads: usize,
    subtitles: Option<&SubtitleTrack>,
    shared_assets: Arc<AssetCache>,
    sink: F,
) -> Result<(), String>
where
    F: FnMut(u32, &Pixmap) -> Result<(), String>,
{
    render_frames_with_assets_and_audio(
        scene,
        clock,
        theme_override,
        start_f,
        end_f,
        num_threads,
        subtitles,
        shared_assets,
        Arc::new(crate::audio::AudioEnvelopes::default()),
        sink,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render_frames_with_assets_and_audio<F>(
    scene: &Scene,
    clock: &TimelineClock,
    theme_override: Option<Theme>,
    start_f: u32,
    end_f: u32,
    num_threads: usize,
    subtitles: Option<&SubtitleTrack>,
    shared_assets: Arc<AssetCache>,
    shared_audio: Arc<crate::audio::AudioEnvelopes>,
    mut sink: F,
) -> Result<(), String>
where
    F: FnMut(u32, &Pixmap) -> Result<(), String>,
{
    let total_frames = end_f.saturating_sub(start_f);
    if total_frames == 0 {
        return Ok(());
    }

    if num_threads <= 1 || cfg!(not(feature = "parallel")) {
        let mut ctx = RenderContext::new_with_assets(
            scene,
            scene.width,
            scene.height,
            theme_override,
            shared_assets,
        );
        ctx.scratch.audio_envelopes = shared_audio;
        for f in start_f..end_f {
            render_frame_into_with_subtitles(&mut ctx, scene, clock, f, subtitles);
            sink(f, &ctx.pixmap)?;
        }
        return Ok(());
    }

    #[cfg(feature = "parallel")]
    {
        let theme = theme_override.unwrap_or(scene.theme);
        let cfg = ThemeConfig::for_theme(theme);
        let preset = scene.resolved_depth_preset(theme);
        let shared_backdrop = Arc::new(BackdropCache::new_with_depth(
            scene.width,
            scene.height,
            &cfg,
            preset,
        ));
        let shared_bakes = Arc::new(ParticleBakeCache::prebake_for_scene(scene));
        let shared_vectors = Arc::new(VectorPathCache::preparse_for_scene(scene));
        let shared_rigs = Arc::new(crate::rig::RigBakeCache::prebake_for_scene(scene));
        let shared_shots = PreparedShot::build_all(scene, scene.width, scene.height, theme_override);
        // Bounded batch (`batch_size = num_threads`) keeps Peak RAM tightly bounded on 1080p runs.
        let batch_size = num_threads.min(total_frames as usize).max(1);
        let mut batch_pixmaps: Vec<Pixmap> = (0..batch_size)
            .map(|_| Pixmap::new(scene.width, scene.height).expect("valid batch pixmap dims"))
            .collect();

        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(num_threads)
            .build()
            .map_err(|e| format!("Failed to build rayon thread pool: {}", e))?;

        let mut cursor = start_f;
        while cursor < end_f {
            let count = ((end_f - cursor) as usize).min(batch_size);
            let bd = Arc::clone(&shared_backdrop);
            let assets = Arc::clone(&shared_assets);
            let bakes = Arc::clone(&shared_bakes);
            let vectors = Arc::clone(&shared_vectors);
            let rigs = Arc::clone(&shared_rigs);
            let audio = Arc::clone(&shared_audio);
            let shots = Arc::clone(&shared_shots);
            pool.install(|| {
                batch_pixmaps[..count]
                    .par_iter_mut()
                    .enumerate()
                    .for_each_init(
                        || {
                            let mut ws = WorkerScratch::new_with_shots(
                                scene.width,
                                scene.height,
                                theme,
                                Arc::clone(&bd),
                                Arc::clone(&assets),
                                Arc::clone(&bakes),
                                Arc::clone(&vectors),
                                Arc::clone(&rigs),
                                Arc::clone(&shots),
                            );
                            ws.audio_envelopes = Arc::clone(&audio);
                            ws
                        },
                        |scratch, (offset, pix)| {
                            render_frame_into_pixmap(
                                pix,
                                scratch,
                                scene,
                                clock,
                                cursor + offset as u32,
                                subtitles,
                            );
                        },
                    );
            });

            for (offset, pix) in batch_pixmaps[..count].iter().enumerate() {
                sink(cursor + offset as u32, pix)?;
            }
            cursor += count as u32;
        }
    }

    #[cfg(not(feature = "parallel"))]
    {
        let _ = (total_frames, &shared_assets, &shared_audio, &mut sink);
    }

    Ok(())
}

/// Renders a single full-resolution frame with optional subtitles and audio envelopes.
pub fn render_single_frame_with_audio(
    scene: &Scene,
    time: f32,
    theme_override: Option<Theme>,
    subtitles: Option<&SubtitleTrack>,
    audio_envelopes: Arc<crate::audio::AudioEnvelopes>,
) -> Pixmap {
    let assets = Arc::new(AssetCache::preload_for_scene(scene).unwrap_or_default());
    let clock = TimelineClock::build(scene);
    let mut ctx = RenderContext::new_with_assets(scene, scene.width, scene.height, theme_override, assets);
    ctx.scratch.audio_envelopes = audio_envelopes;
    let frame = (time.clamp(0.0, scene.duration) * scene.fps as f32).round() as u32;
    render_frame_into_with_subtitles(&mut ctx, scene, &clock, frame, subtitles);
    ctx.pixmap
}

/// Renders a single full-resolution frame at `time` seconds with optional bilingual subtitles.
#[cfg_attr(not(test), allow(dead_code))]
pub fn render_single_frame_with_subtitles(
    scene: &Scene,
    time: f32,
    theme_override: Option<Theme>,
    subtitles: Option<&SubtitleTrack>,
) -> Pixmap {
    let assets = Arc::new(AssetCache::preload_for_scene(scene).unwrap_or_default());
    render_single_frame_with_assets(scene, time, theme_override, subtitles, assets)
}

/// Renders a single frame using a caller-provided `Arc<AssetCache>`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn render_single_frame_with_assets(
    scene: &Scene,
    time: f32,
    theme_override: Option<Theme>,
    subtitles: Option<&SubtitleTrack>,
    assets: Arc<AssetCache>,
) -> Pixmap {
    let clock = TimelineClock::build(scene);
    let mut ctx = RenderContext::new_with_assets(
        scene,
        scene.width,
        scene.height,
        theme_override,
        assets,
    );
    let frame = (time.clamp(0.0, scene.duration) * scene.fps as f32).round() as u32;
    render_frame_into_with_subtitles(&mut ctx, scene, &clock, frame, subtitles);
    ctx.pixmap
}

/// Renders an identical timestamp across all 4 themes into a 2x2 showcase PNG.
pub fn render_theme_sheet_with_subtitles(
    scene: &Scene,
    time: f32,
    subtitles: Option<&SubtitleTrack>,
) -> Pixmap {
    let clock = TimelineClock::build(scene);
    let tile_w = (scene.width / 2).max(320);
    let tile_h = (scene.height / 2).max(180);
    let frame = (time.clamp(0.0, scene.duration) * scene.fps as f32).round() as u32;
    let mut sheet = Pixmap::new(tile_w * 2, tile_h * 2).expect("valid theme sheet dims");
    sheet.fill(Color::from_rgba8(18, 18, 22, 255));

    let themes = [
        Theme::Engraving,
        Theme::Blueprint,
        Theme::TintedEngraving,
        Theme::KurzgesagtVector,
    ];
    let paint = PixmapPaint::default();
    for (i, &t) in themes.iter().enumerate() {
        let mut ctx = RenderContext::new(scene, tile_w, tile_h, Some(t));
        render_frame_into_with_subtitles(&mut ctx, scene, &clock, frame, subtitles);
        let col = (i % 2) as i32;
        let row = (i / 2) as i32;
        sheet.draw_pixmap(
            col * tile_w as i32,
            row * tile_h as i32,
            ctx.pixmap.as_ref(),
            &paint,
            Transform::identity(),
            None,
        );
    }

    draw_sheet_dividers(&mut sheet, tile_w, tile_h);
    sheet
}

fn draw_sheet_dividers_grid(sheet: &mut Pixmap, tile_w: u32, tile_h: u32, cols: u32, rows: u32) {
    let mut div_paint = Paint::default();
    div_paint.set_color(Color::from_rgba8(240, 80, 60, 220));
    let div_stroke = Stroke {
        width: 4.0,
        ..Stroke::default()
    };
    let mut pb = PathBuilder::new();
    for c in 1..cols {
        let x = (tile_w * c) as f32;
        pb.move_to(x, 0.0);
        pb.line_to(x, (tile_h * rows) as f32);
    }
    for r in 1..rows {
        let y = (tile_h * r) as f32;
        pb.move_to(0.0, y);
        pb.line_to((tile_w * cols) as f32, y);
    }
    if let Some(p) = pb.finish() {
        sheet.stroke_path(&p, &div_paint, &div_stroke, Transform::identity(), None);
    }
}

fn draw_sheet_dividers(sheet: &mut Pixmap, tile_w: u32, tile_h: u32) {
    draw_sheet_dividers_grid(sheet, tile_w, tile_h, 2, 2);
}

/// Renders up to 4 timestamps into a 2x2 contact sheet (or 5..=6 into 3x2) with optional audio envelopes.
pub fn render_contact_sheet_with_audio(
    scene: &Scene,
    times: &[f32],
    theme_override: Option<Theme>,
    subtitles: Option<&SubtitleTrack>,
    audio_envelopes: Arc<crate::audio::AudioEnvelopes>,
) -> Pixmap {
    let clock = TimelineClock::build(scene);
    let cols: u32 = if times.len() > 4 { 3 } else { 2 };
    let rows: u32 = 2;
    let max_tiles = (cols * rows) as usize;
    let tile_w = (scene.width / cols).max(320);
    let tile_h = (scene.height / rows).max(180);
    let mut ctx = RenderContext::new(scene, tile_w, tile_h, theme_override);
    ctx.scratch.audio_envelopes = audio_envelopes;
    let mut sheet = Pixmap::new(tile_w * cols, tile_h * rows).expect("valid contact sheet dims");
    sheet.fill(Color::from_rgba8(18, 18, 22, 255));

    let paint = PixmapPaint::default();
    for (i, &t) in times.iter().take(max_tiles).enumerate() {
        let frame = (t.clamp(0.0, scene.duration) * scene.fps as f32).round() as u32;
        render_frame_into_with_subtitles(&mut ctx, scene, &clock, frame, subtitles);
        let col = (i as u32 % cols) as i32;
        let row = (i as u32 / cols) as i32;
        sheet.draw_pixmap(
            col * tile_w as i32,
            row * tile_h as i32,
            ctx.pixmap.as_ref(),
            &paint,
            Transform::identity(),
            None,
        );
    }
    draw_sheet_dividers_grid(&mut sheet, tile_w, tile_h, cols, rows);
    sheet
}

/// Renders up to 4 timestamps into a 2x2 contact sheet, or 5..=6 timestamps into a 3x2 grid.
#[allow(dead_code)]
pub fn render_contact_sheet_with_subtitles(
    scene: &Scene,
    times: &[f32],
    theme_override: Option<Theme>,
    subtitles: Option<&SubtitleTrack>,
) -> Pixmap {
    let clock = TimelineClock::build(scene);
    let cols: u32 = if times.len() > 4 { 3 } else { 2 };
    let rows: u32 = 2;
    let max_tiles = (cols * rows) as usize;
    let tile_w = (scene.width / cols).max(320);
    let tile_h = (scene.height / rows).max(180);
    let mut ctx = RenderContext::new(scene, tile_w, tile_h, theme_override);
    let mut sheet = Pixmap::new(tile_w * cols, tile_h * rows).expect("valid contact sheet dims");
    sheet.fill(Color::from_rgba8(18, 18, 22, 255));

    let paint = PixmapPaint::default();
    for (i, &t) in times.iter().take(max_tiles).enumerate() {
        let frame = (t.clamp(0.0, scene.duration) * scene.fps as f32).round() as u32;
        render_frame_into_with_subtitles(&mut ctx, scene, &clock, frame, subtitles);
        let col = (i as u32 % cols) as i32;
        let row = (i as u32 / cols) as i32;
        sheet.draw_pixmap(
            col * tile_w as i32,
            row * tile_h as i32,
            ctx.pixmap.as_ref(),
            &paint,
            Transform::identity(),
            None,
        );
    }

    draw_sheet_dividers_grid(&mut sheet, tile_w, tile_h, cols, rows);
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipe_elbow_maintains_uniform_thickness() {
        let r = 25.0f32;
        let pts = [
            Vec2::new(0.0, 0.0),
            Vec2::new(200.0, 0.0),
            Vec2::new(200.0, 200.0),
        ];
        let (outer, shadow) = build_pipe_geometry(&pts, r);
        assert!(outer.len() >= 6);
        assert!(shadow.len() >= 6);

        // Check inner corner lies exactly at (200 - r, +r) = (175, 25) with zero pinch
        let has_exact_inner = outer
            .iter()
            .any(|p| (p.x - 175.0).abs() < 0.05 && (p.y - 25.0).abs() < 0.05);
        assert!(
            has_exact_inner,
            "expected exact inner miter at (175, 25), got {:?}",
            outer
        );

        // Check vertical leg width right above endpoint is exactly 2*r = 50
        let end_pts: Vec<&Vec2> = outer.iter().filter(|p| (p.y - 200.0).abs() < 0.05).collect();
        assert_eq!(end_pts.len(), 2);
        let leg_w = (end_pts[0].x - end_pts[1].x).abs();
        assert!((leg_w - 2.0 * r).abs() < 0.05);
    }

    #[test]
    fn all_four_themes_render_without_panic() {
        let scene = Scene::demo_anime();
        let clock = TimelineClock::build(&scene);
        for theme in [
            Theme::Engraving,
            Theme::Blueprint,
            Theme::TintedEngraving,
            Theme::KurzgesagtVector,
        ] {
            let mut ctx = RenderContext::new(&scene, 320, 180, Some(theme));
            render_frame_into(&mut ctx, &scene, &clock, 60);
            assert_eq!(ctx.pixmap.data().len(), 320 * 180 * 4);
        }
    }

    #[test]
    fn pipe_shadow_normal_obeys_top_left_lighting() {
        // Horizontal left->right: shadow on bottom (+y)
        let r = pipe_shadow_normal(Vec2::new(1.0, 0.0));
        assert!(r.y > 0.9, "expected bottom shadow for ->, got {:?}", r);
        // Horizontal right->left: shadow still on bottom (+y)
        let l = pipe_shadow_normal(Vec2::new(-1.0, 0.0));
        assert!(l.y > 0.9, "expected bottom shadow for <-, got {:?}", l);
        // Vertical top->bottom: shadow on right (+x)
        let d = pipe_shadow_normal(Vec2::new(0.0, 1.0));
        assert!(d.x > 0.9, "expected right shadow for down, got {:?}", d);
        // Vertical bottom->top: shadow still on right (+x)
        let u = pipe_shadow_normal(Vec2::new(0.0, -1.0));
        assert!(u.x > 0.9, "expected right shadow for up, got {:?}", u);
    }

    #[test]
    fn gear_and_flange_geometry_are_valid() {
        let gpoly = build_gear_polygon(Vec2::new(100.0, 100.0), 30.0, 10, 0.0);
        assert_eq!(gpoly.len(), 40);

        let gears = compute_chamber_gears(Vec2::new(500.0, 300.0), 120.0, 70.0, 2, 0.5, 1.5);
        assert_eq!(gears.len(), 2);
        let dist = gears[1].center.sub(gears[0].center).len();
        let sum_r = gears[0].pitch_r + gears[1].pitch_r;
        assert!(
            (dist - sum_r).abs() < 0.05,
            "expected meshing pitch circles dist {} == {}",
            dist,
            sum_r
        );

        let pts = [
            Vec2::new(0.0, 0.0),
            Vec2::new(360.0, 0.0),
            Vec2::new(360.0, 240.0),
        ];
        let flanges = compute_pipe_flanges(&pts, 24.0);
        assert!(
            flanges.len() >= 3,
            "expected bend + straight span flanges, got {}",
            flanges.len()
        );
    }

    #[test]
    fn waveform_spike_amplifies_and_decays() {
        let pre = (0..=64)
            .map(|i| evaluate_waveform_sample(i as f32 / 64.0, 1.0, 3.0, Some(1.86)).abs())
            .fold(0.0f32, f32::max);
        let hit = (0..=64)
            .map(|i| evaluate_waveform_sample(i as f32 / 64.0, 1.90, 3.0, Some(1.86)).abs())
            .fold(0.0f32, f32::max);
        let post = (0..=64)
            .map(|i| evaluate_waveform_sample(i as f32 / 64.0, 3.60, 3.0, Some(1.86)).abs())
            .fold(0.0f32, f32::max);
        assert!(hit > pre + 0.3, "expected clear spike hit {} > pre {}", hit, pre);
        assert!(hit > post + 0.3, "expected decay hit {} > post {}", hit, post);
    }

    #[test]
    fn multi_spike_waveform_shows_distinct_peaks() {
        let spikes = [1.5f32, 4.0f32];
        let peak_1 = (0..=64)
            .map(|i| evaluate_waveform_sample_multi(i as f32 / 64.0, 1.54, 3.0, &spikes).abs())
            .fold(0.0f32, f32::max);
        let calm = (0..=64)
            .map(|i| evaluate_waveform_sample_multi(i as f32 / 64.0, 3.00, 3.0, &spikes).abs())
            .fold(0.0f32, f32::max);
        let peak_2 = (0..=64)
            .map(|i| evaluate_waveform_sample_multi(i as f32 / 64.0, 4.04, 3.0, &spikes).abs())
            .fold(0.0f32, f32::max);
        assert!(peak_1 > calm + 0.3, "expected spike #1 {} > calm {}", peak_1, calm);
        assert!(peak_2 > calm + 0.3, "expected spike #2 {} > calm {}", peak_2, calm);
    }

    #[test]
    fn callout_wipe_and_post_break_fade() {
        assert_eq!(evaluate_callout_anim(0.5, Some(1.0), Some(3.0), None), (0.0, 0.0));
        let (w_mid, a_mid) = evaluate_callout_anim(1.09, Some(1.0), Some(3.0), None);
        assert!(w_mid > 0.5 && w_mid < 1.0, "expected mid wipe {}", w_mid);
        assert!(a_mid > 0.5 && a_mid < 1.0, "expected mid alpha {}", a_mid);
        let (w_full, a_full) = evaluate_callout_anim(1.5, Some(1.0), Some(3.0), None);
        assert!((w_full - 1.0).abs() < 1e-4 && (a_full - 1.0).abs() < 1e-4);

        // Post-break fade over 0.45s
        let (_, a_b0) = evaluate_callout_anim(2.0, Some(1.0), Some(4.0), Some(2.0));
        let (_, a_bh) = evaluate_callout_anim(2.225, Some(1.0), Some(4.0), Some(2.0));
        let (_, a_be) = evaluate_callout_anim(2.46, Some(1.0), Some(4.0), Some(2.0));
        assert!((a_b0 - 1.0).abs() < 1e-3);
        assert!(a_bh > 0.3 && a_bh < 0.7, "expected half post-break fade {}", a_bh);
        assert_eq!(a_be, 0.0);
    }

    #[test]
    fn single_frame_and_rayon_batch_are_byte_identical() {
        let yaml = r#"
title: "Determinism Check"
theme: kurzgesagt_vector
width: 640
height: 360
fps: 30
environment:
  - kind: glass_bottle
    id: vial
    at: [420, 260]
    width: 40
    height: 70
  - kind: waveform
    id: wf
    at: [410, 24]
    size: [200, 60]
    label: "TRACE"
beats:
  - label: "MOVE"
    duration: 1.0
    camera: "follow(@hero)"
    callout:
      at: [24, 24]
      title: "TRACK"
      lines: ["Lock"]
      leader_to: "@vial"
      size: [180, 64]
    verbs:
      - verb: enter
        actor: hero
        at: [100, 280]
        to: [340, 280]
        height: 110
        style: stylized_ink
        headgear: hood
        accent: crimson
      - verb: spawn_bio
        id: mac
        kind: macrophage
        at: [520, 180]
        radius: 26
      - verb: spawn_bio
        id: ab
        kind: antibody
        at: [470, 130]
        radius: 14
  - label: "HIT"
    duration: 0.8
    camera: impact_shake
    verbs:
      - verb: slash
        actor: hero
        target: "@vial"
      - verb: shatter_prop
        target: vial
"#;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();
        let target_frame = 24u32;
        let t = target_frame as f32 / scene.fps as f32;

        let single = render_single_frame_with_subtitles(&scene, t, None, None);

        let clock = TimelineClock::build(&scene);
        let mut rayon_hit: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 18, 28, 4, None, |f, pix| {
            if f == target_frame {
                rayon_hit = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(single.data(), rayon_hit.unwrap().as_slice());
    }

    #[test]
    fn parallax_single_frame_vs_rayon_byte_identical() {
        let yaml = r#"
title: "Parallax Determinism"
theme: kurzgesagt_vector
depth_preset: industrial
width: 640
height: 360
fps: 30
beats:
  - label: "PAN"
    duration: 1.5
    camera: "follow(@hero)"
    verbs:
      - verb: enter
        actor: hero
        at: [120, 280]
        to: [520, 280]
        height: 110
        style: stylized_ink
        headgear: hood
"#;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();
        let target_frame = 22u32;
        let t = target_frame as f32 / scene.fps as f32;
        let single = render_single_frame_with_subtitles(&scene, t, None, None);

        let clock = TimelineClock::build(&scene);
        let mut rayon_hit: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 16, 26, 4, None, |f, pix| {
            if f == target_frame {
                rayon_hit = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(single.data(), rayon_hit.unwrap().as_slice());
    }

    #[test]
    fn single_and_multi_thread_frames_are_bit_identical() {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let base = root.join("showcase").join("part_7_demo");

        for (file, start_f, end_f) in [
            ("dsl_bio_explainer.yaml", 40u32, 48u32),
            ("dsl_anime_clash.yaml", 30u32, 36u32),
        ] {
            let scene = crate::dsl::load_scene_or_beatsheet(&base.join(file))
                .expect("part 7 scene loads");
            let clock = TimelineClock::build(&scene);
            let mut frames_1t = Vec::new();
            render_frames(&scene, &clock, None, start_f, end_f, 1, None, |_f, pix| {
                frames_1t.push(pix.data().to_vec());
                Ok(())
            })
            .expect("1T render ok");

            let mut frames_4t = Vec::new();
            render_frames(&scene, &clock, None, start_f, end_f, 4, None, |_f, pix| {
                frames_4t.push(pix.data().to_vec());
                Ok(())
            })
            .expect("4T render ok");

            assert_eq!(frames_1t.len(), frames_4t.len());
            for (i, (a, b)) in frames_1t.iter().zip(frames_4t.iter()).enumerate() {
                assert_eq!(
                    a,
                    b,
                    "1T vs 4T mismatch in {} at frame {}",
                    file,
                    start_f + i as u32
                );
            }
        }
    }

    #[test]
    fn shorts_9_16_neuro_kit_single_vs_rayon_byte_identical() {
        let yaml = r#"
title: "Shorts Neuro Determinism"
theme: kurzgesagt_vector
aspect: shorts
environment:
  - kind: waveform
    id: wf
    at: hud_top_right
    size: [360, 108]
    label: "NEURAL"
  - kind: neuron
    id: n1
    soma: [200, 620]
    axon_end: [880, 620]
    radius: 44
  - kind: synapse_receptor
    id: r1
    at: [540, 1010]
    width: 280
    mode: agonist
  - kind: dna_helix
    id: d1
    from: [200, 1320]
    to: [880, 1320]
    turns: 3.5
beats:
  - label: "FIRE"
    duration: 1.0
    verbs:
      - verb: fire_impulse
        target: n1
        duration: 0.7
  - label: "DOCK"
    duration: 1.2
    verbs:
      - verb: dock_ligand
        target: r1
        mode: agonist
  - label: "UNZIP"
    duration: 1.2
    verbs:
      - verb: unzip_dna
        target: d1
        duration: 1.1
"#;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();
        assert_eq!((scene.width, scene.height), (1080, 1920));
        let srt = "1\n00:00:00,000 --> 00:00:03,400\nAction potential triggers ion channel\nনিউরনের সিগন্যাল চ্যানেল খুলছে\n";
        let track = SubtitleTrack::parse_srt(srt).unwrap();
        let target_frame = 48u32;
        let t = target_frame as f32 / scene.fps as f32;
        let single = render_single_frame_with_subtitles(&scene, t, None, Some(&track));
        let clock = TimelineClock::build(&scene);
        let mut rayon_hit: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 44, 52, 4, Some(&track), |f, pix| {
            if f == target_frame {
                rayon_hit = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(single.data(), rayon_hit.unwrap().as_slice());
    }

    #[test]
    fn z_index_sorting_and_blend_modes_render_deterministically() {
        let yaml = r#"
title: "Layer Lifecycle & Blend Determinism"
version: 2
theme: kurzgesagt_vector
width: 640
height: 360
fps: 30
environment:
  - { kind: membrane_orb, id: back_orb, at: [320, 180], radius: 60, color: cyan, z_index: -1, t_in: 0.0, t_out: 3.0 }
  - { kind: membrane_orb, id: front_orb, at: [320, 180], radius: 42, color: crimson, z_index: 5, t_in: 0.5, t_out: 1.5, fade_in: 0.25, fade_out: 0.25 }
  - { kind: membrane_orb, id: glow_orb, at: [320, 180], radius: 50, color: amber, z_index: 6, blend_mode: add, opacity: 0.85, t_in: 1.0, t_out: 2.0 }
beats:
  - { label: "LAYERS", duration: 3.0, verbs: [] }
"#;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();

        let f_only_back = render_single_frame_with_subtitles(&scene, 0.2, None, None);
        let f_front_on = render_single_frame_with_subtitles(&scene, 0.9, None, None);
        let f_add_glow = render_single_frame_with_subtitles(&scene, 1.3, None, None);
        let f_after_out = render_single_frame_with_subtitles(&scene, 2.5, None, None);

        assert_ne!(f_only_back.data(), f_front_on.data(), "front_orb should draw over back_orb");
        assert_ne!(f_front_on.data(), f_add_glow.data(), "glow_orb add blend should brighten overlap");
        // Verify Add blend increases luminance at center pixel compared to front_orb + back_orb without glow_orb.
        let center_lum = |pix: &Pixmap| {
            let idx = (180 * 640 + 320) * 4;
            let d = pix.data();
            d[idx] as u32 + d[idx + 1] as u32 + d[idx + 2] as u32
        };
        assert!(
            center_lum(&f_add_glow) > center_lum(&f_front_on),
            "expected additive blend to brighten center over front_orb: add={} vs front={}",
            center_lum(&f_add_glow),
            center_lum(&f_front_on)
        );
        // After t_out (t=2.5s), both front_orb and glow_orb disappear.
        assert_ne!(f_after_out.data(), f_add_glow.data(), "expired layers must vanish after t_out");
        assert!(
            center_lum(&f_after_out) > center_lum(&f_front_on),
            "expected bright cyan back_orb exposed after front_orb exits: after={} vs front={}",
            center_lum(&f_after_out),
            center_lum(&f_front_on)
        );

        // Verify 1T vs 4T rayon determinism with offscreen layer_scratch compositing.
        let target_frame = 39u32; // t = 1.3s
        let clock = TimelineClock::build(&scene);
        let mut rayon_hit: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 35, 43, 4, None, |f, pix| {
            if f == target_frame {
                rayon_hit = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(f_add_glow.data(), rayon_hit.unwrap().as_slice());
    }

    #[test]
    fn sprite_arc_cache_shared_across_rayon_threads_byte_identical() {
        let mut sprite_pm = Pixmap::new(96, 96).unwrap();
        let circle = PathBuilder::from_circle(48.0, 48.0, 34.0).unwrap();
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(60, 225, 255, 255));
        paint.anti_alias = true;
        sprite_pm.fill_path(&circle, &paint, FillRule::Winding, Transform::identity(), None);
        let png_bytes = sprite_pm.encode_png().unwrap();

        let mut cache = AssetCache::new();
        let arc_pix = cache
            .register_png_bytes("mem://qa_sprite", &png_bytes)
            .unwrap();
        let shared = Arc::new(cache);

        let yaml = r##"
title: "Sprite Rayon Determinism"
version: 2
theme: kurzgesagt_vector
width: 640
height: 360
fps: 30
environment:
  - kind: sprite
    id: bf
    src: "mem://qa_sprite"
    at: [320, 180]
    size: [140, 140]
    flip_x: true
    rot_deg: 15
    tint: "#FFFFFF"
    tint_amount: 0.0
    shadow: { offset: [8, 10], color: "#040610B0", blur: 4.0 }
    ken_burns: { start_scale: 1.0, end_scale: 1.25 }
    emissive: 0.6
beats:
  - label: "FLASH"
    duration: 2.0
    verbs:
      - { verb: animate, target: bf, prop: tint_amount, from: 0.0, to: 0.9, curve: ease_in_out }
"##;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();

        let target_frame = 30u32; // t = 1.0s
        let single = render_single_frame_with_assets(&scene, 1.0, None, None, Arc::clone(&shared));
        let empty_scene = Scene {
            schematics: vec![],
            ..scene.clone()
        };
        let baseline = render_single_frame_with_assets(&empty_scene, 1.0, None, None, Arc::clone(&shared));
        assert_ne!(single.data(), baseline.data(), "sprite must render visible pixels");

        let clock = TimelineClock::build(&scene);
        let mut rayon_hit: Option<Vec<u8>> = None;
        render_frames_with_assets(
            &scene,
            &clock,
            None,
            26,
            34,
            4,
            None,
            Arc::clone(&shared),
            |f, pix| {
                if f == target_frame {
                    rayon_hit = Some(pix.data().to_vec());
                }
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(single.data(), rayon_hit.unwrap().as_slice());
        // No leaked extra clones of the sprite Pixmap after workers finish.
        assert_eq!(Arc::strong_count(&arc_pix), 2);
    }

    #[test]
    fn bloom_and_emissive_single_vs_rayon_byte_identical() {
        let yaml_base = r#"
title: "Bloom Determinism"
version: 2
theme: kurzgesagt_vector
width: 640
height: 360
fps: 30
environment:
  - { kind: membrane_orb, id: core, at: [320, 180], radius: 55, color: cyan, emissive: 0.0 }
beats:
  - label: "PULSE"
    duration: 2.0
    verbs: []
"#;
        let yaml_bloom = r#"
title: "Bloom Determinism"
version: 2
theme: kurzgesagt_vector
width: 640
height: 360
fps: 30
postfx:
  bloom:
    enabled: true
    threshold: 0.55
    soft_knee: 0.25
    intensity: 1.1
    radius: 1.3
environment:
  - { kind: membrane_orb, id: core, at: [320, 180], radius: 55, color: cyan, emissive: 1.25 }
beats:
  - label: "PULSE"
    duration: 2.0
    verbs:
      - { verb: animate, target: postfx, prop: bloom_intensity, from: 0.6, to: 1.8, curve: ease_in_out }
"#;
        let s_off = crate::dsl::compile_beatsheet(&serde_yaml::from_str(yaml_base).unwrap()).unwrap();
        let s_on = crate::dsl::compile_beatsheet(&serde_yaml::from_str(yaml_bloom).unwrap()).unwrap();

        let f_off = render_single_frame_with_subtitles(&s_off, 1.0, None, None);
        let f_on = render_single_frame_with_subtitles(&s_on, 1.0, None, None);
        assert_ne!(f_off.data(), f_on.data(), "bloom should radiate visibly beyond un-bloomed frame");

        let target_frame = 30u32;
        let clock = TimelineClock::build(&s_on);
        let mut rayon_hit: Option<Vec<u8>> = None;
        render_frames(&s_on, &clock, None, 26, 34, 4, None, |f, pix| {
            if f == target_frame {
                rayon_hit = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(f_on.data(), rayon_hit.unwrap().as_slice());
    }

    #[test]
    fn particles_and_lorenz_swarm_rayon_byte_identical() {
        let yaml = r##"
title: "Particles & Lorenz Rayon"
version: 2
theme: kurzgesagt_vector
width: 640
height: 360
fps: 30
parallax: false
postfx:
  bloom:
    enabled: true
    threshold: 0.45
    intensity: 1.15
    radius: 1.2
environment:
  - kind: particle_emitter
    id: sparks
    at: [180, 180]
    shape: point
    motion: { burst: { speed: 180, spread_deg: 360, gravity: 80 } }
    draw_shape: streak
    count: 1000
    lifetime: 1.8
    size: 2.2
    color_stops: ["#FFFFFF", "#FFE066", "#FF5522", "#44001100"]
    blend_mode: add
    emissive: 1.0
  - kind: attractor_swarm
    id: chaos
    at: [440, 180]
    attractor: lorenz
    count: 200
    epsilon: 0.0005
    trail_len: 32
    line_width: 1.6
    color_ramp: rainbow_spectrum
    yaw_deg_per_s: 11.0
    pitch_deg: 18.0
    scale: 6.0
    blend_mode: add
    emissive: 1.1
beats:
  - label: "FLOW"
    duration: 2.5
    verbs: []
"##;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();

        let target_frame = 45u32; // t = 1.5s
        let single = render_single_frame_with_subtitles(&scene, 1.5, None, None);
        let clock = TimelineClock::build(&scene);
        let mut rayon_hit: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 41, 49, 4, None, |f, pix| {
            if f == target_frame {
                rayon_hit = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(single.data(), rayon_hit.unwrap().as_slice());
    }

    #[test]
    fn step6_3_weather_vfx_dsl_and_rayon_deterministic() {
        let yaml = r##"
title: "Weather VFX Rayon Determinism"
version: 2
theme: kurzgesagt_vector
width: 540
height: 960
fps: 30
postfx:
  bloom:
    enabled: true
    threshold: 0.65
    intensity: 0.95
    radius: 1.2
environment:
  - { kind: storm_clouds, id: sky, storminess: 0.15, wind_speed: 45, layers: 3, z_index: -3, seed: 11 }
  - { kind: rain, id: downpour, intensity: 0.9, angle_deg: 14, ground_y: 720, z_index: 1, seed: 22 }
  - { kind: lightning, id: bolt1, from: [310, 140], to: [250, 720], color: "#A8F0FF", strike_at: [1.0, 2.2], flash_frames: 2, duration: 0.42, emissive: 1.35, z_index: 0, seed: 33 }
  - { kind: sakura, id: petals, count: 60, wind_x: 35, fall_speed: 85, size: 8, z_index: 2, seed: 44 }
  - { kind: snow, id: flurries, count: 40, z_index: 3, seed: 55 }
  - { kind: embers, id: sparks, count: 35, blend_mode: add, emissive: 0.8, z_index: 4, seed: 66 }
beats:
  - label: "STORM_BUILD"
    duration: 2.6
    verbs:
      - { verb: animate, target: sky, prop: storminess, from: 0.05, to: 0.95, curve: ease_in_out }
"##;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();
        scene.validate().expect("weather scene validates cleanly");

        // Compare both calm (t=0.3s) and peak lightning strike (t=1.0s) frames: 1T vs 4T rayon
        let clock = TimelineClock::build(&scene);
        for &(frame, t) in &[(9u32, 0.3f32), (30u32, 1.0f32)] {
            let single = render_single_frame_with_subtitles(&scene, t, None, None);
            let mut rayon_hit: Option<Vec<u8>> = None;
            render_frames(
                &scene,
                &clock,
                None,
                frame.saturating_sub(2),
                frame + 3,
                4,
                None,
                |f, pix| {
                    if f == frame {
                        rayon_hit = Some(pix.data().to_vec());
                    }
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(
                single.data(),
                rayon_hit.unwrap().as_slice(),
                "frame {} (t={}s) must be byte-identical across 1T and 4T rayon",
                frame,
                t
            );
        }

        // Peak lightning strike frame must visibly differ from pre-strike frame due to bolt + flash
        let pre = render_single_frame_with_subtitles(&scene, 0.9333, None, None);
        let peak = render_single_frame_with_subtitles(&scene, 1.0, None, None);
        assert_ne!(pre.data(), peak.data(), "lightning strike must visibly illuminate the frame");
    }

    #[test]
    fn step1_3_multi_scene_cuts_and_rayon_deterministic() {
        let yaml = r##"
title: "Multi-Scene Cuts Determinism"
width: 640
height: 360
fps: 30
theme: tinted_engraving
scenes:
  - id: s1
    theme: tinted_engraving
    environment:
      - { kind: chamber, id: c1, at: [220, 200], width: 150, height: 110, color: crimson }
    beats:
      - { label: "S1", duration: 1.0, verbs: [] }
  - id: s2
    theme: kurzgesagt_vector
    transition_in: { kind: diagonal_slash_wipe, duration: 0.4, angle_deg: -28, edge_color: "#38E8FF" }
    environment:
      - { kind: membrane_orb, id: o1, at: [420, 175], radius: 68, color: cyan, emissive: 0.7 }
    beats:
      - { label: "S2", duration: 1.0, verbs: [] }
  - id: s3
    theme: blueprint
    transition_in: { kind: iris_wipe, duration: 0.4, center: [0.5, 0.5] }
    environment:
      - { kind: dna_helix, id: d1, from: [120, 180], to: [520, 180], width: 32, turns: 3.0, color: amber }
    beats:
      - { label: "S3", duration: 1.0, verbs: [] }
"##;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();
        scene.validate().expect("multi-scene validates");

        let clock = TimelineClock::build(&scene);
        // Check pure shot 1 (0.4s), mid diagonal slash (1.0s), mid iris wipe (2.0s), pure shot 3 (2.6s)
        for &(frame, t) in &[(12u32, 0.4f32), (30u32, 1.0f32), (60u32, 2.0f32), (78u32, 2.6f32)] {
            let single = render_single_frame_with_subtitles(&scene, t, None, None);
            let mut rayon_hit: Option<Vec<u8>> = None;
            render_frames(
                &scene,
                &clock,
                None,
                frame.saturating_sub(2),
                frame + 3,
                4,
                None,
                |f, pix| {
                    if f == frame {
                        rayon_hit = Some(pix.data().to_vec());
                    }
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(
                single.data(),
                rayon_hit.unwrap().as_slice(),
                "multi-scene frame {} (t={}s) must be byte-identical across 1T and 4T rayon",
                frame,
                t
            );
        }

        let shot1 = render_single_frame_with_subtitles(&scene, 0.4, None, None);
        let shot2 = render_single_frame_with_subtitles(&scene, 1.5, None, None);
        let shot3 = render_single_frame_with_subtitles(&scene, 2.6, None, None);
        assert_ne!(shot1.data(), shot2.data(), "theme cut 1->2 must change pixels");
        assert_ne!(shot2.data(), shot3.data(), "theme cut 2->3 must change pixels");
    }

    #[test]
    fn step3_2_vector_path_clip_and_rayon_deterministic() {
        let yaml = r##"
title: "Vector Path Clip & Determinism"
width: 640
height: 360
fps: 30
theme: kurzgesagt_vector
postfx:
  bloom: { enabled: true, threshold: 0.6, intensity: 0.5, radius: 1.0 }
environment:
  - kind: vector_path
    id: badge
    at: [320, 180]
    d: "M -90 -90 H 90 A 20 20 0 0 1 110 -70 V 70 A 20 20 0 0 1 90 90 H -90 A 20 20 0 0 1 -110 70 V -70 A 20 20 0 0 1 -90 -90 Z"
    fill:
      radial_gradient:
        center: [0, 0]
        radius: 130
        stops: [[0.0, "#38E8FF"], [0.6, "#6366F1"], [1.0, "#1E1B4B"]]
    stroke: { color: "#FFFFFF", width: 4 }
    emissive: 0.6
  - kind: vector_path
    id: stripe
    at: [320, 180]
    clip_to: badge
    d: "M -180 60 L 180 -90 L 180 -35 L -180 115 Z"
    fill: "#FF3B7F"
beats:
  - { label: "HOLD", duration: 1.0, verbs: [] }
"##;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();
        scene.validate().expect("vector scene validates");

        let single = render_single_frame_with_subtitles(&scene, 0.5, None, None);
        let clock = TimelineClock::build(&scene);
        let mut rayon_hit: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 13, 18, 4, None, |f, pix| {
            if f == 15 {
                rayon_hit = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(single.data(), rayon_hit.unwrap().as_slice());

        // Corner far outside the clipped badge must NOT have stripe pink (#FF3B7F)
        let corner_idx = (10 * 640 + 10) * 4;
        assert!(
            single.data()[corner_idx] < 120,
            "clip_to stripe must not leak outside badge"
        );
    }

    #[test]
    fn step2_3_speech_bubbles_track_actor_and_rayon_deterministic() {
        let yaml = r##"
title: "Speech Bubbles Tracking"
width: 640
height: 720
fps: 30
theme: tinted_engraving
ground_y: 620
cast:
  - type: actor
    id: kuro
    at: [180, 620]
    height: 220
    style: stylized_ink
environment:
  - kind: speech_bubble
    id: b_speech
    variant: speech
    at: [320, 260]
    text: "Watch out!"
    tail_to: "@kuro"
  - kind: speech_bubble
    id: b_shout
    variant: shout_spiky
    at: [470, 120]
    text: "NOW!"
    font_size: 26
beats:
  - label: "DASH"
    duration: 1.5
    verbs:
      - { verb: dash_to, actor: kuro, to: [480, 620] }
"##;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();
        scene.validate().expect("bubble scene validates");

        let f_start = render_single_frame_with_subtitles(&scene, 0.1, None, None);
        let f_end = render_single_frame_with_subtitles(&scene, 1.3, None, None);
        assert_ne!(f_start.data(), f_end.data(), "bubble tail must follow moving actor");

        let clock = TimelineClock::build(&scene);
        let mut rayon_hit: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 20, 25, 4, None, |f, pix| {
            if f == 22 {
                rayon_hit = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        let single_22 = render_single_frame_with_subtitles(&scene, 22.0 / 30.0, None, None);
        assert_eq!(single_22.data(), rayon_hit.unwrap().as_slice());
    }

    #[test]
    fn step1_4_perspective_camera_tilt_and_rayon_deterministic() {
        let yaml = r##"
title: "2.5D Perspective Rig"
width: 640
height: 360
fps: 30
theme: kurzgesagt_vector
environment:
  - { kind: chamber, id: bg, at: [200, 180], width: 100, height: 140, color: cyan, z: 360, z_index: -2 }
  - { kind: membrane_orb, id: mid, at: [320, 180], radius: 48, color: amber, z: 0 }
  - { kind: vector_path, id: fg, at: [440, 180], d: "M -30 -30 H 30 V 30 H -30 Z", fill: "#FF3B7F", z: -180, z_index: 3 }
beats:
  - label: "TILT"
    duration: 1.0
    camera: { fov_deg: 52, cam_z: -160, tilt_deg: -8.0, focus_z: 0, transition: 0.8 }
    verbs: []
"##;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();
        scene.validate().expect("2.5D scene validates");

        let single = render_single_frame_with_subtitles(&scene, 0.5, None, None);
        let clock = TimelineClock::build(&scene);
        let mut rayon_hit: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 13, 18, 4, None, |f, pix| {
            if f == 15 {
                rayon_hit = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(single.data(), rayon_hit.unwrap().as_slice());
    }

    #[test]
    fn step3_3_draw_on_morph_and_rayon_deterministic() {
        let yaml = r##"
title: "Draw-On & Morph"
width: 640
height: 360
fps: 30
theme: kurzgesagt_vector
environment:
  - kind: vector_path
    id: sh
    at: [320, 180]
    d: "M -60 -60 L 60 -60 L 60 60 L -60 60 Z"
    fill: "#38E8FF"
    stroke: { color: "#FFFFFF", width: 4 }
    pen_tip_color: "#FFD166"
beats:
  - label: "DRAW"
    duration: 1.0
    verbs:
      - { verb: draw_on, target: sh, from: 0.0, to: 1.0, curve: linear }
  - label: "MORPH"
    duration: 1.0
    verbs:
      - { verb: morph, target: sh, to_d: "M 0 -75 L 75 65 L -75 65 Z", curve: ease_in_out }
"##;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();
        scene.validate().expect("draw_on/morph validates");

        let f_mid_draw = render_single_frame_with_subtitles(&scene, 0.5, None, None);
        let f_mid_morph = render_single_frame_with_subtitles(&scene, 1.5, None, None);
        let f_end_morph = render_single_frame_with_subtitles(&scene, 2.0, None, None);
        assert_ne!(f_mid_draw.data(), f_mid_morph.data());
        assert_ne!(f_mid_morph.data(), f_end_morph.data());

        let clock = TimelineClock::build(&scene);
        let mut rayon_hit: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 43, 48, 4, None, |f, pix| {
            if f == 45 {
                rayon_hit = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(f_mid_morph.data(), rayon_hit.unwrap().as_slice());
    }

    #[test]
    fn step3_4_svg_import_group_animation_and_rayon_deterministic() {
        let yaml = r##"
title: "SVG Import QA"
width: 640
height: 360
fps: 30
theme: kurzgesagt_vector
environment:
  - { kind: svg_asset, id: bf, src: "showcase/v2_flagships/assets/butterfly.svg", at: [320, 180], scale: 0.7 }
beats:
  - label: "FLAP"
    duration: 1.0
    verbs:
      - { verb: animate, target: "bf.left_wing", prop: scale, from: [1.0, 1.0], to: [0.3, 1.0], curve: ease_in_out }
      - { verb: animate, target: "bf.right_wing", prop: scale, from: [1.0, 1.0], to: [0.3, 1.0], curve: ease_in_out }
"##;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();
        scene.validate().expect("svg scene validates");

        let f0 = render_single_frame_with_subtitles(&scene, 0.0, None, None);
        let f_mid = render_single_frame_with_subtitles(&scene, 0.5, None, None);
        assert_ne!(f0.data(), f_mid.data(), "SVG wing flap must animate pixels");

        let clock = TimelineClock::build(&scene);
        let mut rayon_hit: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 13, 18, 4, None, |f, pix| {
            if f == 15 {
                rayon_hit = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(f_mid.data(), rayon_hit.unwrap().as_slice());
    }

    #[test]
    fn step2_4_sfx_text_bloom_and_rayon_deterministic() {
        let yaml = r##"
title: "Kinetic SFX QA"
width: 640
height: 360
fps: 30
theme: tinted_engraving
postfx:
  bloom: { enabled: true, threshold: 0.65, intensity: 0.5, radius: 1.0 }
environment:
  - kind: sfx_text
    id: sfx1
    at: [320, 180]
    text: "CRACK!"
    font_size: 72
    tilt_deg: -14
    arc_bend: 0.25
    fill_color: "#FFD166"
    fill_color_bottom: "#FF3B7F"
    outline_color: "#0D1020"
    inner_outline_color: "#FFFFFF"
    emissive: 0.5
    t_in: 0.0
    t_out: 1.5
beats:
  - { label: "HIT", duration: 1.5, verbs: [] }
"##;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();
        scene.validate().expect("sfx_text validates");

        let single = render_single_frame_with_subtitles(&scene, 0.5, None, None);
        let clock = TimelineClock::build(&scene);
        let mut rayon_hit: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 13, 18, 4, None, |f, pix| {
            if f == 15 {
                rayon_hit = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(single.data(), rayon_hit.unwrap().as_slice());
    }

    #[test]
    fn step4_2_screentone_manga_bw_rayon_deterministic() {
        let yaml = r##"
title: "Manga Screentone QA"
width: 640
height: 360
fps: 30
theme: manga_bw
environment:
  - kind: vector_path
    id: panel_dot
    at: [180, 180]
    d: "M -90 -90 L 90 -90 L 90 90 L -90 90 Z"
    fill: "#F7F4EC"
    screentone:
      kind: halftone_dot
      density: 0.45
      lpi: 18.0
      angle_deg: 45.0
      color: "#0A0A0D"
    stroke: { color: "#0A0A0D", width: 4.0 }
  - kind: vector_path
    id: panel_hatch
    at: [460, 180]
    d: "M -90 -90 L 90 -90 L 90 90 L -90 90 Z"
    fill: "#F7F4EC"
    screentone:
      kind: cross_hatch
      spacing: 10.0
      angle_a: 40.0
      angle_b: -40.0
      wobble: 0.4
      color: "#0A0A0D"
    stroke: { color: "#0A0A0D", width: 4.0 }
beats:
  - { label: "HOLD", duration: 1.0, verbs: [] }
"##;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();
        scene.validate().expect("manga_bw screentone scene validates");

        let single = render_single_frame_with_subtitles(&scene, 0.5, None, None);
        let clock = TimelineClock::build(&scene);
        let mut rayon_hit: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 13, 18, 4, None, |f, pix| {
            if f == 15 {
                rayon_hit = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(single.data(), rayon_hit.unwrap().as_slice());
    }

    #[test]
    fn step4_3_action_backdrop_rayon_deterministic() {
        let yaml = r##"
title: "Action Backdrop QA"
width: 640
height: 360
fps: 30
theme: manga_bw
environment:
  - kind: action_backdrop
    id: focus
    style: shuchusen
    center: "@hero"
    inner_radius: 90
    line_count: 110
    boil_fps: 12
    z_index: -5
cast:
  - { type: actor, id: hero, at: [320, 300], height: 220, accent: crimson, style: stylized_ink }
beats:
  - { label: "FOCUS", duration: 1.0, verbs: [] }
"##;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();
        let single = render_single_frame_with_subtitles(&scene, 0.25, None, None);
        let clock = TimelineClock::build(&scene);
        let mut rayon_hit: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 6, 10, 4, None, |f, pix| {
            if f == 7 || f == 8 {
                rayon_hit = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        let exact = render_single_frame_with_subtitles(&scene, 7.0 / 30.0, None, None);
        let mut hit7: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 6, 10, 4, None, |f, pix| {
            if f == 7 {
                hit7 = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(exact.data(), hit7.unwrap().as_slice());
        assert_eq!(single.width(), 640);
        assert!(rayon_hit.is_some());
    }

    #[test]
    fn step4_4_lighting_cel_rim_godrays_rayon_deterministic() {
        let yaml = r##"
title: "Cel Lighting & God Rays QA"
width: 640
height: 360
fps: 30
theme: kurzgesagt_vector
lighting:
  enabled: true
  light_angle_deg: -140
  rim_color: "#38E8FF"
  rim_width: 6.0
  rim_intensity: 1.0
  cel_shadow_color: "#0A0E24"
  cel_shadow_offset: 10.0
  cel_shadow_opacity: 0.52
  god_rays:
    enabled: true
    origin: [0.1, -0.05]
    color: "#FFE8B8"
    intensity: 0.35
    ray_count: 8
    angle_deg: 48
    spread_deg: 65
postfx:
  bloom: { enabled: true, threshold: 0.65, intensity: 0.65, radius: 1.1 }
cast:
  - { type: actor, id: hero, at: [320, 300], height: 220, accent: crimson, style: kurzgesagt }
beats:
  - { label: "LIGHT", duration: 1.0, verbs: [] }
"##;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();
        let exact = render_single_frame_with_subtitles(&scene, 0.5, None, None);
        let clock = TimelineClock::build(&scene);
        let mut hit15: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 13, 18, 4, None, |f, pix| {
            if f == 15 {
                hit15 = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(exact.data(), hit15.unwrap().as_slice());
    }

    #[test]
    fn step5_2_postfx_cinema_rayon_deterministic() {
        let yaml = r##"
title: "Cinema PostFX QA"
width: 640
height: 360
fps: 30
theme: kurzgesagt_vector
postfx:
  bloom: { enabled: true, threshold: 0.6, intensity: 0.55, radius: 1.0 }
  chromatic_aberration: 3.5
  zoom_blur: 0.35
  lens_flare: 0.65
  vignette: 0.55
  film_grain: 0.03
  color_grade: { preset: teal_orange }
cast:
  - { type: actor, id: hero, at: [320, 300], height: 220, accent: cyan, style: kurzgesagt }
beats:
  - { label: "CINEMA", duration: 1.0, verbs: [] }
"##;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();
        let exact = render_single_frame_with_subtitles(&scene, 0.5, None, None);
        let clock = TimelineClock::build(&scene);
        let mut hit15: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 13, 18, 4, None, |f, pix| {
            if f == 15 {
                hit15 = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(exact.data(), hit15.unwrap().as_slice());
    }

    #[test]
    fn step5_3_dof_rack_focus_rayon_deterministic() {
        let yaml = r##"
title: "DOF Rack Focus QA"
width: 640
height: 360
fps: 30
theme: blueprint
postfx:
  dof: { enabled: true, max_blur_px: 16.0 }
environment:
  - { kind: vector_path, id: fg, at: [180, 180], d: "M -55 -55 H 55 V 55 H -55 Z", fill: "#38E8FF", z: -260 }
  - { kind: vector_path, id: bg, at: [460, 180], d: "M -55 -55 H 55 V 55 H -55 Z", fill: "#FFD166", z: 260 }
beats:
  - label: "RACK"
    duration: 1.0
    camera: { fov_deg: 50, focus_z: -260, aperture: 1.2 }
    verbs:
      - { verb: animate, target: camera, prop: focus_z, from: -260, to: 260, curve: ease_in_out }
"##;
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = crate::dsl::compile_beatsheet_with_base_dir(&sheet, Some(&root)).unwrap();
        let f_start = render_single_frame_with_subtitles(&scene, 0.05, None, None);
        let f_end = render_single_frame_with_subtitles(&scene, 0.95, None, None);
        assert_ne!(f_start.data(), f_end.data(), "rack focus must shift blur plane");

        let exact = render_single_frame_with_subtitles(&scene, 0.5, None, None);
        let clock = TimelineClock::build(&scene);
        let mut hit15: Option<Vec<u8>> = None;
        render_frames(&scene, &clock, None, 13, 18, 4, None, |f, pix| {
            if f == 15 {
                hit15 = Some(pix.data().to_vec());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(exact.data(), hit15.unwrap().as_slice());
    }
}
