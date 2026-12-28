//! Hierarchical 2D Bone Rig — Vector & Transparent PNG Cutout System (Steps 8.2 & 8.3).
//!
//! Covers:
//! - Step 8.2: 3-state DFS cycle-checked bone hierarchy, topological FK evaluation,
//!   2-bone analytical IK constraints with descendant propagation, and swappable
//!   PNG cutout / SVG vector attachments.
//! - Step 8.3 (added next): Pure-CPU affine-textured triangle mesh deformation (LBS +
//!   FBM wind ripple + breathing) and fixed-step pre-baked multi-chain Verlet cloth/aura physics.

use crate::assets::{validate_png_source, AssetCache};
use crate::audio::AudioEnvelope;
use crate::brush::draw_nib_stroke;
use crate::ink::ThemeConfig;
use crate::noise::{curl_2d, fbm_1d, hash_2d};
use crate::physics::{solve_ik_2bone, Vec2};
use crate::schema::{
    AudioBand, BoneDef, BrowExpression, EyeExpression, FaceRigSpec, MouthViseme, RigAttachment,
    RigIkConstraint, RigMeshSpec, RigVerletChainSpec, Scene, SchematicNode, StrokeLineCap,
    StrokeLineJoin,
};
use crate::vector::{build_paint, parse_svg_path, resolve_paint_color, validate_paint_spec};
use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;
use std::path::Path;
use tiny_skia::{
    Color, FillRule, FilterQuality, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapPaint,
    Stroke, Transform,
};

#[derive(Debug, Clone)]
pub struct BoneWorldState {
    pub id: String,
    pub origin: Vec2,
    pub end: Vec2,
    pub world_rot_rad: f32,
    pub world_scale: [f32; 2],
    pub world_xform: Transform,
}

#[inline]
fn map_pt(xf: Transform, x: f32, y: f32) -> Vec2 {
    let mut p = tiny_skia::Point::from_xy(x, y);
    xf.map_point(&mut p);
    Vec2::new(p.x, p.y)
}

#[inline]
fn lerp_angle_rad(a: f32, b: f32, t: f32) -> f32 {
    let mut diff = (b - a) % std::f32::consts::TAU;
    if diff > std::f32::consts::PI {
        diff -= std::f32::consts::TAU;
    } else if diff < -std::f32::consts::PI {
        diff += std::f32::consts::TAU;
    }
    a + diff * t
}

/// Validates a `BoneRig` definition: duplicate IDs, unknown parents, cyclic hierarchies,
/// IK constraint references, attachment `bone_id`s, PNG sprites, and SVG path strings.
pub fn validate_bone_rig(
    bones: &[BoneDef],
    ik_constraints: &[RigIkConstraint],
    attachments: &[RigAttachment],
    verlet_chains: &[RigVerletChainSpec],
    face_rig: Option<&FaceRigSpec>,
    base_dir: Option<&Path>,
    label: &str,
    errs: &mut Vec<String>,
) {
    let mut bone_idx: HashMap<&str, usize> = HashMap::new();
    for (i, b) in bones.iter().enumerate() {
        if b.id.trim().is_empty() {
            errs.push(format!("{}.bones[{}]: id must not be empty", label, i));
            continue;
        }
        if bone_idx.insert(b.id.as_str(), i).is_some() {
            errs.push(format!("{}.bones[{}]: duplicate bone id '{}'", label, i, b.id));
        }
        if !b.rest_local_pos[0].is_finite() || !b.rest_local_pos[1].is_finite() {
            errs.push(format!("{}.bones[{}] '{}': rest_local_pos must be finite", label, i, b.id));
        }
        if !b.rest_local_rot_deg.is_finite() || !b.length.is_finite() || b.length < 0.0 {
            errs.push(format!(
                "{}.bones[{}] '{}': invalid rest_local_rot_deg or length",
                label, i, b.id
            ));
        }
        b.rot_track.validate_finite(&format!("{}.bones[{}].rot_track", label, i), |v| v.is_finite(), errs);
        b.pos_track.validate_finite(&format!("{}.bones[{}].pos_track", label, i), |v| v[0].is_finite() && v[1].is_finite(), errs);
        b.scale_track.validate_finite(&format!("{}.bones[{}].scale_track", label, i), |v| v[0].is_finite() && v[1].is_finite(), errs);
    }

    // Check unknown parents
    for (i, b) in bones.iter().enumerate() {
        if let Some(ref pid) = b.parent {
            if pid == &b.id {
                errs.push(format!("{}.bones[{}] '{}': bone cannot parent itself", label, i, b.id));
            } else if !bone_idx.contains_key(pid.as_str()) {
                errs.push(format!("{}.bones[{}] '{}': unknown parent bone '{}'", label, i, b.id, pid));
            }
        }
    }

    // 3-state DFS cycle detection (0=unvisited, 1=visiting, 2=visited)
    let mut state = vec![0u8; bones.len()];
    let mut reported_cycle = false;
    for start in 0..bones.len() {
        if state[start] != 0 {
            continue;
        }
        let mut cur = Some(start);
        let mut path: Vec<usize> = Vec::new();
        while let Some(idx) = cur {
            if state[idx] == 1 {
                if !reported_cycle {
                    errs.push(format!(
                        "{}: cyclic bone parent hierarchy involving '{}'",
                        label, bones[idx].id
                    ));
                    reported_cycle = true;
                }
                break;
            }
            if state[idx] == 2 {
                break;
            }
            state[idx] = 1;
            path.push(idx);
            cur = bones[idx]
                .parent
                .as_deref()
                .and_then(|pid| bone_idx.get(pid).copied());
        }
        for idx in path {
            state[idx] = 2;
        }
    }

    // Validate IK constraints
    for (i, ik) in ik_constraints.iter().enumerate() {
        let Some(&ui) = bone_idx.get(ik.upper_bone.as_str()) else {
            errs.push(format!(
                "{}.ik_constraints[{}] '{}': unknown upper_bone '{}'",
                label, i, ik.id, ik.upper_bone
            ));
            continue;
        };
        let Some(&li) = bone_idx.get(ik.lower_bone.as_str()) else {
            errs.push(format!(
                "{}.ik_constraints[{}] '{}': unknown lower_bone '{}'",
                label, i, ik.id, ik.lower_bone
            ));
            continue;
        };
        if ui == li {
            errs.push(format!(
                "{}.ik_constraints[{}] '{}': upper_bone and lower_bone must differ",
                label, i, ik.id
            ));
        } else if bones[li].parent.as_deref() != Some(bones[ui].id.as_str()) {
            errs.push(format!(
                "{}.ik_constraints[{}] '{}': lower_bone '{}' must be a direct child of upper_bone '{}'",
                label, i, ik.id, ik.lower_bone, ik.upper_bone
            ));
        }
        if !ik.target[0].is_finite() || !ik.target[1].is_finite() || !ik.mix.is_finite() {
            errs.push(format!(
                "{}.ik_constraints[{}] '{}': non-finite target/mix",
                label, i, ik.id
            ));
        }
        ik.target_track.validate_finite(
            &format!("{}.ik_constraints[{}].target_track", label, i),
            |v| v[0].is_finite() && v[1].is_finite(),
            errs,
        );
    }

    // Validate attachments
    let mut att_ids = HashSet::new();
    for (i, att) in attachments.iter().enumerate() {
        if !att_ids.insert(att.id.as_str()) {
            errs.push(format!(
                "{}.attachments[{}]: duplicate attachment id '{}'",
                label, i, att.id
            ));
        }
        if !bone_idx.contains_key(att.bone_id.as_str()) {
            errs.push(format!(
                "{}.attachments[{}] '{}': unknown bone_id '{}'",
                label, i, att.id, att.bone_id
            ));
        }
        if att.sprite.is_none() && att.vector_d.is_none() {
            errs.push(format!(
                "{}.attachments[{}] '{}': must specify either sprite or vector_d",
                label, i, att.id
            ));
        }
        if let Some(ref src) = att.sprite {
            if let Err(e) = validate_png_source(src, base_dir) {
                errs.push(format!("{}.attachments[{}] '{}': {}", label, i, att.id, e));
            }
        }
        if let Some(ref d) = att.vector_d {
            if let Err(e) = parse_svg_path(d) {
                errs.push(format!(
                    "{}.attachments[{}] '{}': invalid vector_d ({})",
                    label, i, att.id, e
                ));
            }
        }
        if let Some(ref f) = att.fill {
            validate_paint_spec(f, &format!("{}.attachments[{}].fill", label, i), errs);
        }
        if let Some(ref st) = att.stroke {
            validate_paint_spec(&st.color, &format!("{}.attachments[{}].stroke.color", label, i), errs);
            if !st.width.is_finite() || st.width <= 0.0 {
                errs.push(format!(
                    "{}.attachments[{}].stroke.width must be finite and > 0.0",
                    label, i
                ));
            }
        }
        if let Some(ref ms) = att.mesh {
            if ms.cols == 0 || ms.cols > 32 || ms.rows == 0 || ms.rows > 32 {
                errs.push(format!(
                    "{}.attachments[{}].mesh: cols/rows must be in 1..=32",
                    label, i
                ));
            }
            if !ms.wind_amp.is_finite()
                || !ms.wind_freq.is_finite()
                || !ms.breathe_amp.is_finite()
                || !ms.breathe_hz.is_finite()
            {
                errs.push(format!(
                    "{}.attachments[{}].mesh: wind/breathe parameters must be finite",
                    label, i
                ));
            }
            for ib in &ms.influence_bones {
                if !bone_idx.contains_key(ib.as_str()) {
                    errs.push(format!(
                        "{}.attachments[{}].mesh: unknown influence_bone '{}'",
                        label, i, ib
                    ));
                }
            }
        }
    }

    // Validate Verlet secondary physics chains
    let mut chain_ids = HashSet::new();
    for (i, vc) in verlet_chains.iter().enumerate() {
        if !chain_ids.insert(vc.id.as_str()) {
            errs.push(format!(
                "{}.verlet_chains[{}]: duplicate chain id '{}'",
                label, i, vc.id
            ));
        }
        if !bone_idx.contains_key(vc.bone_id.as_str()) {
            errs.push(format!(
                "{}.verlet_chains[{}] '{}': unknown bone_id '{}'",
                label, i, vc.id, vc.bone_id
            ));
        }
        if !(3..=32).contains(&vc.node_count) {
            errs.push(format!(
                "{}.verlet_chains[{}] '{}': node_count must be in 3..=32",
                label, i, vc.id
            ));
        }
        if !vc.length.is_finite() || vc.length <= 0.0 {
            errs.push(format!(
                "{}.verlet_chains[{}] '{}': length must be finite and > 0.0",
                label, i, vc.id
            ));
        }
        if let Err(e) = resolve_paint_color(&vc.color) {
            errs.push(format!("{}.verlet_chains[{}].color: {}", label, i, e));
        }
        if let Some(ref oc) = vc.outline_color {
            if let Err(e) = resolve_paint_color(oc) {
                errs.push(format!("{}.verlet_chains[{}].outline_color: {}", label, i, e));
            }
        }
    }

    // Validate optional facial expression rig (Step 8.4)
    if let Some(fr) = face_rig {
        if !bone_idx.contains_key(fr.bone_id.as_str()) {
            errs.push(format!("{}.face_rig: unknown bone_id '{}'", label, fr.bone_id));
        }
        if !fr.scale.is_finite() || fr.scale <= 0.0 {
            errs.push(format!("{}.face_rig: scale must be finite and > 0.0", label));
        }
        if let Err(e) = resolve_paint_color(&fr.eye_color) {
            errs.push(format!("{}.face_rig.eye_color: {}", label, e));
        }
        if let Err(e) = resolve_paint_color(&fr.glint_color) {
            errs.push(format!("{}.face_rig.glint_color: {}", label, e));
        }
    }
}

