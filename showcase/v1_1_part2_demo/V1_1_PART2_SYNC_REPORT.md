# `ink_engine v1.1` — Part 2 Sync Report

**Scope:** 2.5D Multi-Plane Parallax & Atmospheric Depth (`src/backdrop.rs`) + Pure-Rust Procedural Synth Audio & Auto-Foley (`src/audio.rs`).  
**Version:** **`ink_engine 1.1.0`** (`C:\Users\hp\.cargo\bin\ink_engine.exe`, built with `--features preview`).  
**Scope Guardrail:** Strictly excluded Part 3 features (no `9:16` / `1:1` responsive layouts, no `neuron` / `synapse_receptor` / `dna_helix` presets).

---

## 1. Summary of Implemented Upgrades

### Phase 1 — 2.5D Multi-Plane Parallax (`src/backdrop.rs`, `src/schema.rs`, `src/dsl.rs`, `src/ink.rs`, `src/render.rs`)
- Extracted `BackdropCache` out of `src/ink.rs` into **`src/backdrop.rs`** (re-exported from `ink.rs` for compatibility).
- Added **`parallax: bool`** (default `true`) and **`depth_preset: DepthPreset`** (`auto`, `industrial`, `microscopic`, `blueprint_cad`, `none`) to `Scene` and YAML `BeatSheet`.
  - When `auto`, infers `microscopic` if `bio_agents` / `Vessel` / `TissueLayer` are present, `blueprint_cad` in `blueprint` theme, else `industrial`.
- **Far Background Plane (`0.35x` horizontal / `0.18x` vertical):** Pre-rendered once at startup as a single horizontally seamless (`modulo w`) translucent `Pixmap` shared via `Arc<BackdropCache>` across all `rayon` worker threads (~`8.3 MB` total at 1080p).
  - **`industrial`:** Seamless distant support columns, recessed semicircular arches, upper diagonal truss gantry, far horizontal conduits, and atmospheric horizon haze.
  - **`microscopic`:** 24 soft out-of-focus plasma bokeh orbs + 2 seamless undulating distant stromal/vessel contours.
  - **`blueprint_cad`:** Secondary horizontal elevation datum lines with ticks, structural `+` grid crosshairs, and faint circular compass arcs.
- **Foreground Depth Plane (`1.25x` — Zero Extra `Pixmap` RAM):** Lightweight analytical pass rendered after world entities / speed lines and **before** screen-space HUD (`CalloutBox`, `Waveform`, captions):
  - 20 drifting low-opacity dust motes / plasma spores driven by `noise::fbm_1d`.
  - Subtle `1.25x` far-edge silhouettes (`industrial` narrow scrolling rail post + corner brackets, `microscopic` soft edge wisps, `blueprint_cad` margin scale ticks).

### Phase 2 — Pure-Rust Procedural Synth Audio & Auto-Foley (`src/audio.rs`, `src/fracture.rs`, `src/main.rs`)
- Zero external audio/DSP crates; pure-Rust deterministic **44,100 Hz stereo 16-bit PCM `.wav`** generator with SplitMix64 PRNG, Chamberlin SVF (`LP`/`BP`/`HP`), equal-power stereo panning from world X relative to active camera, and smooth `tanh` soft-clip master limiter (`[-0.98, 0.98]`).
- **CLI Flags (`ink_engine render`):**
  - `--auto-sfx`: synthesizes deterministic Foley directly from the compiled `Scene`.
  - `--sfx-gain <dB>`: defaults to **`-14.0 dB`** with `--audio` (dual-track) and **`-4.0 dB`** solo.
  - `--sfx-out <path.wav>`: optionally saves the raw synthesized Foley WAV; otherwise temp `.autosfx_tmp.wav` is cleaned up automatically after FFmpeg finishes.
