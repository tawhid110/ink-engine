# `ink_engine` — Cumulative Planner Sync Report (Part 4 → Visual Upgrade Part 5)

**Prepared for:** Main Planner AI / Architect  
**Date:** 2026-12-24  
**Engine:** `ink_engine v0.1.0` (pure-CPU Rust, `tiny-skia 0.12`, `fontdue 0.9.5`, release build: `opt-level = 3`, `lto = "thin"`, `target-cpu=haswell`, `jobs = 4`, single-threaded)  
**Hardware:** HP ZBook Firefly G7 (i5 10th Gen 4C/8T, 16 GB RAM, Intel UHD `h264_qsv`)  
**Installed binary:** `C:\Users\hp\.cargo\bin\ink_engine.exe`  
**Compiler warnings:** **0 rustc warnings** (`cargo test --release --offline` & `cargo build --release --offline`)  
**Tests:** `cargo test --release --offline` — **23/23 passed (`0.84s`)**  
**Scene compatibility:** **12/12 existing JSON scenes** (`demos/demo_anime.json`, `benchmarks/scene_01..06.json`, `showcase/part_1_demo/scene_part1_bugfix_qa.json`, `showcase/part_2_demo/scene_part2_props_qa.json`, `showcase/part_3_demo/scene_part3_vfx_qa.json`, `showcase/part_4_demo/scene_part4_styles_lineup.json`, `showcase/part_4_demo/scene_part4_characters_qa.json`) verified by `schema::tests::all_existing_json_scenes_deserialize_and_validate` + new Part 5 QA scene.

---

## 1. Part 5 Deliverables Summary (All 4 Items Complete)

1. **Unified Deterministic `BreakEvent` Schema (`src/schema.rs`):**
   - Added `BreakMode::{Shatter, Rupture}` and reusable optional `BreakEvent { mode, crack_at, break_at, impact_point, shard_count, force, seed }`.
   - Hardened `Scene::validate()` via `validate_break_event(...)` rejecting negative/non-finite `crack_at`, `break_at < crack_at`, non-positive/non-finite `force`, and non-finite `impact_point` (plus `fill_level in 0..=1` on `GlassBottle` and `radius > 4.0`, `wobble_hz >= 0.0` on `MembraneOrb`).
2. **Brittle Fracture Mode (`shatter`, `src/fracture.rs` + `src/render.rs`):**
   - **Stress & Creak (`crack_at..break_at`):** Escalating micro-tremor shake (`stress_tremor`) + procedural branching crack network (`draw_stress_cracks`) clipped strictly inside the prop silhouette via exact 2D ray-polygon intersection (`ray_polygon_exit`, zero `Mask` allocation!) with secondary forks, concentric spiderweb rungs past `0.55`, dark ink seams, and glowing fracture underlines in `Blueprint`/`KurzgesagtVector`.
   - **Shatter (`t >= break_at`):** Slices any polygon radially around `impact_point` into non-overlapping inner/outer ring shards (`slice_polygon_into_shards`), simulates each shard analytically (`simulate_shard`: burst velocity, horizontal drag, gravity, spin, exact quadratic `ground_y` bounce + sliding friction), renders faceted 2-tone shading + shimmering glass specular streaks, emits glass glint sparks + brief 4-point flare, and splashes 18 liquid droplets when filled.
   - Wired `break_event: Option<BreakEvent>` onto existing `Chamber` schematics as well.
3. **Organic Rupture Mode (`rupture`, `src/fracture.rs`):**
   - **Swell & Tension (`crack_at..break_at`):** Elastic radial swell (`1.0 → 1.18`), localized tear-point bulge, thinning double-wall bilayer highlight, hot tear-site glow, and radiating tension stress lines.
   - **Tear, Recoil & Spray (`t >= break_at`):** Splits the membrane ring open at `rupture_angle`, curls both torn bilayer tips elastically backward (`evaluate_rupture`), radiates a soft expanding pressure ring, and sprays directional viscous-drag **2-tone cel-shaded teardrop droplets** (with velocity-aligned tails!) and translucent **micro-bubbles**.
4. **Two Dedicated Breakable Prop Primitives (`src/schema.rs` + `src/fracture.rs` + `src/render.rs`):**
   - **`glass_bottle`:** Tapered lab flask / potion vial with cork stopper, translucent glass tint, animated meniscus liquid fill + rising micro-bubbles, diagonal specular streaks, stress cracks, and shatter + liquid splash physics.
   - **`membrane_orb`:** Pressurized organic vesicle / proto-cell with wobbling 32-vertex double-wall lipid bilayer, translucent interior + 2-tone shadow crescent, floating nucleus & 3 organelles, glossy specular arc, swelling tension lines, and native `rupture` recoil + fluid spray.

**Scope guardrails respected:** Biological cell cast (neutrophils/RBCs), Neon beat-sheet DSL, audio muxing, lazy font loading, and `rayon` parallelism were NOT touched. Zero per-shard `Mask` allocations; 100% pure analytical determinism; all M2A/Part 1–4 caches preserved.

---

## 2. Performance Comparison: Part 4 vs. Part 5 (1920×1080 @ 30 FPS, `h264_qsv`)

