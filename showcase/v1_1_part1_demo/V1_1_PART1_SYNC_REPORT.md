# `ink_engine v1.1` — Part 1 Sync Report

**Scope:** Motion, Pure Procedural Noise (`src/noise.rs`), Analytical Distance-Locked 2-Bone IK Locomotion, Smart `follow(@actor)` Camera Framing, Multi-Spike `Waveform`, and Animated `CalloutBox` Wipe / Post-Break Fade.  
**Version:** `1.0.0` → **`1.1.0`** (`Cargo.toml`, `C:\Users\hp\.cargo\bin\ink_engine.exe` built with `--features preview`).  
**Scope Guardrail:** Strictly excluded Part 2 / Part 3 features (no `src/audio.rs` / `--auto-sfx`, no `backdrop.rs`, no `9:16`/`1:1` layouts, no `neuron`/`synapse_receptor`/`dna_helix`).

---

## 1. Summary of Implemented Upgrades

### Phase 1 — Zero-Dependency Procedural Noise (`src/noise.rs`)
- Pure `f32`, stateless, zero-allocation deterministic noise:
  - `simplex_1d(x, seed)` and `simplex_2d(x, y, seed)` in `[-1.0, 1.0]`
  - `fbm_1d(x, octaves, seed)` and `fbm_2d(x, y, octaves, seed)` normalized to `[-1.0, 1.0]`
  - `curl_2d(x, y, seed)` via finite-difference partial derivatives of `fbm_2d`
  - `boil_offset(vertex_idx, t, amp_px, seed)` stepped cleanly at 12 FPS ("on twos")
  - `seed_from_str(s)` FNV-1a 64-bit deterministic seed helper
- Wired into:
  - **Camera (`physics.rs`, `render.rs`):** Replaced raw sine/hash shake with smooth 1D FBM trauma shake (`trauma^2 * fbm_1d(t * freq, 3, seed)`) across X, Y, and subtle roll (`roll_rad`), plus `~1.5 px` low-frequency FBM breathing drift on calm/wide shots.
  - **Curl-Noise Turbulence (`physics.rs`, `vfx.rs`, `bio.rs`):** Divergence-free `curl_2d` wind eddies drive the pre-baked `O(F)` Verlet scarf solver, analytical smoke puffs / `Run` foot-strike dust / airborne `LandSlam` debris, and `Degranulate` granule spray.
  - **Scoped 12 FPS Ink Boil (`ink.rs`, `character.rs`, `render.rs`):** Baked engraving sky etching statically into `BackdropCache` (zero background boil). Applied `<= 0.6 px` 12 FPS `boil_offset` strictly to dynamic foreground character/ink strokes in `engraving` / `tinted_engraving` / `stylized_ink`. Zero boil on `BackdropCache`, `CalloutBox`, `Waveform`, `Bracket`, and `fontdue`/subtitle typography.
  - **Organic Bio-Membranes (`bio.rs`):** Replaced uniform sine lobes in `amoeboid_poly` with periodic 40-vertex `fbm_2d` sampled on `(cos θ, sin θ)` (zero seam at `θ = 0 / 2π`). Added deterministic FBM Brownian thermal drift to `Virus` and unbound `Antibody` agents (preserving exact docked persistence after `Bind`).

### Phase 2 — Analytical 2-Bone IK Locomotion & Camera Framing (`schema.rs`, `dsl.rs`, `physics.rs`, `character.rs`, `vfx.rs`, `render.rs`)
- Added `#[serde(default)] gait: GaitMode` (`auto`, `walk`, `run`, `flash_step`) to `ActionKind::Dash` and DSL `enter` / `dash_to`.
- Stateless analytical stride phase `phi = dist_x(t) / stride_length` including accumulated horizontal distance from prior completed actions (zero mutable frame-to-frame integration).
- C1 smooth ramp-cruise-ramp easing for `Walk`/`Run` (with exact analytical inverse for foot-strike VFX timestamps) and cubic `EaseInOut` for `FlashStep`:
  - **`Walk` (`< 180 px/s`):** Upright torso, 2-bone law-of-cosines leg IK with forward knee bend, zero-slip stance foot locked to `ground_y`, counter-swinging arms & blade.
  - **`Run` (`180..=520 px/s`):** Forward torso lean, airborne bounce (`hip_y` bobbing with `2 * phi`), higher knee drive, and curl-noise analytical dust puffs spawned at exact foot-strike timestamps.
  - **`FlashStep` (`> 520 px/s`):** Explosive burst posture, horizontal tapered speed-blur streaks, and up to 3 fading tinted afterimage ghost silhouettes sampled analytically at `t - 0.09s`, `t - 0.06s`, `t - 0.03s`.
- **Smart `follow(@actor)` Framing (`dsl.rs`, `physics.rs`):** Added `CameraBeat.follow_actor: Option<String>` and `smart_follow_camera_target` tracking chest/shoulder height (`actor_base_y - actor_height * 0.62`) clamped so `ground_y` sits cleanly in the lower ~18–22% of the frame.

### Phase 3 — HUD Polish (`schema.rs`, `dsl.rs`, `render.rs`)
- **Multi-Spike `Waveform`:** Added `#[serde(default)] spikes: Vec<f32>` while preserving legacy `spike_at: Option<f32>` (merged & deduplicated at render time). DSL automatically collects `slash`, `clash`, `shatter_prop`, and `lyse` timestamps into `spikes` (0.15s dedup window so simultaneous slash + shatter count as one clean peak) and draws event tick marks along the oscilloscope baseline.
- **Animated `CalloutBox` Wipe & Post-Break Fade:** Added optional `target_id: Option<String>` alongside `t_start`/`t_end`. Implemented crisp zero-boil `draw_crisp_panel_box`, `0.18s` ease-out horizontal wipe + subtle scale-in, `0.18s` exit fade, and `0.45s` post-break fade with frozen leader endpoint after `shatter_prop` / `lyse`.

