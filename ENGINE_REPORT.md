# `ink_engine` — Final Engine Report (v1.1.0, Milestones M1–v1.1 Part 3)

**Status:** Complete, verified, locked at **v1.1.0**, and installed on `PATH` (`C:\Users\hp\.cargo\bin\ink_engine.exe`, built with `--features preview`).  
**Verification Baseline:** `cargo test --release --offline` **62/62 passed (`1.80s`)**, **15/15** legacy JSON scenes + **8/8** YAML scenes validated, **0 `rustc` warnings** across test/release/`--features preview`, **0 production `.unwrap()` calls**, **0 `h264_qsv` fallbacks** across `1920×1080`, `1080×1920`, and `1080×1080`.  
**Target Hardware:** HP ZBook Firefly G7 (Intel Core i5 10th Gen 4C/8T, 16 GB RAM, Intel UHD Graphics / `h264_qsv`), Windows 11, Gyan FFmpeg 9.1.

---

## 1. Executive Overview

`ink_engine` is a **pure-CPU, headless Rust 2D animation and science-explainer video engine** designed for crisp 1080p30 production on modest laptops without a GPU renderer (`wgpu`/OpenGL/GUI). From a single declarative Beat-Sheet YAML/JSON or raw Scene JSON, it produces deterministic, frame-accurate MP4 video using hardware **Intel Quick Sync (`h264_qsv`)** with optional single-pass **AAC audio muxing**, **bilingual Bangla + English `.srt` subtitles** shaped via `rustybuzz`, and **multi-core `rayon` bounded-batch rendering**.

### Core Capabilities at a Glance
- **4 First-Class Themes:** `engraving`, `blueprint`, `tinted_engraving`, `kurzgesagt_vector`
- **Tiered Character Rigs:** `minimal_ink`, `kurzgesagt`, `stylized_ink` with `headgear` (`none`, `visor`, `hood`, `helm`), dynamic facing flips, IK limbs, upgraded blades, and linear `O(F)` Verlet cloth/scarf physics
- **Anime Action VFX:** 3-layer slash smears, tapered impact sparks with drag, 4-point impact stars, layered cel/ink smoke puffs, elliptical ground shockwaves, bouncing debris chips, floor cracks, radial speed lines (behind HUD), 2-frame impact flashes, and per-actor hitstop clocks
- **Procedural Fracture & Organic Rupture:** Brittle `shatter` (stress cracks + non-overlapping shards + analytical floor bounce) and soft `rupture` (swelling tension + curling torn membrane flaps + fluid droplet spray)
- **Canonical Bio-Cast & Tissue Kit:** 8 scientific/expressive cell & pathogen types (`neutrophil`, `macrophage`, `rbc`, `platelet`, `lymphocyte`, `antibody`, `bacterium`, `virus`), 7 timeline actions, `vessel`, `tissue_layer` (with breach gap), and `cutaway_lens`
- **Mechanical Props & Live Widgets:** Flanged pipes with glowing flow orbs, geared chambers, `glass_bottle`, `membrane_orb`, `arrow`, real-font `callout_box`, spiking `waveform`, and dimension `bracket`
- **Agentic Beat-Sheet DSL:** High-level `.yaml`/`.yml`/`.json` compiler with stage/bio named anchors, live `@entity` tracking, camera presets, and semantic anime/bio verbs
- **Lazy Typography & Complex Script Shaping:** Shared `OnceLock` fonts (reclaims `-71.7%` RAM on text-free scenes), `rustybuzz` + `fontdue` glyph-ID caching for proper Bangla conjuncts and vowel signs (`ি`, `ে`, `ো`)
- **Production I/O:** Hardware-only `h264_qsv` (+ AAC 192k), pure-Rust procedural `--auto-sfx` stereo Foley (with dual-track FFmpeg mixing), live Win32 `--features preview` window, multi-aspect `16:9` / `9:16` / `1:1` responsive layouts, and multi-core `rayon` batch rendering
- **v1.1 Upgrades (Parts 1–3):** Zero-dependency procedural noise (`src/noise.rs`), analytical distance-locked 2-bone IK locomotion (`walk`/`run`/`flash_step`), 2.5D multi-plane parallax (`src/backdrop.rs`), pure-Rust synth Foley (`src/audio.rs`), multi-spike `Waveform`, animated `CalloutBox` wipes/fades, responsive portrait `9:16` captions, and `neuron` / `synapse_receptor` / `dna_helix` vector kit

