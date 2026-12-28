# `NEXT_UPDATE_V2.md` — `ink_engine` Master Roadmap ("The Limit of 2D")

> **Project Root:** `d:\work\ink engine\ink_engine`  
> **Baseline Version:** `ink_engine v1.1.0` (Rust 2021, pure-CPU `tiny-skia 0.12`, `fontdue 0.9`, `rustybuzz 0.20`, `rayon 1`, `clap 4`, `serde`, `serde_json`, `serde_yaml`)  
> **Target Arc:** `v1.1.0` → **`v2.0`** (Universal 2D Core) → **`v2.2`** (Mangaka Ink, Lighting & Particles) → **`v2.5`** (Sakuga, Manhwa & Pro Audio) → **`v3.0`** (Open-Source + WebAssembly Live Playground)

---

## 1. Vision — Pushing Pure-CPU 2D to the Limit

`ink_engine v1.1.0` proved that pure-CPU Rust piped into hardware `h264_qsv` can render faster than real-time on an Intel i5 laptop with zero GPU rendering dependencies. However, v1.1's visuals are limited by **hardcoded domain kits** (anime stick-fighters, bio/neuro/DNA schematics, lab pipes/bottles), a **single permanent stage**, and **small fixed mobile subtitles**.

**`v2.0` → `v3.0` transforms `ink_engine` from a niche explainer script into a general-purpose, open-source 2D filmmaking engine** capable of anything 2D vector, cutout, ink, and shader-like CPU compositing can express:

- **3Blue1Brown / Kurzgesagt Science & Math:** True 500–5,000-particle Lorenz butterfly chaos swarms, glowing rainbow motion trails, animated stroke draw-on, path morphing, arbitrary SVG assets, and multi-scene cuts.
- **Japanese Sakuga Anime:** Variable-width G-Pen ink curves, stepped on-2s/on-3s character timing (12/8 fps on a smooth 30/60 fps camera), curved smear frames, elemental blade ribbons, 3D-projected Yutapon debris cubes, Kanada 2-tone cel smoke, and Kurokoma B&W impact frames.
- **Korean Manhwa / Webtoon Motion Comics:** Slanted dynamic panel borders with **foreground pop-out**, real 60/85 LPI halftone screentones, radial *shūchūsen* focus lines, vertical webtoon-scroll cameras, comic speech/shout bubbles, tilted warped onomatopoeia (English / Japanese / Korean / Bangla), and *Live2D-lite* 2D triangle-mesh cutout rigging with audio-driven lip-sync.
- **GitHub + Live Browser Playground (`v3.0`):** Because the core stays 100% pure-CPU Rust with zero OpenGL/wgpu dependencies, the exact same engine compiles to **WebAssembly (`wasm32-unknown-unknown`)** — zero backend servers required. Visitors edit YAML live, watch real-time `<canvas>` playback, and export PNG/WebM directly in the browser.

### Approved Performance Trade-Off (Quality First)
- **Light / Explainer / Manhwa scenes:** target `20–50 fps` render speed on ZBook i5 (8 `rayon` threads).
- **Heavy Sakuga / Multi-Pass Bloom / Z-DOF / 5,000-Particle / Mesh-Deform shots:** **`5–15 fps` is explicitly acceptable.** Quality and visual authenticity override raw speed when heavy FX are enabled; simple scenes must keep v1.1 speed with zero regression when v2 FX are disabled.
- **Memory Discipline:** Target `≤ 512 MB` peak RAM at `1080×1920` / `1920×1080` even with bloom, DOF, and cached sprites enabled.

---

## 2. Global Invariants & Agent Execution Protocol

Every AI coding agent implementing **any** sub-step below MUST follow these invariants without exception:

### Hard Technical Invariants
1. **Pure-CPU Deterministic Rust Core:**
   - Never add `wgpu`, OpenGL, Vulkan, SDL, or external GUI crates to the core engine. (Optional Win32 live preview in `src/preview.rs` stays strictly behind `--features preview`.)
   - All noise, particle state (or deterministic pre-bake), mesh deformation, lighting, post-FX, camera shake, IK, and audio envelopes MUST be pure deterministic functions of `(seed, t, scene)`.
   - Single-frame renders (`ink_engine frame`) and multi-threaded `rayon` renders (`ink_engine render`) MUST remain **byte-identical**.
2. **100% Backwards Compatibility:**
   - Every existing v1.0 / v1.1 YAML Beat-Sheet and Scene JSON must continue to parse, validate, and render identically. New fields MUST use `#[serde(default)]` and preserve existing defaults.
   - All **62 existing unit tests** in `ink_engine v1.1.0` must continue to pass alongside new tests added for each sub-step.
3. **Hardware `h264_qsv` Only (Native CLI):**
   - Never re-add `libx264` fallback to the native CLI renderer.
4. **Offline-First Crate Discipline:**
   - Current `Cargo.toml` dependencies: `tiny-skia = "0.12"`, `fontdue = "0.9"`, `serde = "1"`, `serde_json = "1"`, `clap = "4"`, `serde_yaml = "0.9"`, `rayon = "1"`, `rustybuzz = "0.20"`.
   - **`png` is already present in `Cargo.lock`** (transitive via `tiny-skia`) and `tiny_skia::Pixmap::decode_png` / `load_png` already works with **zero new crates**.
   - Prefer pure-Rust zero-dependency implementations (e.g., SVG `d` path parser, separable Gaussian blur, triangle rasterizer, Lorenz RK4 solver). Add a lightweight pure-Rust crate only where explicitly noted in a sub-step, and check offline availability first.
5. **Visual QA Gate (Mandatory):**
   - For every sub-step that changes rendered pixels, render a `contact-sheet`, `theme-sheet`, or `frame` PNG, open it with your image reader, and inspect it visually before marking the sub-step complete.
6. **Build & Compiler Hygiene:**
   - Keep `.cargo/config.toml` at `jobs = 4` (`target-cpu=haswell`).
   - Maintain **0 `rustc` warnings**.
   - Always double-quote paths containing `d:\work\ink engine`.
7. **Doc & Tracker Sync:**
   - At the end of every completed sub-step, mark `[x]` in the Master Progress Tracker below, and update `NEON_DSL_SPEC.md` and `AGENTS.md` if CLI flags or YAML DSL fields changed.

### Current Codebase Map (`d:\work\ink engine\ink_engine\src\`)
| Module | Responsibility |
| :--- | :--- |
| `main.rs` | CLI (`validate`, `compile`, `contact-sheet`, `theme-sheet`, `frame`, `render`, `demo`, `preview`), FFmpeg `h264_qsv` pipe, `--auto-sfx` muxing |
| `schema.rs` | Core scene data model (`AspectPreset`, `Theme`, `Easing`, `AccentColor`, `BioKind`, `BioAction`, `BioAgent`, `BreakMode`, `BreakEvent`, `DepthPreset`, `Scene`, `CameraBeat`, `SchematicNode`, `ActorStyle`, `Headgear`, `ActorSpec`, `ActionEvent`, `GaitMode`, `ActionKind`) |
| `dsl.rs` | Beat-Sheet YAML/JSON compiler → validated `Scene` JSON |
| `render.rs` | Frame orchestrator (`render_frame_into`, `render_frame_into_with_subtitles`, `render_frame_into_pixmap`, `render_frames`, `render_single_frame_with_subtitles`, `render_theme_sheet_with_subtitles`, `render_contact_sheet_with_subtitles`) |
| `backdrop.rs` | 4-theme backdrops + 2.5D parallax (`industrial`, `microscopic`, `blueprint_cad`) |
| `character.rs` | Actor rendering, 2-bone IK locomotion, scarf, blade |
| `bio.rs` | 8 `BioKind`s, `vessel`, `tissue_layer`, `cutaway_lens`, `neuron`, `synapse_receptor`, `dna_helix` |
| `brush.rs` | Variable-width Mangaka `g_pen`, `maru_pen`, `brush_ink`, and `dry_brush` ribbon rasterizer |
| `fracture.rs` | Voronoi glass shatter, lysis bubbles, shard floor bounces |
| `ink.rs` | `ThemeConfig`, palette & hatching primitives |
| `lighting.rs` | 2D directional cel shadows, glowing silhouette rim-light, and volumetric god-rays with drifting dust motes |
| `manhwa.rs` | Manga & manhwa comic speech bubbles (`speech`, `shout_spiky`, `thought_cloud`, `whisper_dashed`, `narrator_box`) with live `@entity` tail tracking |
| `noise.rs` | Deterministic hash/FBM/curl noise, trauma shake |
| `particles.rs` | 5,000-particle emitter engine & `f64` RK4 chaos attractor swarms (`Arc<ParticleBakeCache>`) |
| `physics.rs` | `TimelineClock`, easing, camera evaluation, action kinematics |
| `rig.rs` | Hierarchical 2D bone rig (cycle-checked FK + 2-bone IK), swappable PNG/vector attachments, LBS triangle mesh deform, fixed-step Verlet cloth/aura chains, facial expression rig & audio-driven lip-sync |
| `sakuga.rs` | Stepped timing helper consumer, smear crescents, elemental ribbons (`water`/`fire`/`lightning`/`shadow`), Yutapon 3D debris cubes, Kanada 2-tone cel smoke, craters & Kurokoma impact frames |
| `screentone.rs` | Manga screentones (`halftone_dot`, `gradient_tone`, `cross_hatch`, `sand_noise_tone`) and analog paper tooth for `Theme::MangaBw` |
| `subtitles.rs` | `.srt` parser, responsive wrapping, Bangla/English pill rendering |
| `svg_import.rs` | Pure-Rust zero-dependency multi-layer `.svg` importer (`<defs>` gradients, nested `<g>` transforms/styles, `#id` group targeting) |
| `text.rs` | `TextRenderer`, `fontdue` Latin + `rustybuzz` Bangla shaping |
| `timeline.rs` | Generic keyframe curves (`Linear`, `EaseIn/Out/InOut`, `Overshoot`, `Hold`, `CubicBezier`, `Spring`) & `TransformTrack` |
| `transition.rs` | Multi-scene transition compositors (`hard_cut`, `crossfade`, `flash_white`, `flash_black`, `whip_pan`, `iris_wipe`, `diagonal_slash_wipe`, `zoom_through`) |
| `vector.rs` | Pure-Rust SVG 1.1 path `d` parser, `Arc<VectorPathCache>`, multi-stop linear/radial gradients & `clip_to` rendering |
| `vfx.rs` | Slash arcs, sparks, dust puffs, speedlines, impact flash |
| `weather.rs` | Anime weather VFX (`storm_clouds`, branching emissive `lightning` + ambient flash, 3-plane `rain` + splash ripples, `sakura` / `snow` / `embers` 3D-tumbled drift with DOF bokeh) |
| `audio.rs` | Pure-Rust 44.1 kHz stereo procedural `--auto-sfx` Foley synthesizer (incl. anime/manhwa pack), 3-track VO+BGM+SFX sidechain ducking mixer & causal SVF audio-reactive envelopes |
| `preview.rs` | Optional Win32 live preview (`--features preview`) |

### Standard Verification Command (Windows MSVC, Offline)
```cmd
cmd /c 'call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && cd /d "d:\work\ink engine\ink_engine" && set CARGO_INCREMENTAL=0 && cargo test --release --offline && cargo build --release --offline && cargo build --release --features preview --offline'
```
*(If the sandbox raises `os error 183` on `.rustup`, rerun this exact build command with `BypassSandbox: true`.)*

### How to Invoke an Agent on Any Sub-Step
Copy-paste prompt template:
> *"Read `d:\work\ink engine\ink_engine\NEXT_UPDATE_V2.md`, verify all listed dependencies are checked off, and implement **Step X.Y** completely. Follow all Global Invariants, run unit tests + MSVC build with 0 warnings, perform the Visual Verification render and inspect the PNG, update the checkbox in `NEXT_UPDATE_V2.md`, and update `NEON_DSL_SPEC.md`/`AGENTS.md` if DSL/CLI changed."*