- **Foley Voices (`extract_sfx_events`):**
  - **`Walk` / `Run` Footsteps:** Exact analytical foot-strike timestamps from Part 1 IK (`locomotion_stride_len` + `locomotion_inv_progress`).
  - **`FlashStep` Whoosh:** Bandpass noise sweep (`320 → 2400 → 450 Hz`) with dynamic stereo pan tracking dash direction.
  - **`Slash` / `Clash`:** Fast air whoosh + inharmonic metallic FM ring (`1 : 2.756`, `1 : 5.404`; detuned stereo shimmer on dual clash).
  - **`BreakMode::Shatter` (Modal Resonator Bank):** Crisp `> 3.2 kHz` break transient + 10–14 inharmonic high-Q exponentially decaying sine partials (`1.8–7.5 kHz`) + delicate glass tinkles scheduled at the analytical `ground_y` first-bounce of the largest shards via `fracture::shard_first_bounce_info`.
  - **`BreakMode::Rupture` / `lyse`:** Wet pitch-dropping resonant LP membrane pop (`260 → 70 Hz`) + high-frequency fizz + 7 pitch-rising micro-bubbles (`500 → 1400 Hz`).
  - **Bio Action Cues:** Warm organic pulse on `Engulf` / `Degranulate`; crisp harmonic fifth ping on `Bind`.
  - **`LandSlam`:** Sub-bass pitch sweep (`115 → 36 Hz`) + damped metallic beam rattle modes (`195 / 312 / 478 Hz`).
  - **HUD Micro-Foley (`~ -16 dB` relative):** Soft UI click on `CalloutBox` `t_start` wipe-in and subtle radar blip on `Waveform` `spikes`.
- **Dual-Audio FFmpeg Muxing:** When both `--audio <vo>` and `--auto-sfx` are passed, uses `-filter_complex` (`aresample=44100`, `volume=<gain>dB`, `amix=inputs=2:duration=first:dropout_transition=0:normalize=0,alimiter=limit=0.95`) with hardware `h264_qsv` + AAC `192k` (**0 fallbacks**).

---

## 2. Verification & Performance Comparison (1080p30, 8 Threads, `h264_qsv`)

| Metric / Benchmark | v1.1 Part 1 (flat) | v1.1 Part 2 (2.5D parallax) | Notes |
| :--- | :---: | :---: | :--- |
| **Unit Tests** (`cargo test --release --offline`) | 50 / 50 passed | **56 / 56 passed** (`2.29s`) | **+6 new tests** |
| **`rustc` Warnings** (tests / release / preview) | **0** | **0** | All 3 targets clean |
| **Encoder Fallbacks (`h264_qsv` only)** | **0** | **0** | Hardware QSV only |
| **Legacy Scenes** (15 JSON + 7 YAML) | 15 JSON / 6 YAML | **15 JSON / 7 YAML validated** | Includes Part 1 QA YAML |
| **Parallax 1T vs. 4T `rayon` Determinism** | Byte-identical | **Byte-identical** | `parallax_single_frame_vs_rayon_byte_identical` |
| `scene_v1_1_part2_qa.yaml` (`kurzgesagt_vector`, 195f, 8T, `--auto-sfx`) | — | **`40.74 FPS` (`24.55 ms/f`, `169.74 MB`)** | `4.787s` total (`4.45s` render), `41.8 ms` WAV synth |
| `scene_v1_1_part2_qa.yaml` (`tinted_engraving`, 195f, 8T, `--auto-sfx`) | — | **`40.77 FPS` (`24.53 ms/f`, `166.42 MB`)** | `4.783s` total (`4.74s` render), `72.2 ms` WAV synth |
| `v1_bio_explainer.yaml` (`kurzgesagt_vector`, 150f, 8T) | `40.55 FPS` (`24.66 ms/f`, `158.05 MB`) | **`28.70 FPS` (`34.84 ms/f`, `167.11 MB`)** | Auto `microscopic` parallax (`+9 MB` shared `far_layer`) |
| `v1_anime_clash.yaml` (`tinted_engraving`, 135f, 8T) | `26.15 FPS` (`38.23 ms/f`, `157.94 MB`) | **`22.52 FPS` (`44.40 ms/f`, `166.89 MB`)** | Auto `industrial` parallax (`+9 MB` shared `far_layer`) |

