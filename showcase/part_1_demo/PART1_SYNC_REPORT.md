# `ink_engine` — Cumulative Planner Sync Report (M1 → M2A → Visual Upgrade Part 1)

**Prepared for:** Main Planner AI / Architect  
**Date:** 2026-12-24  
**Engine:** `ink_engine v0.1.0` (pure-CPU Rust, `tiny-skia 0.12`, release build: `opt-level = 3`, `lto = "thin"`, `target-cpu=haswell`, `jobs = 4`, single-threaded)  
**Hardware:** HP ZBook Firefly G7 (i5 10th Gen 4C/8T, 16 GB RAM, Intel UHD `h264_qsv`)  
**Installed binary:** `C:\Users\hp\.cargo\bin\ink_engine.exe`  
**Tests:** `cargo test --offline` — **7/7 passed (`0.08s`)**  
**Scene compatibility:** 8/8 validated (`demos/demo_anime.json`, `benchmarks/scene_01..06.json`, `showcase/scene_part1_bugfix_qa.json`).

---

## 1. Cumulative Progress Status (What Is Done vs. What Remains)

| Milestone | Status | Key Deliverables |
| :--- | :---: | :--- |
| **M1 — Baseline & Complexity Suite** | **DONE** | Extracted, fixed 1-line `Cmd::Demo` `?` compile bug, installed on `PATH`, ran 6×10s benchmark suite + `O(F²)` Verlet half-split probe. See [`COMPLEXITY_REPORT.md`](file:///d:/work/ink%20engine/ink_engine/benchmarks/COMPLEXITY_REPORT.md). |
| **M2A — Speed & Physics Plumbing** | **DONE** | Static `BackdropCache`, single reusable dirty-bbox hatching `Mask`, `GlowScratch` reuse + `O(1)` 2-pass separable running-sum blur + soft-clamp (`BUG-06`), linear `O(F)` pre-baked Verlet + per-actor hitstop (`BUG-01`, `BUG-02`). See [`M2A_PERF_REPORT.md`](file:///d:/work/ink%20engine/ink_engine/benchmarks/M2A_PERF_REPORT.md). |
| **Visual Upgrade — Part 1** | **DONE** | `BUG-03`/`04`/`05` fixed, layered structural floor beam, 2-tone cel shading + `ShadowOnly` selective hatching, 4-theme `ThemeConfig` system (`engraving`, `blueprint`, `tinted_engraving`, `kurzgesagt_vector`), `theme-sheet` CLI. *(This report)* |
| **Visual Upgrade — Part 2–5** | **NOT STARTED** | Character rig complexity, typography/`cosmic-text` callouts & Bangla `.srt` captions, smoke/dust VFX, scene DSL expansion, `BUG-07` validation hardening, audio muxing, `rayon` parallelism. |

---

## 2. Bug Tracker Sync (`BUG-01` through `BUG-07`)

| ID | Description | Status | Verified In |
| :--- | :--- | :---: | :--- |
| **BUG-01** | Detached floating Verlet scarves after hitstop | **FIXED (M2A)** | Unit test `hitstop_is_scoped_per_actor_and_scarf_stays_attached` + `sheet_05.png`, `sheet_06.png`, `part1_themes_sheet.png` |
| **BUG-02** | Cumulative hitstop drift & global freeze of bystanders | **FIXED (M2A)** | Unit test + `sheet_03.png` bottom-right (`t=7.5s` speed lines aligned) |
| **BUG-03** | World geometry / ground / speed lines piercing frame borders | **FIXED (Part 1)** | Unit test `border_clip_restores_outer_margin` + `part1_bugfix_sheet.png` (top-left & bottom-right) + `part1_themes_sheet.png` |
| **BUG-04** | Ground hatching cutting off on wide zoom-outs | **FIXED (Part 1)** | `part1_bugfix_sheet.png` top-right (`zoom = 0.55` edge-to-edge beam, trusses, rivets) |
| **BUG-05** | 90° pipe corner pinching (~29% thinner) | **FIXED (Part 1)** | Unit test `pipe_elbow_maintains_uniform_thickness` + `part1_bugfix_sheet.png` bottom-left (`zoom = 1.75` uniform beveled elbows) |
| **BUG-06** | Blueprint glow white-out blowout | **FIXED (M2A)** | Unit test `glow_soft_clamp_prevents_pure_white_blowout` + `sheet_06.png` + `part1_themes_sheet.png` |
| **BUG-07** | Incomplete `Scene::validate()` (unsorted/overlapping actions, `t_end > duration`, `facing == 0`) | **DEFERRED** | Saved for later hardening pass |

*Minor polish items also intentionally left for Parts 2–5:* wireframe dust rings, placeholder ticker lines inside `CalloutBox`, fixed per-actor `facing`, and no audio muxing yet.

---

## 3. Part 1 Architectural & API Summary (Files Modified)

- **`src/schema.rs`:** Extended `Theme` enum with `TintedEngraving` (`"tinted_engraving"`) and `KurzgesagtVector` (`"kurzgesagt_vector"`). No other DSL changes.
- **`src/ink.rs`:**
  - Replaced `Palette` with unified `ThemeConfig` + `BackdropStyle` (`ParchmentGrain`, `BlueprintGrid`, `VintageSlatePaper`, `TwilightGradient`), `HatchMode` (`Full`, `ShadowOnly`, `None`), and `LineStyle` (`HandDrawnBoil`, `CleanVector`).
  - Added `frame_margins(w, h) -> (outer_m, inner_m)`.
  - Upgraded `BackdropCache` to support all 4 cached static backdrops and added `clip_and_draw_frame_border(&self, dst, cfg)` — restores the 4 outer margin strips from `self.base` (fast `copy_from_slice` clip of world/FX/glow) and strokes the double border on top (`BUG-03`).
  - Added `draw_theme_stroke(...)` (tapered pen boil for hand-drawn themes; crisp round-cap vector strokes for `KurzgesagtVector`).
  - Replaced `draw_hatched_polygon` with `draw_shaded_polygon(...)`: base fill + clipped 2-tone cel shadow (explicit `shadow_poly` for pipes or directional top-left-lit L-shadow for chambers/panels/actors) + selective hatching (`Full`, pixel-exact `ShadowOnly` via `tiny_skia::Mask::intersect_path`, or `None`) + dirty-bbox clear of the single reusable `scratch_mask`.
  - Extended `apply_impact_flash(...)` for all 4 themes.
- **`src/render.rs`:**
  - Updated `RenderContext` to hold `ThemeConfig` and enable `GlowScratch` whenever `cfg.glow_gain.is_some()` (`Blueprint`: `1.35`, `KurzgesagtVector`: `0.82`).
  - Added `build_pipe_geometry(pts, radius) -> (outer_poly, shadow_poly)` using exact inner miters + chamfered outer elbows (`BUG-05`) and continuous underside 2-tone shadow band.
  - Replaced 1px ground line with a camera-adaptive **layered structural floor beam** (`BUG-04`): base fill, 2-tone bottom shadow band, top cap rail, world-locked vertical seams, alternating V-truss ribs (clean angled accents in Kurzgesagt), rivet dots, and crisp flange outlines.
  - Added `render_theme_sheet(scene, time)` (2×2 identical-frame comparison across all 4 themes).
- **`src/main.rs`:** Extended `CliTheme` (`engraving`, `blueprint`, `tinted-engraving` / `tinted_engraving`, `kurzgesagt-vector` / `kurzgesagt_vector`) and added `ink_engine theme-sheet <scene.json> --time <sec> --out <png>`.
- **`src/physics.rs`:** Untouched from M2A (preserves linear `O(F)` pre-baked Verlet + per-actor hitstop clock).

---

## 4. Part 1 Showcase Render Metrics (1920×1080 @ 30 FPS, `h264_qsv`)

Reference baseline from M1: `demos/demo_engraving.mp4` (`120f`, `4.00s`) took **`28.86s` (`4.16 FPS`, `240.5 ms/f`, `4.00 MB`)**.

| Deliverable | Theme | Frames | Render Time | Wall Time | Eff. FPS | ms/frame | Peak RAM | Encoder | Fallbacks | Size | Bitrate |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | :--- | ---: | ---: | ---: |
| [`part1_tinted_engraving.mp4`](file:///d:/work/ink%20engine/ink_engine/showcase/part1_tinted_engraving.mp4) | `tinted_engraving` | 120 | **`6.26s`** | `6.31s` | **`19.17`** | `52.17` | `26.41 MB` | `h264_qsv` | **0** | `2.29 MB` | `4.80 Mbps` |
| [`part1_kurzgesagt_vector.mp4`](file:///d:/work/ink%20engine/ink_engine/showcase/part1_kurzgesagt_vector.mp4) | `kurzgesagt_vector` | 120 | **`3.93s`** | `3.98s` | **`30.53`** | `32.75` | `29.64 MB` | `h264_qsv` | **0** | `0.97 MB` | `2.03 Mbps` |

- **Speedup vs. M1 4s demo:** **`4.6×`** faster (`tinted_engraving`) and **`7.3×`** faster (`kurzgesagt_vector` — **faster than real-time 30 FPS on a single CPU thread!**).
- **File size vs. M1 4s demo:** **`-43%`** (`tinted_engraving`) and **`-76%`** (`kurzgesagt_vector`, `0.97 MB`!).
- **Contact sheets:**
  - [`part1_themes_sheet.png`](file:///d:/work/ink%20engine/ink_engine/showcase/part1_themes_sheet.png) (`0.63s`): Identical `t=2.0s` mid-slash frame across all 4 themes — Engraving (top-left), Blueprint (top-right), Tinted Engraving (bottom-left), Kurzgesagt Vector (bottom-right).
  - [`part1_bugfix_sheet.png`](file:///d:/work/ink%20engine/ink_engine/showcase/part1_bugfix_sheet.png) (`0.49s`): QA scene [`scene_part1_bugfix_qa.json`](file:///d:/work/ink%20engine/ink_engine/showcase/scene_part1_bugfix_qa.json) verifying `t=0.5s` border clipping (`BUG-03`), `t=1.5s` `zoom=0.55` wide floor beam (`BUG-04`), `t=2.5s` `zoom=1.75` uniform 90°/45° elbows (`BUG-05`), and `t=3.5s` `shake=22` speed-line clipping (`BUG-03`).

---

## 5. Visual QA Notes & Recommendations for Parts 2–5

1. **All 4 themes look distinctly styled and production-ready:**
   - `engraving`: Classic warm parchment woodcut with full cross-hatching over subtle 2-tone shading.
   - `blueprint`: Deep navy drafting grid with clamped neon cyan/amber glow (zero white blowout).
   - `tinted_engraving`: Editorial slate-teal paper, slate-steel pipes, ochre/brass chamber, ivory coat, crimson accents — `ShadowOnly` hatching reads cleanly and looks rich.
   - `kurzgesagt_vector`: Rich twilight indigo gradient with stars, crisp flat vector shapes, 2-tone cel shadows, smooth round stroke caps, soft cyan slash glow, zero hatching — and encodes at **30.5 FPS / 2.03 Mbps**!
2. **Good next targets for Parts 2–5:**
   - **Part 2 (Character Rig & Articulation):** Layered clothing/limbs, joint caps, dynamic per-action `facing` flips, grounded vs. airborne action validation (`BUG-07`).
   - **Part 3 (Typography & Callouts):** `cosmic-text` for crisp English HUD labels inside `CalloutBox` + Bangla `.srt` captions (`Hind Siliguri` / `Noto Sans Bengali`).
   - **Part 4 (VFX & Smoke):** Replace wireframe landing-dust rings with shaded cel smoke puffs; consider subtle glowing particles in `kurzgesagt_vector` and `blueprint`.
   - **Part 5 (Performance & Audio):** Direct 2D polygon-line hatching clip (eliminating full-res mask work for heavy `scene_06`-class Blueprint scenes), optional static schematic caching, `rayon` frame-batch parallelism, and FFmpeg audio muxing (`--audio vo_master.wav`).
   - **Tiny polish note:** On vertical pipe segments running top→bottom, `offset_pipe_side`'s `+n` shadow side shifts left (`(-1, 0)`) instead of matching strict screen-space light direction; minor, easy to unify if desired in Part 2.
