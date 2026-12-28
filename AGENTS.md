# AGENTS.md — `ink_engine v3.0.0` AI Operator Manual

`ink_engine` is an open-source, pure-CPU deterministic Rust 2D animation & science-explainer video engine (`tiny-skia 0.12`, `fontdue 0.9.5`, `rustybuzz 0.20`, optional `rayon`, WebAssembly live playground, pure-Rust procedural noise/parallax/synth Foley, hardware `h264_qsv` via FFmpeg).  
Installed binary: **`C:\Users\hp\.cargo\bin\ink_engine.exe`** (`ink_engine 3.0.0`, built with `--features preview`, also at `target\release\ink_engine.exe`).

**Cargo Workspace Layout:**
- `crates/ink_engine_core` — 28 platform-agnostic rendering/DSL/audio modules (`default = ["parallel"]`, `--no-default-features` compiles single-threaded for WASM)
- `crates/ink_engine_cli` — `clap` CLI producing `ink_engine.exe`, FFmpeg `h264_qsv` pipe, and optional Win32 live preview (`--features preview`)
- `crates/ink_engine_wasm` — `wasm-bindgen` crate (`1.43 MB` gzipped) powering `web/`
- `web/` — Vite + TypeScript + CodeMirror 6 browser live playground with bundled SIL OFL fonts
- `schemas/beatsheet_v2.schema.json` — Draft-07 JSON Schema for VS Code YAML validation & autocomplete