---

## 3. Master Progress Tracker

| Step | Sub-Step | Title | Release | Status | Depends On |
| :---: | :---: | :--- | :---: | :---: | :--- |
| **1** | **1.1** | Layer Lifecycle, Z-Order & Blend Modes | `v2.0` | `[x]` | — |
| | **1.2** | Generic Keyframe Animation Tracks | `v2.0` | `[x]` | 1.1 |
| | **1.3** | Multi-Scene Cuts & Transitions | `v2.0` | `[x]` | 1.1, 1.2 |
| | **1.4** | True 2.5D Perspective Camera Rig | `v2.0` | `[x]` | 1.2, 1.3 |
| **2** | **2.1** | Big Mobile Shorts Subtitles & Styles | `v2.0` | `[x]` | — |
| | **2.2** | Word-Level Karaoke Highlighting | `v2.0` | `[x]` | 2.1 |
| | **2.3** | Manga & Manhwa Speech Bubbles | `v2.0` | `[x]` | 1.1 |
| | **2.4** | Kinetic Floating Comic SFX Typography | `v2.0` | `[x]` | 1.1, 1.2 |
| **3** | **3.1** | Transparent RGBA PNG `sprite` Prop & Cache | `v2.0` | `[x]` | 1.1, 1.2 |
| | **3.2** | Arbitrary Vector Paths & Multi-Stop Gradients | `v2.0` | `[x]` | 1.1 |
| | **3.3** | Animated Stroke Draw-On & Path Morphing | `v2.0` | `[x]` | 1.2, 3.2 |
| | **3.4** | Multi-Layer SVG Asset Importer | `v2.0` | `[x]` | 3.2, 3.3 |
| **4** | **4.1** | Variable-Width G-Pen & Brush Rasterizer | `v2.2` | `[x]` | 3.2 |
| | **4.2** | Manga Screentones & Procedural Hatching | `v2.2` | `[x]` | 3.2 |
| | **4.3** | Dramatic Action Backdrops (*Shūchūsen* / Speedlines) | `v2.2` | `[x]` | 1.1, 4.1 |
| | **4.4** | 2D Cel Lighting, Rim-Glow & God-Rays | `v2.2` | `[x]` | 1.1, 3.1 |
| **5** | **5.1** | Multi-Pass Quarter-Res Bloom & Emissive Buffer | `v2.2` | `[x]` | 1.1 |
| | **5.2** | Chromatic Aberration, Zoom Blur, Flares & Grading | `v2.2` | `[x]` | 5.1 |
| | **5.3** | Z-Depth Camera Depth-of-Field (Rack Focus) | `v2.2` | `[x]` | 1.4, 5.1 |
| **6** | **6.1** | Deterministic 5,000-Particle Engine | `v2.2` | `[x]` | 1.1, 5.1 |
| | **6.2** | Math Attractors & Glowing Rainbow Ribbons (Lorenz) | `v2.2` | `[x]` | 6.1 |
| | **6.3** | Anime Weather VFX (Clouds, Lightning, Rain, Sakura) | `v2.2` | `[x]` | 6.1, 5.1 |
| **7** | **7.1** | Stepped On-2s / On-3s Clock & Pose-to-Pose Timing | `v2.5` | `[x]` | 1.2 |
| | **7.2** | Smear Frames & Elemental Blade Ribbons | `v2.5` | `[x]` | 4.1, 5.1, 7.1 |
| | **7.3** | Yutapon Debris Cubes & Kanada Cel Smoke | `v2.5` | `[x]` | 1.4, 4.4, 7.1 |
| | **7.4** | Kurokoma Impact Frame Engine | `v2.5` | `[x]` | 4.2, 4.3, 5.2 |
| **8** | **8.1** | Dynamic Manhwa Panels, Scroll & Pop-Out Layers | `v2.5` | `[x]` | 1.3, 3.1, 4.2 |
| | **8.2** | Hierarchical 2D Bone Rig (Vector + PNG Cutout) | `v2.5` | `[x]` | 3.1, 7.1 |
| | **8.3** | 2D Triangle Mesh Deform & Verlet Cloth/Aura Physics | `v2.5` | `[x]` | 8.2 |
| | **8.4** | Facial Expression Rig & Automatic Audio Lip-Sync | `v2.5` | `[x]` | 8.2, 9.2 |
| **9** | **9.1** | 3-Track Mix & Automatic BGM Sidechain Ducking | `v2.5` | `[x]` | — |
| | **9.2** | Audio-Reactive Animation Bindings | `v2.5` | `[x]` | 1.2, 9.1 |
| | **9.3** | Anime & Manhwa Procedural Foley Pack | `v2.5` | `[x]` | 6.3, 7.4, 8.1 |
| **10** | **10.1** | Workspace Split (`ink_engine_core` + `ink_engine_cli`) | `v3.0` | `[x]` | Steps 1–9 |
| | **10.2** | WebAssembly Target (`ink_engine_wasm`) | `v3.0` | `[x]` | 10.1 |
| | **10.3** | Browser Live Playground (`web/`) | `v3.0` | `[ ]` | 10.2 |
| | **10.4** | Open-Source Launch Kit & 4 Flagship Showcases | `v3.0` | `[ ]` | 10.3 |

---

## 4. Detailed Step-by-Step Engineering Specs

---

## Step 1 — Multi-Scene Director, Keyframe Tracks & 2.5D Camera (`v2.0`)

### Step 1.1 — Layer Lifecycle, Z-Order & Blend Modes
- **Goal:** Give every renderable entity (`SchematicNode`, `ActorSpec`, `BioAgent`) explicit lifetime windows, fade curves, stacking order, opacity, and compositing blend modes so scenes aren't permanently cluttered by every prop from frame 0.
- **Dependencies:** None (foundation for almost all v2 features).
- **Files to Modify:** `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - Add `#[serde(default)]` `LayerMeta` struct embedded via `#[serde(flatten)]` on `SchematicNode` entries (wrapper or field helper), `ActorSpec`, and `BioAgent`:
    ```rust
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum BlendMode2D {
        #[default]
        Normal,
        Add,
        Screen,
        Multiply,
        Overlay,
        SoftLight,
        Darken,
        Lighten,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct LayerMeta {
        #[serde(default)]
        pub t_in: Option<f32>,          // None = visible from 0.0
        #[serde(default)]
        pub t_out: Option<f32>,         // None = visible until scene end
        #[serde(default)]
        pub fade_in: f32,               // seconds, default 0.0
        #[serde(default)]
        pub fade_out: f32,              // seconds, default 0.0
        #[serde(default)]
        pub z_index: i32,               // default 0; higher draws on top
        #[serde(default = "default_one")]
        pub opacity: f32,               // 0.0..=1.0
        #[serde(default)]
        pub blend_mode: BlendMode2D,    // mapped to tiny_skia::BlendMode
        #[serde(default)]
        pub emissive: f32,              // 0.0..=2.0 (consumed by Step 5.1 bloom)
    }
    ```
  - Helper `LayerMeta::effective_alpha(&self, t: f32) -> f32` returns `0.0` outside `[t_in, t_out)` and applies smoothstep fade-in/out; skip rasterizing entities whose effective alpha `<= 1e-4`.
  - In `render_frame_into_pixmap`, collect draw items into a `Vec<DrawItem { z_index, stable_order, kind }>` and `sort_by_key(|d| (d.z_index, d.stable_order))`. Preserve exact v1.1 order when all `z_index == 0`.
  - When `blend_mode != Normal` or `effective_alpha < 0.999`, render the item into a reusable scratch `Pixmap` (thread-local or passed buffer to avoid per-frame allocations!) and blit onto the target with `tiny_skia::PixmapPaint { opacity, blend_mode, .. }`.
  - Add DSL verbs: `show { target, fade? }`, `hide { target, fade? }`, `fade { target, to, easing? }`.
  - Fix `spawn_bio` semantics (opt-in or auto via `t_in = beat.start_s` when `spawn_on_beat: true` so existing v1.1 scenes stay byte-identical; default `true` for newly authored `spawn_bio` in v2 scenes via top-level `version: 2` or per-verb `appear_at_beat`).
- **Beat-Sheet YAML Example:**
  ```yaml
  environment:
    - { kind: membrane_orb, id: sun, at: [540, 810], radius: 90, t_in: 0.0, t_out: 6.0, fade_out: 0.4, z_index: 5, blend_mode: screen, emissive: 0.8 }
  beats:
    - label: "REVEAL"
      duration: 2.0
      verbs:
        - { verb: show, target: hero, fade: 0.25 }
        - { verb: hide, target: sun, fade: 0.40 }
  ```
- **Unit Tests & Visual Verification:**
  - Tests: `effective_alpha` boundary tests (`t < t_in`, `t == t_in`, mid-fade, `t >= t_out`), `z_index` stable tie-breaking, `BlendMode2D` round-trip serde, scratch buffer reuse determinism.
  - Visual QA: render a 4-panel `contact-sheet` proving an orb fades in over an actor (`Normal`), switches to `Add` glow, drops to `z_index: -1` behind, and disappears cleanly after `t_out`.

### Step 1.2 — Generic Keyframe Animation Tracks
- **Goal:** Let *any* numeric, 2D position, angle, scale, or color property animate smoothly over time with custom easing curves, springs, or stepped holds.
- **Dependencies:** Step 1.1.
- **Files to Create / Modify:** `src/timeline.rs` *(new)*, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - Define generic track primitives in `src/timeline.rs`:
    ```rust
    #[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum CurveKind {
        Linear,
        EaseIn,
        EaseOut,
        EaseInOut,
        Overshoot,
        Hold,                                // stepped anime hold
        CubicBezier { x1: f32, y1: f32, x2: f32, y2: f32 },
        Spring { stiffness: f32, damping: f32 },
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Keyframe<T> {
        pub t: f32,
        pub value: T,
        #[serde(default)]
        pub curve: CurveKind,
    }

    #[derive(Debug, Clone, Default, Serialize, Deserialize)]
    pub struct Track<T> {
        #[serde(default)]
        pub keys: Vec<Keyframe<T>>,
    }
    ```
  - Implement `Interpolate` trait for `f32`, `[f32; 2]`, and `[f32; 4]` (premultiplied-safe RGBA or linear-sRGB lerp for vivid rainbow gradients without muddy mid-tones!).
  - Implement Newton-Raphson solver (8 iterations + binary clamp) for `CubicBezier` and closed-form damped harmonic oscillator for `Spring` so evaluation stays strictly stateless `O(log n)` in `t`.
  - Add `TransformTrack` (`pos: Track<[f32;2]>`, `scale: Track<[f32;2]>`, `rot_deg: Track<f32>`, `opacity: Track<f32>`) attached optionally to `LayerMeta` and `CameraBeat`.
  - DSL: support `animate:` verb `{ target, prop: pos|scale|rot_deg|opacity|emissive, to, from?, curve? }` and inline `keyframes:` map on any entity.
- **Beat-Sheet YAML Example:**
  ```yaml
  beats:
    - label: "PULSE"
      duration: 1.5
      verbs:
        - { verb: animate, target: logo, prop: scale, from: [0.2, 0.2], to: [1.0, 1.0], curve: overshoot }
        - { verb: animate, target: logo, prop: rot_deg, from: -12, to: 0, curve: { spring: { stiffness: 220, damping: 14 } } }
  ```
- **Unit Tests & Visual Verification:**
  - Tests: monotonic cubic-bezier endpoints & midpoints, damped spring convergence, `Hold` step continuity, sorted-key validation error on duplicate/unsorted timestamps, `Track` empty fallback.
  - Visual QA: render a 6-panel `contact-sheet` comparing `linear`, `ease_in_out`, `overshoot`, `spring`, and `hold` motion side-by-side.