---

## 2. Architecture & Source Module Map (`src/`)

All rendering is deterministic (pure function of frame index / real time), guaranteeing that random-access `contact-sheet` / `frame` PNGs match final MP4 renders frame-for-frame.

| File | Size | Responsibility |
| :--- | ---: | :--- |
| `src/main.rs` | `16.9 KB` | Clap CLI (`validate`, `compile`, `contact-sheet`, `theme-sheet`, `frame`, `render`, `demo`), `rayon` bounded-batch loop, strict `h264_qsv` (+ AAC) FFmpeg stdin pipe. |
| `src/schema.rs` | `42.8 KB` | Serde scene graph (`Scene`, `Theme`, `SchematicNode`, `ActorSpec`, `BioAgent`, `BreakEvent`) and strict `Scene::validate()` (`BUG-07` hardened). |
| `src/dsl.rs` | `61.1 KB` | Declarative Beat-Sheet YAML/JSON compiler, spatial anchor & `@entity` resolver, camera presets, anime & bio verbs, auto-detection loader. |
| `src/physics.rs` | `38.5 KB` | Linear `O(F)` pre-baked Verlet scarf simulation (ambient wind + torso clearance), per-actor hitstop clock (`BUG-01`/`BUG-02`), IK pose evaluation, camera curves, dynamic facing flips. |
| `src/ink.rs` | `50.2 KB` | Unified 4-theme `ThemeConfig`, cached `BackdropCache`, single reusable dirty-bbox hatching `Mask`, `GlowScratch` 2-pass separable blur + soft-clamp (`BUG-06`), 2-tone cel shading, frame-border clip (`BUG-03`), speed lines. |
| `src/render.rs` | `88.0 KB` | Layered render orchestrator (`WorkerScratch`, `RenderContext`), screen-space pinned HUD (`CalloutBox`/`Waveform`), floor beam (`BUG-04`), flanged pipes & flow orbs (`BUG-05`), geared chambers, `waveform`, `bracket`, sheet builders. |
| `src/character.rs` | `43.3 KB` | Depth-sorted character rigs (`minimal_ink`, `kurzgesagt`, `stylized_ink`), headgear, expressive eyes/visor reactions, crossguard/glow blades. |
| `src/vfx.rs` | `45.2 KB` | Deterministic layered smoke puffs, elliptical ground shockwaves, parabolic debris chips, floor cracks, 3-layer slash smears, drag sparks, 4-point impact stars. |
| `src/fracture.rs` | `51.4 KB` | Unified `BreakEvent` physics: branching stress cracks, rigid shard slicing + analytical `ground_y` bounce (`shatter`), elastic swelling + curling membrane flaps + droplet spray (`rupture`), `glass_bottle`, `membrane_orb`. |
| `src/bio.rs` | `66.7 KB` | 8 canonical `BioKind` renderers (scientific & expressive modes), 7 deterministic `BioAction`s, `Vessel`, `TissueLayer`, `CutawayLens`, seamless lysis via `fracture.rs`. |
| `src/text.rs` | `19.0 KB` | Lazy `OnceLock` shared Latin + Bangla fonts, mixed script-run splitting, `rustybuzz` BENGALI shaping, `fontdue::rasterize_indexed` glyph-ID cache. |
| `src/subtitles.rs` | — | BOM/CRLF-safe `.srt` parser with HTML tag stripping, whitespace word wrapping, and responsive theme-aware bilingual pill (Shorts `9:16` safe zone at `bottom_y = 0.82 * H`). |
| `src/noise.rs` | — | Pure zero-dependency deterministic noise: `simplex_1d/2d`, `fbm_1d/2d`, `curl_2d`, 12 FPS `boil_offset`, `seed_from_str`. |
| `src/backdrop.rs` | — | Extracted `BackdropCache` + horizontally seamless `0.35x` far parallax layer (`industrial`, `microscopic`, `blueprint_cad`) + zero-alloc `1.25x` foreground depth plane. |
| `src/audio.rs` | — | Pure-Rust 44.1 kHz stereo 16-bit PCM procedural synth Foley & event extractor (modal glass shatter + tinkles, rupture pops, metallic FM clash, footsteps, neuro/receptor/DNA cues, `tanh` limiter). |
| `src/preview.rs` | — | Optional native Win32 pure-CPU live preview window (`--features preview`, zero external GUI crates) with scrubbing, speed, theme cycling, PNG capture, and hot-reload. |