| Deliverable / Scene | Theme | Frames | Render Time | Eff. FPS | ms/frame | Peak RAM | Size | Bitrate | Encoder | Fallbacks |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :--- | ---: |
| **Part 4** `scene_part4_characters_qa.json` (`part4_kurzgesagt_vector.mp4`) | `kurzgesagt_vector` | 120 | `5.81s` | `20.65` | `48.42` | `76.81 MB` | `2.15 MB` | `4.50 Mbps` | `h264_qsv` | **0** |
| **Part 5** `scene_part5_fracture_qa.json` ([`part5_kurzgesagt_vector.mp4`](file:///d:/work/ink%20engine/ink_engine/showcase/part_5_demo/part5_kurzgesagt_vector.mp4)) | `kurzgesagt_vector` | **135** | **`7.13s`** | **`18.93`** | `52.81` | `77.49 MB` | `1.93 MB` | `3.59 Mbps` | `h264_qsv` | **0** |
| **Part 4** `scene_part4_characters_qa.json` (`part4_tinted_engraving.mp4`) | `tinted_engraving` | 120 | `9.78s` | `12.27` | `81.50` | `76.55 MB` | `2.94 MB` | `6.17 Mbps` | `h264_qsv` | **0** |
| **Part 5** `scene_part5_fracture_qa.json` ([`part5_tinted_engraving.mp4`](file:///d:/work/ink%20engine/ink_engine/showcase/part_5_demo/part5_tinted_engraving.mp4)) | `tinted_engraving` | **135** | **`9.35s`** | **`14.44`** | **`69.26`** | `76.48 MB` | `2.97 MB` | `5.54 Mbps` | `h264_qsv` | **0** |

### Performance Notes
- **Zero-mask fracture efficiency:** Adding live stress cracks, 14 bouncing glass shards, 18 splashing droplets, glowing vesicle rupture, recoiling bilayer flaps, and 22 teardrop droplets/bubbles added only `+4.4 ms/f` in `kurzgesagt_vector` (`18.93 FPS`), while `tinted_engraving` actually improved to **`14.44 FPS` (`69.26 ms/f`)**!
- **Flat memory:** Peak RAM held steady at **`76.48–77.49 MB`**.
- **Contact sheets:** `part5_fracture_sheet.png` **`0.35s`**; `part5_themes_sheet.png` (all 4 themes) **`1.23s`**.

---

## 3. Visual QA & Polish Applied

During inspection of the initial Part 5 sheets, we applied 3 crisp polish improvements before exporting the final MP4s:
1. Tightened camera panning (`target.x: 860..1065 → 935..985`, `zoom: 1.0..1.03`) and nudged `BRITTLE SHATTER` (`x: 120 → 140`) & `PRESSURE // RUPTURE` (`x: 1445 → 1425`) so **zero HUD panels clip** across the entire 4.5s timeline.
2. Raised `vesicle_span` bracket (`y: 480 → 442`, `offset: -46 → -26`) and nudged `rupture_label` leader anchor (`[1388, 520]`) so the bracket clears the maximum swelled (`1.18×`) membrane orb cleanly.
3. Added velocity-aligned teardrop tails on fast rupture droplets and removed the 2 minor warnings in `src/fracture.rs` (`unused_parens` & unused `RuptureDroplet::vel`).

### Verified Artifacts in `showcase/part_5_demo/`
- [`scene_part5_fracture_qa.json`](file:///d:/work/ink%20engine/ink_engine/showcase/part_5_demo/scene_part5_fracture_qa.json) — 4.5s @ 1080p30 scene staging glass bottle shatter (hero slash @ `1.47s`) + pressurized membrane orb rupture (@ `2.55s`) + spiking waveform.
- [`part5_fracture_sheet.png`](file:///d:/work/ink%20engine/ink_engine/showcase/part_5_demo/part5_fracture_sheet.png) — 2×2 keyframe progression (`kurzgesagt_vector`, `1.35s` cracks, `1.58s` shatter burst, `2.38s` shards on floor + swelling orb, `2.82s` rupture recoil + droplet spray + spike, `0.35s`).
- [`part5_themes_sheet.png`](file:///d:/work/ink%20engine/ink_engine/showcase/part_5_demo/part5_themes_sheet.png) — 2×2 4-theme comparison at `t = 2.75s` (`1.23s`).
- [`part5_kurzgesagt_vector.mp4`](file:///d:/work/ink%20engine/ink_engine/showcase/part_5_demo/part5_kurzgesagt_vector.mp4) — 4.5s, 1080p30, `h264_qsv`, **`7.13s` (`18.93 FPS`)**, `1.93 MB`.
- [`part5_tinted_engraving.mp4`](file:///d:/work/ink%20engine/ink_engine/showcase/part_5_demo/part5_tinted_engraving.mp4) — 4.5s, 1080p30, `h264_qsv`, **`9.35s` (`14.44 FPS`)**, `2.97 MB`.
- [`PART5_SYNC_REPORT.md`](file:///d:/work/ink%20engine/ink_engine/showcase/part_5_demo/PART5_SYNC_REPORT.md) — This report.

---

## 4. Recommended Next Targets (Parts 6–7)

- **Part 6 (Biological Cell Cast & High-Level Neon Beat-Sheet DSL):** Neutrophils, RBCs, platelets, macrophages, pathogens, vessels — building directly on Part 5's `membrane_orb` + `rupture` physics.
- **Part 7 (Audio, Bangla Text & Performance Pass):** FFmpeg `--audio vo_master.wav` muxing, `cosmic-text`/HarfBuzz Bangla `.srt` captions, lazy font loading (reclaims ~45 MB RAM on text-free scenes), direct 2D polygon-line hatching clip for `scene_06`-class Blueprint renders, and optional `rayon` frame-batch parallelism.