### Step 1.3 — Multi-Scene Cuts & Transitions
- **Goal:** Enable genuine video editing with multiple independent scenes/shots inside one Beat-Sheet, joined by crisp anime & motion-graphics transitions.
- **Dependencies:** Step 1.1, Step 1.2.
- **Files to Create / Modify:** `src/transition.rs` *(new)*, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - Add optional `scenes: Vec<SceneShot>` to `Scene` (when empty, v1.1 single-scene mode runs untouched!). Each `SceneShot` owns its own `id`, `t_start`, `t_end`, `theme` override, `environment`, `actors`, `bio_agents`, `camera_beats`, `backdrop` preset, and `transition_in`.
  - Transition enum:
    ```rust
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(tag = "kind", rename_all = "snake_case")]
    pub enum TransitionSpec {
        HardCut,
        Crossfade { duration: f32 },
        FlashWhite { duration: f32 },
        FlashBlack { duration: f32 },
        WhipPan { duration: f32, dir: [f32; 2] },       // directional smear + horizontal blur
        IrisWipe { duration: f32, center: [f32; 2] },   // circular mask expand/close
        DiagonalSlashWipe { duration: f32, angle_deg: f32, edge_color: String },
        ZoomThrough { duration: f32, focal: [f32; 2] }, // zoom-in crossfade
    }
    ```
  - During a transition window `[shot_b.t_start - d/2, shot_b.t_start + d/2]`, `render_frame_into_pixmap` renders Shot A into buffer A, Shot B into buffer B, and calls `transition::composite(a, b, out, progress, &spec)`. Outside transition windows, only **one** shot renders (zero overhead!).
  - Scene validation verifies shots are ordered, non-overlapping (outside declared transition overlap), and unique-ID scoped per shot (`@shot_id.entity_id` optional).
- **Beat-Sheet YAML Example:**
  ```yaml
  scenes:
    - id: butterfly_intro
      duration: 6.0
      theme: kurzgesagt_vector
      environment: [...]
      beats: [...]
    - id: storm_cut
      duration: 8.0
      theme: tinted_engraving
      transition_in: { kind: diagonal_slash_wipe, duration: 0.35, angle_deg: -28, edge_color: "#38E8FF" }
      environment: [...]
      beats: [...]
  ```
- **Unit Tests & Visual Verification:**
  - Tests: composite boundary checks (`p=0.0` == Shot A, `p=1.0` == Shot B byte-identical), all 8 transition variants panic-free at `p ∈ {0, 0.25, 0.5, 0.75, 1}`, theme switch across cuts.
  - Visual QA: render a 6-panel `contact-sheet` spanning a `diagonal_slash_wipe`, `whip_pan`, and `iris_wipe` mid-transition, verifying clean edges and zero bleed.

### Step 1.4 — True 2.5D Perspective Camera Rig
- **Goal:** Upgrade the 2D pan/zoom camera to a true 2.5D multiplane camera supporting layer Z-depth, FOV perspective, Dutch tilt angles, dolly-zooms, and spline camera paths.
- **Dependencies:** Step 1.2, Step 1.3.
- **Files to Modify:** `src/schema.rs`, `src/physics.rs`, `src/backdrop.rs`, `src/render.rs`.
- **Technical Spec:**
  - Add `z: f32` (default `0.0`, positive = further away, negative = closer to lens) to `LayerMeta`.
  - Extend `CameraBeat` / evaluated `CameraState` with:
    - `fov_deg: f32` (default `0.0` = orthographic 2D for 100% v1.1 compat; `35.0..=75.0` enables perspective scaling `proj_scale = focal_len / (focal_len + z - cam_z).max(min_near)`).
    - `cam_z: f32` (default `0.0`).
    - `tilt_deg: f32` (Dutch angle rotation around screen center, default `0.0`).
    - `focus_z: f32` & `aperture: f32` (consumed by Step 5.3 Depth-of-Field!).
    - `path: Option<Track<[f32; 3]>>` (Catmull-Rom / cubic spline `[x, y, z]` fly-through).
  - Screen-pinned HUD (`CalloutBox`, `Waveform`, `subtitles`, `narrator_box`) always bypasses perspective & tilt.
  - Implement `dolly_zoom` camera preset helper (moves `cam_z` while inversely solving `fov_deg` so focal-plane subject stays constant screen width while background warps dramatically).
- **Beat-Sheet YAML Example:**
  ```yaml
  beats:
    - label: "DRAMATIC_TILT"
      duration: 2.0
      camera: { mode: push_in, zoom: 1.28, fov_deg: 50, tilt_deg: -7.5, cam_z: -120, shake: 12, transition: 0.45 }
  ```
- **Unit Tests & Visual Verification:**
  - Tests: `fov_deg == 0` matches v1.1 affine matrix exactly; near-plane clamp prevents divide-by-zero/inversion when `z <= cam_z - focal_len`; `dolly_zoom` keeps subject width within `±0.5px`.
  - Visual QA: render 3 parallax layers (`z = -180`, `0`, `+400`) under a pan + Dutch tilt (`-8°`) + `cam_z` push-in; verify crisp perspective separation and zero clipping.

---

## Step 2 — Viral Shorts Typography, Comic Bubbles & Kinetic SFX (`v2.0`)

### Step 2.1 — Big Mobile Shorts Subtitles & Styles
- **Goal:** Make vertical `9:16` subtitles bold, instantly readable on a phone screen, and customizable across 4 creator-ready styles without touching Bangla `rustybuzz` shaping.
- **Dependencies:** None (immediate high-impact win).
- **Files to Modify:** `src/subtitles.rs`, `src/text.rs`, `src/main.rs`, `src/preview.rs` (optional flag parity).
- **Technical Spec:**
  - Add CLI flags on `Render`, `Frame`, `ContactSheet`, `ThemeSheet` (and `Preview` if desired):
    - `--srt-scale <f32>` (default `1.0`).
    - `--srt-style <pill|bold_outline|karaoke|minimal>` (default `pill` for v1.1 compat).
    - `--srt-y <f32>` (optional normalized vertical anchor `0.0..=1.0`; overrides default `0.82` on `9:16`).
  - Raise portrait `9:16` base font size: when `height > width` and style != legacy override, use **`52.0 * s * srt_scale`** (1 line) / **`46.0 * s * srt_scale`** (2+ lines) — roughly 1.5–1.7× larger than v1.1's `30–34px`. Keep `16:9` at crisp `36–40px * srt_scale`.
  - Implement `bold_outline` style (viral TikTok/Shorts look): no pill box; render **multi-pass circular stroke outline** (8–12 offset stamps at `stroke_w = font_px * 0.14`, dark ink) + crisp offset drop shadow + bright foreground fill (`#FFFFFF` or theme accent).
  - Ensure `draw_text_stroked` in `src/text.rs` supports **both** Latin (`fontdue`) and Bangla (`rustybuzz` shaped glyph clusters) identically with zero tofu boxes.
- **CLI Example:**
  ```powershell
  ink_engine render scene.yaml --srt captions.srt --srt-style bold_outline --srt-scale 1.15 --out short.mp4
  ```
- **Unit Tests & Visual Verification:**
  - Tests: wrapping bounds at `srt_scale = 1.4` on `1080×1920`, CLI enum parsing for all 4 styles, Bangla + English mixed line width measurement.
  - Visual QA: render a 4-panel `contact-sheet` comparing `pill`, `bold_outline`, `minimal`, and `1.3x` Bangla+English text on `9:16`.

### Step 2.2 — Word-Level Karaoke Highlighting
- **Goal:** Highlight the actively spoken word inside mobile captions (color pop + slight scale bounce) automatically from `.srt` cues OR accurately from Whisper word-timestamp JSON.
- **Dependencies:** Step 2.1.
- **Files to Modify:** `src/subtitles.rs`, `src/main.rs`.
- **Technical Spec:**
  - Add `pub struct WordTiming { pub word: String, pub start_s: f32, pub end_s: f32 }` and optional `words: Vec<WordTiming>` on `SubtitleCue`.
  - Two ingestion modes:
    1. **Auto-timing (zero extra files):** distribute `[cue.start_s, cue.end_s]` across whitespace words weighted by character count + punctuation pause bonus (`,` = `+0.18s` equiv, `.!?` = `+0.30s`).
    2. **Exact Whisper JSON:** `--srt-words <words.json>` parsing standard Whisper/faster-whisper `{ "segments": [{ "words": [{ "word", "start", "end" }] }] }` or flat `[{ "word", "start", "end" }]`.
  - In `karaoke` style, render inactive words white/muted with bold dark outline, and the active word in `--srt-highlight` (default `#FFD166` gold or theme primary) scaled `1.0 → 1.12` over the first `0.09s` of its window.
- **Unit Tests & Visual Verification:**
  - Tests: Whisper JSON parse (nested & flat formats), punctuation-weighted auto-timing sums strictly to `cue.end_s - cue.start_s`, zero flicker between adjacent words.
  - Visual QA: render 4 frames `0.3s` apart across one sentence verifying smooth word-by-word highlight progression and crisp kerning.

### Step 2.3 — Manga & Manhwa Speech Bubbles
- **Goal:** Add authentic comic dialogue, shout, thought, whisper, and narrator caption boxes directly as `SchematicNode` props with dynamic tail tracking to speaking characters.
- **Dependencies:** Step 1.1.
- **Files to Create / Modify:** `src/manhwa.rs` *(new)*, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - Add `SchematicNode::SpeechBubble { id, at, size, text, variant, tail_to, style_color, bg_color, font_size, meta }`:
    ```rust
    pub enum BubbleVariant {
        Speech,         // smooth ellipse + curved Bezier tail toward tail_to
        ShoutSpiky,     // jagged radial spike polygon + bold outline
        ThoughtCloud,   // scalloped cloud lobes + 3 shrinking trailing circles
        WhisperDashed,  // dashed thin ink contour + softer opacity
        NarratorBox,    // sharp double-bordered manga caption rectangle
    }
    ```
  - Auto-size bubble padding around wrapped mixed-script text (`Latin` / `Bangla` / `CJK` fallback notes).
  - Tail dynamically computes the tangent anchor on the bubble perimeter pointing to `tail_to` (`@entity_id` resolved per frame!).
  - Pop-in animation: `0.14s` overshoot scale from tail root (for `Speech`/`ShoutSpiky`) so bubbles feel alive.
- **Beat-Sheet YAML Example:**
  ```yaml
  environment:
    - kind: speech_bubble
      id: b1
      variant: shout_spiky
      at: [320, 420]
      text: "RUN! NOW!"
      tail_to: "@kuro"
      t_in: 1.2
      t_out: 3.0
  ```
- **Unit Tests & Visual Verification:**
  - Tests: tail perimeter intersection for all 4 quadrants, polygon closure validity for `ShoutSpiky` & `ThoughtCloud`.
  - Visual QA: render all 5 bubble variants in one `1080×1920` frame across `tinted_engraving` and `kurzgesagt_vector`.