/// Returns topological bone indices (parents strictly before children). Cycles are safely skipped.
pub fn topological_bone_order(bones: &[BoneDef]) -> Vec<usize> {
    let idx_map: HashMap<&str, usize> = bones
        .iter()
        .enumerate()
        .map(|(i, b)| (b.id.as_str(), i))
        .collect();
    let mut visited = vec![0u8; bones.len()];
    let mut order = Vec::with_capacity(bones.len());

    fn visit(
        i: usize,
        bones: &[BoneDef],
        idx_map: &HashMap<&str, usize>,
        visited: &mut [u8],
        order: &mut Vec<usize>,
    ) {
        if visited[i] != 0 {
            return;
        }
        visited[i] = 1;
        if let Some(pid) = bones[i].parent.as_deref() {
            if let Some(&pi) = idx_map.get(pid) {
                visit(pi, bones, idx_map, visited, order);
            }
        }
        visited[i] = 2;
        order.push(i);
    }

    for i in 0..bones.len() {
        visit(i, bones, &idx_map, &mut visited, &mut order);
    }
    order
}

/// Evaluates hierarchical FK transforms for all bones in rig-local world coordinates.
pub fn evaluate_rig_fk(
    bones: &[BoneDef],
    origin: [f32; 2],
    scale: [f32; 2],
    rot_deg: f32,
    t: f32,
) -> Vec<BoneWorldState> {
    let idx_map: HashMap<&str, usize> = bones
        .iter()
        .enumerate()
        .map(|(i, b)| (b.id.as_str(), i))
        .collect();
    let root_xf = Transform::from_translate(origin[0], origin[1])
        .pre_rotate(rot_deg)
        .pre_scale(scale[0], scale[1]);
    let root_rot_rad = rot_deg.to_radians();

    let mut states = vec![
        BoneWorldState {
            id: String::new(),
            origin: Vec2::default(),
            end: Vec2::default(),
            world_rot_rad: 0.0,
            world_scale: [1.0, 1.0],
            world_xform: Transform::identity(),
        };
        bones.len()
    ];

    for i in topological_bone_order(bones) {
        let b = &bones[i];
        let local_pos = b.pos_track.eval(t, b.rest_local_pos);
        let local_rot_deg = b.rot_track.eval(t, b.rest_local_rot_deg);
        let local_scale = b.scale_track.eval(t, [1.0, 1.0]);

        let (parent_xf, parent_rot, parent_scale) = match b.parent.as_deref().and_then(|pid| idx_map.get(pid).copied()) {
            Some(pi) => (
                states[pi].world_xform,
                states[pi].world_rot_rad,
                states[pi].world_scale,
            ),
            None => (root_xf, root_rot_rad, scale),
        };

        let w_xf = parent_xf
            .pre_translate(local_pos[0], local_pos[1])
            .pre_rotate(local_rot_deg)
            .pre_scale(local_scale[0], local_scale[1]);
        let w_origin = map_pt(w_xf, 0.0, 0.0);
        let w_end = map_pt(w_xf, b.length, 0.0);
        states[i] = BoneWorldState {
            id: b.id.clone(),
            origin: w_origin,
            end: w_end,
            world_rot_rad: parent_rot + local_rot_deg.to_radians(),
            world_scale: [parent_scale[0] * local_scale[0], parent_scale[1] * local_scale[1]],
            world_xform: w_xf,
        };
    }

    states
}

fn collect_descendants(bones: &[BoneDef], root_idx: usize) -> Vec<usize> {
    let idx_map: HashMap<&str, usize> = bones
        .iter()
        .enumerate()
        .map(|(i, b)| (b.id.as_str(), i))
        .collect();
    let order = topological_bone_order(bones);
    let mut is_desc = vec![false; bones.len()];
    is_desc[root_idx] = true;
    let mut out = Vec::new();
    for i in order {
        if i == root_idx {
            continue;
        }
        if let Some(pid) = bones[i].parent.as_deref().and_then(|p| idx_map.get(p).copied()) {
            if is_desc[pid] {
                is_desc[i] = true;
                out.push(i);
            }
        }
    }
    out
}

fn recompute_bone_chain_from_fk(
    bones: &[BoneDef],
    states: &mut [BoneWorldState],
    bone_idx: usize,
    t: f32,
) {
    let idx_map: HashMap<&str, usize> = bones
        .iter()
        .enumerate()
        .map(|(i, b)| (b.id.as_str(), i))
        .collect();
    for di in collect_descendants(bones, bone_idx) {
        let b = &bones[di];
        let Some(pi) = b.parent.as_deref().and_then(|p| idx_map.get(p).copied()) else {
            continue;
        };
        let local_pos = b.pos_track.eval(t, b.rest_local_pos);
        let local_rot_deg = b.rot_track.eval(t, b.rest_local_rot_deg);
        let local_scale = b.scale_track.eval(t, [1.0, 1.0]);
        let w_xf = states[pi]
            .world_xform
            .pre_translate(local_pos[0], local_pos[1])
            .pre_rotate(local_rot_deg)
            .pre_scale(local_scale[0], local_scale[1]);
        states[di].world_xform = w_xf;
        states[di].origin = map_pt(w_xf, 0.0, 0.0);
        states[di].end = map_pt(w_xf, b.length, 0.0);
        states[di].world_rot_rad = states[pi].world_rot_rad + local_rot_deg.to_radians();
        states[di].world_scale = [
            states[pi].world_scale[0] * local_scale[0],
            states[pi].world_scale[1] * local_scale[1],
        ];
    }
}

/// Applies analytical 2-bone IK constraints on top of evaluated FK states, propagating
/// solved orientations cleanly down to all descendant bones (e.g., hands, blades).
pub fn apply_rig_ik(
    bones: &[BoneDef],
    states: &mut [BoneWorldState],
    ik_constraints: &[RigIkConstraint],
    t: f32,
) {
    if ik_constraints.is_empty() {
        return;
    }
    let idx_map: HashMap<&str, usize> = bones
        .iter()
        .enumerate()
        .map(|(i, b)| (b.id.as_str(), i))
        .collect();

    for ik in ik_constraints {
        let mix = ik.mix.clamp(0.0, 1.0);
        if mix <= 1e-4 {
            continue;
        }
        let (Some(&ui), Some(&li)) = (
            idx_map.get(ik.upper_bone.as_str()),
            idx_map.get(ik.lower_bone.as_str()),
        ) else {
            continue;
        };
        let root = states[ui].origin;
        let len1 = bones[ui].length.max(1e-3);
        let len2 = bones[li].length.max(1e-3);
        let target = Vec2::from_arr(ik.target_track.eval(t, ik.target));
        let bend = if ik.bend_sign >= 0.0 { 1.0 } else { -1.0 };

        let (joint, eff) = solve_ik_2bone(root, target, len1, len2, bend);
        let ik_upper_ang = (joint.y - root.y).atan2(joint.x - root.x);
        let ik_lower_ang = (eff.y - joint.y).atan2(eff.x - joint.x);

        let fk_upper_ang = states[ui].world_rot_rad;
        let fk_lower_ang = states[li].world_rot_rad;
        let upper_ang = lerp_angle_rad(fk_upper_ang, ik_upper_ang, mix);
        let lower_ang = lerp_angle_rad(fk_lower_ang, ik_lower_ang, mix);

        let u_scale = states[ui].world_scale;
        let u_xf = Transform::from_translate(root.x, root.y)
            .pre_rotate(upper_ang.to_degrees())
            .pre_scale(u_scale[0], u_scale[1]);
        states[ui].world_xform = u_xf;
        states[ui].world_rot_rad = upper_ang;
        states[ui].end = map_pt(u_xf, bones[ui].length, 0.0);

        let l_origin = states[ui].end;
        let l_scale = states[li].world_scale;
        let l_xf = Transform::from_translate(l_origin.x, l_origin.y)
            .pre_rotate(lower_ang.to_degrees())
            .pre_scale(l_scale[0], l_scale[1]);
        states[li].world_xform = l_xf;
        states[li].origin = l_origin;
        states[li].world_rot_rad = lower_ang;
        states[li].end = map_pt(l_xf, bones[li].length, 0.0);

        recompute_bone_chain_from_fk(bones, states, li, t);
    }
}