### External Crates (`Cargo.toml`)
- `tiny-skia = "0.12"` — pure-CPU anti-aliased 2D rasterizer
- `fontdue = "0.9"` — pure-Rust glyph-ID rasterizer
- `rustybuzz = "0.20"` — HarfBuzz-compatible pure-Rust Unicode/Bangla shaper
- `serde = "1"`, `serde_json = "1"`, `serde_yaml = "0.9"` — Scene JSON & Beat-Sheet DSL serialization
- `rayon = "1"` — bounded-batch multi-core frame parallelism
- `clap = "4"` — CLI argument parsing

### Build Configuration (`.cargo/config.toml`)
```toml
[build]
jobs = 4

[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "target-cpu=haswell"]
```
Release profile uses `opt-level = 3`, `lto = "thin"`.

---

## 3. Render Layer Stack (Back → Front)

1. Cached static backdrop + horizontally seamless **`0.35x` far parallax layer** (`BackdropCache` in `src/backdrop.rs`; `industrial`, `microscopic`, `blueprint_cad`)
2. Layered structural floor beam (camera-adaptive wide-zoom bounds, `BUG-04`)
3. Ground fracture cracks etched onto floor beam top cap
4. World schematics (`vessel`, `tissue_layer`, `pipe`, `chamber`, `glass_bottle`, `membrane_orb`, `neuron`, `synapse_receptor`, `dna_helix`, `arrow`)
5. Elliptical ground shockwaves along `ground_y`
6. Bio-agents (`neutrophil`, `macrophage`, `rbc`, `platelet`, `lymphocyte`, `antibody`, `bacterium`, `virus`)
7. Articulated actors (2-bone IK locomotion, FlashStep afterimages, Verlet scarf with curl-noise wind, upgraded blade, 3-layer slash smear)
8. Foreground VFX (curl-noise smoke puffs, debris chips, impact sparks, 4-point impact stars)
9. Radial anime speed lines (**behind** HUD so labels stay crisp)
10. Analytical **`1.25x` foreground depth plane** (20 FBM-drifting motes/spores + subtle edge silhouettes; zero extra `Pixmap` RAM)
11. World-anchored diagrams (`cutaway_lens`, `bracket`)
12. Screen-space pinned HUD (`callout_box` with `0.18s` wipe & `0.45s` post-break fade, multi-spike `waveform`)
13. Separable-blur additive glow composite with soft-clamp (`blueprint`, `kurzgesagt_vector`)
14. Optional bilingual Bangla + English `.srt` subtitle pill (wrapping; `y ~ 960–1022` on `16:9`/`1:1`, `bottom_y = 0.82 * H` on `9:16` Shorts)
15. Inner picture-frame border clip & double border (`BUG-03`)
16. Optional 2-frame anime impact flash

---

## 4. Visual Themes (`ThemeConfig`)