> For full architecture, benchmarks, and milestone history (M1 → v1.1 Part 3), see [ENGINE_REPORT.md](file:///d:/work/ink%20engine/ink_engine/ENGINE_REPORT.md).  
> For a compact LLM system-prompt Beat-Sheet DSL reference, see [NEON_DSL_SPEC.md](file:///d:/work/ink%20engine/ink_engine/NEON_DSL_SPEC.md).

---

## 1. Hard Rules & Guardrails

1. **Always inspect visuals before final MP4 renders.** Generate a `contact-sheet`, `theme-sheet`, or `frame` PNG and open it with your image reader before rendering full videos.
2. **Pure CPU headless CLI by default.** Never add `wgpu`, OpenGL, or external GUI crates. Keep `.cargo/config.toml` at `jobs = 4` (`target-cpu=haswell`). The optional native Win32 live preview window (`crates/ink_engine_cli/src/preview.rs`, zero external crates) lives strictly behind `--features preview` (`default = []`), and is enabled in the installed binary on `PATH`.
3. **`h264_qsv` ONLY — zero `libx264` fallback.** `ink_engine render` intentionally fails loudly if Intel Quick Sync (`h264_qsv`) is unavailable. Do not re-add software fallback unless the user explicitly asks.
4. **Strict `rayon` & random-access determinism.** Noise, 2-bone IK stride phase, camera drift/shake, 2.5D parallax, neuro/receptor/DNA animations, and `--auto-sfx` audio synthesis must remain pure stateless functions of `(seed, t, scene)`. Single-frame renders and multi-threaded `rayon` renders must stay byte-identical.
5. **Stay inside this workspace.** Do not modify external factory folders unless explicitly instructed.
6. **Voiceover Source Gate:** For real video narration (Bangla or English), always ask the user whether they will supply audio or want it generated via the remote Google Colab GPU TTS Factory before generating speech. Do not download/run heavy local TTS models.
7. **Zero warnings & offline builds:** When modifying Rust source, verify with MSVC initialized and incremental debug PDB disabled (avoids Windows sandbox `LNK1104`/`LNK1201`):
   ```cmd
   cmd /c 'call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && cd /d "d:\work\ink engine\ink_engine" && set CARGO_INCREMENTAL=0 && cargo check -p ink_engine_core --no-default-features --offline && cargo test --workspace --release --offline && cargo test -p ink_engine_cli --features preview --release --offline && cargo build -p ink_engine_cli --release --features preview --offline'
   ```
   All **165/165** tests (`160` core + `5` CLI/preview) must pass with **0 `rustc` warnings**. Note: all paths containing `d:\work\ink engine` MUST be double-quoted in PowerShell/cmd.
   - **WebAssembly build:** `wasm-pack build crates/ink_engine_wasm --target web --release --out-dir ../../web/src/wasm`
   - **Browser playground build:** `cd web && npm run build`
8. **Default `--threads 8` is safe:** Peak RAM is **`~158–170 MB`** at `1920×1080` or `1080×1920` (with 2.5D parallax enabled) and **`~116 MB`** at `1080×1080`. Use `--threads 4` only if you want even tighter RAM (`~118–123 MB`).

---

## 2. CLI Command Reference

`validate`, `render`, `frame`, `contact-sheet`, and `theme-sheet` **auto-detect** both raw Scene `.json` and Beat-Sheet `.yaml` / `.yml` / `.json` (JSON containing `"beats"`).

| Command | Purpose |
| :--- | :--- |
| `ink_engine --version` | Print installed engine version (`ink_engine 3.0.0`). |
| `ink_engine validate <scene_or_dsl>` | Parse, compile (if DSL), and run strict `Scene::validate()`. |
| `ink_engine compile <beatsheet.yaml> --out <scene.json>` | Compile a Beat-Sheet YAML/JSON into pretty-printed, validated Scene JSON. |
| `ink_engine preview <file> [--theme <t>] [--srt <subs.srt>] [--srt-style <s>] [--srt-scale <f>] [--srt-y <f>] [--srt-words <json>] [--srt-highlight <col>] [--font-bn <path>] [--scale 0.5] [--start <s>]` | *(Enabled with `--features preview`, installed on `PATH`)* Native pure-CPU Win32 live preview window with scrubber, speed control, theme cycling, PNG capture, and automatic YAML/SRT/Whisper-JSON hot-reload. |
| `ink_engine contact-sheet <file> --times 0.5,1.5,2.5,3.5 --out qa.png [--theme <t>] [--audio <vo>] [--bgm <bgm>] [--srt <subs.srt>] [--srt-style <s>] [--srt-scale <f>] [--srt-y <f>] [--srt-words <json>] [--srt-highlight <col>] [--font-bn <path>]` | Fast PNG contact sheet (2×2 for ≤4 timestamps, 3×2 for 5–6 timestamps, `~0.3–1.2s`), with optional audio-reactive & lip-sync preview via `--audio`/`--bgm`. |
| `ink_engine theme-sheet <file> --time 2.0 --out themes.png [--srt <subs.srt>] [--srt-style <s>] [--srt-scale <f>] [--srt-y <f>] [--srt-words <json>] [--srt-highlight <col>] [--font-bn <path>]` | Identical timestamp across themes (including `manga_bw`) in a grid PNG. |
| `ink_engine frame <file> --time 1.8 --out frame.png [--theme <t>] [--audio <vo>] [--bgm <bgm>] [--srt <subs.srt>] [--srt-style <s>] [--srt-scale <f>] [--srt-y <f>] [--srt-words <json>] [--srt-highlight <col>] [--font-bn <path>]` | Single full-resolution PNG frame (supports `--audio`/`--bgm` envelopes). |
| `ink_engine render <file> --out out.mp4 [--theme <t>] [--start 0] [--end 5] [--audio track.wav] [--bgm music.wav] [--bgm-gain <dB>] [--bgm-duck-db <dB>] [--bgm-fade-out <s>] [--auto-sfx] [--sfx-gain <dB>] [--sfx-out <path.wav>] [--srt subs.srt] [--srt-style <s>] [--srt-scale <f>] [--srt-y <f>] [--srt-words <json>] [--srt-highlight <col>] [--font-bn path.ttf] [--threads N] [--progress-json path.json]` | Hardware `h264_qsv` MP4 render with AAC audio mux (`-c:a aac -b:a 192k`), pure-Rust 3-track VO+BGM+SFX sidechain ducking mixer (`--bgm`, `--bgm-gain` default `-16 dB`, `--bgm-duck-db` default `-10 dB`, `--bgm-fade-out` default `1.5s`), procedural Auto-Foley (`--auto-sfx`), audio-reactive `audio_bindings`, auto lip-sync, Bangla/English `.srt` burn-in, and live JSON progress telemetry. |
| `ink_engine demo --out-dir demos` | Write the built-in 4-second `demo_anime.json`. |

**Accepted `--theme` values:** `engraving`, `blueprint`, `tinted-engraving` (`tinted_engraving`), `kurzgesagt-vector` (`kurzgesagt_vector`), `manga-bw` (`manga_bw`).

**`--auto-sfx` & 3-Track Mix Notes:**
- Synthesizes deterministic 44.1 kHz stereo 16-bit PCM Foley from the compiled `Scene` timeline: footsteps, flash-step whoosh, slash/clash metallic FM ring, modal glass shatter + shard floor tinkles, organic rupture/lysis pop + micro-bubbles, land slam sub-thud, neuron impulse snap, receptor ion chime / block thud, DNA unzip sweep, HUD micro-foley, **plus Step 9.3 anime/manhwa Foley** (`AnimeImpactDrop` sub-bass drop + snap on `impact_frame`/`impact_burst`, `ElementalSlash` water/fire/lightning/shadow bursts, `ThunderCrack` branching crack + low roll on `lightning`, `StormWindBed` stereo howling bed on `storm_clouds`/`rain`, `PanelSnap` crisp comic pop on `panel`/`sfx_text`, and `MorphShimmer` harmonic swell on animated `vector_path` / `attractor_swarm`).
- Default `--sfx-gain`: **`-4.0 dB`** when used solo, **`-14.0 dB`** when combined with `--audio <vo_file>` or `--bgm <music>`.
- When `--bgm` is supplied, `ink_engine` runs a pure-Rust deterministic 3-track stereo mixer: loops BGM with a `1.0s` equal-power crossfade, applies a cosine fade-out (`--bgm-fade-out`, default `1.5s`), ducks BGM by `--bgm-duck-db` (`-10.0 dB`) whenever VO RMS exceeds speech threshold (attack `~60 ms`, release `~350 ms`), and soft-limits output cleanly below `-0.4 dBFS` (zero clipping).
- Temporary `.autosfx_tmp.wav` / `.mix_tmp.wav` files are removed automatically unless `--sfx-out <path.wav>` is supplied.

**`ink_engine preview` controls:** `Space` play/pause · `←`/`→` step ±1 frame (`Shift` ±10) · `Home`/`0` start · `End` last frame · `[`/`]` speed (`0.25x`–`2.0x`) · `T` cycle all 5 themes · `R` reload · `H` toggle HUD · `S` save clean PNG · click/drag bottom bar to scrub · `Esc`/`Q` quit. Saves to the scene or `.srt` file hot-reload automatically (~300 ms); invalid YAML shows a red top banner without closing the window.

---

## 3. Recommended Production Workflow

1. **Author** a Beat-Sheet `.yaml` (preferred for AI direction) using named anchors, `aspect` preset, and semantic verbs — see Section 4.
2. **Validate / Compile:** `ink_engine compile my_scene.yaml --out my_scene.json`
3. **Visual QA:** Render a contact sheet covering key action/break/subtitle beats:
   ```powershell
   ink_engine contact-sheet my_scene.yaml --times 0.6,1.8,2.8,4.0 --srt my_subs.srt --out qa.png
   ```
   Verify framing, chest-level `follow(@actor)`, zero foot slip, Bangla conjuncts/vowel signs (zero tofu boxes), narrow-canvas HUD spacing, fracture/lysis timing, and character facing.
4. **Render final MP4 (with optional procedural Foley):**
   ```powershell
   ink_engine render my_scene.yaml --auto-sfx --audio my_audio.wav --srt my_subs.srt --out final.mp4
   ```
   *(Omit `--audio` for solo `--auto-sfx`; add `--sfx-out sfx.wav` to inspect raw Foley.)*
5. **Verify output streams** with `ffprobe` / `ffmpeg -af volumedetect` when audio is muxed (confirm H.264 video + AAC 44.1 kHz stereo audio + matching duration + no clipping).

---

## 4. Authoring Beat-Sheet DSL (`.yaml` / `.yml` / `.json`)

### Top-Level Fields
- `version`: optional `2` (enables v2 defaults such as `spawn_bio` auto-setting `t_in = beat.start_s`; omit or `1` for 100% v1.1 compat)
- `title`: string (required)
- `camera_tracks`: optional `{ target?, zoom?, shake? }` continuous keyframe tracks overriding camera beats
- `postfx`: optional `{ bloom: { enabled, threshold, soft_knee, intensity, radius, mode: screen|add, intensity_track? }, chromatic_aberration, zoom_blur, zoom_blur_focal, lens_flare, lens_flare_anchor?, lens_flare_color?, vignette, film_grain, color_grade: { preset: none|teal_orange|cold_storm|sepia_flashback|cyber_neon, lift, gamma, gain, saturation, contrast, temperature, tint }, dof: { enabled, max_blur_px }, bloom_intensity_track?, chromatic_aberration_track?, zoom_blur_track?, lens_flare_track?, vignette_track?, film_grain_track? }`
- `lighting`: optional `{ enabled, light_angle_deg, ambient_color, ambient_strength, rim_color, rim_width, rim_intensity, cel_shadow_color, cel_shadow_offset, cel_shadow_opacity, god_rays?: { enabled, origin, color, intensity, ray_count, spread_deg, angle_deg, length, drift_speed, seed, dust_motes } }` (2D cel shadow band + emissive silhouette rim-glow + volumetric shafts)
- `theme`: `kurzgesagt_vector` (default) | `tinted_engraving` | `engraving` | `blueprint` | `manga_bw`
- `aspect`: optional `landscape` (aliases `"16:9"`, `"16x9"`, `"widescreen"` → `1920×1080`, `ground_y: 840`) | `shorts` (aliases `"9:16"`, `"9x16"`, `"portrait"`, `"reels"` → `1080×1920`, `ground_y: 1380`) | `square` (aliases `"1:1"`, `"1x1"` → `1080×1080`, `ground_y: 840`)
- `width`, `height`, `ground_y`: optional overrides (default from `aspect`, defaulting to `landscape`)
- `fps`: `30` (default, `1..=120`)
- `parallax`: `true` (default; set `false` for flat backdrop)
- `depth_preset`: `auto` (default) | `industrial` | `microscopic` | `blueprint_cad` | `none`
  - When `auto`: infers `microscopic` if any bio agents / `vessel` / `tissue_layer` / `neuron` / `synapse_receptor` / `dna_helix` exist, `blueprint_cad` in `blueprint` theme, else `industrial`.
- `environment`: list of tagged props (`kind`):
  - **General 2D / Sprites & Vectors:** `sprite` (`src` relative to YAML dir or `mem://` key, `at`, `size?`, `pivot`, `flip_x`, `flip_y`, `rot_deg`, `tint?`, `tint_amount`, `shadow?`, `ken_burns?`, `filter_quality`: `nearest|bilinear|bicubic`, plus all `LayerMeta` fields), `vector_path` (`d` full SVG 1.1 path, `at`, `scale`, `rot_deg`, `fill?` solid/`linear_gradient`/`radial_gradient`, `stroke?` with `dash`/`nib`: `g_pen|maru_pen|brush_ink|dry_brush`, `screentone?` (`halftone_dot|gradient_tone|cross_hatch|sand_noise_tone`), `clip_to?`, `fill_rule`: `winding|even_odd`, `trim_start?`/`trim_end?`, `pen_tip_color?`, `morph_to?`/`morph_t?`), `svg_asset` (`src` relative `.svg`, `at`, `scale`, `rot_deg` — animates `#id` groups as `"<id>.<group_id>"`), `speech_bubble` (`variant`: `speech|shout_spiky|thought_cloud|whisper_dashed|narrator_box`, `at`, `size?`, `text`, `tail_to?` with live `@entity` tracking, `style_color?`, `bg_color?`, `font_size`), `sfx_text` (kinetic 3-layer ink arc-warped onomatopoeia with gradient fill, shake, slam-in pop, Bangla & CJK `--font-cjk`), `action_backdrop` (`style`: `shuchusen|kokasen|beta_flash|split_tone_shock`, live `@entity` `center` tracking, `inner_radius`, `line_count`, `thickness`, `density_jitter`, `boil_fps`, `angle_deg`, `speed`, `spike_count`, `color`, `bg_color`, `divider_width`)
  - **Particles & Chaos Attractors:** `particle_emitter` (`at`, `shape`: `point|line|circle|rect|path`, `motion`: `burst|fountain|curl_drift|rain|vortex`, `draw_shape`: `soft_dot|sharp_circle|streak|petal|diamond|spark|custom_sprite`, `count` `1..=10000`, `lifetime`, `size`, `color_stops`, `color_ramp`, `seed`), `attractor_swarm` (`at`, `attractor`: `lorenz|aizawa|thomas|rossler|double_pendulum`, `count` `1..=5000`, `epsilon`, `trail_len` `<=240`, `line_width`, `color_ramp`: `rainbow_spectrum|thermal|cyber_neon|custom_stops`, `custom_stops`, `yaw_deg`, `yaw_deg_per_s`, `pitch_deg`, `fov_deg`, `scale`, `time_scale`, `prewarm_s`)
  - **Anime Weather VFX:** `storm_clouds` (`storminess`, `wind_speed`, `coverage`, `sky_height`, `layers` `1..=6`, `seed`; supports `animate` `prop: storminess`), `lightning` (`from`, `to`, `color`, `strike_at[]`, `flash_frames`, `duration`, `branch_depth`, `jaggedness`, `width`, `ambient_flash`, `seed`), `rain` (`intensity`, `angle_deg`, `ground_y?`, `color`, `splash_ripples`, `seed`), `sakura` (`style`: `sakura|snow|embers`, `count` `1..=2000`, `wind_x`, `fall_speed`, `size`, `color`, `secondary_color?`, `dof_foreground`, `seed`), plus convenience aliases `snow` and `embers`
  - **Bio / Neuro / Pharma / Genetics:** `vessel`, `tissue_layer`, `cutaway_lens`, `neuron`, `synapse_receptor` (`mode: agonist | antagonist`), `dna_helix`
  - **Mechanical / Breakable:** `pipe`, `chamber`, `glass_bottle`, `membrane_orb`
  - **HUD Widgets:** `waveform` (`spikes: Vec<f32>` + legacy `spike_at`; auto-collects `slash`, `clash`, `shatter_prop`, `lyse`, `fire_impulse`, `dock_ligand`), `bracket`
- `cast`: optional list of upfront entities (`type: actor` or `type: bio`).
- `beats`: list of timed/sequential story beats (`label?`, `at?`, `duration`, `camera?`, `caption?`, `callout?`, `verbs` — alias `actions`).
- `scenes`: optional multi-scene shots (`id`, `duration?`, `theme?`, `ground_y?`, `parallax?`, `depth_preset?`, `transition_in`, `camera_tracks?`, `postfx?`, `environment`, `cast`, `beats`). Transitions: `hard_cut` (default), `crossfade`, `flash_white`, `flash_black`, `whip_pan` (`dir`), `iris_wipe` (`center`), `diagonal_slash_wipe` (`angle_deg`, `edge_color`), `zoom_through` (`focal`). Global `.srt` subtitles stay continuous across cuts and transitions.

### Named Anchors & Offsets (`AnchorRef`)
Any position field accepts `[x, y]`, `"anchor_name"`, `"anchor_name + [dx, dy]"`, `"anchor_name - [dx, dy]"`, `"@entity_id"`, `"@entity_id + [dx, dy]"`, or `{ anchor: "@id", offset: [dx, dy] }`.

- **Stage anchors:** `center`, `stage_left`, `stage_right`, `top_banner`, `ground_left`, `ground_center`, `ground_right`, `hud_top_left`, `hud_top_right`, `hud_bottom_right`
  - On `1920×1080`, returns exact v1.0.0 pixel coordinates.
  - On narrow widths (`w ≤ 1200`, e.g. `9:16` and `1:1`), applies `52 px` side margins and automatically clamps/stacks `CalloutBox` vs `Waveform` to prevent overlap.
- **Bio anchors:** `vessel_top`, `vessel_left`, `vessel_right`, `tissue_bottom`, `breach_site` (tracks `tissue_layer.breach_x`), `lens_center`, `lens_left`, `lens_right` (track `cutaway_lens`)
- **Dynamic entity tracking:** `@<id>` resolves to the entity's live position at the start of the current beat.

- **Camera Directives:**
  - Presets (case-insensitive, `-`/space normalized to `_`): `wide` (`0.90x`, `1.0s`), `push_in` (`1.18x`, `1.0s`), `impact_shake` (`1.12x`, FBM trauma shake `16.0`, `0.3s`), `follow(@entity_id)` (`1.14x`, smart chest/shoulder framing for actors with floor clamped to lower ~18–22% of frame).
  - Structured: `{ mode?, target?, zoom?, shake?, easing?, transition?, fov_deg?, cam_z?, tilt_deg?, focus_z?, aperture?, path?, dolly_zoom? }` (`mode: dolly_zoom` warps background while locking `focus_z` width; `LayerMeta.z` sets per-layer depth; `fov_deg: 0` preserves orthographic v1.1 compat).
  - `CalloutBox` and `Waveform` stay pinned in screen space during camera zooms; `CalloutBox` animates a crisp `0.18s` ease-out wipe-in and `0.45s` post-break fade with frozen leader when tracking a broken `target_id`.

### Action, Bio, Neuro/DNA & v2 Layer/Keyframe Verbs
- **v2 Layer Lifecycle & Keyframes (accepted on every `environment[]`, `cast[]`, `enter`, `spawn_bio`):**
  - `LayerMeta` fields: `t_in?`, `t_out?`, `fade_in`, `fade_out`, `z_index` (default `0`, higher draws on top), `opacity` (`0..=1`), `blend_mode` (`normal` | `add` | `screen` | `multiply` | `overlay` | `soft_light` | `darken` | `lighten`), `emissive` (`0..=2`), `stepped_fps?` (`0<fps<=120`, on-2s=`12` / on-3s=`8`; actor `slash` peak boosts to `>=24` fps on-1s while camera/particles/rain/bloom/subtitles stay smooth!), `keyframes: { pos?, scale?, rot_deg?, opacity?, emissive? }`.
  - Curves (`CurveKind`): `linear`, `ease_in`, `ease_out`, `ease_in_out`, `overshoot`, `hold`, `{ cubic_bezier: { x1, y1, x2, y2 } }`, `{ spring: { stiffness, damping } }`.
  - Verbs: `show { target, fade? }`, `hide { target, fade? }`, `fade { target, to, from?, curve? }`, `animate { target, prop: pos|scale|rot_deg|opacity|emissive|tint_amount|bloom_intensity|chromatic_aberration|zoom|shake|fov_deg|cam_z|tilt_deg|focus_z|aperture|trim_start|trim_end|morph_t|storminess, to, from?, curve? }`, `draw_on { target, from?, to?, curve? }`, `morph { target, to_d, from?, to?, curve? }` (`target: "camera"` supports `pos`/`zoom`/`shake`/`fov_deg`/`cam_z`/`tilt_deg`/`focus_z`/`aperture`; `target: "postfx"` supports `bloom_intensity`/`chromatic_aberration`; `storminess` targets `storm_clouds`).
- **Sakuga Anime VFX (v2.5a — Step 7):**
  - `slash` / `clash` optional fields: `element` (`none` | `water` | `fire` | `lightning` | `shadow`), `smear_echoes` (`0..=6`), `trail_dt` (`0.0..=0.5`), `impact_style` (`bw_invert` | `spot_color_flash` | `halftone_blast` | `ink_splatter`), `spot_color` (`"#RRGGBB"`).
  - `impact_burst` (`environment[]` node or verb): `{ id?, at, style: yutapon_cubes|kanada_smoke|both, force (0.1..=5.0), count (1..=80), seed, ground_y? }` — tumbling 3D cel-shaded debris cubes, union-silhouette 2-tone cel smoke puffs, and radial ground craters.
  - `impact_frame` verb (or `impact_style` + `spot_color` on `slash` / `clash` / `shatter_prop` / `lyse`): `{ style, frames (1..=6), spot_color?, alternating_polarity (true), ca_decay_frames (2), center?, seed? }`.
- **Manhwa Panels, Cutout Bone Rigs & Facial Lip-Sync (v2.5 — Steps 8.1–8.4):**
  - `panel` (`environment[]`): `{ id, polygon: [[x,y],...], border_width (10), border_color, gutter_color?, bg_color?, screentone?, clip_children[], popout_children[], scroll_offset?, shatter_at?, shatter_force (1.25), seed }` — 3-pass masked interior + inked border + unclipped pop-out across gutters + Voronoi shatter (`shatter_panel { target, force? }` or `shatter_prop`). Camera mode `webtoon_scroll { from_y, to_y, curve? }`.
  - `bone_rig` (`environment[]`): `{ id, at, scale, rot_deg, bones[], ik_constraints[], attachments[], verlet_chains[], face_rig? }` — DFS cycle-checked FK + 2-bone IK, swappable PNG/SVG attachments, optional `mesh { cols, rows, influence_bones?, wind_amp, wind_freq, breathe_amp, breathe_hz, pin_top, seed }` triangle deformation, fixed-step `60 Hz` pre-baked `verlet_chains` with emissive bloom rims, and optional `face_rig { bone_id, local_offset, scale, auto_blink, lip_sync, default_eyes, default_brows, default_mouth, eye_color, glint_color, seed }` with automatic `2.4–5.2s` blinks and stepped-FPS causal-hysteresis VO lip-sync (`closed`/`small_o`/`mid_open`/`wide_a`/`grit`). Verbs: `pose_bone { rig, bone, rot_deg?, pos?, scale?, curve? }`, `swap_attachment { rig, attachment, visible }`, `ik_target { rig, constraint, to, curve? }`, `expression { target, eyes?, brows?, mouth?, eye_glint? }`.
- **Audio-Reactive Bindings (v2.5 — Step 9.2):**
  - Top-level or per-shot `audio_bindings: [{ source: vo|bgm, band: rms|low|mid|high, target: "<id>|camera|postfx", prop: scale|opacity|emissive|camera_zoom|camera_shake|bloom_intensity|storminess, min, max, smooth_ms }]` — driven deterministically by causal SVF 3-band + Hann RMS envelopes from `--audio` / `--bgm`.
- **Anime / Mechanical:** `enter` (`gait?`), `dash_to` (`gait?`), `slash`, `clash`, `block`, `knockback`, `shatter_prop`
  - `gait`: `auto` (default: `walk <180 px/s`, `run 180..=520 px/s`, `flash_step >520 px/s`) | `walk` | `run` | `flash_step`
- **Bio / Immunology:** `spawn_bio`, `flow_vessel` *(alias `flow_along`)*, `crawl_to`, `bind`, `degranulate`, `engulf`, `divide`, `lyse`
- **Neuro / Pharmacology / Genetics:**
  - `fire_impulse`: `{ target: "<neuron_id>", duration? }`
  - `dock_ligand`: `{ target: "<receptor_id>", mode?: agonist|antagonist, open_duration? }`
  - `unzip_dna`: `{ target: "<dna_id>", duration? }`

### Character Styles & Accent Colors
- `style`: `minimal_ink` | `kurzgesagt` | `stylized_ink`
- `headgear`: `none` | `visor` | `hood` | `helm`
- `accent`: `primary` | `cyan` | `amber` | `crimson`

### Beat Timing Rule
- Avoid overlapping actions on the same actor — each actor's timeline must be strictly non-overlapping (`next.t_start >= prev.t_end`) and within `duration` (`BUG-07` validator enforces this).
- Working examples:
  - **v3.0 Flagships:**
    - `9:16` 500-Dot Lorenz Chaos + Storm + Karaoke: [01_butterfly_chaos_9x16.yaml](file:///d:/work/ink%20engine/ink_engine/showcase/v2_flagships/01_butterfly_chaos_9x16.yaml)
    - `16:9` Sakuga Elemental Duel (Yutapon / Kanada / Kurokoma): [02_sakuga_duel_16x9.yaml](file:///d:/work/ink%20engine/ink_engine/showcase/v2_flagships/02_sakuga_duel_16x9.yaml)
    - `9:16` Manhwa Chapter (`manga_bw`, Pop-Out Rig, Verlet, Shatter): [03_manhwa_chapter_9x16.yaml](file:///d:/work/ink%20engine/ink_engine/showcase/v2_flagships/03_manhwa_chapter_9x16.yaml)
    - `1:1` Science / Neuro Explainer (Morph, Audio-Reactive, Ducking): [04_science_neuro_1x1.yaml](file:///d:/work/ink%20engine/ink_engine/showcase/v2_flagships/04_science_neuro_1x1.yaml)
  - `9:16` Shorts Neuro/Receptor/DNA: [scene_v1_1_part3_shorts_neuro.yaml](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part3_demo/scene_v1_1_part3_shorts_neuro.yaml)
  - `1:1` Square Pharma: [scene_v1_1_part3_square_pharma.yaml](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part3_demo/scene_v1_1_part3_square_pharma.yaml)
  - `16:9` 4-Theme Kit: [scene_v1_1_part3_themes_kit.yaml](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part3_demo/scene_v1_1_part3_themes_kit.yaml)
  - 2.5D Parallax + Auto-SFX: [scene_v1_1_part2_qa.yaml](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part2_demo/scene_v1_1_part2_qa.yaml)
  - IK Locomotion + Noise: [scene_v1_1_part1_qa.yaml](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part1_demo/scene_v1_1_part1_qa.yaml)
  - v1.0.0 Classics: [dsl_bio_explainer.yaml](file:///d:/work/ink%20engine/ink_engine/showcase/part_7_demo/dsl_bio_explainer.yaml) · [dsl_anime_clash.yaml](file:///d:/work/ink%20engine/ink_engine/showcase/part_7_demo/dsl_anime_clash.yaml)

---

## 5. Subtitles & Bangla Typography

- Pass UTF-8 `.srt` via `--srt <file.srt>` (supports BOM, `\r\n`, `.` or `,` ms separators, simple HTML tag stripping, multi-line cues).
- **Subtitle Styles & Flags (v2 Step 2.1 + 2.2):**
  - `--srt-style <pill|bold_outline|karaoke|minimal>` (default `pill`; accepts `bold-outline` alias).
  - `--srt-scale <f32>` (default `1.0`, must be finite and `> 0.0`).
  - `--srt-y <f32>` (optional normalized vertical anchor `0.0..=1.0`; defaults to `0.82` on `9:16` portrait, `1022/1080` on landscape/square).
  - `--srt-words <words.json>` (optional Whisper / faster-whisper word-timing JSON, nested `{ "segments": [{ "words": [...] }] }` or flat `[{ "word", "start", "end" }]`). Without it, `karaoke` auto-computes punctuation-weighted word timings from the `.srt` cue span.
  - `--srt-highlight <color>` (optional `#RRGGBB`, `#RRGGBBAA`, or named color like `gold`, `cyan`, `amber`, `crimson`, `lime`; default `#FFD166`).
- **Responsive Mobile Shorts Sizing:** Portrait `9:16` uses **`52.0 * s * srt_scale`** (1 line) / **`46.0 * s * srt_scale`** (2+ lines), while `16:9` / `1:1` uses `40.0` / `36.0 * s * srt_scale` (`s = min(w, h) / 1080`). `minimal` uses `0.88×` base size.
- `bold_outline` and `karaoke` render multi-pass circular outlines (`0.14 * font_px`) + drop shadow for **both** Latin (`fontdue`) and Bangla (`rustybuzz` shaped glyph clusters) identically, with `karaoke` popping the active word `1.0 → 1.12×` over `0.09s`.
- Mixed Bangla (`U+0980..=U+09FF`) + English strings are split into script runs: Latin renders in `Segoe UI Bold`, Bangla shapes via `rustybuzz` (`BENGALI` script, `LeftToRight`) using `kalpurush.ttf` (with fallbacks to `Shonarb.ttf`, `Shonar.ttf`, `vrindab.ttf`, `vrinda.ttf`, `NirmalaB.ttf`, `Nirmala.ttf`, `Nirmala.ttc`), or `--font-bn <path.ttf>`.
- Long lines wrap cleanly on whitespace inside safe margins (`55 * s` each side) at each line's rendered scale (`0.94×` for line 2+).

---

## 6. Quick Diagnostics Checklist

- **Compile error about unknown `@entity`?** Check spelling or ensure the entity was declared in `cast:`, `environment:`, or spawned in an earlier beat (`enter` / `spawn_bio`).
- **Actor action overlap error?** Give each actor at most one movement/combat verb per beat, or use explicit non-overlapping `at`/`duration` values.
- **`h264_qsv` error?** Verify FFmpeg is on `PATH` and Intel Quick Sync isn't locked; remember `libx264` fallback is intentionally disabled.
- **Bangla tofu boxes?** Verify `C:\Windows\Fonts\kalpurush.ttf` exists or pass `--font-bn`.
- **Single-frame debugging:** Use `ink_engine frame <file> --time <sec> --out debug.png` to inspect exact timing in `< 0.5s`.
- **Windows sandbox note:** If `cargo` fails with `os error 183` on `.rustup`, run the MSVC build command with `BypassSandbox: true`.
