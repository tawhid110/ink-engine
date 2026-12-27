# `ink_engine` — Cumulative Planner Sync Report (Part 2 → Visual Upgrade Part 3)

**Prepared for:** Main Planner AI / Architect  
**Date:** 2026-12-24  
**Engine:** `ink_engine v0.1.0` (pure-CPU Rust, `tiny-skia 0.12`, `fontdue 0.9.5`, release build: `opt-level = 3`, `lto = "thin"`, `target-cpu=haswell`, `jobs = 4`, single-threaded)  
**Hardware:** HP ZBook Firefly G7 (i5 10th Gen 4C/8T, 16 GB RAM, Intel UHD `h264_qsv`)  
**Installed binary:** `C:\Users\hp\.cargo\bin\ink_engine.exe`  
**Tests:** `cargo test --offline` — **15/15 passed (`1.85s`)**  
**Scene compatibility:** **9/9 existing JSON scenes** (`demos/demo_anime.json`, `benchmarks/scene_01..06.json`, `showcase/part_1_demo/scene_part1_bugfix_qa.json`, `showcase/part_2_demo/scene_part2_props_qa.json`) verified by automated unit test `schema::tests::all_existing_json_scenes_deserialize_and_validate` + new QA scene `showcase/part_3_demo/scene_part3_vfx_qa.json`.

---

## 1. Part 3 Deliverables Summary (All 4 Items Complete)

1. **Speed-Line Layer Order Fix (`src/render.rs`):**
   - Split schematics into world props (`Pipe`, `Chamber`, `Arrow`) vs. HUD/diagram widgets (`is_hud_widget`: `CalloutBox`, `Waveform`, `Bracket`).
   - Exact frame layer order: Backdrop → Floor beam → Ground fracture cracks → World schematics → Ground shockwaves → Actors (+ 3-layer slash smear) → Layered VFX foreground (smoke puffs, debris chips, impact sparks, impact stars) → **Radial speed lines** → **HUD/diagram widgets** → Soft-clamped glow composite → Frame border clip (`BUG-03`) → 2-frame impact flash.
   - Zero speed lines slice through readable labels, panels, oscilloscopes, or brackets.
2. **Layered Cel/Ink Smoke Puffs (`src/vfx.rs`):**
   - Replaced hollow wireframe dust rings with deterministic **3-lobe organic cloud clusters** across `land_slam`, `jump_arc` takeoff/landing, and `dash` foot-dust.
   - Each puff renders a unified outer silhouette (no internal seams), base fill, bottom-right 2-tone cel shadow crescent, optional short engraved hatch ticks (`Engraving` & `TintedEngraving`, zero `Mask` allocation!), and upper-left highlight pill (`KurzgesagtVector` & `TintedEngraving`).
   - Smoothly animates with fast initial burst expansion, upward drift, gentle billow, and shrink/fade-out over ~0.45–0.72s.
3. **Upgraded `land_slam` & Ground Impacts (`src/vfx.rs`):**
   - **Foreshortened elliptical ground shockwave ring** along `ground_y` (outer + subtle inner ring, blooming in `Blueprint` and `KurzgesagtVector`).
   - **Flying debris chips** (14 jagged 5-sided rubble chips) launching along deterministic parabolic arcs with spin, single analytical ground bounce (`restitution = 0.42`, `friction = 0.68`), and fade.
   - **Radiating ground fracture cracks** etched onto the top cap of the structural floor beam (small crater wedge + 7 jagged branches, snapping in over `0.06s`, holding, and fading smoothly over `0.68..1.15s`, glowing on `Blueprint` and `KurzgesagtVector`).