### Step 2.4 — Kinetic Floating Comic SFX Typography
- **Goal:** Render explosive, tilted, arc-warped onomatopoeia (`CRACK!`, `WHOOSH!`, `ドゴォン`, `콰직!`, `ঠাশ!`) that shake, scale-pop, and vanish like real manga/manhwa action lettering.
- **Dependencies:** Step 1.1, Step 1.2.
- **Files to Modify:** `src/manhwa.rs`, `src/text.rs`, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - Add `SchematicNode::SfxText { id, at, text, font_size, tilt_deg, arc_bend, fill_color, outline_color, inner_outline_color, jitter, shake_amp, scale_pop, meta }`.
  - Render per-glyph along an optional quadratic baseline curve (`arc_bend`) with slight randomized angle/offset (`jitter` seeded deterministically!).
  - 3-layer ink stacking: outer dark/colored stroke (`font_px * 0.16`) → optional white/highlight inner rim (`font_px * 0.08`) → solid or vertical-gradient fill.
  - Default entry animation: `0.08s` slam-in (`scale 1.9 → 0.96 → 1.0`), high-frequency FBM decay tremor during `[t_in, t_in + 0.35s]`, crisp `0.15s` fade or scatter exit.
  - Support custom `--font-cjk <path>` (optional auto-detect `YuGothB.ttc`, `malgunbd.ttf`, `msgothic.ttc` on Windows) so Japanese/Korean SFX render cleanly without tofu boxes.
- **Beat-Sheet YAML Example:**
  ```yaml
  environment:
    - { kind: sfx_text, id: sfx1, at: [540, 920], text: "SHATTER!", font_size: 118, tilt_deg: -16, arc_bend: 0.25, fill_color: "#FFD166", outline_color: "#0D1020", inner_outline_color: "#FFFFFF", t_in: 2.3, t_out: 3.1, emissive: 0.5 }
  ```
- **Unit Tests & Visual Verification:**
  - Tests: baseline curve tangent math (`arc_bend == 0` == straight line), deterministic per-glyph jitter repeatability, font fallback behavior.
  - Visual QA: render 4 kinetic SFX callouts (`CRACK!`, `WHOOSH!`, Bangla `ঠাশ!`, slanted arc) over a battle frame and inspect edges & contrast.

---

## Step 3 — Universal 2D Visuals: Sprites, Vector Paths & SVG (`v2.0`)

### Step 3.1 — Transparent RGBA PNG `sprite` Prop & Cache
- **Goal:** Let users drop *any* illustrated transparent PNG (real butterfly, storm cloud, painted anime background, manhwa character layer, product photo) onto any scene with zero new crates.
- **Dependencies:** Step 1.1, Step 1.2.
- **Files to Create / Modify:** `src/assets.rs` *(new)*, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - Build `AssetCache` (`HashMap<String, Arc<Pixmap>>` plus raw-bytes registration hook for future WASM Step 10.2). Decode PNG via **`tiny_skia::Pixmap::decode_png`** (already in-tree, zero new deps!). Pre-load all scene asset paths once before `rayon` spawns threads so render workers share immutable `Arc<Pixmap>` with zero locks and zero disk I/O per frame.
  - Support relative paths resolved against the scene `.yaml` parent directory (plus explicit absolute paths). Add strict existence/format error reporting in `Scene::validate()`.
  - Add `SchematicNode::Sprite`:
    - `id`, `src` (file path or asset key), `at`, `size: Option<[f32; 2]>` (auto-preserves aspect if only one axis or omitted), `pivot: [f32; 2]` (default `[0.5, 0.5]`), `flip_x`, `flip_y`, `rot_deg`, `tint: Option<String>` (colorize/silhouette flash!), `tint_amount: f32`, `shadow: Option<DropShadow>`, `ken_burns: Option<KenBurns>`, `filter_quality: Nearest | Bilinear | Bicubic`, `meta: LayerMeta`.
  - Apply `TransformTrack` (Step 1.2) on top so sprites smoothly fly, breathe, pulse, flip, and flash white on impact.
- **Beat-Sheet YAML Example:**
  ```yaml
  environment:
    - { kind: sprite, id: butterfly, src: "assets/butterfly_glow.png", at: [540, 820], size: [640, 640], t_in: 0.0, t_out: 12.0, fade_in: 0.5, z_index: 2, emissive: 0.4 }
  ```
- **Unit Tests & Visual Verification:**
  - Tests: decode synthetic in-memory RGBA PNG, verify alpha transparency preserved, `flip_x`/`pivot` affine transform math, missing-file validation error, `Arc` sharing across `rayon` threads.
  - Visual QA: composite a multi-layered transparent PNG butterfly + background painting with Ken Burns drift, `tint` white-flash hit frame, and drop shadow; inspect alpha edges for zero premultiply fringing.

### Step 3.2 — Arbitrary Vector Paths & Multi-Stop Gradients
- **Goal:** Unlock drawing *any* custom 2D vector art (logos, maps, flames, stylized wings, UI badges, geometric diagrams) directly from YAML using standard SVG path syntax and rich gradients.
- **Dependencies:** Step 1.1.
- **Files to Create / Modify:** `src/vector.rs` *(new)*, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - Implement a clean pure-Rust SVG path `d` parser supporting **all** commands: `M/m`, `L/l`, `H/h`, `V/v`, `C/c`, `S/s`, `Q/q`, `T/t`, `A/a` (elliptical arc → cubic Bezier approximation), `Z/z` (multiple subpaths, even-odd or non-zero fill rule).
  - Add `PaintSpec` enum:
    - `Solid(String)`
    - `LinearGradient { from: [f32; 2], to: [f32; 2], stops: Vec<(f32, String)> }`
    - `RadialGradient { center: [f32; 2], radius: f32, focal: Option<[f32; 2]>, stops: Vec<(f32, String)> }`
  - Add `SchematicNode::VectorPath { id, d, at, scale, rot_deg, fill: Option<PaintSpec>, stroke: Option<StrokeSpec>, clip_to: Option<String>, fill_rule, meta }`.
  - Pre-parse and cache `Vec<PathCmd>` / `tiny_skia::Path` once at compile/load time so per-frame rasterization is blazing fast.
- **Beat-Sheet YAML Example:**
  ```yaml
  environment:
    - kind: vector_path
      id: wing_l
      at: [540, 810]
      d: "M 0 0 C -180 -220 -380 -120 -260 40 C -320 140 -140 240 0 40 Z"
      fill: { linear_gradient: { from: [-300, -180], to: [0, 200], stops: [[0.0, "#38E8FF"], [0.5, "#6366F1"], [1.0, "#FF3B7F"]] } }
      stroke: { color: "#FFFFFF", width: 4 }
  ```
- **Unit Tests & Visual Verification:**
  - Tests: parse all SVG commands including relative/chained shorthand (`s`, `t`, implicit `l` after `m`), arc-to-cubic accuracy, multi-stop gradient clamping, invalid syntax produces clear line/column error.
  - Visual QA: render a rainbow-gradient custom vector butterfly + sharp emblem with inner clip mask; inspect crisp anti-aliased curves.

### Step 3.3 — Animated Stroke Draw-On & Vector Path Morphing
- **Goal:** Enable 3Blue1Brown-style self-drawing ink lines (`trim_start` → `trim_end`) and smooth shape-to-shape morphing (e.g., **butterfly silhouette → storm cloud → lightning bolt**).
- **Dependencies:** Step 1.2, Step 3.2.
- **Files to Modify:** `src/vector.rs`, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - **Arc-length flattening & resampling:** flatten any `tiny_skia::Path` into polylines with cumulative arc length `L`.
  - **Trim stroke (`trim_start: Track<f32>`, `trim_end: Track<f32>`):** extract exact sub-polyline for `[trim_start * L, trim_end * L]` with linear endpoint interpolation so lines draw smoothly with zero segment popping; also return active pen tip coordinate `Option<[f32; 2]>` so optional sparks/glow dots can ride the drawing tip!
  - **Path morphing (`morph_to: Option<String>`, `morph_t: Track<f32>`):** resample both source and target closed/open paths to `N = 256` uniform arc-length samples, align starting vertex by minimum squared-distance cyclic shift (eliminates twisting!), and lerp vertex-by-vertex per frame.
  - DSL verbs: `draw_on { target, from?, to?, curve? }` and `morph { target, to_d, curve? }`.
- **Beat-Sheet YAML Example:**
  ```yaml
  beats:
    - label: "DRAW_AND_MORPH"
      duration: 2.5
      verbs:
        - { verb: draw_on, target: butterfly_outline, from: 0.0, to: 1.0, curve: ease_in_out }
        - { verb: morph, target: hero_shape, to_d: "M -200 40 C -220 -60 -90 -110 0 -70 ...", curve: ease_in_out }
  ```
- **Unit Tests & Visual Verification:**
  - Tests: `trim_start=0, trim_end=0.5` yields half total arc length (`±1%`); cyclic vertex alignment prevents inverted morphs between clockwise and CCW shapes; `morph_t=0` matches source, `morph_t=1` matches target.
  - Visual QA: render 6 frames showing a butterfly wing drawing itself on with a glowing pen tip, then smoothly morphing into a storm cloud silhouette.

### Step 3.4 — Multi-Layer SVG Asset Importer
- **Goal:** Load full multi-layer `.svg` artwork exported from Figma / Inkscape / Illustrator / Clip Studio and animate individual `#id` groups independently inside `ink_engine`.
- **Dependencies:** Step 3.2, Step 3.3.
- **Files to Create / Modify:** `src/svg_import.rs` *(new)*, `src/assets.rs`, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - Evaluate optional pure-Rust crate (`usvg` if available offline, OR lightweight built-in XML subset parser supporting `<svg>`, `<g id transform opacity>`, `<path>`, `<rect>`, `<circle>`, `<ellipse>`, `<polygon>`, `<polyline>`, `<line>`, `<linearGradient>`, `<radialGradient>`, `<defs>`, `<clipPath>`). Prefer **built-in zero-dep XML subset** if offline crate cache lacks `usvg` so builds always stay offline-clean.
  - Flatten parsed `<g id="...">` into addressed `VectorPath` sub-nodes keyed by `"<asset_id>.<svg_group_id>"`.
  - Allow targeting sub-layers in YAML (`verbs: [{ verb: animate, target: "butterfly.left_wing", prop: rot_deg, from: -22, to: 22 }]`) — **instant flapping wings, rotating gears, swinging arms, blinking eyes from any SVG file!**
- **Beat-Sheet YAML Example:**
  ```yaml
  environment:
    - { kind: svg_asset, id: bf, src: "assets/butterfly.svg", at: [540, 800], scale: 1.5 }
  beats:
    - label: "FLAP"
      duration: 0.4
      verbs:
        - { verb: animate, target: "bf.left_wing", prop: scale, from: [1.0, 1.0], to: [0.35, 1.0], curve: ease_in_out }
        - { verb: animate, target: "bf.right_wing", prop: scale, from: [1.0, 1.0], to: [0.35, 1.0], curve: ease_in_out }
  ```
- **Unit Tests & Visual Verification:**
  - Tests: parse SVG with nested `<g transform>` matrix inheritance, `<defs>` gradient ref resolution, `#id` lookup, missing-group error.
  - Visual QA: import a multi-layer butterfly SVG and render 4 flapping frames showing independent left/right wing articulation with crisp gradients.

---

## Step 4 — Authentic Mangaka Ink, Screentones & 2D Cel Lighting (`v2.2`)

### Step 4.1 — Variable-Width G-Pen & Brush Rasterizer
- **Goal:** Replace uniform sterile vector outlines with genuine hand-inked **pressure-tapered manga G-Pen, Maru-Pen, and calligraphy brush strokes** that a real mangaka notices immediately.
- **Dependencies:** Step 3.2.
- **Files to Create / Modify:** `src/brush.rs` *(new)*, `src/ink.rs`, `src/schema.rs`, `src/render.rs`.
- **Technical Spec:**
  - Convert any polyline `[(x, y, pressure)]` + nib preset into a closed variable-width ribbon polygon:
    - Compute smoothed unit normals at each vertex with miter-clamp (`<= 2.5× half_width`) to prevent spikes at sharp corners.
    - Apply **nib presets**:
      - `GPen`: crisp sharp entry/exit taper, thick belly on downward/shadow segments, subtle ink pooling flare (`+12%`) at acute corners.
      - `MaruPen`: ultra-fine hairline tips for eyes, hair strands, fabric creases.
      - `BrushInk`: heavy dynamic swell (`0.2× .. 2.2×`), organic low-freq edge wobble.
      - `DryBrush`: splits trailing edge into 3–5 bristle sub-ribbons with deterministic gaps at high curvature/low pressure.
  - **Auto-pressure derivation** for plain vector paths: modulate width using curve tangent dot scene light direction (shadow-facing curves automatically become thicker — the classic manga shading trick!) plus start/end taper and curvature weighting.
  - Wire optional `nib: Option<NibPreset>` into `StrokeSpec`, `VectorPath`, and `ActorStyle`.
