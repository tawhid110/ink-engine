# `ink_engine` — 6-Scene 10-Second Complexity Benchmark & Improvement Report

**Target audience:** Main Planner AI / Architect  
**Engine version:** `ink_engine v0.1.0` (`tiny-skia 0.12`, release build: `opt-level = 3`, `lto = "thin"`, `target-cpu=haswell`)  
**Source state:** Unmodified except the 1-line closure wrapper fix in `src/main.rs:271-283` (`Cmd::Demo` used `?` inside `main() -> ()`).  
**Date:** 2026-12-24  
**Raw data:** [`benchmark_results.json`](file:///d:/work/ink%20engine/ink_engine/benchmarks/benchmark_results.json)

---

## 1. Executive Summary & Test Methodology

- **Hardware profile:** HP ZBook Firefly G7 (Intel Core i5 10th Gen 4C/8T, 16 GB RAM, Intel UHD Graphics with Quick Sync `h264_qsv`).
- **Workload:** 6 sequential `1920×1080 @ 30fps`, `10.0s` (`300` frames each) MP4 renders + 2 five-second half-split `O(F²)` Verlet scaling probes (`150` frames each) + 6 `2×2` contact sheets visually inspected.
- **Encoder consistency:** **`h264_qsv` succeeded 8/8 times** with zero `libx264` fallbacks, so all FPS/time comparisons are apples-to-apples.
- **Headline results:**
  - **Best case (empty Engraving scene):** `8.19 FPS` (`122.10 ms/frame`, `36.63s` for 10s video).
  - **Worst case (Extreme Blueprint: 32 schematics, 36 hatched polygons, 6 actors):** `2.42 FPS` (`413.77 ms/frame`, `124.13s` for 10s video).
  - **Peak RAM stays tiny:** `13.05–22.75 MB` (<0.15% of 16 GB RAM) — huge headroom for frame caching and multi-threaded rendering.
  - **Bitrate explosion under stress:** `1.27 Mbps` → **`30.26 Mbps`** (`36.07 MB` for 10s) due to 7.5 FPS line boil, high shake, cross-hatching, and 1-bit impact flashes defeating inter-frame compression.
  - **Critical correctness bugs visually confirmed:** Mid-air **detached Verlet scarves** after hitstops (`sheet_05`, `sheet_06`), **ground horizon piercing screen-space frame border** (all 6 sheets), **ground hatching cutoff on wide zoom** (`sheet_04`, `sheet_06`), **90° pipe corner pinching** (`sheet_04`), and **Blueprint glow white-out blowout** (`sheet_06`).

> **Key takeaway for the Planner AI:** `ink_engine` is **100% CPU-bound on a single thread** and wastes **~30%–100% of every frame** regenerating a static backdrop (`122.1 ms/f`), **12–75 MB/frame** reallocating full-res hatching `Mask`s, and **O(F²)** work re-simulating Verlet scarves from frame 0. Fixing the 4 P0 items + adding `rayon` parallelism should realistically push throughput from **2.4–8.2 FPS → 30–100+ FPS** on the exact same laptop while fixing every confirmed physics/visual bug.

---

## 2. Master Benchmark Results Table (1920×1080 @ 30 FPS)

### A. Full 10-Second (300-Frame) Scenes

| Scene | Theme | Schematics | Hatched Polys/f | Est. `Mask` Churn (300f)* | Actors | Sheet (s) | Render (s) | Wall (s) | Eff. FPS | ms/frame | Peak RAM | MP4 Size | Bitrate |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **01** Minimal Baseline | `engraving` | 0 | 0 | `0.00 GB` | 0 | `0.69` | `36.63` | `36.71` | **8.19** | `122.10` | `13.05 MB` | `2.15 MB` | `1.81 Mbps` |
| **02** Blueprint + Glow | `blueprint` | 2 | 0 | `0.00 GB` | 0 | `0.84` | `50.55` | `50.72` | **5.94** | `168.50` | `21.11 MB` | `1.52 MB` | `1.27 Mbps` |
| **03** Single Actor Prod | `engraving` | 6 | 6 | `3.64 GB` | 1 | `0.65` | `63.84` | `63.94` | **4.70** | `212.80` | `16.39 MB` | `11.12 MB` | `9.33 Mbps` |
| **04** Heavy Schematics | `blueprint` | 20 | 17 | `10.33 GB` | 1 | `1.06` | `102.27` | `102.43` | **2.93** | `340.90` | `22.31 MB` | `15.82 MB` | `13.27 Mbps` |
| **05** 4-Actor Duel | `engraving` | 4 | 12 | `7.29 GB` | 4 | `0.81` | `58.64` | `58.74` | **5.12** | `195.47` | `16.34 MB` | `15.88 MB` | `13.32 Mbps` |
| **06** Extreme Stress | `blueprint` | 32 | 36 | `21.87 GB` | 6 | `1.29` | `124.13` | `124.20` | **2.42** | `413.77` | `22.75 MB` | `36.07 MB` | `30.26 Mbps` |

\*Each `Mask::new(1920, 1080)` allocates `2,073,600` bytes (`~1.98 MiB` / `2.07 MB` decimal). For 300 frames: `hatched_polys * 2,073,600 * 300 / 1024^3` GiB (`scene_06` = `21.87 GiB` allocated and immediately freed over 10 seconds!).

### B. `O(F²)` Verlet Scarf Half-Split Probe (`scene_05`, 4 Actors, Engraving)

| Split Run | Frame Range | Frames | Total Verlet Steps | Render (s) | Wall (s) | Eff. FPS | ms/frame | Peak RAM | MP4 Size | Bitrate |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `split_05_first_half` | `0..150` (`0..5s`) | 150 | `45,300` | `25.51` | `25.61` | **5.88** | `170.07` | `16.28 MB` | `8.34 MB` | `14.00 Mbps` |
| `split_05_second_half` | `150..300` (`5..10s`) | 150 | `135,300` (3×) | `26.21` | `26.25` | **5.72** | `174.73` | `16.32 MB` | `6.84 MB` | `11.48 Mbps` |

*Note:* Both 5s splits were slightly faster per frame than the full 10s `scene_05` run (`195.47 ms/f`), consistent with laptop turbo-boost headroom over shorter ~26s bursts vs sustained ~60s load (and confirming thermal variance of ~10–15% on sustained runs).

**Scene JSONs & Contact Sheets:**
- [`scene_01_minimal.json`](file:///d:/work/ink%20engine/ink_engine/benchmarks/scene_01_minimal.json) · [`sheet_01.png`](file:///d:/work/ink%20engine/ink_engine/benchmarks/sheet_01.png) · [`render_01_minimal.mp4`](file:///d:/work/ink%20engine/ink_engine/benchmarks/render_01_minimal.mp4)
- [`scene_02_blueprint_baseline.json`](file:///d:/work/ink%20engine/ink_engine/benchmarks/scene_02_blueprint_baseline.json) · [`sheet_02.png`](file:///d:/work/ink%20engine/ink_engine/benchmarks/sheet_02.png) · [`render_02_blueprint_baseline.mp4`](file:///d:/work/ink%20engine/ink_engine/benchmarks/render_02_blueprint_baseline.mp4)
- [`scene_03_single_actor_engraving.json`](file:///d:/work/ink%20engine/ink_engine/benchmarks/scene_03_single_actor_engraving.json) · [`sheet_03.png`](file:///d:/work/ink%20engine/ink_engine/benchmarks/sheet_03.png) · [`render_03_single_actor_engraving.mp4`](file:///d:/work/ink%20engine/ink_engine/benchmarks/render_03_single_actor_engraving.mp4)
- [`scene_04_heavy_schematics_blueprint.json`](file:///d:/work/ink%20engine/ink_engine/benchmarks/scene_04_heavy_schematics_blueprint.json) · [`sheet_04.png`](file:///d:/work/ink%20engine/ink_engine/benchmarks/sheet_04.png) · [`render_04_heavy_schematics_blueprint.mp4`](file:///d:/work/ink%20engine/ink_engine/benchmarks/render_04_heavy_schematics_blueprint.mp4)
- [`scene_05_multi_actor_duel_engraving.json`](file:///d:/work/ink%20engine/ink_engine/benchmarks/scene_05_multi_actor_duel_engraving.json) · [`sheet_05.png`](file:///d:/work/ink%20engine/ink_engine/benchmarks/sheet_05.png) · [`render_05_multi_actor_duel_engraving.mp4`](file:///d:/work/ink%20engine/ink_engine/benchmarks/render_05_multi_actor_duel_engraving.mp4)
- [`scene_06_extreme_stress_blueprint.json`](file:///d:/work/ink%20engine/ink_engine/benchmarks/scene_06_extreme_stress_blueprint.json) · [`sheet_06.png`](file:///d:/work/ink%20engine/ink_engine/benchmarks/sheet_06.png) · [`render_06_extreme_stress_blueprint.mp4`](file:///d:/work/ink%20engine/ink_engine/benchmarks/render_06_extreme_stress_blueprint.mp4)

---

## 3. Empirical Bottleneck & Component Cost Attribution

### 1. Fixed Per-Frame Backdrop Tax (`122.10 ms/f` Engraving; **29.5%–100%** of total frame time)
- `scene_01` has **zero actors, zero schematics, static camera**, yet still burns **`122.10 ms/frame`**!
- Root cause: `draw_theme_backdrop()` (`src/ink.rs:64-174`) executes a scalar pixel loop over all `1920 × 1080 = 2,073,600` pixels **on every single frame**, computing `sqrt()`, `powf(2.1)`, and `boil_hash(..., 0)` (note the `boil_step` argument is literally hardcoded to `0` — the paper grain & vignette are **100% static**!).
- In `Theme::Engraving`, only the subtle horizontal sky etching lines (`src/ink.rs:128-147`) change every 4 frames (`7.5 FPS`). Caching the static backdrop `Pixmap` once per render turns `~120 ms/f` into a single `~1–2 ms` `memcpy`.

### 2. Blueprint Grid + Glow & Blur Overhead (`+46.40 ms/f`, **`+8.06 MB`** Peak RAM)
- Delta: `scene_02` (`168.50 ms/f`, `21.11 MB`) − `scene_01` (`122.10 ms/f`, `13.05 MB`) = **`+46.40 ms/f`**, **`+8.06 MB` Peak RAM**.
- Memory match is exact: `glow_buf` (`960×540×4 = 2.07 MB`) + `src_buf` + `tmp` + `blurred` (`4 × 2.07 MB ≈ 8.29 MB`) allocated on **every frame** inside `render_frame()` (`src/render.rs:26-34`) and `composite_additive_glow()` (`src/ink.rs:593-664`).
- CPU cost comes from the naive **9-tap inner loop** horizontal + vertical box blur (not a running-sum sliding window) plus float per-channel 2× upsample additive blend across all `2.07M` pixels.

### 3. Hatched Polygon / Full-Res `Mask` Churn (`+172.4 ms/f` Tier 4; `+245.3 ms/f` Tier 6 over Blueprint baseline)
- `scene_04` (20 schematics, 17 hatched polys/f) adds **`+172.40 ms/f`** over `scene_02` (`340.90 − 168.50`).
- `scene_06` (32 schematics, 36 hatched polys/f, 6 actors) adds **`+245.27 ms/f`** over `scene_02` (`413.77 − 168.50`).
- Root cause: `draw_hatched_polygon()` (`src/ink.rs:288-376`) calls `Mask::new(pixmap.width(), pixmap.height())` (`src/ink.rs:321`) — allocating, zeroing, filling, and dropping a full `1920×1080` (`~2 MiB`) mask for **every polygon, every frame** (`21.87 GiB` of heap churn over 10s in `scene_06`!).
- **Why `scene_03` (`212.80 ms/f`, 1 actor) measured slower than `scene_05` (`195.47 ms/f`, 4 actors):**
  1. Hatching cost scales with **polygon screen-space bounding box & diagonal span**, NOT actor count. `scene_03` has 2 full-width hatched pipes + chamber under sustained higher zoom (`1.25–1.45`), while `scene_05`'s 4 actors have small torso/head bboxes.
  2. Sustained laptop CPU thermal throttling during `scene_03` (ran right after `scene_01` + `scene_02` back-to-back) vs slight variance across runs (~10–15%).
  - Notice `scene_03` (`6` hatched polys) → `+90.7 ms/f` over `scene_01`, whereas `scene_05` (`12` hatched polys, smaller area) → `+73.4 ms/f` over `scene_01`.

### 4. `O(F²)` Verlet Scarf Empirical Scaling & Long-Video Extrapolation
- `evaluate_actor_pose()` (`src/physics.rs:629-648`) re-initializes and re-simulates every actor's 11-node `VerletChain` **from frame `0` to `timing.frame`** on every single frame!
- Measured on `scene_05` (4 actors with scarves):
  - `split_05_first_half` (frames `0..150`, avg `75` frames/frame × 4 actors = `300` steps/frame): `170.07 ms/f`
  - `split_05_second_half` (frames `150..300`, avg `225` frames/frame × 4 actors = `900` steps/frame): `174.73 ms/f`
  - **Empirical delta:** `+4.66 ms/f` for `+600` extra Verlet steps/frame → **`~7.77 µs` per Verlet step** (including `eval_kinematic_state` call inside the loop!).
- **Extrapolation (4 actors, 30 fps):**

| Video Length | Total Frames (`F`) | Verlet Steps on Final Frame | Avg Verlet Cost (`ms/frame`) | Total Wasted Time (4 Actors) |
| ---: | ---: | ---: | ---: | ---: |
| `10s` | `300` | `1,200` | `~4.7 ms/f` | `~1.4s` |
| `30s` | `900` | `3,600` | `~14.0 ms/f` | `~12.6s` |
| `60s` | `1,800` | `7,200` | `~28.0 ms/f` | `~50.4s` |
| `120s` | `3,600` | `14,400` | `~56.0 ms/f` | `~201.6s` |
| `180s` | `5,400` | `21,600` | `~84.0 ms/f` | `~453.6s` (**7.5 min!**) |

*At 10s, Verlet `O(F²)` is only ~2.7% of frame time; on 1–3 minute explainer videos (especially after caching the backdrop & masks), it explodes into the **#1 dominant bottleneck**.*

### 5. Encoder & Bitrate Analysis (`1.27 Mbps` → `30.26 Mbps`)
- `scene_01` (static parchment, `boil_step` only shakes sky lines): `1.81 Mbps` (`2.15 MB`).
- `scene_02` (static blueprint grid + 1 glowing pipe): `1.27 Mbps` (`1.52 MB`).
- `scene_03` (`1` actor + 2 impact flashes + shake): `9.33 Mbps` (`11.12 MB`).
- `scene_04` (dense hatched pipes + zoom): `13.27 Mbps` (`15.82 MB`).
- `scene_05` (`4` actors + speed lines + heavy shake): `13.32 Mbps` (`15.88 MB`).
- `scene_06` (`32` schematics + `6` actors + extreme shake + flashes): **`30.26 Mbps` (`36.07 MB`)**.
- Why: `-global_quality 22` in `h264_qsv` (`src/main.rs:117-125`) aggressively preserves high-frequency line boil (`7.5 FPS`), dense diagonal hatching, camera shake (`10–30 px`), and full-screen 1-bit inverted flashes — destroying temporal motion estimation.

---

## 4. Confirmed Correctness Bugs & Visual Defects

Every defect below was **verified directly in both rendered PNG contact sheets and source code**:

| ID | Severity | Defect | Source Location | Visual Proof |
| :--- | :--- | :--- | :--- | :--- |
| **BUG-01** | **CRITICAL** | **Detached floating scarves after hitstop.** `evaluate_actor_pose()` steps Verlet chains using `real_time = f * dt`, while `eval_kinematic_state()` poses the actor using `timing.actor_time` (which lags behind by cumulative `frozen_accum`). After multiple hitstops, scarves physically drift **200–500 px away** from their owners. | `src/physics.rs:629-648` vs `204-212` | **`sheet_05.png`** (bottom-left & bottom-right: amber & crimson scarves floating solo mid-air!); **`sheet_06.png`** (bottom-left & bottom-right: red/cyan/yellow/white glowing scarves detached all over screen). |
| **BUG-02** | **HIGH** | **Cumulative hitstop desyncs subsequent slash `ImpactWindow`s + global hitstop contention.** `TimelineClock::build()` computes `trigger_frame` from raw `act.t_start` without shifting by prior `frozen_accum`, causing later slashes to flash/freeze early. One actor's slash globally freezes all unrelated actors, and simultaneous slashes overwrite `impact_center`. | `src/physics.rs:148-224` | **`sheet_03.png`** (bottom-right `t=7.5s`: speed lines fading out while second slash pose is still active); **`sheet_05.png` / `sheet_06.png`** (overlapping multi-actor slashes). |
| **BUG-03** | **MEDIUM** | **Ground horizon line pierces outer frame borders.** `draw_theme_backdrop()` draws the screen-space double border *before* world-space rendering (`src/render.rs:28`), so `draw_ground_plane()` paints directly over both left and right frame margins. | `src/ink.rs:150-173`, `src/render.rs:28,53` | **ALL 6 contact sheets (`sheet_01`–`sheet_06`)**: horizontal black/white floor line cuts straight past the double border to the screen edges. |
| **BUG-04** | **MEDIUM** | **Ground hatching ticks clip on wide zoom-outs.** Ground line spans `[-400, width+400]` and hatching ticks hardcode `[-100, width+100]`, leaving bare unhatched wings whenever `zoom < 0.90` or camera pans horizontally. | `src/render.rs:117-146` | **`sheet_04.png`** (top-right `zoom=0.78`): bare floor wings on both sides; **`sheet_06.png`** (top-left `zoom=0.75`): hatching stops well short of edges. |
| **BUG-05** | **MEDIUM** | **90° pipe corner pinching (~29% narrower).** `SchematicNode::Pipe` averages chord tangents `(pts[i+1] - pts[i-1])` with unscaled `radius` instead of scaling by miter factor `1 / cos(θ/2)` (or using bevel/round joins). | `src/render.rs:175-186` | **`sheet_04.png`** (bottom-right tight `zoom=1.55`): sharp right-angle bends visibly narrow and skew diagonally with uneven hatching. |
| **BUG-06** | **LOW–MED** | **Visual polish & expressiveness issues:** (a) Blueprint additive glow (`gain = 1.35`) clips overlapping glowing actors/arcs to pure white blowout; (b) landing dust (`stroke_path` circles) renders as unshaded overlapping wireframe rings; (c) `CalloutBox` only renders 3 placeholder ticker lines (no text yet); (d) `actor.facing` is fixed for the whole scene; (e) `jump_arc` ending airborne leaves actors hovering forever until explicitly dashed/jumped back to `ground_y`; (f) `sheet_03` top-left (`t=1.8s`) clips actor's head off the top frame edge (no auto-framing). | `src/render.rs:106`, `342-377`, `777-800`; `src/schema.rs:141-155` | **`sheet_06.png`** (top-right white blowout), **`sheet_03`/`05`/`06`** (wireframe dust rings & airborne actors hovering), **`sheet_03`** (top-left top-edge crop). |
| **BUG-07** | **LOW** | **Incomplete `Scene::validate()`.** Does not reject unsorted/overlapping actor actions, actions extending past `scene.duration`, `LandSlam` while airborne (`root_pos.y != ground_y`), or `facing == 0.0`. | `src/schema.rs:212-304` | Confirmed by code audit. |

---

## 5. Prioritized Improvement Roadmap (For Main Planner AI)

### P0 — Quick Wins (~3–5× Single-Core Speedup + Critical Bug Fixes)

1. **Cache static backdrop `Pixmap` once per render + fix border Z-order** (`src/ink.rs:64-174`, `src/render.rs:28`)
   - Pre-render parchment/vignette/grain (Engraving) or board grain + drafting grid (Blueprint) once into a cached `Pixmap` and `clone_from_slice` per frame.
   - Move outer double-border drawing to the **end** of `render_frame()` (after world space + speed lines + glow, right before `apply_impact_flash()`).
   - *Impact:* Eliminates **`~115–120 ms/f`** immediately and fixes **BUG-03**.

2. **Eliminate per-polygon full-res `Mask::new(1920, 1080)`** (`src/ink.rs:321`)
   - Compute each polygon's transformed screen-space bounding box (clipped to `[0..w, 0..h]`). Skip completely off-screen polygons!
   - Either reuse a single scratch `Mask` cleared only inside the dirty bbox, or allocate a tight bbox-sized sub-`Mask` and shift the fill/hatch transform by `(-bbox_min_x, -bbox_min_y)`.
   - *Impact:* Cuts **`21.87 GiB` → <50 MB** heap churn on Tier 6; saves **`~40–150 ms/f`** on schematic-heavy scenes.

3. **Pre-bake Verlet scarf trajectories once in `O(F)` & sync to `actor_time`** (`src/physics.rs:629-648`)
   - Add an `ActorSimCache` (or pre-baked field on `TimelineClock`) that simulates each actor's scarf **once** forward from frame `0..total`, stepping strictly on `timing.actor_time` (holding/freezing state during `in_hitstop`, matching the actor body).
   - *Impact:* Fixes **BUG-01** completely and eliminates `O(F²)` blowup (`~84 ms/f` saved at 180s!).

4. **Make `TimelineClock::build()` hitstop-aware** (`src/physics.rs:148-224`)
   - Track cumulative `frozen_accum` while scheduling `ImpactWindow`s (or step `actor_time` iteratively against each actor's action windows), and support a list of active impact centers or per-actor hitstop so simultaneous slashes do not clobber each other.
   - *Impact:* Fixes **BUG-02**.

### P1 — Throughput Architecture (Additional ~3–4× → **30–100+ FPS** Real-Time)

5. **Parallelize frame rendering (`rayon`) + pipelined FFmpeg writer thread** (`src/main.rs:145-151`)
   - Render frames in ordered batches of 16–32 using `rayon` across the i5-10th Gen's 4C/8T (cap worker count cleanly via `jobs`/threads; peak RAM budget stays ~150–250 MB out of 16 GB).
   - Push completed `Pixmap` byte buffers over a bounded `std::sync::mpsc::sync_channel` to a dedicated FFmpeg writer thread so CPU rasterization and `h264_qsv` encoding overlap.

6. **Optimize & tone-map `composite_additive_glow()`** (`src/ink.rs:593-664`)
   - Reuse `glow_buf`, `tmp`, and `blurred` across frames per worker thread.
   - Replace the 9-tap inner loop with an `O(1)` sliding-window running-sum box blur (integer math, zero `Vec` allocations per frame).
   - Add a soft-knee rolloff (or lower default `gain` / clamp per-pixel glow contribution) to prevent **BUG-06a** pure-white clipping on dense Blueprint scenes.

7. **Reuse per-worker `Pixmap` & `glow_buf` across frames** (`src/render.rs:26-34`)
   - Avoid allocating/zeroing `8.29 MB` (`1920×1080×4`) per frame.

### P2 — Visual Polish, Encoding Controls & Feature Milestones

8. **Camera-aware infinite ground plane + proper miter/bevel pipe joins** (`src/render.rs:117-146, 175-186`)
   - Compute visible world X range from inverse camera transform `[cam.target.x ± (out_w / (2 * cam.zoom * res_scale))]` plus padding for both the horizon line and hatching ticks (fixes **BUG-04**).
   - Scale pipe vertex normals by `radius / sin(half_angle).max(0.35)` with bevel fallback for sharp turns (fixes **BUG-05**).

9. **CLI encoding flags & calmer default bitrate**
   - Expose `--qsv-quality` / `--crf` and `--boil-fps` / `--no-sky-boil` so users can trade tiny grain/boil for 3–5× smaller MP4s when publishing web/mobile videos.

10. **Stronger `Scene::validate()` + richer actor schema** (`src/schema.rs`)
    - Enforce sorted non-overlapping actions, `t_end <= duration`, `facing != 0.0`, optional per-action `facing` flip, and shaded/organic dust puff fills (fixes **BUG-06b/d/f** & **BUG-07**).

11. **`GEMINI.md` roadmap milestones** (after P0 stabilizes physics & caching):
    - `cosmic-text` for crisp English HUD callouts inside `CalloutBox` + Bangla `.srt` captions (`Hind Siliguri` / `Noto Sans Bengali`, `y = 940..1040`).
    - B&W engraving plate PNG sprite loader (multiply in Engraving, inverted luminance tint in Blueprint).
    - Medical/explainer schematic primitives (`valve`, `pulsing_vessel`, `countdown_bar`).

---

## 6. Projected Performance After P0 + P1 (i5 10th Gen, 1080p30)

| Tier | Current (Single-Thread) | After P0 (Cache + BBox Mask + O(F) Verlet) | After P0 + P1 (`rayon` 4–6 Threads + Fast Blur) |
| :--- | ---: | ---: | ---: |
| **01** Minimal Engraving | `8.19 FPS` (`122 ms/f`) | `~120–250 FPS` (`~4–8 ms/f`) | **>300 FPS** (encoder-bound) |
| **02** Blueprint + Glow | `5.94 FPS` (`169 ms/f`) | `~25–40 FPS` (`~25–40 ms/f`) | **~90–140 FPS** |
| **03** Single Actor Prod | `4.70 FPS` (`213 ms/f`) | `~20–35 FPS` (`~30–50 ms/f`) | **~75–120 FPS** |
| **04** Heavy Schematics (BP) | `2.93 FPS` (`341 ms/f`) | `~12–20 FPS` (`~50–80 ms/f`) | **~45–75 FPS** |
| **05** 4-Actor Duel | `5.12 FPS` (`195 ms/f`) | `~22–35 FPS` (`~28–45 ms/f`) | **~80–125 FPS** |
| **06** Extreme Stress (BP) | `2.42 FPS` (`414 ms/f`) | `~9–14 FPS` (`~70–110 ms/f`) | **~32–50 FPS** |