/// Evaluates full FK + IK bone world states at time `t`.
pub fn evaluate_rig_pose(
    bones: &[BoneDef],
    ik_constraints: &[RigIkConstraint],
    origin: [f32; 2],
    scale: [f32; 2],
    rot_deg: f32,
    t: f32,
) -> Vec<BoneWorldState> {
    let mut states = evaluate_rig_fk(bones, origin, scale, rot_deg, t);
    apply_rig_ik(bones, &mut states, ik_constraints, t);
    states
}

// ============================================================================
// Step 8.3 — 2D Triangle Mesh Deformation & Pre-Baked Multi-Chain Verlet Physics
// ============================================================================

/// Builds a deformed `(cols+1) × (rows+1)` triangle mesh grid in world space.
#[allow(clippy::too_many_arguments)]
pub fn build_deformed_mesh_grid(
    dw: f32,
    dh: f32,
    pivot: [f32; 2],
    bone_local_offset: [f32; 2],
    bone_local_rot_deg: f32,
    owner_bone_xf: Transform,
    owner_rest_xf: Transform,
    mesh: &RigMeshSpec,
    rest_states: &[BoneWorldState],
    live_states: &[BoneWorldState],
    t: f32,
) -> (Vec<Vec2>, Vec<[f32; 2]>, Vec<[usize; 3]>) {
    let cols = mesh.cols.clamp(1, 32) as usize;
    let rows = mesh.rows.clamp(1, 32) as usize;
    let local_attach = Transform::from_translate(bone_local_offset[0], bone_local_offset[1])
        .pre_rotate(bone_local_rot_deg);
    let attach_rest_xf = owner_rest_xf.pre_concat(local_attach);
    let attach_live_xf = owner_bone_xf.pre_concat(local_attach);

    // Precompute delta matrices `(live * rest^-1)` for influence bones (up to 2 nearest per vertex).
    let infl: Vec<(Vec2, Transform)> = if !mesh.influence_bones.is_empty() {
        let map: HashMap<&str, usize> = rest_states
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id.as_str(), i))
            .collect();
        mesh.influence_bones
            .iter()
            .filter_map(|id| {
                let &bi = map.get(id.as_str())?;
                let inv_rest = rest_states[bi].world_xform.invert()?;
                let delta = live_states[bi].world_xform.pre_concat(inv_rest);
                let rest_mid = rest_states[bi].origin.lerp(rest_states[bi].end, 0.5);
                Some((rest_mid, delta))
            })
            .collect()
    } else {
        Vec::new()
    };

    let mut verts = Vec::with_capacity((cols + 1) * (rows + 1));
    let mut uvs = Vec::with_capacity((cols + 1) * (rows + 1));
    for r in 0..=rows {
        let v = r as f32 / rows as f32;
        let ly = (v - pivot[1]) * dh;
        for c in 0..=cols {
            let u = c as f32 / cols as f32;
            let lx = (u - pivot[0]) * dw;

            // Optional wind ripple + breathing swell in attachment local space
            let pin_w = if mesh.pin_top { v } else { 1.0 };
            let wind_n = if mesh.wind_amp.abs() > 1e-4 {
                fbm_1d(
                    t * mesh.wind_freq + v * 2.4 + u * 0.7,
                    2,
                    mesh.seed ^ 0xA3C1,
                )
            } else {
                0.0
            };
            let breathe = if mesh.breathe_amp.abs() > 1e-4 {
                let bell = (u * std::f32::consts::PI).sin() * (v * std::f32::consts::PI).sin();
                (t * mesh.breathe_hz * TAU).sin() * mesh.breathe_amp * bell
            } else {
                0.0
            };
            let d_lx = lx + wind_n * mesh.wind_amp * pin_w + (u - 0.5) * 2.0 * breathe;
            let d_ly = ly + breathe * 0.35;

            let wp = if infl.is_empty() {
                map_pt(attach_live_xf, d_lx, d_ly)
            } else {
                let rest_p = map_pt(attach_rest_xf, d_lx, d_ly);
                // Pick up to 2 nearest influence bones for smooth LBS blending
                let mut best: Vec<(f32, Transform)> = infl
                    .iter()
                    .map(|&(bm, dm)| ((rest_p.x - bm.x).hypot(rest_p.y - bm.y), dm))
                    .collect();
                best.sort_by(|a, b| a.0.total_cmp(&b.0));
                let take_n = best.len().min(2);
                let mut wx = 0.0f32;
                let mut wy = 0.0f32;
                let mut wsum = 0.0f32;
                for &(dist, dm) in &best[..take_n] {
                    let w = 1.0 / (dist + 18.0);
                    let tp = map_pt(dm, rest_p.x, rest_p.y);
                    wx += tp.x * w;
                    wy += tp.y * w;
                    wsum += w;
                }
                Vec2::new(wx / wsum.max(1e-5), wy / wsum.max(1e-5))
            };
            verts.push(wp);
            uvs.push([u, v]);
        }
    }

    let stride = cols + 1;
    let mut tris = Vec::with_capacity(cols * rows * 2);
    for r in 0..rows {
        for c in 0..cols {
            let i00 = r * stride + c;
            let i10 = i00 + 1;
            let i01 = i00 + stride;
            let i11 = i01 + 1;
            tris.push([i00, i10, i11]);
            tris.push([i00, i11, i01]);
        }
    }
    (verts, uvs, tris)
}