| Theme | Style & Hatching | Glow | Best Use |
| :--- | :--- | :---: | :--- |
| `engraving` | Warm parchment, dark charcoal ink, `Full` hatching, 7.5 FPS line boil | Off | Classic woodcut / history / literary explainers |
| `blueprint` | Deep technical navy grid, cyan/amber chalk lines, clamped additive glow | On | Engineering schematics, physics & CAD breakdowns |
| `tinted_engraving` | Vintage slate-teal paper, muted ochre/crimson editorial fills, `ShadowOnly` hatching | Off | Stylized anime action & editorial documentaries |
| `kurzgesagt_vector` | Deep twilight gradient, vibrant 2-tone cel flat vector fills, minimal/no hatching, soft glow | On | Modern science, biology, and education explainers |

---

## 5. Complete Performance & Evolution History (1080p30, `h264_qsv`, 0 Fallbacks)

### M1 → M2A Optimization Pass (6×10s / 300f Benchmark Suite)
| Scene | M1 Time (FPS) | M2A Time (FPS) | Speedup | Key Fix |
| :--- | ---: | ---: | ---: | :--- |
| `01` Minimal Engraving | `36.63s` (`8.19`) | **`8.77s` (`34.21`)** | **4.18×** | `BackdropCache` (`-93 ms/f`) |
| `02` Blueprint + Glow | `50.55s` (`5.94`) | **`19.87s` (`15.10`)** | **2.54×** | `GlowScratch` + separable blur |
| `03` Single Actor | `63.84s` (`4.70`) | **`40.86s` (`7.34`)** | **1.56×** | Dirty-bbox `Mask` + `O(F)` Verlet |
| `04` Heavy Schematics | `102.27s` (`2.93`) | **`97.53s` (`3.08`)** | **1.05×** | Mask reuse (`hatch` dominates) |
| `05` 4-Actor Duel (`0..5s` vs `5..10s`) | `+4.66 ms/f` drift | **`-7.60 ms/f`** | **`O(F)`** | Pre-baked Verlet eliminated `O(F²)` |
| `06` Extreme Blueprint | `124.13s` (`2.42`) | `346.7 ms/f` cool\* | — | `BUG-06` soft-clamp (`-9.1%` size) |

*\*Sustained thermal throttling occurred on the back-to-back M2A 300f `scene_06` run; cool 30f slice ran `346.7 ms/f`, faster than M1's `413.8 ms/f`.*

### Visual Upgrade Progression (Parts 1 → 6, Single-Thread)
| Milestone | Focus | Showcase Scene | `kurzgesagt_vector` FPS | `tinted_engraving` FPS | Peak RAM | Tests | Warnings |
| :--- | :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| **Part 1** | `BUG-03`/`04`/`05`, floor beam, 2-tone cel, 4 themes | `demo_anime.json` (120f) | `30.53` (`3.93s`) | `19.17` (`6.26s`) | `26–30 MB` | 7/7 | 0\* |
| **Part 2** | Flanges, flow orbs, gears, `fontdue`, `waveform`, `bracket` | `scene_part2_props_qa.json` (120f) | `13.47` (`8.91s`) | `12.10` (`9.92s`) | `76–78 MB` | 12/12 | minor |
| **Part 3** | Smoke puffs, shockwaves, cracks, debris, 3-layer slash, sparks | `scene_part3_vfx_qa.json` (120f) | `19.51` (`6.15s`) | `13.03` (`9.21s`) | `76–77 MB` | 15/15 | minor |
| **Part 4** | Tiered rigs, headgear, facing flips, scarf wind, `BUG-07` | `scene_part4_characters_qa.json` (120f) | `20.65` (`5.81s`) | `12.27` (`9.78s`) | `76–77 MB` | 19/19 | **0** |
| **Part 5** | `BreakEvent` (`shatter`/`rupture`), `glass_bottle`, `membrane_orb` | `scene_part5_fracture_qa.json` (135f) | `18.93` (`7.13s`) | `14.44` (`9.35s`) | `76–77 MB` | 23/23 | **0** |
| **Part 6** | 8 `BioKind`s, 7 `BioAction`s, `vessel`, `tissue_layer`, `cutaway_lens` | `scene_part6_bio_cast_qa.json` (135f) | `16.15` (`8.36s`) | `22.17` (`6.09s`) | `76–77 MB` | 25/25 | **0** |