---

## 2. Verification & Performance Comparison (1080p30, 8 Threads, `h264_qsv`)

| Metric / Benchmark | v1.0.0 Baseline | v1.1 Part 1 | Delta |
| :--- | :---: | :---: | :---: |
| **Unit Tests** (`cargo test --release --offline`) | 42 / 42 passed | **50 / 50 passed** (`1.68s`) | **+8 tests** |
| **`rustc` Warnings** (release & preview) | **0** | **0** | **0** |
| **Encoder Fallbacks (`h264_qsv` only)** | **0** | **0** | **0** |
| **Legacy v1.0.0 Scenes** (15 JSON + 6 YAML) | 15 JSON / 2 YAML | **15 JSON / 6 YAML validated** | 100% compatible |
| **Single-Frame vs. 4T `rayon` Determinism** | Bit-identical | **Byte-identical** (incl. noise/IK/HUD) | Verified |
| `v1_bio_explainer.yaml` (`kurzgesagt_vector`, 150f, 8T) | `31.93 FPS` (`31.32 ms/f`, `158.48 MB`) | **`40.55 FPS` (`24.66 ms/f`, `158.05 MB`)** | **+27.0% FPS / -0.43 MB** |
| `v1_anime_clash.yaml` (`tinted_engraving`, 135f, 8T) | `30.33 FPS` (`32.97 ms/f`, `158.28 MB`) | **`26.15 FPS` (`38.23 ms/f`, `157.94 MB`)** | -4.18 FPS\* / **-0.34 MB** |
| `scene_v1_1_part1_qa.yaml` (`kurzgesagt_vector`, 180f, 8T) | — | **`32.31 FPS` (`30.95 ms/f`, `160.95 MB`)** | New 6.0s showcase |
| `scene_v1_1_part1_qa.yaml` (`engraving`, 180f, 8T) | — | **`46.03 FPS` (`21.73 ms/f`, `147.18 MB`)** | New 6.0s showcase |

*\*`v1_anime_clash.yaml` adds curl-noise scarf wind, 12 FPS boiled foreground outlines across two `stylized_ink` duelists, and FlashStep streaks/afterimages while keeping Peak RAM flat (`157.94 MB` vs `158.28 MB`).*

### New Unit Tests Added (+8)
1. `noise::tests::simplex_and_fbm_are_deterministic_finite_and_bounded`
2. `noise::tests::fbm_circle_is_seam_free`
3. `noise::tests::curl_2d_is_deterministic_finite_and_nontrivial`
4. `noise::tests::boil_offset_steps_at_12fps_and_respects_amp_bound`
5. `character::tests::ik_locomotion_gait_tiers_and_zero_slip_stance`
6. `render::tests::multi_spike_waveform_shows_distinct_peaks`
7. `render::tests::callout_wipe_and_post_break_fade`
8. `render::tests::single_frame_and_rayon_batch_are_byte_identical`

---

## 3. QA Artifacts & Visual Inspection Notes

| Artifact | Details |
| :--- | :--- |
| [scene_v1_1_part1_qa.yaml](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part1_demo/scene_v1_1_part1_qa.yaml) | 6.0s @ 1080p30 beat-sheet exercising Walk → Run → FlashStep → Slash/Shatter → Bio Lysis |
| [v1_1_part1_sheet.png](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part1_demo/v1_1_part1_sheet.png) | 3×2 contact sheet (`kurzgesagt_vector`: `0.80, 2.25, 3.25, 3.60, 4.10, 5.30s`) |
| [v1_1_part1_engraving_sheet.png](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part1_demo/v1_1_part1_engraving_sheet.png) | 2×2 contact sheet (`engraving`: `0.08, 2.25, 3.25, 5.30s`) |
| [v1_1_part1_kurzgesagt.mp4](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part1_demo/v1_1_part1_kurzgesagt.mp4) | `1599.6 KB`, `h264`, `1920x1080`, `30/1`, `180 frames`, `6.000s`, 0 fallbacks |
| [v1_1_part1_engraving.mp4](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part1_demo/v1_1_part1_engraving.mp4) | `2807.5 KB`, `h264`, `1920x1080`, `30/1`, `180 frames`, `6.000s`, 0 fallbacks |

### Visual Fixes Caught & Resolved During QA Pass
1. **CalloutBox text truncation:** First QA render clipped labels inside `[340, 114]` panels; widened to `[425, 116]` so all titles and body lines render completely with clean margins.
2. **Off-screen leader lines on Walk/Run:** Removed `leader_to: "@target_vial"` from the Walk and Run HUD callouts so no diagonal leader cuts across the frame edge before the vial enters view.
3. **Waveform duplicate tick:** Simultaneous `slash` (`3.912s`) and `shatter_prop` (`3.868s`) were `0.044s` apart (just over the `0.04s` dedup threshold), yielding 3 ticks instead of 2; widened `record_waveform_spike` dedup window to `0.15s` so Spike #1 (slash/shatter) and Spike #2 (bio lysis) appear as **2 clean distinct spikes**.
4. **Verified clean on final sheets:** Forward knee bend (zero inversion), planted zero-slip Walk boots on `ground_y`, dynamic Run bounce + curl dust puffs, FlashStep speed-blur streaks + 3 tinted afterimages, chest-level `follow(@hero)` framing with floor in lower ~20%, mid-fade post-shatter `CalloutBox` (`t=4.10s`), organic seam-free FBM `Macrophage` engulfing lysing `Bacterium`, thermal-drifting `Antibody` & `Virus`, and razor-sharp non-jittering HUD text in `engraving`.