- **Unit Tests & Visual Verification:**
  - Tests: ribbon polygon finite-vertex checks (no `NaN` on zero-length segments), miter clamp at `179°` hairpin corners, deterministic `DryBrush` gaps across threads.
  - Visual QA: render a close-up manga sword/face/wave sheet comparing uniform `tiny-skia` stroke vs `GPen`, `MaruPen`, `BrushInk`, and `DryBrush`.

### Step 4.2 — Manga Screentones & Procedural Hatching
- **Goal:** Render authentic Japanese manga **halftone dot screentones**, gradient tone fades, cross-hatching, and subtle analog paper tooth — clipped cleanly inside any character shadow, panel, or silhouette.
- **Dependencies:** Step 3.2.
- **Files to Create / Modify:** `src/screentone.rs` *(new)*, `src/ink.rs`, `src/schema.rs`, `src/render.rs`.
- **Technical Spec:**
  - Pre-generate deterministic tileable `tiny_skia::Pixmap` patterns cached per `(kind, lpi, angle_deg, density, ink_color)`:
    - `HalftoneDot`: rotated `45°` dot grid (`40`, `60`, `85` LPI equivalents relative to canvas scale), exact circle radius `r = pitch * sqrt(density / PI)` with anti-aliased edge.
    - `GradientTone { from, to, start_density, end_density }`: classic manga sky/mood fade where dot radius smoothly varies across the region.
    - `CrossHatch { angle_a, angle_b, spacing, wobble }`: organic hand-drawn parallel/crossed pen lines with slight FBM ink breaks.
    - `SandNoiseTone`: stippled grain texture for dramatic psychological/horror panels.
  - Paper-tooth post-overlay: subtle warm monochrome analog fiber noise tile (`Multiply` at `4–8%` opacity in `engraving` / `tinted_engraving` / `manga_bw`).
  - Add `Theme::MangaBw` (pure stark black `#0A0A0D`, paper `#F7F4EC`, optional single spot accent `#E63946` — classic Shonen Jump / Berserk aesthetic!).
- **Unit Tests & Visual Verification:**
  - Tests: seamless tile boundary symmetry check, density `0.0` produces zero ink, density `1.0` approaches full coverage, `Theme::MangaBw` round-trip serde.
  - Visual QA: render a `manga_bw` dramatic portrait frame combining `GradientTone` sky, `HalftoneDot` coat shadow, `CrossHatch` deep shadow, and paper tooth.

### Step 4.3 — Dramatic Action Backdrops (*Shūchūsen* / Speedlines)
- **Goal:** Provide procedural Shonen/Manhwa background energy layers that instantly sell tension, speed, revelation, and horror without hand-drawing hundreds of lines.
- **Dependencies:** Step 1.1, Step 4.1.
- **Files to Modify:** `src/backdrop.rs`, `src/vfx.rs`, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - Add `SchematicNode::ActionBackdrop`:
    - `Shuchusen { center, inner_radius, line_count, thickness, density_jitter, boil_fps }` — radial tapered black/white/glowing focus lines converging onto `@entity` eye/blade!
    - `Kokasen { angle_deg, speed, density, thickness_range }` — high-velocity parallel speedlines with tapered ends scrolling seamlessly.
    - `BetaFlash { center, inner_radius, spike_count, bg_color, fg_color }` — jagged solid-ink starburst flash behind a shout or power-up reveal.
    - `SplitToneShock { split_angle_deg, color_a, color_b, divider_width }` — dramatic angled 2-panel/half-screen manhwa tension wash.
  - Uses Step 4.1 variable-width tapered strokes and optional 12 FPS stepped ink boil (`boil_fps: 12.0`).
- **Beat-Sheet YAML Example:**
  ```yaml
  environment:
    - { kind: action_backdrop, id: focus, style: shuchusen, center: "@kuro + [0, -180]", inner_radius: 170, line_count: 140, boil_fps: 12, t_in: 2.0, t_out: 3.0, z_index: -5 }
  ```
- **Unit Tests & Visual Verification:**
  - Tests: radial lines never intrude inside `inner_radius`, deterministic boil frame quantization (`t = 0.01` and `t = 0.05` identical at `12 fps`).
  - Visual QA: render 2×2 sheet showcasing `Shuchusen`, `Kokasen`, `BetaFlash`, and `SplitToneShock` behind a silhouette character.

### Step 4.4 — 2D Cel Lighting, Rim-Glow & God-Rays
- **Goal:** Give flat 2D characters and sprites that **expensive *Ufotable / Solo Leveling* cinematic lighting** — crisp directional cel shadow, bright colored silhouette rim-light, and atmospheric god-rays.
- **Dependencies:** Step 1.1, Step 3.1.
- **Files to Create / Modify:** `src/lighting.rs` *(new)*, `src/schema.rs`, `src/render.rs`.
- **Technical Spec:**
  - Scene-level optional `lighting: LightingSpec { light_angle_deg, ambient_color, ambient_strength, rim_color, rim_width, rim_intensity, cel_shadow_color, cel_shadow_offset, god_rays: Option<GodRaySpec> }`.
  - Per-layer offscreen cel lighting pass (fast alpha-mask compositing in `tiny-skia` / raw RGBA slice):
    1. **Cel Shadow Mask:** shift layer alpha mask opposite `light_angle_deg` by `cel_shadow_offset`, invert, intersect with original alpha mask → fill with `cel_shadow_color` (`Multiply`, `0.35–0.55` alpha). Produces instant sharp anime shadow bands on *any* actor, sprite, or SVG!
    2. **Silhouette Rim-Light:** shift layer alpha mask *toward* `light_angle_deg` by `rim_width`, subtract shifted mask from original alpha mask → tint bright `rim_color` (`Add`/`Screen`, tagged emissive for Step 5.1 bloom!).
  - **Volumetric God-Rays:** deterministic radial fan of soft gradient shafts emanating from `origin: [x, y]` (sun/window/portal), optionally drifting with subtle FBM dust motes.
- **Unit Tests & Visual Verification:**
  - Tests: opaque rectangle receives shadow only on far edge and rim only on lit edge; `rim_width == 0` is a no-op; alpha mask strictly preserves outer transparency (zero halo bleed outside silhouette).
  - Visual QA: side-by-side comparison of an anime fighter + sprite **without** lighting vs **with** cyan/crimson rim-light + hard cel shadow + angled god-rays.

---

## Step 5 — After-Effects-Grade Post-Processing Pipeline (`src/postfx.rs`) (`v2.2`)

### Step 5.1 — Multi-Pass Quarter-Res Bloom & Emissive Buffer
- **Goal:** Make glowing eyes, rainbow butterfly trails, neon magic circles, lightning bolts, and sword auras genuinely *radiate* soft cinematic light instead of flat colored circles.
- **Dependencies:** Step 1.1.
- **Files to Create / Modify:** `src/postfx.rs` *(new)*, `src/schema.rs`, `src/render.rs`.
- **Technical Spec:**
  - Maintain an optional **Emissive Buffer** (`emissive_pix: Pixmap`) alongside the main canvas whenever any entity has `meta.emissive > 0` or `postfx.bloom.enabled`.
  - Also extract luminance above `threshold` (`0.0..=1.0`) from the main canvas (`lum = 0.2126*r + 0.7152*g + 0.0722*b`, soft knee curve) and combine with `emissive_pix`.
  - **Dual-pyramid separable Gaussian blur (parallelized with `rayon`):**
    - Downsample 1/2 → 1/4 → 1/8 resolution using bilinear box filter.
    - Apply 3-pass separable horizontal + vertical Gaussian/box blur at each mip level (preserves both tight neon halos *and* wide atmospheric glow!).
    - Sum weighted mips back to full resolution and composite with `Add` / `Screen` × `bloom.intensity`.
  - Strictly deterministic and allocation-light (reuse mip buffers across frames via a `PostFxScratch` struct).
  - Add `PostFxSpec { bloom, chromatic_aberration, zoom_blur, lens_flare, vignette, film_grain, color_grade, dof }` on `Scene` (and per-beat overrides via `Track<f32>` so impact beats spike bloom & RGB split automatically!).
- **Unit Tests & Visual Verification:**
  - Tests: `intensity == 0` is byte-identical to un-bloomed frame; black canvas stays pure black; energy conservation sanity check on centered white dot (radial falloff monotonically decreases); `rayon` determinism.
  - Visual QA: side-by-side comparison of glowing neon wings & sword aura with Bloom off vs Bloom on (verify rich inner core + smooth halo, zero banding or clipping blocks).

### Step 5.2 — Chromatic Aberration, Zoom Blur, Flares & Grading
- **Goal:** Add cinema-grade finishing touches that make impact hits, lightning strikes, and dramatic manhwa panels look like a theatrical feature.
- **Dependencies:** Step 5.1.
- **Files to Modify:** `src/postfx.rs`, `src/schema.rs`, `src/render.rs`.
- **Technical Spec:**
  - **Chromatic Aberration (RGB Split):** radial or directional offset shifting `R` by `+amount`, `B` by `-amount` pixels (bilinear sample, clamped edges); auto-spikable on `impact_shake` / `slash` / `lyse`!
  - **Radial Zoom Blur:** `N = 8..16` weighted radial samples pulling toward `focal: [x, y]` for flash-steps, punches, and speed reveals.
  - **Anamorphic Lens Flare:** detect top emissive peaks (or explicit anchor), render wide horizontal cyan/gold translucent streak + subtle ghost rings.
  - **Vignette & Deterministic Film Grain:** cosine/power corner darkening + hash-seeded `(frame_idx, x, y)` subtle luminance grain (`±0.015–0.04`).
  - **Color Grade:** lift/gamma/gain + saturation + contrast + temperature/tint (e.g., teal-and-orange cinema, cold blue storm grade, sepia flashback).
- **Unit Tests & Visual Verification:**
  - Tests: zero-amount identity for every pass, edge clamping (no panic or black border wrap on RGB split), deterministic grain per `frame_idx`.
  - Visual QA: render a 2×2 showcase comparing raw frame, RGB split + zoom blur impact, anamorphic flare + cold storm grade, and warm sepia flashback.

### Step 5.3 — Z-Depth Camera Depth-of-Field (Rack Focus)
- **Goal:** Blur out-of-focus foreground debris rushing past the camera and far background layers based on `CameraState.focus_z` and `aperture`, delivering true anime movie cinematography.
- **Dependencies:** Step 1.4, Step 5.1.
- **Files to Modify:** `src/postfx.rs`, `src/render.rs`, `src/schema.rs`.
- **Technical Spec:**
  - Compute per-layer Circle of Confusion blur radius:
    `blur_px = ((layer_z - cam.focus_z).abs() * cam.aperture).clamp(0.0, max_blur_px)`.
  - Fast layer-grouped implementation (ideal for pure-CPU 2D!): skip blur entirely when `blur_px < 0.75`. When `blur_px >= 0.75`, render that layer into its offscreen pixmap, apply fast separable Gaussian/hex-bokeh blur at `1/2` or `1/4` res when `blur_px > 6.0` (maintaining silky bokeh with low CPU cost!), and composite in Z-order.
  - Supports **rack focus** simply by animating `camera.focus_z` via `Track<f32>` from foreground eye → background storm!