*(RAM jumped from ~28 MB → ~76 MB in Part 2 due to eager font loading; fixed in Part 7 via lazy `OnceLock` loading.)*

### Part 7 Final Integration Benchmarks (`batch_size = num_threads`, Audio + Bilingual `.srt` Muxed)
| Run | Scene / Theme | Threads | Time | FPS | ms/f | Peak RAM | Speedup vs 1T |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| `bio_t1` | `dsl_bio_explainer.yaml` (`kurzgesagt_vector`, 150f) | 1 | `7.95s` | `18.86` | `53.03` | `86.84 MB` | `1.00×` |
| `bio_t4` | `dsl_bio_explainer.yaml` (`kurzgesagt_vector`, 150f) | 4 | `5.83s` | `25.71` | `38.89` | `123.06 MB` | `1.36×` |
| `bio_mt_b8` | `dsl_bio_explainer.yaml` (`kurzgesagt_vector`, 150f) | 8 | `4.41s` | **`34.03`** | `29.38` | `182.23 MB` | **`1.80×`** |
| `anime_t1` | `dsl_anime_clash.yaml` (`tinted_engraving`, 135f) | 1 | `9.54s` | `14.16` | `70.63` | `87.18 MB` | `1.00×` |
| `anime_t4` | `dsl_anime_clash.yaml` (`tinted_engraving`, 135f) | 4 | `5.15s` | `26.23` | `38.12` | `117.83 MB` | `1.85×` |
| `anime_mt_b8` | `dsl_anime_clash.yaml` (`tinted_engraving`, 135f) | 8 | `4.59s` | **`29.39`** | `34.02` | `158.27 MB` | **`2.08×`** |
| `minimal_lazy_t1` | `benchmarks/scene_01_minimal.json` (text-free, 300f) | 1 | `8.28s` | **`36.25`** | `27.59` | **`21.72 MB`** | — |

