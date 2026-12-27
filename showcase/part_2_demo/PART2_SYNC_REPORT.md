# `ink_engine` — Cumulative Planner Sync Report (Part 1 → Visual Upgrade Part 2)

**Prepared for:** Main Planner AI / Architect  
**Date:** 2026-12-24  
**Engine:** `ink_engine v0.1.0` (pure-CPU Rust, `tiny-skia 0.12`, `fontdue 0.9.5`, release build: `opt-level = 3`, `lto = "thin"`, `target-cpu=haswell`, `jobs = 4`, single-threaded)  
**Hardware:** HP ZBook Firefly G7 (i5 10th Gen 4C/8T, 16 GB RAM, Intel UHD `h264_qsv`)  
**Installed binary:** `C:\Users\hp\.cargo\bin\ink_engine.exe`  
**Tests:** `cargo test --offline` — **12/12 passed (`1.66s`)**  
**Scene compatibility:** **8/8 existing JSON scenes** (`demos/demo_anime.json`, `benchmarks/scene_01..06.json`, `showcase/part_1_demo/scene_part1_bugfix_qa.json`) verified by automated unit test `schema::tests::all_existing_json_scenes_deserialize_and_validate` + new QA scene `showcase/part_2_demo/scene_part2_props_qa.json`.

---

## 1. Part 2 Deliverables Summary (All 4 Items Complete)

1. **Two Part 1 Shadow Fixes:**
   - **Chamber & CalloutBox Rim Shadow (`src/ink.rs`):** Added `build_rim_shadow_poly(...)` so chambers (~18% right / 20% bottom) and callout/waveform panels (~14–16% right / 16–18% bottom) keep a clean unshaded interior underneath gears, energy cores, text, and oscilloscope traces.
   - **Consistent Top-Left Pipe Lighting (`src/render.rs`):** Added `pipe_shadow_normal(seg_dir)` + `build_pipe_shadow_path(pts, radius)` using CW-wound union quads so horizontal, vertical-up, vertical-down, and angled pipe segments always cast their shadow on the screen-space bottom/right side.
2. **Rich Mechanical Pipes & Geared Chambers:**
   - **Flanged Pipes + Glowing Flow Orbs:** Added `compute_pipe_flanges(pts, radius)` (collar flanges with bottom/right shadow band + bolt rivets near bends and every ~230 px on straight spans), thin top-left lit specular highlight lines, and animated glowing energy beads (soft halo, core bead, bright off-center pip, curved 4-step polyline comet tail, and `glow_buf` bloom in `Blueprint`/`KurzgesagtVector`).
   - **Detailed Geared Chambers:** Added recessed inner beveled bezel, top-left rim bevel highlight, 4 corner bolts with screw slots, multi-ring pulsing core (rotating segmented outer ring + soft fill + pulsing ring + bright pip), and optional meshing rotating procedural gears (`gears: u8`, defaulting to `0` for backward compatibility; `2` in `demo_anime.json` & Part 2 QA scene) with exact pitch-circle contact (`dist == r1 + r2`) and counter-rotating phase.
3. **Real Pure-Rust Typography (`src/text.rs`):**
   - Added `fontdue = "0.9"` and `TextRenderer` loading local Windows fonts (`segoeuib.ttf`, `segoeui.ttf`, `consolab.ttf` with clean fallback discovery).
   - Caches rasterized glyph bitmaps keyed by `(FontStyle, char, quantized_px_int)` inside `RenderContext` and blends directly into the RGBA buffer with crisp native-resolution screen-space coordinates and `max_x` clipping.
   - Extended `CalloutBox` with optional `title: Option<String>` and `lines: Vec<String>` (defaulting cleanly so all 8 legacy JSON scenes validate & render; legacy boxes show uppercase `id` header + 2 drafting bars).
   - Added top accent header strip with luminance-aware high-contrast text (`color_lum > 0.50` → dark ink, else off-white), accent bullet pips, zero distracting hatch lines behind text, and smart left/right `leader_to` anchor with ringed target dot.