- **Unit Tests & Visual Verification:**
  - Tests: focal-plane layer (`z == focus_z`) has `blur_px == 0` (stays razor sharp); symmetric CoC scaling; alpha edges stay clean with zero dark-fringe premultiply bug.
  - Visual QA: render 2 frames of a rack focus across `z = -200` (foreground blade/petals), `z = 0` (hero), `z = +350` (storm skyline).

---

## Step 6 — High-Count Particle, Ribbon & Weather Simulator (`src/particles.rs`) (`v2.2`)

### Step 6.1 — Deterministic 5,000-Particle Engine
- **Goal:** Render 500–5,000 simultaneous glowing, swirling, falling, or exploding particles safely under `rayon` random-access parallelism.
- **Dependencies:** Step 1.1, Step 5.1.
- **Files to Create / Modify:** `src/particles.rs` *(new)*, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - **Stateless vs Pre-Baked Dual Strategy:**
    - For analytic emitters (fountain, radial burst, falling rain, curl drift, ambient motes): pure closed-form function of `(seed, particle_idx, t)` — **zero RAM, `O(1)` random-access**.
    - For stateful ODE / force-field systems (attractors, vortex, bouncing sparks): **deterministic fixed-timestep pre-bake** (`dt = 1/60s` or `1/120s`) computed once at scene init (or lazily cached per system in `Arc<ParticleBake>`) storing quantized `f32` positions & velocities only every render frame. Strictly deterministic and lock-free for `rayon`!
  - Emitter shapes: `Point`, `Line`, `Circle`, `Rect`, `Path` (emit particles directly from any SVG/vector outline!).
  - Particle draw shapes: `SoftDot`, `SharpCircle`, `Streak` (velocity-aligned motion blur line), `Petal`, `Diamond`, `Spark`, `CustomSprite(asset_id)`.
  - Color over lifetime: multi-stop RGBA + `emissive` ramp; `Add` / `Screen` blend modes.
- **Unit Tests & Visual Verification:**
  - Tests: `5,000` particles pre-bake & render within memory/time budget; byte-identical frame output between sequential and random-order `rayon` queries.
  - Visual QA: render burst explosion + curl-noise fire ember drift with bloom enabled.

### Step 6.2 — Math Attractors & Glowing Rainbow Ribbons (Lorenz)
- **Goal:** Render the **true, mathematically accurate 500-dot Lorenz Butterfly Chaos Attractor** (and other iconic attractors) with luminous rainbow ribbon trails — solving the exact limitation that forced v1.1 to fake a butterfly with circles.
- **Dependencies:** Step 6.1.
- **Files to Modify:** `src/particles.rs`, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - Implement 4th-order Runge-Kutta (`RK4`) integrators in `f64` (zero drift/numerical explosion!) for:
    - **`Lorenz`:** `dx = σ(y−x)`, `dy = x(ρ−z)−y`, `dz = xy−βz` (defaults `σ=10, ρ=28, β=8/3`, initial epsilon `1e-5`..`1e-3` across `N = 500` trajectories!).
    - **`Aizawa`**, **`Thomas`**, **`Rossler`**, **`DoublePendulum`**.
  - **Project 3D trajectory `(x, y, z)`** through the camera's 2.5D rotation (`yaw_deg`, `pitch_deg`, `fov_deg`) so the viewer watches the butterfly wings smoothly spin in 3D space!
  - **Color Ramps:** `RainbowSpectrum` (HSL/HSV hue mapped to particle index `i/N` or velocity magnitude), `Thermal`, `CyberNeon`, `CustomStops`.
  - **Glowing Ribbon Trails:** each particle draws its last `trail_len` (e.g., `24–80`) positions as a tapered alpha-faded polyline into the **Emissive Buffer** (Step 5.1 bloom makes it *breathe* neon light!).
  - Supports **live time-scale & camera separation** so beats can smoothly zoom into the `0.000001 mm` initial separation, watch the dots fly in lockstep, then explode into a full rainbow butterfly!
- **Beat-Sheet YAML Example:**
  ```yaml
  environment:
    - kind: attractor_swarm
      id: chaos
      attractor: lorenz
      count: 500
      epsilon: 0.0005
      trail_len: 52
      color_ramp: rainbow_spectrum
      yaw_deg_per_s: 12.0
      pitch_deg: 18.0
      at: [540, 860]
      scale: 21.0
      blend_mode: add
      emissive: 1.0
  ```
- **Unit Tests & Visual Verification:**
  - Tests: `RK4` determinism (two identical runs produce bitwise-identical coordinates at `t = 40s`), boundedness check (no `NaN`/`Inf` for `500` Lorenz trajectories over `60s`), initial-condition divergence increases exponentially as expected (`dist(t=15s) >> dist(t=0s)`).
  - Visual QA: render 4 key frames of the 500-dot Lorenz swarm (`t=1s` single dot, `t=8s` tight lockstep beam, `t=16s` first fracture, `t=28s` full glowing rainbow butterfly!) and inspect bloom, framing, and vibrancy.

### Step 6.3 — Anime Weather VFX (Clouds, Lightning, Rain, Sakura)
- **Goal:** Provide gorgeous, ready-to-use atmospheric nature & storm visuals so any prompt mentioning *"storm"*, *"rain"*, *"lightning"*, *"sunny sky"*, or *"sakura"* renders cinematic anime art instantly.
- **Dependencies:** Step 6.1, Step 5.1.
- **Files to Create / Modify:** `src/weather.rs` *(new)*, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - **`storm_clouds`:** layered FBM-sculpted 2-tone cel-shaded cumulus/thunderheads (bright rim highlight top, deep slate-indigo underbelly, subtle rolling drift, optional darkening factor `storminess: Track<f32>` to morph sunny sky → raging storm!).
  - **`lightning`:** recursive midpoint-displacement branching bolt from `from` to `to` with core white stroke + wide colored outer stroke into Emissive Buffer (Step 5.1). Supports `flash_frames: 2`, flicker decay, and synchronized screen ambient flash.
  - **`rain`:** 3 depth planes of angled translucent streaks (`z_far`, `z_mid`, `z_near`) + animated elliptical splash ripples at `ground_y`!
  - **`sakura` / `snow` / `embers`:** fluttering 3D-tumbled petals/flakes with sinusoidal curl drift, foreground soft-focus DOF particles.
- **Beat-Sheet YAML Example:**
  ```yaml
  environment:
    - { kind: storm_clouds, id: sky, storminess: 0.9, z_index: -3 }
    - { kind: rain, id: downpour, intensity: 0.85, angle_deg: 14, ground_y: 1380 }
    - { kind: lightning, id: bolt1, from: [620, 260], to: [480, 1380], color: "#A8F0FF", strike_at: [1.4, 3.8], emissive: 1.4 }
  ```
- **Unit Tests & Visual Verification:**
  - Tests: lightning branch tree deterministic per `(seed, strike_idx)`, zero branches outside finite bounds, `storminess=0` bright vs `storminess=1` dark palette check.
  - Visual QA: render a dramatic `9:16` storm scene (dark rolling clouds + branching cyan lightning flash + layered angled rain + wet ground ripples).

---

## Step 7 — True Sakuga Anime Animation & VFX (`src/sakuga.rs`) (`v2.5`)

### Step 7.1 — Stepped On-2s / On-3s Clock & Pose-to-Pose Timing
- **Goal:** Give character animation that unmistakable hand-drawn Japanese anime snap by letting characters step at **12 fps (on-2s) or 8 fps (on-3s)** while cameras, lighting, rain, and particles glide smoothly at **30/60 fps**.
- **Dependencies:** Step 1.2.
- **Files to Modify:** `src/physics.rs`, `src/schema.rs`, `src/character.rs`, `src/render.rs`.
- **Technical Spec:**
  - Add `stepped_fps: Option<f32>` to `LayerMeta` (e.g., `Some(12.0)` for on-2s, `Some(8.0)` for on-3s, `Some(24.0)` for on-1s sakuga bursts, `None` = smooth canvas FPS).
  - Support dynamic stepping overrides per action (`ActionKind::Slash` automatically allows `on-1s` peak blur while idle breathes `on-3s`!).
  - Quantization helper: `let entity_t = (t * stepped_fps).floor() / stepped_fps;`. Ensure **camera shake, particles, rain, bloom, and subtitles** always sample continuous `t`.
- **Unit Tests & Visual Verification:**
  - Tests: quantized `entity_t` holds identical pose across consecutive 30fps frames at `12fps`, transitions cleanly on step boundary.
  - Visual QA: verify 3 consecutive frames (`0.00s`, `0.033s`, `0.066s`) during a camera pan show camera moving smoothly every frame while actor holds pose on-2s.

### Step 7.2 — Smear Frames & Elemental Blade Ribbons
- **Goal:** Draw authentic hand-animated **smear arcs, multi-limb echoes, and *Demon Slayer / Ufotable*-style flowing elemental ribbons** (water, fire, lightning, dark void) following any blade or fast limb trajectory.
- **Dependencies:** Step 4.1, Step 5.1, Step 7.1.
- **Files to Create / Modify:** `src/sakuga.rs` *(new)*, `src/vfx.rs`, `src/character.rs`, `src/schema.rs`.
- **Technical Spec:**
  - **Motion Smear Generator:** sample weapon/hand positions across `[t - trail_dt, t]` (`N = 10..16`), build a curved tapered smear crescent polygon spanning the swept arc with interior dry-brush streak lines (Step 4.1) and optional multi-echo ghost silhouettes (`echo_count: 2..4`).
  - **Elemental Ribbons (`ElementKind`):**
    - `Water` (*Ukiyo-e* swirling cobalt/cyan ribbon + white foam curling crests + droplets)
    - `Fire` (layered yellow-white inner core → orange → jagged crimson tongue tips + emissive glow + rising embers)
    - `Lightning` (jagged high-voltage cyan/gold crackling arcs riding the blade path)
    - `Shadow` (*Solo Leveling* dark violet-black smoky tendrils with glowing neon rim)
  - Emissive pass routes bright cores automatically into Step 5.1 Bloom.
- **Unit Tests & Visual Verification:**
  - Tests: swept arc polygon has non-zero positive area for rotating blade, `trail_dt == 0` produces no geometry, deterministic foam/flame crests.
  - Visual QA: render 2×2 action sheet showing `Water`, `Fire`, `Lightning`, and `Shadow` slash ribbons on a samurai silhouette.

### Step 7.3 — Yutapon Debris Cubes & Kanada Cel Smoke
- **Goal:** Add signature sakuga action destruction — shattering walls and floors into **tumbling 3D-projected cel-shaded ink cubes (*Yutapon cubes*)** plus **hard-edged 2-tone cel smoke puffs (*Kanada smoke*)**.
- **Dependencies:** Step 1.4, Step 4.4, Step 7.1.
- **Files to Modify:** `src/sakuga.rs`, `src/fracture.rs`, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - **Yutapon Cubes:** stateless ballistic + rotation solver (`pos(t)`, `rot(t)`, ground bounce restitution, angular drag) for `N = 12..80` irregular rectangular prisms. Project 8 vertices through 2.5D camera; backface-cull and depth-sort visible faces; shade each face with hard 2-tone cel light + crisp variable-width black ink silhouette edges.
  - **Kanada Smoke:** overlapping cluster of curved organic blobs (`union` outer ink silhouette — no cluttered interior lines! — plus crisp offset cel shadow band inside). Expands rapidly on impact, then breaks into shrinking angular rings as it dissipates.
  - **Ground Impact Crater:** radial perspective-squashed fracture cracks on `ground_y` synced with the debris burst.
  - DSL verb: `impact_burst { at, style: yutapon_cubes|kanada_smoke|both, force, count, seed }`.