- **Lazy Font Savings:** Text-free `scene_01_minimal.json` dropped to **`21.72 MB`** Peak RAM (**`-55.10 MB` / `-71.7%`** vs Part 6's `76.82 MB` baseline).
- **Verified Part 7 `ffprobe` Outputs:**
  - `part7_bio_bilingual.mp4`: `h264` `1920x1080` `30/1` (`5.000s`) + `aac` `44100 Hz` stereo (`5.000s`), `1.80 MB` (`1,882,186 B`)
  - `part7_anime_clash.mp4`: `h264` `1920x1080` `30/1` (`4.500s`) + `aac` `44100 Hz` stereo (`4.500s`), `2.84 MB` (`2,982,187 B`)

---

## 6. Bug-Fix Ledger (`BUG-01` – `BUG-07` — 7/7 Closed)

| ID | Description | Resolution | Milestone |
| :--- | :--- | :--- | :--- |
| `BUG-01` | Scarves detached / floated after hitstop | Per-actor hitstop-aware clock drives Verlet scarf | M2A |
| `BUG-02` | Global hitstop froze bystanders & drifted slash timings | Scoped hitstop per colliding actor | M2A |
| `BUG-03` | Ground/pipes/FX pierced inner picture-frame border | Full scene clip & double-border redraw pass | Part 1 |
| `BUG-04` | Ground & hatching cut off on wide zoom | Camera-adaptive dynamic ground bounds | Part 1 |
| `BUG-05` | 90° pipe elbows pinched ~29% thinner | Exact miter elbow joins + consistent top-left lighting | Part 1–2 |
| `BUG-06` | Dense Blueprint glow blew out to pure white | Soft-clamped additive glow accumulation | M2A |
| `BUG-07` | Weak `Scene::validate()` allowed invalid facing/overlaps | Rejects `facing == 0`, unsorted/overlapping actions, out-of-range times, invalid `BreakEvent`/`BioAgent` | Part 4–6 |

---

## 7. System Prerequisites & Known Operational Notes

- **FFmpeg:** Must be on `PATH` with Intel Quick Sync (`h264_qsv`) enabled; `libx264` fallback is intentionally disabled in Part 7.
- **Fonts (Windows):**
  - Latin UI: `segoeuib.ttf`, `segoeui.ttf`, `consolab.ttf` (with fallbacks to `arialbd.ttf`, `arial.ttf`, `consola.ttf`, `bahnschrift.ttf`).
  - Bangla Unicode: `kalpurush.ttf` (with fallbacks to `Shonarb.ttf`, `Shonar.ttf`, `vrindab.ttf`, `vrinda.ttf`, `NirmalaB.ttf`, `Nirmala.ttf`, `Nirmala.ttc`), or custom via `--font-bn <path>`.
- **Multi-Core Glow RAM Note (v1.0.0 Resolved):** Streaming 10-row ring-buffer glow blur cut `kurzgesagt_vector` 8-thread Peak RAM from `182.23 MB` → **`158.48 MB`** (`-23.75 MB`), matching non-glow `tinted_engraving` (`158.28 MB`). Default `--threads 8` is now safe strictly under `< 165 MB`.

---

## 7b. v1.0.0 Final Polish & Benchmarks (`showcase/v1_release/`)

- **Bio Persistence & Continuous Flow:** Fixed `Divide` snap-back (daughter cells persist with subtle drift), preserved `heading`/rotation/breathing across completed actions, added `wrap`/`start_s`/`speed` continuous `flow_vessel` with absorb semantics, and added automatic post-lysis drift for bound antibodies.
- **Smooth Camera & Time Snapping:** Added `CameraBeat.transition` (`1.0s` for `wide`/`push_in`/`follow`, `0.3s` for `impact_shake`), snapped beat boundaries to `1e-4 s`, and verified zero snaps via unit test.
- **Streaming Glow & Determinism:** Replaced `GlowScratch`'s `tmp`/`blurred` buffers with a 10-row streaming ring buffer (bit-identical to reference), extracted shared `render::render_frames()`, added `--progress-json` and `--version`, verified 1T vs 4T bit-identical pixels, and removed all 7 production `.unwrap()` calls.
- **LLM Ergonomics & Spec:** Added `color`/`active_color` aliases, optional `@` prefix stripping, beat/verb error context, and authored [NEON_DSL_SPEC.md](file:///d:/work/ink%20engine/ink_engine/NEON_DSL_SPEC.md).

| Run | Scene / Theme | Threads | Wall Time | FPS | ms/f | Peak RAM |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| `bio_t1` | `v1_bio_explainer.yaml` (`kurzgesagt_vector`, 150f, 10 bio agents) | 1 | `9.51s` | `15.78` | `63.38` | `87.13 MB` |
| `bio_t4` | `v1_bio_explainer.yaml` (`kurzgesagt_vector`, 150f) | 4 | `5.98s` | `25.10` | `39.84` | `117.69 MB` |
| `bio_t8` | `v1_bio_explainer.yaml` (`kurzgesagt_vector`, 150f) | 8 | `4.70s` | **`31.93`** | `31.32` | **`158.48 MB`** |
| `anime_t1` | `v1_anime_clash.yaml` (`tinted_engraving`, 135f) | 1 | `9.64s` | `14.00` | `71.44` | `87.26 MB` |
| `anime_t4` | `v1_anime_clash.yaml` (`tinted_engraving`, 135f) | 4 | `5.66s` | `23.85` | `41.92` | `118.07 MB` |
| `anime_t8` | `v1_anime_clash.yaml` (`tinted_engraving`, 135f) | 8 | `4.45s` | **`30.33`** | `32.97` | **`158.28 MB`** |

- **v1.0.0 `ffprobe` Outputs:**
  - `v1_bio_bilingual.mp4`: `h264 1920x1080 30/1 (5.000s)` + `aac 44100 Hz stereo (5.000s)`, `1.61 MB`
  - `v1_anime_clash.mp4`: `h264 1920x1080 30/1 (4.500s)` + `aac 44100 Hz stereo (4.500s)`, `2.87 MB`
- **Legacy `GEMINI.md`:** Retained for historical context; refer to [AGENTS.md](file:///d:/work/ink%20engine/ink_engine/AGENTS.md) for current Part 7 commands and workflows.
- **No `rayon` on single-frame helpers:** `contact-sheet`, `theme-sheet`, and `frame` run single-threaded (`~0.3–1.2s`) for minimal startup overhead.

---

## 7c. v1.1.0 Upgrades & Benchmarks (Parts 1–3)

### Part 1 — Motion, Procedural Noise, 2-Bone IK Locomotion & HUD Polish
- Added `src/noise.rs`, FBM trauma camera shake + breathing drift, curl-noise scarf/smoke/degranulation turbulence, scoped 12 FPS foreground ink boil, periodic FBM `amoeboid_poly` bio membranes, analytical distance-locked 2-bone IK (`Walk`/`Run`/`FlashStep` + afterimages), smart chest-level `follow(@actor)` camera framing, multi-spike `Waveform.spikes[]`, and animated `CalloutBox` wipes + `0.45s` post-break fade.
- **Tests:** 50/50 passed (`1.68s`), 0 warnings.
- **8T 1080p30:** `v1_bio_explainer.yaml` `40.55 FPS` (`158.05 MB`), `v1_anime_clash.yaml` `26.15 FPS` (`157.94 MB`), `scene_v1_1_part1_qa.yaml` `32.31 FPS` (`kurzgesagt_vector`, `160.95 MB`) / `46.03 FPS` (`engraving`, `147.18 MB`).

### Part 2 — 2.5D Multi-Plane Parallax (`src/backdrop.rs`) & Procedural Synth Foley (`src/audio.rs`)
- Extracted `BackdropCache` into `src/backdrop.rs` with `parallax: bool`, `DepthPreset` (`auto`, `industrial`, `microscopic`, `blueprint_cad`, `none`), seamless `0.35x` far layer, and zero-alloc `1.25x` foreground depth pass.
- Added pure-Rust `src/audio.rs` (44.1 kHz stereo 16-bit PCM WAV, modal glass shatter + shard bounce tinkles, organic rupture pops, FM metallic clash, footsteps, UI micro-foley, `tanh` soft-clip limiter), `--auto-sfx`/`--sfx-gain`/`--sfx-out`, and dual-track FFmpeg `-filter_complex` mixing.
- **Tests:** 56/56 passed (`2.29s`), 0 warnings.
- **8T 1080p30:** `scene_v1_1_part2_qa.yaml` `40.74 FPS` (`kurzgesagt_vector`, `169.74 MB`, `27` SFX in `41.8 ms`, `-3.58 / -27.36 dBFS`) / `40.77 FPS` (`tinted_engraving`, `166.42 MB`).

### Part 3 — Multi-Aspect Layouts (`16:9` / `9:16` / `1:1`) & Neuro / Pharma / Genetics Kit
- Added `AspectPreset` (`landscape`, `shorts`, `square`), narrow-canvas (`w ≤ 1200`) HUD clamping/stacking, exact `1920×1080` anchor equivalence, responsive `.srt` wrapping + portrait `9:16` safe zone (`bottom_y = 0.82 * H`), and aspect-safe parallax scaling.
- Added `neuron` (`fire_impulse`), `synapse_receptor` (`agonist`/`antagonist`, `dock_ligand`), and `dna_helix` (`unzip_dna`) across all 4 themes with procedural Foley cues (`NeuronImpulseSnap`, `ReceptorIonChime`, `ReceptorBlockThud`, `DnaUnzipSweep`).
- **Tests:** **62/62 passed** (`1.80s`), **0 warnings** across test/release/`--features preview`.
- **8T `h264_qsv + aac` Benchmarks:**
  - `9:16` Shorts (`1080×1920`, 180f, `--auto-sfx --srt`): **`32.20 FPS`** (`5.59s`; bench `6.22s`, Peak RAM **`167.05 MB`**), 9 SFX in `31.3 ms` (`-11.87 / -35.97 dBFS`)
  - `1:1` Square (`1080×1080`, 135f, `--auto-sfx`): **`50.19 FPS`** (`2.69s`; bench `2.99s`, Peak RAM **`115.81 MB`**), 6 SFX in `16.9 ms` (`-14.26 / -37.84 dBFS`)
  - `16:9` Themes Kit (`1920×1080`, 60f, `--auto-sfx`): **`22.64 FPS`** (`2.65s`; bench `2.73s`, Peak RAM **`166.96 MB`**), 6 SFX in `23.3 ms` (`-8.62 / -29.85 dBFS`)

---

## 8. Showcase & Report Index

- **Operator Guide:** [AGENTS.md](file:///d:/work/ink%20engine/ink_engine/AGENTS.md)
- **Benchmarks:** [COMPLEXITY_REPORT.md](file:///d:/work/ink%20engine/ink_engine/benchmarks/COMPLEXITY_REPORT.md) · [M2A_PERF_REPORT.md](file:///d:/work/ink%20engine/ink_engine/benchmarks/M2A_PERF_REPORT.md)
- **Part 1 — Geometry, Cel Shading & 4 Themes:** [PART1_SYNC_REPORT.md](file:///d:/work/ink%20engine/ink_engine/showcase/part_1_demo/PART1_SYNC_REPORT.md)
- **Part 2 — Props, Real Fonts & Live Widgets:** [PART2_SYNC_REPORT.md](file:///d:/work/ink%20engine/ink_engine/showcase/part_2_demo/PART2_SYNC_REPORT.md)
- **Part 3 — Action Juice & Layered VFX:** [PART3_SYNC_REPORT.md](file:///d:/work/ink%20engine/ink_engine/showcase/part_3_demo/PART3_SYNC_REPORT.md)
- **Part 4 — Tiered Character Rigs & `BUG-07`:** [PART4_SYNC_REPORT.md](file:///d:/work/ink%20engine/ink_engine/showcase/part_4_demo/PART4_SYNC_REPORT.md)
- **Part 5 — Fracture, Shatter & Organic Rupture:** [PART5_SYNC_REPORT.md](file:///d:/work/ink%20engine/ink_engine/showcase/part_5_demo/PART5_SYNC_REPORT.md)
- **Part 6 — Canonical Bio-Cast & Tissue Kit:** [PART6_SYNC_REPORT.md](file:///d:/work/ink%20engine/ink_engine/showcase/part_6_demo/PART6_SYNC_REPORT.md)
- **Part 7 — DSL, Lazy Fonts, `--audio`, Bangla `.srt` & `rayon`:** [PART7_SYNC_REPORT.md](file:///d:/work/ink%20engine/ink_engine/showcase/part_7_demo/PART7_SYNC_REPORT.md)
- **v1.0.0 — Lock, Bio Persistence, Streaming Glow & Neon Spec:** [V1_RELEASE_REPORT.md](file:///d:/work/ink%20engine/ink_engine/showcase/v1_release/V1_RELEASE_REPORT.md) · [NEON_DSL_SPEC.md](file:///d:/work/ink%20engine/ink_engine/NEON_DSL_SPEC.md)
- **v1.1 Part 1 — Noise, 2-Bone IK Locomotion & HUD Polish:** [V1_1_PART1_SYNC_REPORT.md](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part1_demo/V1_1_PART1_SYNC_REPORT.md)
- **v1.1 Part 2 — 2.5D Parallax & Procedural Auto-Foley:** [V1_1_PART2_SYNC_REPORT.md](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part2_demo/V1_1_PART2_SYNC_REPORT.md)
- **v1.1 Part 3 — Multi-Aspect Layouts & Neuro / Pharma / DNA Kit:** [V1_1_PART3_SYNC_REPORT.md](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part3_demo/V1_1_PART3_SYNC_REPORT.md)