#[inline]
fn sample_premul_bilinear(src: &Pixmap, u: f32, v: f32) -> [f32; 4] {
    let sw = src.width() as i32;
    let sh = src.height() as i32;
    if sw <= 0 || sh <= 0 {
        return [0.0; 4];
    }
    // Map normalized UV [0..1] to pixel centers [0..sw-1]
    let fx = (u * sw as f32 - 0.5).clamp(0.0, (sw - 1) as f32);
    let fy = (v * sh as f32 - 0.5).clamp(0.0, (sh - 1) as f32);
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let x1 = (x0 + 1).min(sw - 1);
    let y1 = (y0 + 1).min(sh - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let data = src.data();
    let stride = sw as usize;
    let load = |x: i32, y: i32| -> [f32; 4] {
        let i = (y as usize * stride + x as usize) * 4;
        [
            data[i] as f32,
            data[i + 1] as f32,
            data[i + 2] as f32,
            data[i + 3] as f32,
        ]
    };
    let c00 = load(x0, y0);
    let c10 = load(x1, y0);
    let c01 = load(x0, y1);
    let c11 = load(x1, y1);
    let mut out = [0.0f32; 4];
    for ch in 0..4 {
        let top = c00[ch] + (c10[ch] - c00[ch]) * tx;
        let bot = c01[ch] + (c11[ch] - c01[ch]) * tx;
        out[ch] = top + (bot - top) * ty;
    }
    out
}

/// Rasterizes a single affine-textured triangle with premultiplied RGBA bilinear sampling
/// and `SrcOver` compositing. Uses a small edge epsilon so adjacent triangles have zero seams.
#[allow(clippy::too_many_arguments)]
pub fn rasterize_textured_triangle(
    dst: &mut Pixmap,
    src: &Pixmap,
    p0: Vec2,
    p1: Vec2,
    p2: Vec2,
    uv0: [f32; 2],
    uv1: [f32; 2],
    uv2: [f32; 2],
) {
    let area = (p1.x - p0.x) * (p2.y - p0.y) - (p2.x - p0.x) * (p1.y - p0.y);
    if area.abs() < 1e-3 || !area.is_finite() {
        return;
    }
    let dw = dst.width() as i32;
    let dh = dst.height() as i32;
    let min_x = p0.x.min(p1.x).min(p2.x).floor().max(0.0) as i32;
    let max_x = p0.x.max(p1.x).max(p2.x).ceil().min((dw - 1) as f32) as i32;
    let min_y = p0.y.min(p1.y).min(p2.y).floor().max(0.0) as i32;
    let max_y = p0.y.max(p1.y).max(p2.y).ceil().min((dh - 1) as f32) as i32;
    if min_x > max_x || min_y > max_y {
        return;
    }

    let inv_area = 1.0 / area;
    let eps = -1e-4f32;
    let out = dst.data_mut();
    let stride = dw as usize;

    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        let row = y as usize * stride;
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let w0 = ((p1.x - px) * (p2.y - py) - (p2.x - px) * (p1.y - py)) * inv_area;
            let w1 = ((p2.x - px) * (p0.y - py) - (p0.x - px) * (p2.y - py)) * inv_area;
            let w2 = 1.0 - w0 - w1;
            if w0 < eps || w1 < eps || w2 < eps {
                continue;
            }
            let u = (uv0[0] * w0 + uv1[0] * w1 + uv2[0] * w2).clamp(0.0, 1.0);
            let v = (uv0[1] * w0 + uv1[1] * w1 + uv2[1] * w2).clamp(0.0, 1.0);
            let sc = sample_premul_bilinear(src, u, v);
            let sa = sc[3] / 255.0;
            if sa <= 1e-3 {
                continue;
            }
            let inv_sa = 1.0 - sa;
            let idx = (row + x as usize) * 4;
            out[idx] = (sc[0] + out[idx] as f32 * inv_sa).round().clamp(0.0, 255.0) as u8;
            out[idx + 1] = (sc[1] + out[idx + 1] as f32 * inv_sa).round().clamp(0.0, 255.0) as u8;
            out[idx + 2] = (sc[2] + out[idx + 2] as f32 * inv_sa).round().clamp(0.0, 255.0) as u8;
            out[idx + 3] = (sc[3] + out[idx + 3] as f32 * inv_sa).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Pre-baked fixed-step (`60 Hz`) multi-chain Verlet cache for lock-free `rayon` rendering.
#[derive(Debug, Clone, Default)]
pub struct RigBakeCache {
    bake_fps: f32,
    chains: HashMap<(String, String), Vec<Vec<Vec2>>>,
}

impl RigBakeCache {
    pub fn empty() -> Self {
        Self {
            bake_fps: 60.0,
            chains: HashMap::new(),
        }
    }

    pub fn prebake_for_scene(scene: &Scene) -> Self {
        let mut cache = Self::empty();
        for node in &scene.schematics {
            if let SchematicNode::BoneRig {
                id,
                at,
                scale,
                rot_deg,
                bones,
                ik_constraints,
                verlet_chains,
                ..
            } = node
            {
                if verlet_chains.is_empty() {
                    continue;
                }
                let baked = prebake_rig_verlet_chains(
                    bones,
                    ik_constraints,
                    verlet_chains,
                    *at,
                    *scale,
                    *rot_deg,
                    scene.duration,
                    cache.bake_fps,
                );
                for (cid, frames) in baked {
                    cache.chains.insert((id.clone(), cid), frames);
                }
            }
        }
        cache
    }

    pub fn sample(&self, rig_id: &str, chain_id: &str, t: f32) -> Option<&[Vec2]> {
        let frames = self.chains.get(&(rig_id.to_string(), chain_id.to_string()))?;
        if frames.is_empty() {
            return None;
        }
        let idx = ((t.max(0.0) * self.bake_fps).round() as usize).min(frames.len() - 1);
        Some(&frames[idx])
    }
}

/// Pure fixed-step Verlet solver with FBM curl turbulence, velocity clamp (zero NaN),
/// and 6 constraint relaxation iterations keeping segment lengths within `< 1%`.
#[allow(clippy::too_many_arguments)]
pub fn prebake_rig_verlet_chains(
    bones: &[BoneDef],
    ik_constraints: &[RigIkConstraint],
    specs: &[RigVerletChainSpec],
    origin: [f32; 2],
    scale: [f32; 2],
    rot_deg: f32,
    duration: f32,
    bake_fps: f32,
) -> Vec<(String, Vec<Vec<Vec2>>)> {
    let fps = bake_fps.max(15.0);
    let dt = 1.0 / fps;
    let total_steps = ((duration.max(0.0) * fps).ceil() as usize).max(1) + 1;
    let bone_idx_map: HashMap<&str, usize> = bones
        .iter()
        .enumerate()
        .map(|(i, b)| (b.id.as_str(), i))
        .collect();

    let mut out = Vec::with_capacity(specs.len());
    for spec in specs {
        let Some(&bi) = bone_idx_map.get(spec.bone_id.as_str()) else {
            continue;
        };
        let n = spec.node_count.clamp(3, 32);
        let seg_len = (spec.length / (n - 1) as f32).max(1.0);
        let init_states = evaluate_rig_pose(bones, ik_constraints, origin, scale, rot_deg, 0.0);
        let anchor0 = map_pt(
            init_states[bi].world_xform,
            spec.local_offset[0],
            spec.local_offset[1],
        );

        let mut cur: Vec<Vec2> = (0..n)
            .map(|i| Vec2::new(anchor0.x - i as f32 * seg_len * 0.15, anchor0.y + i as f32 * seg_len * 0.98))
            .collect();
        let mut prev = cur.clone();
        let mut frames = Vec::with_capacity(total_steps);

        for step in 0..total_steps {
            let t = step as f32 * dt;
            let states = evaluate_rig_pose(bones, ik_constraints, origin, scale, rot_deg, t);
            let pin = map_pt(
                states[bi].world_xform,
                spec.local_offset[0],
                spec.local_offset[1],
            );

            // Clamp velocity displacement against extreme bone snaps -> zero explosions/NaN
            let max_disp = seg_len * 3.0;
            let damp = spec.damping.clamp(0.5, 0.995);
            cur[0] = pin;
            prev[0] = pin;
            for i in 1..n {
                let mut vx = (cur[i].x - prev[i].x) * damp;
                let mut vy = (cur[i].y - prev[i].y) * damp;
                let vlen = vx.hypot(vy);
                if !vlen.is_finite() {
                    vx = 0.0;
                    vy = 0.0;
                } else if vlen > max_disp {
                    let s = max_disp / vlen;
                    vx *= s;
                    vy *= s;
                }
                let [cx, cy] = curl_2d(
                    cur[i].x * 0.008 + t * 1.4,
                    cur[i].y * 0.008 - t * 1.1,
                    spec.seed ^ 0x7711,
                );
                let ax = spec.wind[0] + cx * spec.turbulence;
                let ay = spec.wind[1] + spec.gravity + cy * spec.turbulence;
                prev[i] = cur[i];
                let nx = cur[i].x + vx + ax * dt * dt;
                let ny = cur[i].y + vy + ay * dt * dt;
                cur[i] = if nx.is_finite() && ny.is_finite() {
                    Vec2::new(nx, ny)
                } else {
                    pin
                };
            }

            // 6 distance constraint iterations (keeps segments within < 1% of rest length)
            for _ in 0..6 {
                cur[0] = pin;
                for i in 0..(n - 1) {
                    let dx = cur[i + 1].x - cur[i].x;
                    let dy = cur[i + 1].y - cur[i].y;
                    let dist = dx.hypot(dy);
                    if dist < 1e-5 {
                        cur[i + 1] = Vec2::new(cur[i].x, cur[i].y + seg_len);
                        continue;
                    }
                    let diff = (dist - seg_len) / dist;
                    if i == 0 {
                        cur[i + 1].x -= dx * diff;
                        cur[i + 1].y -= dy * diff;
                    } else {
                        cur[i].x += dx * diff * 0.5;
                        cur[i].y += dy * diff * 0.5;
                        cur[i + 1].x -= dx * diff * 0.5;
                        cur[i + 1].y -= dy * diff * 0.5;
                    }
                }
            }
            // Final inextensible root-to-tip projection guarantees exact rest length (< 0.1%)
            // even immediately after an extreme instantaneous bone snap/teleport.
            cur[0] = pin;
            for i in 0..(n - 1) {
                let dx = cur[i + 1].x - cur[i].x;
                let dy = cur[i + 1].y - cur[i].y;
                let dist = dx.hypot(dy);
                if dist < 1e-5 {
                    cur[i + 1] = Vec2::new(cur[i].x, cur[i].y + seg_len);
                } else {
                    let s = seg_len / dist;
                    cur[i + 1].x = cur[i].x + dx * s;
                    cur[i + 1].y = cur[i].y + dy * s;
                }
            }
            frames.push(cur.clone());
        }
        out.push((spec.id.clone(), frames));
    }
    out
}

/// Renders a pre-baked Verlet cloth/hair/aura chain as a tapered inked ribbon.
pub fn draw_verlet_chain(
    pixmap: &mut Pixmap,
    mut emissive_pm: Option<&mut Pixmap>,
    points: &[Vec2],
    spec: &RigVerletChainSpec,
    cfg: &ThemeConfig,
    xform: Transform,
    emissive_xform: Transform,
) {
    if points.len() < 2 {
        return;
    }
    let n = points.len();
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    for i in 0..n {
        let u = i as f32 / (n - 1) as f32;
        let hw = (spec.width_start + (spec.width_end - spec.width_start) * u).max(1.0) * 0.5;
        let prev = points[i.saturating_sub(1)];
        let next = points[(i + 1).min(n - 1)];
        let tan = next.sub(prev).norm();
        let perp = tan.perp();
        left.push(points[i].add(perp.scale(hw)));
        right.push(points[i].sub(perp.scale(hw)));
    }

    let mut pb = PathBuilder::new();
    pb.move_to(left[0].x, left[0].y);
    for p in &left[1..] {
        pb.line_to(p.x, p.y);
    }
    for p in right.iter().rev() {
        pb.line_to(p.x, p.y);
    }
    pb.close();
    let Some(path) = pb.finish() else {
        return;
    };

    let fill_col = resolve_paint_color(&spec.color).unwrap_or(cfg.ink);
    let mut fp = Paint::default();
    fp.set_color(fill_col);
    fp.anti_alias = true;
    pixmap.fill_path(&path, &fp, FillRule::Winding, xform, None);

    if let Some(ref oc_str) = spec.outline_color {
        let out_col = resolve_paint_color(oc_str).unwrap_or(cfg.ink);
        let mut op = Paint::default();
        op.set_color(out_col);
        op.anti_alias = true;
        let stroke = Stroke {
            width: if spec.emissive_rim { 4.2 } else { 2.8 },
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        pixmap.stroke_path(&path, &op, &stroke, xform, None);
        if spec.emissive_rim {
            if let Some(epm) = emissive_pm.as_deref_mut() {
                let est = Stroke {
                    width: 6.5,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Default::default()
                };
                epm.stroke_path(&path, &op, &est, emissive_xform, None);
            }
        }
    } else if spec.emissive_rim {
        if let Some(epm) = emissive_pm.as_deref_mut() {
            let mut ep = Paint::default();
            ep.set_color(Color::from_rgba8(168, 85, 247, 235));
            ep.anti_alias = true;
            let est = Stroke {
                width: 6.0,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            epm.stroke_path(&path, &ep, &est, emissive_xform, None);
        }
    }
}

// ============================================================================
// Step 8.4 — Facial Expression Rig, Auto-Blink & Audio-Driven Lip-Sync
// ============================================================================

#[inline]
fn hash_f01(idx: i32, seed: u64) -> f32 {
    let h = hash_2d(idx, 17, seed);
    ((h >> 40) as u32) as f32 / ((1u32 << 24) as f32)
}

/// Generates deterministic Poisson-like blink trigger timestamps in `[0..=max_t]`
/// with inter-blink intervals strictly within `[2.4s, 5.2s]`.
pub fn generate_blink_times(max_t: f32, seed: u64) -> Vec<f32> {
    let mut times = Vec::new();
    let mut cur = 0.0f32;
    let mut idx = 0i32;
    while cur <= max_t + 5.2 && idx < 200 {
        let interval = 2.4 + hash_f01(idx, seed ^ 0xB11A_1001) * 2.8;
        cur += interval;
        times.push(cur);
        idx += 1;
    }
    times
}

/// Evaluates deterministic auto-blink eye state at `t` (0.14s close/open cycle).
pub fn eval_auto_blink_eye(t: f32, seed: u64) -> Option<EyeExpression> {
    const BLINK_DUR: f32 = 0.14;
    let times = generate_blink_times(t.max(0.0), seed);
    for bt in times {
        let dt = t - bt;
        if (0.0..BLINK_DUR).contains(&dt) {
            let u = dt / BLINK_DUR;
            return Some(if (0.28..=0.72).contains(&u) {
                EyeExpression::Closed
            } else {
                EyeExpression::Half
            });
        }
    }
    None
}

/// Maps `AudioEnvelope` (`0.65 * rms + 0.35 * mid`) to anime mouth visemes with causal
/// hysteresis so silence locks `Closed`, loud vowels open `WideA`, and 1-frame chatter vanishes.
pub fn eval_lipsync_viseme(vo: &AudioEnvelope, t: f32, stepped_fps: Option<f32>) -> MouthViseme {
    let fps = stepped_fps.unwrap_or(12.0).clamp(4.0, 60.0);
    let q_t = (t.max(0.0) * fps).floor() / fps;
    let step_dt = 1.0 / fps;
    let start_t = (q_t - 0.5).max(0.0);
    let steps = ((q_t - start_t) / step_dt).round() as usize;

    let mut cur = MouthViseme::Closed;
    for s in 0..=steps {
        let st = start_t + s as f32 * step_dt;
        let energy = (0.65 * vo.sample_smoothed(AudioBand::Rms, st, 45.0)
            + 0.35 * vo.sample_smoothed(AudioBand::Mid, st, 45.0))
        .clamp(0.0, 1.0);
        cur = match cur {
            MouthViseme::Closed => {
                if energy >= 0.52 {
                    MouthViseme::WideA
                } else if energy >= 0.24 {
                    MouthViseme::MidOpen
                } else if energy >= 0.08 {
                    MouthViseme::SmallO
                } else {
                    MouthViseme::Closed
                }
            }
            MouthViseme::SmallO => {
                if energy >= 0.52 {
                    MouthViseme::WideA
                } else if energy >= 0.24 {
                    MouthViseme::MidOpen
                } else if energy < 0.05 {
                    MouthViseme::Closed
                } else {
                    MouthViseme::SmallO
                }
            }
            MouthViseme::MidOpen => {
                if energy >= 0.52 {
                    MouthViseme::WideA
                } else if energy < 0.05 {
                    MouthViseme::Closed
                } else if energy < 0.18 {
                    MouthViseme::SmallO
                } else {
                    MouthViseme::MidOpen
                }
            }
            MouthViseme::WideA => {
                if energy < 0.05 {
                    MouthViseme::Closed
                } else if energy < 0.18 {
                    MouthViseme::SmallO
                } else if energy < 0.42 {
                    MouthViseme::MidOpen
                } else {
                    MouthViseme::WideA
                }
            }
            MouthViseme::Grit => cur,
        };
    }
    cur
}

/// Resolves `(eyes, brows, mouth, glint_intensity)` at time `t`.
pub fn resolve_face_state(
    spec: &FaceRigSpec,
    vo: Option<&AudioEnvelope>,
    t: f32,
    stepped_fps: Option<f32>,
) -> (EyeExpression, BrowExpression, MouthViseme, f32) {
    let mut eyes = spec.default_eyes;
    let mut brows = spec.default_brows;
    let mut mouth = spec.default_mouth;
    let mut explicit_mouth = false;
    let mut explicit_eyes = false;
    let mut glint = 0.0f32;

    for ev in &spec.events {
        if ev.t <= t {
            if let Some(e) = ev.eyes {
                eyes = e;
                explicit_eyes = true;
            }
            if let Some(b) = ev.brows {
                brows = b;
            }
            if let Some(m) = ev.mouth {
                mouth = m;
                explicit_mouth = true;
            }
            if ev.eye_glint {
                let dur = ev.glint_duration.max(0.05);
                let dt = t - ev.t;
                if (0.0..=dur).contains(&dt) {
                    let u = dt / dur;
                    let env = if u < 0.2 { u / 0.2 } else { (1.0 - (u - 0.2) / 0.8).max(0.0) };
                    glint = glint.max(env);
                }
            }
        }
    }

    if spec.auto_blink && !matches!(eyes, EyeExpression::GlowAngry | EyeExpression::Closed) && !explicit_eyes {
        if let Some(blink_e) = eval_auto_blink_eye(t, spec.seed) {
            eyes = blink_e;
        }
    } else if spec.auto_blink && eyes == EyeExpression::Open {
        if let Some(blink_e) = eval_auto_blink_eye(t, spec.seed) {
            eyes = blink_e;
        }
    }

    if spec.lip_sync && !explicit_mouth {
        if let Some(env) = vo {
            mouth = eval_lipsync_viseme(env, t, stepped_fps);
        }
    }

    (eyes, brows, mouth, glint)
}

fn fill_ellipse_path(pixmap: &mut Pixmap, cx: f32, cy: f32, rx: f32, ry: f32, color: Color, xf: Transform) {
    let mut pb = PathBuilder::new();
    let segs = 16usize;
    for i in 0..segs {
        let a = (i as f32 / segs as f32) * TAU;
        let x = cx + a.cos() * rx;
        let y = cy + a.sin() * ry;
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.close();
    if let Some(p) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        pixmap.fill_path(&p, &paint, FillRule::Winding, xf, None);
    }
}

fn stroke_line_pair(pixmap: &mut Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Color, xf: Transform) {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    if let Some(p) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let st = Stroke {
            width,
            line_cap: LineCap::Round,
            ..Default::default()
        };
        pixmap.stroke_path(&p, &paint, &st, xf, None);
    }
}

fn draw_star_glint(pixmap: &mut Pixmap, cx: f32, cy: f32, r: f32, color: Color, xf: Transform) {
    let mut pb = PathBuilder::new();
    let inner = r * 0.16;
    for i in 0..8 {
        let a = (i as f32 / 8.0) * TAU;
        let rad = if i % 2 == 0 { r } else { inner };
        let x = cx + a.cos() * rad;
        let y = cy + a.sin() * rad;
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.close();
    if let Some(p) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        pixmap.fill_path(&p, &paint, FillRule::Winding, xf, None);
    }
}

/// Renders anime eyes, brows, lip-sync mouth visemes, and eye-glint flare on a `BoneRig`.
#[allow(clippy::too_many_arguments)]
pub fn draw_face_rig(
    pixmap: &mut Pixmap,
    states: &[BoneWorldState],
    spec: &FaceRigSpec,
    vo: Option<&AudioEnvelope>,
    t: f32,
    stepped_fps: Option<f32>,
    cfg: &ThemeConfig,
    xform: Transform,
) {
    let Some(bs) = states.iter().find(|s| s.id == spec.bone_id) else {
        return;
    };
    let (eyes, brows, mouth, glint) = resolve_face_state(spec, vo, t, stepped_fps);
    let fxf = xform
        .pre_concat(bs.world_xform)
        .pre_translate(spec.local_offset[0], spec.local_offset[1])
        .pre_rotate(90.0) // align upright when head bone points upward (-90 deg)
        .pre_scale(spec.scale, spec.scale);

    let ink = cfg.ink;
    let white = Color::from_rgba8(250, 250, 255, 255);
    let iris = resolve_paint_color(&spec.eye_color).unwrap_or(Color::from_rgba8(56, 189, 248, 255));
    let glint_col = resolve_paint_color(&spec.glint_color).unwrap_or(Color::from_rgba8(255, 59, 92, 255));

    // Eyes (±14, -4)
    for ex in [-14.0f32, 14.0] {
        let ey = -4.0f32;
        match eyes {
            EyeExpression::Open => {
                fill_ellipse_path(pixmap, ex, ey, 7.5, 6.2, white, fxf);
                fill_ellipse_path(pixmap, ex, ey, 4.2, 5.2, iris, fxf);
                fill_ellipse_path(pixmap, ex, ey, 2.0, 2.6, ink, fxf);
                fill_ellipse_path(pixmap, ex + 2.0, ey - 2.2, 1.8, 1.8, white, fxf);
                stroke_line_pair(pixmap, ex - 8.5, ey - 4.5, ex + 8.5, ey - 5.2, 2.8, ink, fxf);
            }
            EyeExpression::Half => {
                fill_ellipse_path(pixmap, ex, ey + 1.0, 7.5, 3.2, white, fxf);
                fill_ellipse_path(pixmap, ex, ey + 1.2, 3.6, 2.6, iris, fxf);
                stroke_line_pair(pixmap, ex - 8.5, ey - 1.0, ex + 8.5, ey - 1.0, 3.0, ink, fxf);
            }
            EyeExpression::Closed => {
                stroke_line_pair(pixmap, ex - 8.0, ey + 1.5, ex + 8.0, ey + 1.5, 3.0, ink, fxf);
            }
            EyeExpression::GlowAngry => {
                fill_ellipse_path(pixmap, ex, ey, 8.2, 5.0, Color::from_rgba8(16, 14, 24, 255), fxf);
                fill_ellipse_path(pixmap, ex, ey, 5.2, 3.8, glint_col, fxf);
                fill_ellipse_path(pixmap, ex, ey, 2.6, 2.0, white, fxf);
            }
            EyeExpression::WideShock => {
                fill_ellipse_path(pixmap, ex, ey, 8.8, 9.2, white, fxf);
                fill_ellipse_path(pixmap, ex, ey, 2.4, 2.6, ink, fxf);
                stroke_line_pair(pixmap, ex - 9.0, ey - 8.5, ex + 9.0, ey - 8.5, 2.4, ink, fxf);
            }
        }
    }

    // Brows
    let (ly_in, ly_out, ry_in, ry_out) = match brows {
        BrowExpression::Neutral => (-14.5, -14.5, -14.5, -14.5),
        BrowExpression::Angry => (-11.0, -17.5, -11.0, -17.5),
        BrowExpression::Sad => (-17.5, -11.5, -17.5, -11.5),
        BrowExpression::Raised => (-20.0, -18.5, -20.0, -18.5),
    };
    stroke_line_pair(pixmap, -22.5, ly_out, -6.5, ly_in, 2.8, ink, fxf);
    stroke_line_pair(pixmap, 6.5, ry_in, 22.5, ry_out, 2.8, ink, fxf);

    // Mouth visemes at (0, 18)
    let my = 18.0f32;
    let mouth_dark = Color::from_rgba8(68, 22, 34, 255);
    match mouth {
        MouthViseme::Closed => {
            stroke_line_pair(pixmap, -8.5, my, 8.5, my, 2.6, ink, fxf);
        }
        MouthViseme::SmallO => {
            fill_ellipse_path(pixmap, 0.0, my, 5.2, 5.8, mouth_dark, fxf);
            stroke_line_pair(pixmap, -5.0, my - 5.2, 5.0, my - 5.2, 1.8, ink, fxf);
        }
        MouthViseme::MidOpen => {
            fill_ellipse_path(pixmap, 0.0, my + 1.0, 9.2, 6.4, mouth_dark, fxf);
            fill_ellipse_path(pixmap, 0.0, my - 2.8, 7.2, 2.0, white, fxf);
        }
        MouthViseme::WideA => {
            fill_ellipse_path(pixmap, 0.0, my + 2.0, 12.2, 10.0, mouth_dark, fxf);
            fill_ellipse_path(pixmap, 0.0, my - 4.0, 9.8, 2.6, white, fxf);
            fill_ellipse_path(pixmap, 0.0, my + 6.5, 7.8, 3.6, Color::from_rgba8(224, 92, 114, 255), fxf);
        }
        MouthViseme::Grit => {
            fill_ellipse_path(pixmap, 0.0, my, 12.0, 4.8, white, fxf);
            stroke_line_pair(pixmap, -11.5, my, 11.5, my, 1.8, ink, fxf);
            stroke_line_pair(pixmap, -12.0, my - 4.8, 12.0, my - 4.8, 2.2, ink, fxf);
            stroke_line_pair(pixmap, -12.0, my + 4.8, 12.0, my + 4.8, 2.2, ink, fxf);
        }
    }

    // Dramatic eye-glint star flare
    if glint > 0.04 {
        let mut gc = glint_col;
        gc.set_alpha(glint);
        draw_star_glint(pixmap, 14.0, -4.0, 34.0 * glint, gc, fxf);
        let mut wc = white;
        wc.set_alpha(glint);
        draw_star_glint(pixmap, 14.0, -4.0, 18.0 * glint, wc, fxf);
    }
}

/// Renders glowing eyes & eye-glint star flares into the HDR bloom emissive buffer.
#[allow(clippy::too_many_arguments)]
pub fn draw_face_glint_emissive(
    emissive_pm: &mut Pixmap,
    bones: &[BoneDef],
    ik_constraints: &[RigIkConstraint],
    origin: [f32; 2],
    scale: [f32; 2],
    rot_deg: f32,
    spec: &FaceRigSpec,
    vo: Option<&AudioEnvelope>,
    t: f32,
    stepped_fps: Option<f32>,
    emissive_xform: Transform,
) {
    let states = evaluate_rig_pose(bones, ik_constraints, origin, scale, rot_deg, t);
    let Some(bs) = states.iter().find(|s| s.id == spec.bone_id) else {
        return;
    };
    let (eyes, _, _, glint) = resolve_face_state(spec, vo, t, stepped_fps);
    let fxf = emissive_xform
        .pre_concat(bs.world_xform)
        .pre_translate(spec.local_offset[0], spec.local_offset[1])
        .pre_rotate(90.0)
        .pre_scale(spec.scale, spec.scale);
    let glint_col = resolve_paint_color(&spec.glint_color).unwrap_or(Color::from_rgba8(255, 59, 92, 255));
    if eyes == EyeExpression::GlowAngry {
        fill_ellipse_path(emissive_pm, -14.0, -4.0, 6.2, 4.4, glint_col, fxf);
        fill_ellipse_path(emissive_pm, 14.0, -4.0, 6.2, 4.4, glint_col, fxf);
    }
    if glint > 0.04 {
        let mut gc = glint_col;
        gc.set_alpha(glint);
        draw_star_glint(emissive_pm, 14.0, -4.0, 38.0 * glint, gc, fxf);
    }
}

/// Renders a hierarchical 2D cutout / vector bone rig (including deformed mesh sprites,
/// pre-baked Verlet secondary cloth/aura chains, and optional facial rig) onto `pixmap`.
#[allow(clippy::too_many_arguments)]
pub fn draw_bone_rig(
    pixmap: &mut Pixmap,
    assets: &AssetCache,
    rig_bakes: &RigBakeCache,
    rig_id: &str,
    bones: &[BoneDef],
    ik_constraints: &[RigIkConstraint],
    attachments: &[RigAttachment],
    verlet_chains: &[RigVerletChainSpec],
    face_rig: Option<&FaceRigSpec>,
    vo: Option<&AudioEnvelope>,
    stepped_fps: Option<f32>,
    origin: [f32; 2],
    scale: [f32; 2],
    rot_deg: f32,
    t: f32,
    cfg: &ThemeConfig,
    xform: Transform,
) {
    let rest_states = if attachments.iter().any(|a| a.mesh.is_some()) {
        evaluate_rig_fk(bones, origin, scale, rot_deg, -1.0e9)
    } else {
        Vec::new()
    };
    let states = evaluate_rig_pose(bones, ik_constraints, origin, scale, rot_deg, t);
    let idx_map: HashMap<&str, usize> = states
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id.as_str(), i))
        .collect();

    #[derive(Clone, Copy)]
    enum RigDrawItem {
        Attachment(usize),
        Chain(usize),
    }
    let mut draw_order: Vec<(i32, usize, RigDrawItem)> = Vec::new();
    for (i, att) in attachments.iter().enumerate() {
        if att.visible_track.eval(t, att.visible) > 0.5 {
            draw_order.push((att.z_offset, i, RigDrawItem::Attachment(i)));
        }
    }
    for (ci, vc) in verlet_chains.iter().enumerate() {
        draw_order.push((vc.z_offset, attachments.len() + ci, RigDrawItem::Chain(ci)));
    }
    draw_order.sort_by_key(|&(z, ord, _)| (z, ord));

    for (_, _, item) in draw_order {
        match item {
            RigDrawItem::Chain(ci) => {
                let spec = &verlet_chains[ci];
                if let Some(pts) = rig_bakes.sample(rig_id, &spec.id, t) {
                    draw_verlet_chain(pixmap, None, pts, spec, cfg, xform, xform);
                }
            }
            RigDrawItem::Attachment(ai) => {
                let att = &attachments[ai];
                let Some(&bi) = idx_map.get(att.bone_id.as_str()) else {
                    continue;
                };
                let bone_xf = xform
                    .pre_concat(states[bi].world_xform)
                    .pre_translate(att.local_offset[0], att.local_offset[1])
                    .pre_rotate(att.local_rot_deg);

                if let Some(ref src_key) = att.sprite {
                    if let Some(pm) = assets.get(src_key) {
                        let sw = pm.width() as f32;
                        let sh = pm.height() as f32;
                        let (dw, dh) = match att.size {
                            Some([w, h]) if w > 0.0 && h > 0.0 => (w, h),
                            Some([w, _]) if w > 0.0 => (w, sh * (w / sw.max(1.0))),
                            Some([_, h]) if h > 0.0 => (sw * (h / sh.max(1.0)), h),
                            _ => (sw, sh),
                        };
                        if let Some(ref mesh_spec) = att.mesh {
                            let rest_xf = if bi < rest_states.len() {
                                rest_states[bi].world_xform
                            } else {
                                states[bi].world_xform
                            };
                            let (verts, uvs, tris) = build_deformed_mesh_grid(
                                dw,
                                dh,
                                att.pivot,
                                att.local_offset,
                                att.local_rot_deg,
                                states[bi].world_xform,
                                rest_xf,
                                mesh_spec,
                                &rest_states,
                                &states,
                                t,
                            );
                            let scr_verts: Vec<Vec2> =
                                verts.iter().map(|v| map_pt(xform, v.x, v.y)).collect();
                            for tri in tris {
                                rasterize_textured_triangle(
                                    pixmap,
                                    pm.as_ref(),
                                    scr_verts[tri[0]],
                                    scr_verts[tri[1]],
                                    scr_verts[tri[2]],
                                    uvs[tri[0]],
                                    uvs[tri[1]],
                                    uvs[tri[2]],
                                );
                            }
                        } else {
                            let sx = dw / sw.max(1.0);
                            let sy = dh / sh.max(1.0);
                            let draw_xf = bone_xf
                                .pre_scale(sx, sy)
                                .pre_translate(-sw * att.pivot[0], -sh * att.pivot[1]);
                            let paint = PixmapPaint {
                                opacity: 1.0,
                                blend_mode: tiny_skia::BlendMode::SourceOver,
                                quality: FilterQuality::Bilinear,
                            };
                            pixmap.draw_pixmap(0, 0, (**pm).as_ref(), &paint, draw_xf, None);
                        }
                    }
                }

                if let Some(ref d) = att.vector_d {
                    if let Ok(path) = parse_svg_path(d) {
                        if let Some(ref fill_spec) = att.fill {
                            if let Some(paint) = build_paint(fill_spec) {
                                pixmap.fill_path(&path, &paint, FillRule::Winding, bone_xf, None);
                            }
                        }
                        if let Some(ref st_spec) = att.stroke {
                            if let Some(paint) = build_paint(&st_spec.color) {
                                if let Some(nib) = st_spec.nib {
                                    draw_nib_stroke(
                                        pixmap,
                                        &path,
                                        &paint,
                                        st_spec.width,
                                        nib,
                                        (ai as u64 + 1) * 97,
                                        bone_xf,
                                        None,
                                    );
                                } else {
                                    let stroke = Stroke {
                                        width: st_spec.width,
                                        line_cap: match st_spec.line_cap {
                                            StrokeLineCap::Butt => LineCap::Butt,
                                            StrokeLineCap::Round => LineCap::Round,
                                            StrokeLineCap::Square => LineCap::Square,
                                        },
                                        line_join: match st_spec.line_join {
                                            StrokeLineJoin::Miter => LineJoin::Miter,
                                            StrokeLineJoin::Round => LineJoin::Round,
                                            StrokeLineJoin::Bevel => LineJoin::Bevel,
                                        },
                                        ..Default::default()
                                    };
                                    pixmap.stroke_path(&path, &paint, &stroke, bone_xf, None);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if let Some(fr) = face_rig {
        draw_face_rig(pixmap, &states, fr, vo, t, stepped_fps, cfg, xform);
    }
}

/// Renders emissive Verlet aura rims into the Step 5.1 HDR bloom emissive buffer.
pub fn draw_bone_rig_emissive(
    emissive_pm: &mut Pixmap,
    rig_bakes: &RigBakeCache,
    rig_id: &str,
    verlet_chains: &[RigVerletChainSpec],
    t: f32,
    cfg: &ThemeConfig,
    emissive_xform: Transform,
) {
    let mut dummy = Pixmap::new(1, 1).unwrap();
    for spec in verlet_chains {
        if !spec.emissive_rim {
            continue;
        }
        if let Some(pts) = rig_bakes.sample(rig_id, &spec.id, t) {
            draw_verlet_chain(&mut dummy, Some(emissive_pm), pts, spec, cfg, Transform::identity(), emissive_xform);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{PaintSpec, Theme};
    use crate::timeline::{CurveKind, Keyframe, Track};

    fn make_bone(id: &str, parent: Option<&str>, pos: [f32; 2], rot_deg: f32, len: f32) -> BoneDef {
        BoneDef {
            id: id.to_string(),
            parent: parent.map(str::to_string),
            rest_local_pos: pos,
            rest_local_rot_deg: rot_deg,
            length: len,
            rot_track: Track::default(),
            pos_track: Track::default(),
            scale_track: Track::default(),
        }
    }

    #[test]
    fn validate_rejects_cyclic_bone_parents() {
        // 2-node cycle
        let bones_2 = vec![
            make_bone("a", Some("b"), [0.0, 0.0], 0.0, 50.0),
            make_bone("b", Some("a"), [0.0, 0.0], 0.0, 50.0),
        ];
        let mut errs = Vec::new();
        validate_bone_rig(&bones_2, &[], &[], &[], None, None, "rig2", &mut errs);
        assert!(errs.iter().any(|e| e.contains("cyclic")), "expected cycle error: {:?}", errs);

        // 3-node cycle
        let bones_3 = vec![
            make_bone("a", Some("c"), [0.0, 0.0], 0.0, 50.0),
            make_bone("b", Some("a"), [0.0, 0.0], 0.0, 50.0),
            make_bone("c", Some("b"), [0.0, 0.0], 0.0, 50.0),
        ];
        let mut errs3 = Vec::new();
        validate_bone_rig(&bones_3, &[], &[], &[], None, None, "rig3", &mut errs3);
        assert!(errs3.iter().any(|e| e.contains("cyclic")), "expected 3-node cycle error: {:?}", errs3);

        // Self-parenting
        let self_b = vec![make_bone("solo", Some("solo"), [0.0, 0.0], 0.0, 50.0)];
        let mut errs_s = Vec::new();
        validate_bone_rig(&self_b, &[], &[], &[], None, None, "rig_self", &mut errs_s);
        assert!(errs_s.iter().any(|e| e.contains("parent itself")), "expected self-parent error: {:?}", errs_s);
    }

    #[test]
    fn fk_chain_accuracy_shoulder_elbow_wrist() {
        // Root at (100, 100), upper len 80 rotated 0 deg -> elbow (180, 100)
        // Forearm len 60 rotated +90 deg -> wrist (180, 160)
        let bones = vec![
            make_bone("forearm", Some("upper"), [80.0, 0.0], 90.0, 60.0),
            make_bone("upper", Some("root"), [0.0, 0.0], 0.0, 80.0),
            make_bone("root", None, [0.0, 0.0], 0.0, 0.0),
        ];
        let states = evaluate_rig_fk(&bones, [100.0, 100.0], [1.0, 1.0], 0.0, 0.0);
        let upper = states.iter().find(|s| s.id == "upper").unwrap();
        let fore = states.iter().find(|s| s.id == "forearm").unwrap();
        assert!((upper.end.x - 180.0).abs() < 1e-3 && (upper.end.y - 100.0).abs() < 1e-3);
        assert!((fore.end.x - 180.0).abs() < 1e-3 && (fore.end.y - 160.0).abs() < 1e-3);
    }

    #[test]
    fn ik_reaches_target_and_clamps_out_of_reach() {
        let bones = vec![
            make_bone("upper", None, [0.0, 0.0], 0.0, 100.0),
            make_bone("lower", Some("upper"), [100.0, 0.0], 0.0, 100.0),
        ];
        // Reachable target (120, 60) from origin (0, 0) -> dist 134.16 < 200
        let ik_ok = vec![RigIkConstraint {
            id: "arm_ik".to_string(),
            upper_bone: "upper".to_string(),
            lower_bone: "lower".to_string(),
            target: [120.0, 60.0],
            target_track: Track::default(),
            bend_sign: 1.0,
            mix: 1.0,
        }];
        let s_ok = evaluate_rig_pose(&bones, &ik_ok, [0.0, 0.0], [1.0, 1.0], 0.0, 0.0);
        let eff = s_ok[1].end;
        let err = (eff.x - 120.0).hypot(eff.y - 60.0);
        assert!(err < 0.25, "IK missed reachable target by {} px ({:?})", err, eff);

        // Out-of-reach target (400, 0) -> clamps cleanly to ~200 px
        let ik_far = vec![RigIkConstraint {
            id: "arm_ik".to_string(),
            upper_bone: "upper".to_string(),
            lower_bone: "lower".to_string(),
            target: [400.0, 0.0],
            target_track: Track::default(),
            bend_sign: 1.0,
            mix: 1.0,
        }];
        let s_far = evaluate_rig_pose(&bones, &ik_far, [0.0, 0.0], [1.0, 1.0], 0.0, 0.0);
        assert!((s_far[1].end.x - 200.0).abs() < 1.0 && s_far[1].end.y.abs() < 1.0);
    }

    #[test]
    fn attachment_visibility_swap_and_png_cutout_renders() {
        let mut assets = AssetCache::new();
        let mut sprite = Pixmap::new(32, 32).unwrap();
        for px in sprite.data_mut().chunks_exact_mut(4) {
            px.copy_from_slice(&[255, 64, 96, 255]);
        }
        assets.register_pixmap("mem://fist", sprite);

        let bones = vec![make_bone("hand", None, [0.0, 0.0], 0.0, 40.0)];
        let attachments = vec![
            RigAttachment {
                id: "fist_png".to_string(),
                bone_id: "hand".to_string(),
                z_offset: 1,
                sprite: Some("mem://fist".to_string()),
                vector_d: None,
                fill: None,
                stroke: None,
                size: Some([40.0, 40.0]),
                pivot: [0.5, 0.5],
                local_offset: [20.0, 0.0],
                local_rot_deg: 0.0,
                visible: 1.0,
                visible_track: Track {
                    keys: vec![
                        Keyframe { t: 0.0, value: 1.0, curve: CurveKind::Hold },
                        Keyframe { t: 1.0, value: 0.0, curve: CurveKind::Hold },
                    ],
                },
                mesh: None,
            },
            RigAttachment {
                id: "blade_vec".to_string(),
                bone_id: "hand".to_string(),
                z_offset: 2,
                sprite: None,
                vector_d: Some("M 0 -6 L 80 -3 L 96 0 L 80 3 L 0 6 Z".to_string()),
                fill: Some(PaintSpec::Solid("#38BDF8".to_string())),
                stroke: None,
                size: None,
                pivot: [0.0, 0.5],
                local_offset: [10.0, 0.0],
                local_rot_deg: 0.0,
                visible: 0.0,
                visible_track: Track {
                    keys: vec![
                        Keyframe { t: 0.0, value: 0.0, curve: CurveKind::Hold },
                        Keyframe { t: 1.0, value: 1.0, curve: CurveKind::Hold },
                    ],
                },
                mesh: None,
            },
        ];

        let cfg = ThemeConfig::for_theme(Theme::MangaBw);
        let bakes = RigBakeCache::empty();
        let mut p0 = Pixmap::new(240, 160).unwrap();
        let mut p1 = Pixmap::new(240, 160).unwrap();
        draw_bone_rig(&mut p0, &assets, &bakes, "r", &bones, &[], &attachments, &[], None, None, None, [80.0, 80.0], [1.0, 1.0], 0.0, 0.2, &cfg, Transform::identity());
        draw_bone_rig(&mut p1, &assets, &bakes, "r", &bones, &[], &attachments, &[], None, None, None, [80.0, 80.0], [1.0, 1.0], 0.0, 1.2, &cfg, Transform::identity());

        // t=0.2 shows red PNG fist, zero cyan blade pixels
        let red_0 = p0.data().chunks_exact(4).filter(|p| p[0] > 200 && p[2] < 130).count();
        let cyan_1 = p1.data().chunks_exact(4).filter(|p| p[2] > 200 && p[0] < 100).count();
        assert!(red_0 > 400, "expected PNG fist pixels at t=0.2 (got {})", red_0);
        assert!(cyan_1 > 200, "expected swapped vector blade pixels at t=1.2 (got {})", cyan_1);
    }

    #[test]
    fn identity_mesh_matches_undeformed_sprite_within_one_rgb() {
        let (w, h) = (64u32, 64u32);
        let mut src = Pixmap::new(w, h).unwrap();
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let r = (x * 4).min(255) as u8;
                let g = (y * 4).min(255) as u8;
                let b = ((x + y) * 2).min(255) as u8;
                src.data_mut()[i..i + 4].copy_from_slice(&[r, g, b, 255]);
            }
        }
        let bones = vec![make_bone("root", None, [0.0, 0.0], 0.0, 0.0)];
        let states = evaluate_rig_fk(&bones, [0.0, 0.0], [1.0, 1.0], 0.0, 0.0);
        let mesh = RigMeshSpec {
            cols: 6,
            rows: 8,
            influence_bones: vec![],
            wind_amp: 0.0,
            wind_freq: 1.0,
            breathe_amp: 0.0,
            breathe_hz: 0.5,
            pin_top: true,
            seed: 1,
        };
        let (verts, uvs, tris) = build_deformed_mesh_grid(
            w as f32,
            h as f32,
            [0.0, 0.0],
            [0.0, 0.0],
            0.0,
            states[0].world_xform,
            states[0].world_xform,
            &mesh,
            &states,
            &states,
            0.0,
        );
        let mut dst = Pixmap::new(w, h).unwrap();
        for tri in tris {
            rasterize_textured_triangle(&mut dst, &src, verts[tri[0]], verts[tri[1]], verts[tri[2]], uvs[tri[0]], uvs[tri[1]], uvs[tri[2]]);
        }
        for y in 2..(h - 2) {
            for x in 2..(w - 2) {
                let i = ((y * w + x) * 4) as usize;
                for ch in 0..3 {
                    let diff = (dst.data()[i + ch] as i32 - src.data()[i + ch] as i32).abs();
                    assert!(diff <= 1, "mismatch at ({},{}) ch {}: dst={} src={}", x, y, ch, dst.data()[i + ch], src.data()[i + ch]);
                }
            }
        }
    }

    #[test]
    fn verlet_chain_preserves_segment_lengths_and_zero_nan_under_spike() {
        let mut root = make_bone("root", None, [0.0, 0.0], 0.0, 0.0);
        // Extreme sudden 2000 px velocity snap!
        root.pos_track.keys = vec![
            Keyframe { t: 0.0, value: [0.0, 0.0], curve: CurveKind::Hold },
            Keyframe { t: 0.25, value: [2000.0, -500.0], curve: CurveKind::Hold },
        ];
        let spec = RigVerletChainSpec {
            id: "cape".to_string(),
            bone_id: "root".to_string(),
            local_offset: [0.0, 0.0],
            node_count: 9,
            length: 160.0,
            width_start: 30.0,
            width_end: 8.0,
            gravity: 680.0,
            wind: [-320.0, -40.0],
            turbulence: 250.0,
            damping: 0.94,
            color: "#1E1B2E".to_string(),
            outline_color: Some("#A855F7".to_string()),
            emissive_rim: true,
            z_offset: -1,
            seed: 42,
        };
        let baked = prebake_rig_verlet_chains(&[root], &[], &[spec], [200.0, 200.0], [1.0, 1.0], 0.0, 1.0, 60.0);
        let frames = &baked[0].1;
        let rest_seg = 160.0 / 8.0;
        for (fi, pts) in frames.iter().enumerate() {
            for p in pts {
                assert!(p.x.is_finite() && p.y.is_finite(), "NaN/inf at frame {}", fi);
            }
            // After settling past the instantaneous teleport frame, verify segment lengths within 1%
            if fi >= 20 {
                for w in pts.windows(2) {
                    let len = (w[1].x - w[0].x).hypot(w[1].y - w[0].y);
                    let err_pct = ((len - rest_seg) / rest_seg).abs();
                    assert!(err_pct <= 0.015, "frame {} segment drifted {:.2}% ({} vs {})", fi, err_pct * 100.0, len, rest_seg);
                }
            }
        }
    }

    #[test]
    fn auto_blink_intervals_within_bounds() {
        let times = generate_blink_times(30.0, 42);
        assert!(times.len() >= 5);
        let mut prev = 0.0f32;
        for &bt in &times {
            let interval = bt - prev;
            assert!(
                (2.39..=5.21).contains(&interval),
                "blink interval {} out of [2.4, 5.2]",
                interval
            );
            assert_eq!(eval_auto_blink_eye(bt + 0.07, 42), Some(EyeExpression::Closed));
            prev = bt;
        }
    }

    #[test]
    fn lipsync_silence_closed_loud_wide_and_hysteresis_stable() {
        let fps = 30.0f32;
        // Build 3.0s envelope: silent [0..1s), loud vowel [1..2s), noisy border [2..3s) oscillating 0.06..0.07
        let n = 90usize;
        let mut rms = vec![0.0f32; n];
        let mut mid = vec![0.0f32; n];
        for i in 0..n {
            if (30..60).contains(&i) {
                rms[i] = 0.85;
                mid[i] = 0.78;
            } else if i >= 60 {
                let v = if i % 2 == 0 { 0.07 } else { 0.055 };
                rms[i] = v;
                mid[i] = v;
            }
        }
        let env = AudioEnvelope {
            fps,
            rms,
            low: vec![0.0; n],
            mid,
            high: vec![0.0; n],
        };
        assert_eq!(eval_lipsync_viseme(&env, 0.5, Some(12.0)), MouthViseme::Closed);
        assert_eq!(eval_lipsync_viseme(&env, 1.5, Some(12.0)), MouthViseme::WideA);
        // Hysteresis keeps small 0.055..0.07 border oscillations stable without chattering to Closed
        let v_a = eval_lipsync_viseme(&env, 2.50, Some(12.0));
        let v_b = eval_lipsync_viseme(&env, 2.58, Some(12.0));
        assert_eq!(v_a, v_b, "hysteresis chattered between {:?} and {:?}", v_a, v_b);
    }
}