4. **Two Live Explainer Widgets (`src/schema.rs` + `src/render.rs`):**
   - **`waveform`:** Oscilloscope/signal panel (`rect`, `freq_hz`, `label`, `active_color`, `spike_at`) with subtle grid, live indicator dot (turns crimson during active spike), 96-sample animated multi-harmonic trace with Gaussian ringing shockwave (`evaluate_waveform_sample`), translucent area fill, peak pip on spike, and `glow_buf` pass.
   - **`bracket`:** Technical dimension bracket (`from`, `to`, `offset`, `label`, `active_color`) with witness/extension lines, 45° architectural end ticks, centered pill badge, and crisp monospace label.

**Scope guardrails respected:** `draw_actor`, `pose.dust_burst`, `BUG-07` validation rules, audio muxing, and `rayon` parallelism were NOT touched. All M2A/Part 1 caches (`BackdropCache`, single reusable dirty-bbox `hatch_mask`, `GlowScratch`, linear `O(F)` pre-baked Verlet) remain intact.

---

## 2. Performance Comparison: Part 1 vs. Part 2 (1920×1080 @ 30 FPS, `h264_qsv`, 120 frames / 4.0s)

| Deliverable / Scene | Theme | Schematics | Render Time | Eff. FPS | ms/frame | Peak RAM | Size | Bitrate | Encoder | Fallbacks |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :--- | ---: |
| **Part 1** `demo_anime.json` (`part1_tinted_engraving.mp4`) | `tinted_engraving` | 4 | `6.26s` | `19.17` | `52.17` | `26.41 MB` | `2.29 MB` | `4.80 Mbps` | `h264_qsv` | **0** |
| **Part 2** `demo_anime.json` *(apples-to-apples)* | `tinted_engraving` | 4 | **`8.70s`** | **`13.79`** | `72.50` | `76.73 MB` | — | — | `h264_qsv` | **0** |
| **Part 2** `scene_part2_props_qa.json` ([`part2_tinted_engraving.mp4`](file:///d:/work/ink%20engine/ink_engine/showcase/part_2_demo/part2_tinted_engraving.mp4)) | `tinted_engraving` | 9 | **`9.92s`** | **`12.10`** | `82.67` | `76.33 MB` | `2.52 MB` | `5.28 Mbps` | `h264_qsv` | **0** |
| **Part 1** `demo_anime.json` (`part1_kurzgesagt_vector.mp4`) | `kurzgesagt_vector` | 4 | `3.93s` | `30.53` | `32.75` | `29.64 MB` | `0.97 MB` | `2.03 Mbps` | `h264_qsv` | **0** |
| **Part 2** `demo_anime.json` *(apples-to-apples)* | `kurzgesagt_vector` | 4 | **`5.35s`** | **`22.43`** | `44.58` | `77.28 MB` | — | — | `h264_qsv` | **0** |
| **Part 2** `scene_part2_props_qa.json` ([`part2_kurzgesagt_vector.mp4`](file:///d:/work/ink%20engine/ink_engine/showcase/part_2_demo/part2_kurzgesagt_vector.mp4)) | `kurzgesagt_vector` | 9 | **`8.91s`** | **`13.47`** | `74.25` | `77.57 MB` | `1.79 MB` | `3.75 Mbps` | `h264_qsv` | **0** |

### Performance Notes
- **Same-scene overhead (Part 1 → Part 2 code):** Only **`+20.3 ms/f` (`1.39×`)** in `tinted_engraving` and **`+11.8 ms/f` (`1.36×`)** in `kurzgesagt_vector` — attributable to collar flanges, rivets, specular highlights, glowing orb tails, recessed bezel/bolts, and multi-ring core (zero glyph-cache thrashing).
- **Part 2 QA scene (`9` schematics vs `4`):** `part2_tinted_engraving.mp4` (`9.92s` / `12.10 FPS`) and `part2_kurzgesagt_vector.mp4` (`8.91s` / `13.47 FPS`) both render smoothly with **0 `h264_qsv` fallbacks**. The extra `+29.7 ms/f` in `kurzgesagt_vector` on the 9-schematic scene comes from drawing ~20 glowing flow orbs + curved tails, the glowing waveform, and 2 labeled brackets onto both the main canvas and `glow_buf`.
- **Peak RAM (`~26–30 MB` → `~76–77 MB`):** Caused by eagerly loading & parsing 3 full Windows TTFs (`segoeuib.ttf`, `segoeui.ttf`, `consolab.ttf`) at session startup in `TextRenderer::new()`. Still `< 0.5%` of system RAM (16 GB).
- **Contact sheet speed:** [`part2_themes_sheet.png`](file:///d:/work/ink%20engine/ink_engine/showcase/part_2_demo/part2_themes_sheet.png) rendered all 4 themes in **`1.21s`**.

---

## 3. Visual QA & Polish Applied

During visual inspection of `part2_themes_sheet.png`, we spotted and fixed 4 minor polish details before exporting the final MP4s:
1. Shifted `CONDUIT MANIFOLD` (`manifold_panel`) from `x=90` to `x=132` (`w=304`) so its left edge stays fully inside the inner frame border at peak camera zoom (`1.05`).
2. Disabled polygon hatching (`hatch_spacing = 0.0`) inside `CalloutBox` and `Waveform` so text, numbers, and oscilloscope traces remain razor-sharp across `Engraving` and `Blueprint` while retaining 2-tone rim shadows.
3. Lowered the hero's `jump_arc` target (`y: 765 → 808`, `apex_height: 185 → 145`) so the geared `pressure_core` chamber stays completely unobstructed at `t = 2.00s`.
4. Lowered `contrast_text_on` luminance threshold (`0.56 → 0.50`) and nudged `CalloutBox` body text `x` `+2px` for crisp header readability on `TintedEngraving` ochre amber headers.

### Verified Artifacts in `showcase/part_2_demo/`
- [`scene_part2_props_qa.json`](file:///d:/work/ink%20engine/ink_engine/showcase/part_2_demo/scene_part2_props_qa.json) — 4.0s @ 1080p30 QA scene with 2 flanged pipes (upward + downward vertical legs), 2-gear chamber, 2 real labeled `CalloutBox` panels, live `Waveform` (`spike_at: 1.86`), and 2 labeled `Bracket` widgets.
- [`part2_themes_sheet.png`](file:///d:/work/ink%20engine/ink_engine/showcase/part_2_demo/part2_themes_sheet.png) — 2×2 identical-frame (`t = 2.00s`) comparison across `Engraving`, `Blueprint`, `TintedEngraving`, and `KurzgesagtVector`.
- [`part2_tinted_engraving.mp4`](file:///d:/work/ink%20engine/ink_engine/showcase/part_2_demo/part2_tinted_engraving.mp4) — 4.0s, 1080p30, `h264_qsv`, `2.52 MB`.
- [`part2_kurzgesagt_vector.mp4`](file:///d:/work/ink%20engine/ink_engine/showcase/part_2_demo/part2_kurzgesagt_vector.mp4) — 4.0s, 1080p30, `h264_qsv`, `1.79 MB`.
- [`PART2_SYNC_REPORT.md`](file:///d:/work/ink%20engine/ink_engine/showcase/part_2_demo/PART2_SYNC_REPORT.md) — This report.

---

## 4. Recommended Next Targets (Parts 3–5)

- **Part 3 (Character Rig & Articulation):** Layered clothing/limbs, joint caps, dynamic per-action `facing` flips, and `BUG-07` validation rules (sorted/non-overlapping actions, `t_end > duration`, `facing == 0`).
- **Part 4 (Smoke/Dust VFX & Particles):** Replace wireframe landing-dust rings with shaded cel smoke puffs + glowing spark particles.
- **Part 5 (Performance, Audio & Bangla Text):**
  - Lazy font loading in `TextRenderer` (reduces RAM for text-free scenes back to ~29 MB).
  - Direct 2D polygon-line hatching clip (eliminates full-res mask overhead on `scene_06`-class Blueprint renders) + optional `rayon` frame-batch parallelism.
  - FFmpeg audio muxing (`--audio vo_master.wav`) and `cosmic-text` / HarfBuzz shaping for Bangla `.srt` captions.