### New Unit Tests Added (+6)
1. `backdrop::tests::parallax_panning_extreme_coords_never_panics_or_leaves_blanks`
2. `backdrop::tests::parallax_false_matches_flat_backdrop`
3. `render::tests::parallax_single_frame_vs_rayon_byte_identical`
4. `audio::tests::audio_synthesis_is_deterministic_and_zero_clip`
5. `audio::tests::audio_energy_aligns_with_scheduled_events_and_silent_lead_in`
6. `audio::tests::wav_header_and_sample_count_are_valid`

---

## 3. Audio Telemetry & Dual-Audio Mux Verification

| Output | Streams | Size | Synth Time | Events | `volumedetect` (`mean / max`) |
| :--- | :--- | ---: | ---: | :---: | :---: |
| [v1_1_part2_sfx.wav](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part2_demo/v1_1_part2_sfx.wav) | `pcm_s16le`, 44.1 kHz, 2ch, `6.500s` | `1119.8 KB` | `41.8 ms` | `27` | `-27.4 dB / -3.6 dB` (internal: `-27.36 / -3.58 dBFS`) |
| [v1_1_part2_kurzgesagt_sfx.mp4](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part2_demo/v1_1_part2_kurzgesagt_sfx.mp4) | `h264` 1080p30 + `aac` 44.1 kHz 2ch (`6.500s`) | `2468.7 KB` | `41.8 ms` | `27` | `-27.5 dB / -4.1 dB` |
| [v1_1_part2_tinted_sfx.mp4](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part2_demo/v1_1_part2_tinted_sfx.mp4) | `h264` 1080p30 + `aac` 44.1 kHz 2ch (`6.500s`) | `4729.2 KB` | `72.2 ms` | `27` | `-27.5 dB / -4.1 dB` |
| Dual-audio CLI mix test (`--audio` + `--auto-sfx --sfx-gain -14.0`) | `h264` 1080p30 + `aac` 44.1 kHz 2ch (`6.500s`) | temp cleaned | `45.8 ms` | `27` | `-23.5 dB / -11.8 dB` (0 clipping, temp WAV removed) |

- Verified zero leftover `.autosfx_tmp.wav` files after both solo `--auto-sfx` (`v1_1_part2_tinted_sfx.mp4`) and dual-audio (`--audio` + `--auto-sfx`) renders.

---

## 4. Visual QA Artifacts & Notes

| Artifact | Details |
| :--- | :--- |
| [scene_v1_1_part2_qa.yaml](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part2_demo/scene_v1_1_part2_qa.yaml) | 6.5s @ 1080p30 wide-pan QA scene (`industrial` 2.5D parallax + all major Foley cues) |
| [v1_1_part2_parallax_sheet.png](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part2_demo/v1_1_part2_parallax_sheet.png) | 3×2 contact sheet (`kurzgesagt_vector`: `0.70, 2.00, 2.85, 3.45, 4.55, 5.70s`) |
| [v1_1_part2_tinted_sheet.png](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part2_demo/v1_1_part2_tinted_sheet.png) | 2×2 contact sheet (`tinted_engraving`: `0.70, 2.85, 3.45, 5.70s`) |

### Visual Fix Caught & Resolved During QA Pass
- **`pan_zone` bracket left-edge clip:** On the initial contact sheet, the `pan_zone` bracket (`from: [220, 840]` to `[1240, 840]`) placed its pill right on the left border during the final wide pan (`target: [1480, 540]`), clipping `"2."`. Shifted `from` to `[660, 840]` so the `2.5D PAN: 0.35x / 1.0x / 1.25x` label stays completely unclipped across all 6 tiles.
- **Verified clean:** Distinct `0.35x` far column/arch/truss lag vs. `1.0x` floor beam & hero vs. `1.25x` drifting motes/rail post; zero seam across panning; zero foreground occlusion of hero/biology/HUD; crisp non-jittering HUD text and clean Spike #1 / Spike #2 ticks on both themes.