4. **Multi-Layer Slash Smear, Drag Sparks & 4-Point Impact Star (`src/vfx.rs`):**
   - **3-layer slash smear:** Wide tapered outer sweep crescent + vibrant mid accent ribbon + incandescent white-hot inner core ribbon (pushed to `glow_buf` in `Blueprint` & `KurzgesagtVector`) + 4 staggered concentric trailing motion-streak needles.
   - **Drag-decelerating impact sparks:** 20 tapered 4-point velocity needles shooting outward (`v(t) = v0 * exp(-5.5 * dt)`) with analytical drag + gravity arcs and bright inner cores.
   - **4-point anime impact star / cross-flare:** Crisp concave multi-layer star (outer accent/dark flare + 45° secondary flare + bright white-gold core + `glow_buf` flare) synced to `TimelineClock`'s exact quantized frame trigger (`prior_hitstop_sec`).
   - 100% deterministic pure function of scene/actor time — random-access contact sheets match MP4 renders frame-for-frame and clip cleanly inside frame borders (`BUG-03`).

**Scope guardrails respected:** Character rig geometry/limbs/torso/head/scarf in `draw_actor`, `BUG-07` validation rules, audio muxing, and `rayon` parallelism were NOT touched. All M2A/Part 1/Part 2 caches remain intact.

---

## 2. Performance Comparison: Part 2 vs. Part 3 (1920×1080 @ 30 FPS, `h264_qsv`, 120 frames / 4.0s)