- **Unit Tests & Visual Verification:**
  - Tests: cube face winding/backface cull correctness, zero cubes penetrate below `ground_y` after bounce, deterministic crater crack layout.
  - Visual QA: render a 4-frame sequence (`+0.05s`, `+0.20s`, `+0.50s`, `+1.0s`) of a ground slam shattering concrete into tumbling ink cubes and blooming cel smoke.

### Step 7.4 — Kurokoma Impact Frame Engine
- **Goal:** Elevate v1.1's basic impact flash into genuine **1–3 frame *Kurokoma* anime impact frames** (high-contrast B&W silhouette invert, halftone burst, ink splatter, radial speedlines) synced tightly with hitstop & trauma micro-zoom.
- **Dependencies:** Step 4.2, Step 4.3, Step 5.2.
- **Files to Modify:** `src/sakuga.rs`, `src/vfx.rs`, `src/postfx.rs`, `src/schema.rs`, `src/render.rs`.
- **Technical Spec:**
  - `ImpactFrameStyle`:
    - `BwInvert` (crisp thresholded ink/paper inversion with `shūchūsen` radial spikes)
    - `SpotColorFlash` (black/white frame with **only** the hero's blade/eyes in vivid crimson or cyan!)
    - `HalftoneBlast` (Step 4.2 heavy comic halftone shock frame)
    - `InkSplatter` (deterministic splash arcs tearing across frame border)
  - Optional 2-frame alternating polarity sequence (Frame 1: stark white-on-black → Frame 2: inverted black-on-white → Frame 3: chromatic aberration decay back to full color!).
  - Configurable on `slash`, `clash`, `shatter_prop`, `lyse`, or standalone `impact_frame { style, frames, spot_color? }` verb.
- **Unit Tests & Visual Verification:**
  - Tests: exact frame count duration (`frames = 2` touches *only* 2 frames), polarity inversion check, `spot_color` channel preservation.
  - Visual QA: render 4 consecutive frames across a katana clash (`normal` → `BwInvert` → `SpotColorFlash` → `chromatic decay`).

---

## Step 8 — Korean Manhwa Panel Engine & Live2D-Lite Cutout Rigging (`v2.5`)

### Step 8.1 — Dynamic Manhwa Panels, Scroll & Pop-Out Layers
- **Goal:** Let artists and AI turn static comic pages or layered scenes into living **Korean Webtoon / Manhwa chapters** with slanted gutters, vertical scroll choreography, shattering panels, and characters bursting *outside* the panel border.
- **Dependencies:** Step 1.3, Step 3.1, Step 4.2.
- **Files to Modify:** `src/manhwa.rs`, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - Add `SchematicNode::Panel { id, polygon: Vec<[f32;2]>, border_width, border_color, gutter_color, bg_color, clip_children: Vec<String>, popout_children: Vec<String>, scroll_offset: Track<[f32;2]>, shatter_at: Option<f32>, meta }`.
  - **2-Pass Panel Rendering:**
    1. Render `clip_children` strictly inside the slanted polygon clip mask (`tiny_skia::Mask`) with internal panel parallax/scroll offset + optional screentone backdrop.
    2. Stroke crisp inked panel frame borders around the polygon.
    3. Render `popout_children` *unclipped* on top — enabling a sword, punch, lightning bolt, or character head to literally **break out of the panel into the white/black gutter**!
  - **Panel Shatter (`shatter_at`):** integrates with `src/fracture.rs` Voronoi shatter so the entire framed panel cracks and explodes outward!
  - **Webtoon Vertical Scroll Camera:** helper preset `webtoon_scroll { from_y, to_y, curve }` for effortless `9:16` panel-by-panel reading videos.
- **Beat-Sheet YAML Example:**
  ```yaml
  environment:
    - kind: panel
      id: p1
      polygon: [[60, 260], [1020, 190], [1020, 920], [60, 1020]]
      border_width: 10
      border_color: "#0A0A0D"
      clip_children: ["storm_bg", "focus_lines"]
      popout_children: ["hero_slash_fg", "sfx_crack"]
  ```
- **Unit Tests & Visual Verification:**
  - Tests: clipped child draws zero pixels outside slanted polygon; pop-out child draws freely outside polygon; panel shatter triggers deterministically at `shatter_at`.
  - Visual QA: render a 3-panel slanted manhwa page on `9:16` where the middle panel's hero sword + SFX text pop boldly across the gutter.

### Step 8.2 — Hierarchical 2D Bone Rig (Vector + PNG Cutout)
- **Goal:** Upgrade from rigid actors to a general **Spine / Live2D-lite 2D skeletal rig** where every bone can drive *either* crisp procedural vectors *or* layered transparent PNG art exported from Clip Studio Paint / Photoshop.
- **Dependencies:** Step 3.1, Step 7.1.
- **Files to Create / Modify:** `src/rig.rs` *(new)*, `src/assets.rs`, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - Data model:
    ```rust
    pub struct BoneDef {
        pub id: String,
        pub parent: Option<String>,
        pub rest_local_pos: [f32; 2],
        pub rest_local_rot_deg: f32,
        pub length: f32,
        pub rot_track: Track<f32>,
        pub pos_track: Track<[f32; 2]>,
        pub scale_track: Track<[f32; 2]>,
    }

    pub struct RigAttachment {
        pub bone_id: String,
        pub z_offset: i32,
        pub sprite: Option<String>,       // transparent PNG part
        pub vector_d: Option<String>,     // or vector shape
        pub local_offset: [f32; 2],
        pub local_rot_deg: f32,
        pub visible: Track<f32>,          // swappable hands, weapons, faces!
    }
    ```
  - Topological forward kinematics (`FK`) pass resolving world `Transform` for every bone + reusable analytical 2-bone `IK` constraints (`target: AnchorRef`, `bend_sign: 1 | -1`).
  - Supports **skin/attachment swaps** (closed fist → open palm → gripping katana).
- **Unit Tests & Visual Verification:**
  - Tests: cycle detection rejects cyclic bone parents in `validate()`, FK matrix chain accuracy (`shoulder → elbow → wrist`), 2-bone IK reaches exact target within `0.1px` (and gracefully clamps out-of-reach targets).
  - Visual QA: render a multi-part PNG cutout character across 4 keyed poses (idle, windup, strike, recovery) checking clean joint overlap.

### Step 8.3 — 2D Triangle Mesh Deform & Verlet Cloth/Aura Physics
- **Goal:** Breathe organic life into static illustrations and character rigs with **smooth breathing, swaying hair, flowing coats, and *Solo Leveling*-style shadow-monarch aura tendrils**.
- **Dependencies:** Step 8.2.
- **Files to Modify:** `src/rig.rs`, `src/physics.rs`, `src/schema.rs`, `src/render.rs`.
- **Technical Spec:**
  - **Pure-CPU Affine-Textured Triangle Mesh Rasterizer:**
    - Divide any PNG sprite into a regular grid (`cols × rows`, e.g., `6×8` or custom vertices) with bone skin weights (1–2 nearest bones per vertex).
    - Rasterize deformed triangles via edge-function bounding-box scanline loop with **premultiplied RGBA bilinear UV sampling** (parallelized cleanly if high poly count; zero new crates!).
    - Enables smooth torso breathing, wind-ripple hair, perspective head turn fakes, and squash-and-stretch.
  - **Multi-Chain Verlet Secondary Physics:**
    - Generalize v1.1's scarf to arbitrary `VerletChain` nodes attached to any bone socket (hair locks, ribbons, cape edges, coat tails, shadow aura wisps).
    - Fixed-step deterministic pre-bake (`dt = 1/60s`, gravity + FBM curl wind + bone velocity impulse + constraint iterations `= 6`) so `rayon` random-access renders stay byte-identical.
- **Unit Tests & Visual Verification:**
  - Tests: identity mesh matches un-deformed sprite within `±1` RGB channel value; Verlet chain maintains segment rest length within `1%` after wind impulse; zero `NaN` under extreme velocity spikes.
  - Visual QA: render 4 frames of a layered coat + long-hair anime cutout standing in heavy storm wind with waving mesh hair and Verlet cape fluttering dynamically.

### Step 8.4 — Facial Expression Rig & Automatic Audio Lip-Sync
- **Goal:** Make dialogue-heavy anime and manhwa shorts feel genuinely alive with automatic blinking, emotion swaps, eye-glints, and **lip-sync driven automatically by the voiceover waveform**.
- **Dependencies:** Step 8.2, Step 9.2.
- **Files to Modify:** `src/rig.rs`, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - `FaceRig`: references attachment groups for `eyes` (`open`, `half`, `closed`, `glow_angry`, `wide_shock`), `brows` (`neutral`, `angry`, `sad`, `raised`), and `mouth` (`closed`, `small_o`, `mid_open`, `wide_a`, `grit`).
  - **Deterministic Auto-Blink:** Poisson-like hash-seeded blink intervals (`2.4–5.2s`, `0.14s` close/open cycle) — no robotic metronome blinking.
  - **Audio-Driven Lip-Sync:** maps `AudioEnvelope.rms` + `mid_band` (Step 9.2) with hysteresis thresholds to mouth visemes (`closed` → `small_o` → `mid_open` → `wide_a`), quantized cleanly to the entity's stepped FPS (Step 7.1) for authentic anime mouth-flap timing!
  - DSL verb: `expression { target, eyes?, brows?, mouth?, eye_glint? }` (`eye_glint` triggers a glowing star flare + rim burst on reveal beats).
- **Unit Tests & Visual Verification:**
  - Tests: auto-blink interval bounds, silent audio locks mouth `closed`, loud vowel frame opens `wide_a`, hysteresis prevents 1-frame mouth chatter.
  - Visual QA: render 4 dialogue frames synced to a real `.wav` speech clip showing blinking + open/mid/closed visemes + dramatic angry eye-glint.

---

## Step 9 — Pro Audio Engine v2 (`src/audio.rs`) (`v2.5`)

### Step 9.1 — 3-Track Mix & Automatic BGM Sidechain Ducking
- **Goal:** Deliver broadcast-ready Shorts and anime audio in a single CLI command by mixing **Voiceover (`--audio`) + Background Music (`--bgm`) + Procedural Foley (`--auto-sfx`)** with smooth automatic music ducking whenever the narrator speaks.
- **Dependencies:** None (can be implemented early independently!).
- **Files to Modify:** `src/audio.rs`, `src/main.rs`.
- **Technical Spec:**
  - Add CLI flags on `render`:
    - `--bgm <music_file>` (loops seamlessly with optional `1.0s` crossfade or trims to scene duration).
    - `--bgm-gain <dB>` (default `-10.0 dB` when solo, `-16.0 dB` when paired with `--audio`).
    - `--bgm-duck-db <dB>` (default `-10.0 dB` attenuation while speech is active).
    - `--bgm-fade-out <sec>` (default `1.5s`).
  - Build FFmpeg `-filter_complex` pipeline using `sidechaincompress` (or pure-Rust WAV envelope ducking pre-pass for exact deterministic preview/WASM parity!) + final `alimiter=limit=0.95`.
  - Pure-Rust WAV loader (handles 16-bit PCM & 32-bit float; FFmpeg pre-converts MP3/M4A/OGG inputs to 44.1 kHz stereo temp WAV and cleans up afterward).
- **Unit Tests & Visual Verification:**
  - Tests: ducking gain drops smoothly during speech segment (`attack ~60ms`), recovers cleanly during silence (`release ~350ms`), zero clipping (`peak <= -0.4 dBFS`).
  - Verification: render a 15s test MP4 with VO + BGM + `--auto-sfx` and verify with `ffprobe` + `ffmpeg -af volumedetect` + segment RMS check proving speech segments duck BGM clearly.

### Step 9.2 — Audio-Reactive Animation Bindings
- **Goal:** Let any visual parameter (glow intensity, bloom spike, camera beat-pulse, scale bounce, particle burst rate, mouth viseme) automatically pulse and breathe in sync with `--audio` or `--bgm`.
- **Dependencies:** Step 1.2, Step 9.1.
- **Files to Modify:** `src/audio.rs`, `src/schema.rs`, `src/dsl.rs`, `src/render.rs`.
- **Technical Spec:**
  - Pre-compute deterministic `AudioEnvelope` sampled at `scene.fps` (pure-Rust Hann-windowed 3-band biquad/FFT energy splitter):
    - `rms: Vec<f32>` (overall loudness, normalized `0.0..=1.0`)
    - `low: Vec<f32>` (`20–160 Hz` bass / kick drums)
    - `mid: Vec<f32>` (`160–2400 Hz` voice / melodies)
    - `high: Vec<f32>` (`2400–12000 Hz` hi-hats / sibilance / shimmer)
  - Add `AudioBinding { source: Vo | Bgm, band: Rms | Low | Mid | High, target: String, prop: Scale | Opacity | Emissive | CameraZoom | CameraShake | BloomIntensity | Storminess, min: f32, max: f32, smooth_ms: f32 }`.
  - Strictly read-only immutable `Arc<AudioEnvelope>` shared across `rayon` threads.
- **Beat-Sheet YAML Example:**
  ```yaml
  audio_bindings:
    - { source: bgm, band: low, target: camera, prop: camera_zoom, min: 1.0, max: 1.045, smooth_ms: 80 }
    - { source: vo, band: rms, target: chaos, prop: emissive, min: 0.5, max: 1.35, smooth_ms: 50 }
  ```
- **Unit Tests & Visual Verification:**
  - Tests: synthetic 60 Hz sine concentrates energy in `low`, 1 kHz in `mid`, 6 kHz in `high`; silence yields `0.0` across all bands; smoothing prevents jitter.
  - Visual QA: render 4 frames across a bass drum hit vs silence and confirm measurable zoom/glow pulse.

### Step 9.3 — Anime & Manhwa Procedural Foley Pack
- **Goal:** Expand `src/audio.rs` so `--auto-sfx` automatically scores all new v2 anime, storm, and manhwa events with theatrical-quality pure-Rust procedural sound design.
- **Dependencies:** Step 6.3, Step 7.4, Step 8.1.
- **Files to Modify:** `src/audio.rs`.
- **Technical Spec:**
  - Add deterministic stereo procedural synthesizers triggered automatically from compiled scene events:
    - **Sub-bass Anime Impact Drop** (`impact_frame` / `yutapon_cubes`): pitch-swept `120 Hz → 32 Hz` sine + saturated harmonic punch + short noise transient.
    - **Katana Unsheathe (*Shing!*) & Elemental Slash Whoosh**: metallic harmonic comb shimmer + bandpass-swept pink noise (`water` bubbling / `fire` roaring / `lightning` crackling).
    - **Thunder Crack + Rolling Rumble** (`lightning` strikes): sharp impulse crack + stereo delayed low-pass filtered noise roll (`2.5–4.0s`).
    - **Heavy Storm Wind Bed** (`storm_clouds` / `rain`): subtle modulated stereo hiss + filtered rain patter.
    - **Manhwa Panel Snap & Kinetic SFX Pop**: crisp percussive click/slam synced to `panel.t_in` / `panel.shatter_at` / `sfx_text.t_in`.
    - **Morph / Draw-On Shimmer**: soft rising crystalline chime sweep for 3Blue1Brown / butterfly reveals.
- **Unit Tests & Visual Verification:**
  - Tests: every new synth produces finite non-NaN stereo samples within `[-1.0, 1.0]`, deterministic checksums, zero DC offset.
  - Verification: run `ink_engine render --auto-sfx --sfx-out v2_sfx.wav` on a combined storm+slash+panel scene and verify peak/RMS with `ffmpeg -af volumedetect`.

---

## Step 10 — Open-Source GitHub Release & Live WebAssembly Playground (`v3.0`)

### Step 10.1 — Workspace Split (`ink_engine_core` + `ink_engine_cli`)
- **Goal:** Cleanly separate platform-agnostic rendering/DSL/audio logic from Windows-only preview and FFmpeg process piping so the exact same Rust core compiles natively **and** to `wasm32-unknown-unknown`.
- **Dependencies:** Steps 1–9 complete (or any target release milestone you want to publish early!).
- **Files to Create / Modify:** `Cargo.toml` (workspace root), `crates/ink_engine_core/`, `crates/ink_engine_cli/`.
- **Technical Spec:**
  - **`ink_engine_core`:** zero `std::process`, zero Win32, zero filesystem hard-requirements (accept `&str` YAML, `&[u8]` PNG/SVG/TTF assets via `AssetCache` in-memory registry).
    - Optional `parallel` feature (`rayon`) enabled on native CLI, disabled on single-thread WASM (with clean sequential fallback iterator).
  - **`ink_engine_cli`:** owns `clap` CLI, filesystem I/O, font auto-discovery, FFmpeg `h264_qsv` muxing, and `--features preview` Win32 window. Produces identical `ink_engine.exe` binary name.
  - Ensure all unit tests pass under **both** `--features parallel` and `--no-default-features`!
- **Unit Tests & Verification:**
  - Run `cargo test --workspace --release --offline` AND `cargo check -p ink_engine_core --no-default-features --offline` (0 warnings).

### Step 10.2 — WebAssembly Target (`ink_engine_wasm`)
- **Goal:** Compile `ink_engine_core` to a fast, compact `.wasm` module so anyone on Earth can run your engine in Chrome/Firefox/Safari with zero installation and zero server costs.
- **Dependencies:** Step 10.1.
- **Files to Create:** `crates/ink_engine_wasm/Cargo.toml`, `crates/ink_engine_wasm/src/lib.rs`.
- **Technical Spec:**
  - Export clean `wasm-bindgen` API:
    - `init_font(name: &str, bytes: &[u8])` (registers Latin / Bangla / CJK TTF/OTF bytes in memory).
    - `register_asset(key: &str, bytes: &[u8])` (registers uploaded PNG/SVG files).
    - `compile_yaml(yaml: &str) -> Result<String, JsValue>` (returns validated JSON or structured error with line/column!).
    - `render_frame_rgba(scene_json: &str, srt: &str, t: f32, width: u32, height: u32) -> Vec<u8>` (writes RGBA straight to JS `ImageData` for `<canvas>`).
    - `synthesize_sfx_wav(scene_json: &str) -> Vec<u8>` (browser-side procedural Foley playback via Web Audio API!).
  - Optimize bundle size: `opt-level = "s"` / `"z"` option + `wasm-opt -O3` (target **`< 1.8 MB` gzipped**).
  - Optional: WebWorker pool API for parallel frame rendering during browser video export.
- **Verification:**
  - `wasm-pack build --target web --release` succeeds with 0 errors; smoke test `compile_yaml` + `render_frame_rgba` returning valid non-empty RGBA buffer in Node/headless browser.

### Step 10.3 — Browser Live Playground (`web/`)
- **Goal:** Build a sleek, zero-backend interactive website ready to deploy on GitHub Pages / Cloudflare Pages / Vercel where users can literally say *"Whoa, try this 2D engine in your browser!"*.
- **Dependencies:** Step 10.2.
- **Files to Create:** `web/` (Vite + TypeScript + minimal dark studio UI).
- **Technical Spec:**
  - **Left Pane:** YAML Beat-Sheet editor (CodeMirror/Monaco) with live schema validation, red error gutter, drag-and-drop PNG/SVG/SRT/audio uploader.
  - **Right Pane:** Real-time `<canvas>` player, play/pause, frame scrubber, speed selector (`0.25×`–`2×`), theme switcher (instant 5-theme toggle including `manga_bw`!), resolution preview toggle (`16:9` / `9:16` / `1:1`).
  - **Preset Gallery:** 1-click switch between iconic demos (*500-Dot Lorenz Butterfly Chaos*, *Sakuga Sword Clash*, *Manhwa Panel Pop-Out*, *Storm & Lightning*, *Bio/Neuro Explainer*).
  - **Client-Side Export:** Save PNG snapshot + export WebM/MP4 right inside the browser (via WebCodecs API or `MediaRecorder` + synthesized Foley Web Audio stream!).
  - **Shareable Links:** compress YAML into URL hash (`#s=<base64-deflate>`) so users can share animations as a single link!
- **Verification:**
  - Run `npm run build` producing static `web/dist/`; test loading every preset, scrubbing, switching themes, dragging a PNG sprite, and exporting a PNG frame.

### Step 10.4 — Open-Source Launch Kit & 4 Flagship Showcases
- **Goal:** Package the repository so developers, mangaka, and content creators immediately understand it, star it, install it, and start creating.
- **Dependencies:** Step 10.3.
- **Files to Create / Modify:** `schemas/beatsheet_v2.schema.json`, `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `README.md`, `LICENSE` (MIT/Apache-2.0 dual recommended), `showcase/v2_flagships/`.
- **Technical Spec:**
  - **Auto-generated JSON Schema** (`schemars` or script) so VS Code gives full hover docs & YAML autocomplete out of the box.
  - **GitHub Actions CI:**
    - `ci.yml`: run `cargo test --workspace`, check `wasm32` build, build `web/`.
    - `release.yml`: tagged releases build prebuilt native binaries for Windows (`x86_64`), macOS (`arm64` + `x86_64`), Linux (`x86_64`), and auto-deploy `web/dist/` to GitHub Pages.
  - **4 Flagship Showcase Videos** (rendered locally with `ink_engine v2/v3` and embedded as crisp WebP/GIF/MP4 previews in `README.md`):
    1. **True 500-Dot Butterfly Chaos (`9:16`, Kurzgesagt + Rainbow Bloom + Your Synced Voiceover & Big Karaoke Captions)**
    2. **Sakuga Sword Duel (`16:9`, Tinted Engraving / Ufotable Rim-Light + Elemental Ribbons + Yutapon Cubes + Kurokoma Impact Frames)**
    3. **Animated Manhwa Chapter (`9:16`, `manga_bw` + Slanted Panels + Pop-Out Blade + Halftone Screentones + Kinetic SFX + Cutout Mesh Hair)**
    4. **Science / Neuro Explainer (`1:1`, Blueprint + SVG Morph + Audio-Reactive Waveform + BGM Auto-Ducking)**
- **Verification:**
  - Clean `README.md` with hero banner, "Try Live in Browser" button, 3-line Quickstart, showcase gallery, and full links to `NEON_DSL_SPEC.md`, `AGENTS.md`, and `NEXT_UPDATE_V2.md`.

---

## 5. Recommended First Sprint (Quickest Wow Factor)

If you want the **biggest visible leap** in the shortest time next week, execute sub-steps in this exact order:

1. **Step 2.1 + 2.2** — Big Shorts `--srt-scale` + bold outline / word-by-word karaoke captions *(instant mobile readability win!)*
2. **Step 1.1 + 1.2** — Layer lifecycle (`t_in`/`t_out`/blend modes/z-index) + keyframe tracks *(unlocks real editing!)*
3. **Step 3.1** — Transparent RGBA PNG `sprite` prop *(unlocks ANY illustration immediately — zero new crates!)*
4. **Step 5.1** — Quarter-res Bloom / Emissive Buffer *(makes everything look cinematic!)*
5. **Step 6.2 + 6.3** — True 500-dot **Lorenz Butterfly Chaos** + real **Storm Clouds / Branching Lightning / Rain** *(remake your Butterfly Effect Short from just your audio + `.srt` as the first v2 benchmark!)*

After that, roll straight into **Step 4 (Mangaka Ink & Screentones)** → **Step 7 (Sakuga VFX)** → **Step 8 (Manhwa Panels & Cutout Rigs)** → **Step 9 (Pro Audio v2)** → **Step 10 (GitHub + Live WebAssembly Playground)**.