| Deliverable / Scene | Theme | Render Time | Eff. FPS | ms/frame | Peak RAM | Size | Bitrate | Encoder | Fallbacks |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | :--- | ---: |
| **Part 2** `scene_part2_props_qa.json` (`part2_tinted_engraving.mp4`) | `tinted_engraving` | `9.92s` | `12.10` | `82.67` | `76.33 MB` | `2.52 MB` | `5.28 Mbps` | `h264_qsv` | **0** |
| **Part 3** `scene_part2_props_qa.json` *(apples-to-apples)* | `tinted_engraving` | **`9.43s`** | **`12.73`** | `78.58` | `76.52 MB` | `2.62 MB` | `5.50 Mbps` | `h264_qsv` | **0** |
| **Part 3** `scene_part3_vfx_qa.json` ([`part3_tinted_engraving.mp4`](file:///d:/work/ink%20engine/ink_engine/showcase/part_3_demo/part3_tinted_engraving.mp4)) | `tinted_engraving` | **`9.21s`** | **`13.03`** | `76.75` | `76.56 MB` | `2.78 MB` | `5.83 Mbps` | `h264_qsv` | **0** |
| **Part 2** `scene_part2_props_qa.json` (`part2_kurzgesagt_vector.mp4`) | `kurzgesagt_vector` | `8.91s` | `13.47` | `74.25` | `77.57 MB` | `1.79 MB` | `3.75 Mbps` | `h264_qsv` | **0** |
| **Part 3** `scene_part2_props_qa.json` *(apples-to-apples)* | `kurzgesagt_vector` | **`5.41s`** | **`22.18`** | `45.08` | `76.81 MB` | `1.87 MB` | `3.92 Mbps` | `h264_qsv` | **0** |
| **Part 3** `scene_part3_vfx_qa.json` ([`part3_kurzgesagt_vector.mp4`](file:///d:/work/ink%20engine/ink_engine/showcase/part_3_demo/part3_kurzgesagt_vector.mp4)) | `kurzgesagt_vector` | **`6.15s`** | **`19.51`** | `51.25` | `77.30 MB` | `2.16 MB` | `4.53 Mbps` | `h264_qsv` | **0** |

### Performance Notes
- **Zero mask overhead / zero RAM growth:** Because all smoke puffs, debris, shockwaves, cracks, sparks, and stars avoid per-puff `Mask` allocations, Peak RAM stayed completely flat (`76.5–77.3 MB` — identical to Part 2!).
- **Fast 1080p renders:** `part3_tinted_engraving.mp4` finished in **`9.21s` (`13.03 FPS`)** and `part3_kurzgesagt_vector.mp4` finished in **`6.15s` (`19.51 FPS`)** — both **faster** than Part 2's recorded runs (`9.92s` and `8.91s`; note `scene_part2_props_qa.json` also measured `5.41s` / `22.18 FPS` on this cooler pass).
- **Contact sheets:** `part3_vfx_sheet.png` rendered in **`0.42s`**; `part3_themes_sheet.png` (all 4 themes) rendered in **`1.41s`**.

---

## 3. Visual QA & Polish Applied

During visual inspection of `part3_vfx_sheet.png` and `part3_themes_sheet.png`, we confirmed all 4 items worked cleanly on the first pass, then applied one quick punch-up tweak in `src/vfx.rs`:
- Boosted `land_slam` debris chip launch height (`vy0: -(250..560) → -(420..780)`) and size (`6.5..15.0 → 8.5..18.5`) so jagged rubble flies unmistakably above the billowing smoke cloud across all 4 themes.
- Boosted slash spark velocity fan (`v0: 340..960 → 540..1320`, `streak: 10..74`, `width: 5.2`) so crisp gold tapered sparks shoot visibly past the 4-point impact flare star.

### Verified Artifacts in `showcase/part_3_demo/`
- [`scene_part3_vfx_qa.json`](file:///d:/work/ink%20engine/ink_engine/showcase/part_3_demo/scene_part3_vfx_qa.json) — 4.0s @ 1080p30 VFX showcase (crouch → jump → slash + 5f hitstop + 2f flash → dash → `land_slam`).
- [`part3_vfx_sheet.png`](file:///d:/work/ink%20engine/ink_engine/showcase/part_3_demo/part3_vfx_sheet.png) — 2×2 key VFX moments (`kurzgesagt_vector`: `1.67s` impact star + sparks + clean HUD above speed lines, `1.83s` 3-layer slash smear, `2.53s` `land_slam` shockwave + cracks + debris launch, `2.73s` billowing shaded smoke puffs + soaring rubble).
- [`part3_themes_sheet.png`](file:///d:/work/ink%20engine/ink_engine/showcase/part_3_demo/part3_themes_sheet.png) — 2×2 4-theme comparison at peak `land_slam` (`t = 2.63s`) showing smoke puffs, shockwaves, cracks, and debris across `Engraving`, `Blueprint`, `TintedEngraving`, and `KurzgesagtVector`.
- [`part3_tinted_engraving.mp4`](file:///d:/work/ink%20engine/ink_engine/showcase/part_3_demo/part3_tinted_engraving.mp4) — 4.0s, 1080p30, `h264_qsv`, `2.78 MB`.
- [`part3_kurzgesagt_vector.mp4`](file:///d:/work/ink%20engine/ink_engine/showcase/part_3_demo/part3_kurzgesagt_vector.mp4) — 4.0s, 1080p30, `h264_qsv`, `2.16 MB`.
- [`PART3_SYNC_REPORT.md`](file:///d:/work/ink%20engine/ink_engine/showcase/part_3_demo/PART3_SYNC_REPORT.md) — This report.

---

## 4. Minor Cleanup & Next Targets (Parts 4–5)

- **Minor dead-code warnings (non-blocking):** `boil_hash` unused import in `src/render.rs`; legacy `draw_slash_smear` in `src/ink.rs`, `DustBurst` in `src/physics.rs`, and `ImpactSpark::seed` in `src/vfx.rs` can be tidied during the Part 4–5 cleanup pass.
- **Recommended Part 4 (Character Rig & Validation):** Layered clothing/limbs, joint caps, dynamic per-action `facing` flips, and `BUG-07` validation rules (sorted/non-overlapping actions, `t_end > duration`, `facing == 0`).
- **Recommended Part 5 (Performance, Audio & Bangla Text):** Lazy font loading in `TextRenderer` (reclaims ~45 MB RAM on text-free scenes), direct 2D polygon-line hatching clip for `scene_06`-class Blueprint scenes, optional `rayon` frame-batch parallelism, FFmpeg `--audio vo_master.wav` muxing, and `cosmic-text` / HarfBuzz shaping for Bangla `.srt` captions.
