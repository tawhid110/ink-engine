# `ink_engine v1.0.0` — Release Report

**Status:** Locked, verified, and installed on `PATH` (`C:\Users\hp\.cargo\bin\ink_engine.exe`, `ink_engine 1.0.0`).  
**Verification Baseline:** `cargo test --release --offline` **42/42 passed (`1.74s`)**, **15/15** legacy JSON scenes validated `OK`, **2/2** golden DSL YAML examples validated `OK`, **0 `rustc` warnings**, **0 production `.unwrap()` calls**, **0 `h264_qsv` fallbacks**.

---

## 1. Summary of v1.0.0 Polish Changes

### Bio State Persistence & Continuous Vessel Flow (`src/schema.rs`, `src/bio.rs`, `src/dsl.rs`)
- **`Divide` persistence:** Fixed the confirmed snap-back bug in `evaluate_bio_state()` by recording `divide_done` across completed actions so divided cells remain two daughter cells with subtle deterministic idle drift after `t >= t_end` (`lymph_1` verified in Beat 3 & 4).
- **Orientation & breathing persistence:** `CrawlTo`, `Engulf`, `Bind`, and wrapping `FlowAlong` now carry `heading` (and `rot_rad` / calm idle breathing) across completed intervals.
- **Continuous wrap-around `flow_vessel`:** Added optional `wrap`, `start_s`, and `speed` to `BioAction::FlowAlong` (backward-compatible `#[serde(default, skip_serializing_if = ...)]`). `dsl.rs` defaults `flow_vessel` (`alias: flow_along`) to `continuous: true`, absorbs duplicate declarations on already-wrapping agents, projects `start_s` from initial `pos`, and extends flow windows seamlessly across the scene (zero mid-video freezes or `-80` teleports).
- **Antibody lysis drift:** `Bind` tracks docked position and bound target entity IDs; when `Lyse` ruptures a target, bound agents with no subsequent action automatically append a gentle drift `CrawlTo` away from the lysed debris.

### Smooth Beat-to-Beat Camera Transitions (`src/schema.rs`, `src/physics.rs`, `src/dsl.rs`)
- Added optional `transition: Option<f32>` to `CameraBeat` and `CameraDirective::Detailed` (`wide`/`push_in`/`follow`/fallback → `1.0s`, `impact_shake` → `0.3s`), easing `target`/`zoom` over `min(transition, beat_duration)` while preserving full-beat damped `shake`.
- Snapped all DSL timestamps with `snap_t` (`1e-4 s`) to eliminate floating-point gaps (`3.1999998` vs `3.2`).
- Normalized camera preset strings (case-insensitive, `-`/space → `_`, plus `follow:@id` / `follow @id`).
- Verified zero snaps across `dsl_bio_explainer.yaml` (`dsl::tests::camera_has_no_snaps`).

### Streaming Glow Blur & `< 165 MB` 8-Thread Peak RAM (`src/ink.rs`, `src/render.rs`, `src/main.rs`)
- Replaced `GlowScratch`'s two full-plane half-res buffers (`tmp` + `blurred`, `~4.1 MB` per worker) with a **10-row streaming horizontal-blur ring buffer** (`~38 KB` per worker) compositing straight into the destination frame.
- Added `ink::tests::streaming_glow_matches_reference` confirming **bit-identical** output on both even (`194x122`) and odd (`195x123`) dimensions.
- Extracted shared `render::render_frames()` for both CLI rendering and determinism testing, added `--progress-json <path>` live telemetry, and added `--version` (`1.0.0`).
- Added `render::tests::single_and_multi_thread_frames_are_bit_identical` confirming **bit-identical** pixels between `--threads 1` and `--threads 4` on both bio and anime scenes.

### Code Hardening & LLM Ergonomics (`src/*.rs`)
- Added `color` / `active_color` serde aliases across `EnvProp`, `CalloutDirective`, `CastMember::Bio`, and `SpawnBio`.
- Normalized optional leading `@` prefixes on verb/cast/spawn IDs, added case-insensitive anchor lookup with bare-id entity fallback, replaced `spatial.entity_pos[...]` indexing with `.get(...).ok_or_else(...)`, and wrapped verb/camera/callout errors with beat index, label, and verb name.
- Added max resolution validation (`<= 7680x4320`) plus `speed`/`start_s` checks in `Scene::validate()`.
- Eliminated all **7** production `.unwrap()` calls (remaining `.unwrap()`s exist strictly inside `#[cfg(test)]`).

### AI Director Documentation
- Authored [NEON_DSL_SPEC.md](file:///d:/work/ink%20engine/ink_engine/NEON_DSL_SPEC.md) with two validated golden examples (`golden_anime.yaml`, `golden_bio.yaml`).

---

## 2. Benchmark Comparison (`1080p30`, `h264_qsv + aac`, 20s Cooldowns)

Data: [v1_benchmark_results.json](file:///d:/work/ink%20engine/ink_engine/benchmarks/v1_benchmark_results.json) (wall-clock via `run_v1_bench.ps1`; Part 7 baseline from `PART7_SYNC_REPORT.md`).

| Run | Scene / Theme | Threads | Wall Time | FPS | ms/f | Peak RAM | Part 7 Peak RAM | Delta |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `bio_t1` | `v1_bio_explainer.yaml` (`kurzgesagt_vector`, 150f, 10 bio agents) | 1 | `9.51s` | `15.78` | `63.38` | `87.13 MB` | `86.84 MB` | `+0.29 MB` |
| `bio_t4` | `v1_bio_explainer.yaml` (`kurzgesagt_vector`, 150f) | 4 | `5.98s` | `25.10` | `39.84` | **`117.69 MB`** | `123.06 MB` | **`-5.37 MB`** |
| `bio_t8` | `v1_bio_explainer.yaml` (`kurzgesagt_vector`, 150f) | 8 | `4.70s` | **`31.93`**\* | `31.32` | **`158.48 MB`** | `182.23 MB` | **`-23.75 MB`** |
| `anime_t1` | `v1_anime_clash.yaml` (`tinted_engraving`, 135f) | 1 | `9.64s` | `14.00` | `71.44` | `87.26 MB` | `87.18 MB` | `+0.08 MB` |
| `anime_t4` | `v1_anime_clash.yaml` (`tinted_engraving`, 135f) | 4 | `5.66s` | `23.85` | `41.92` | `118.07 MB` | `117.83 MB` | `+0.24 MB` |
| `anime_t8` | `v1_anime_clash.yaml` (`tinted_engraving`, 135f) | 8 | `4.45s` | **`30.33`**\* | `32.97` | **`158.28 MB`** | `158.27 MB` | `+0.01 MB` |

*\*Engine-reported render times inside `ink_engine`: `bio_t8` = `4.62s` (`32.47 FPS`), `anime_t8` = `4.42s` (`30.54 FPS`). `v1_bio_explainer.yaml` adds a 4th flowing vessel cell (`rbc_3`), continuous wrap sampling, and post-lysis antibody drift compared to Part 7's 9-agent scene. Both 8-thread Peak RAM figures are **`~6.5 MB` under the `< 165 MB` ceiling**.*

---

## 3. `ffprobe` & Visual QA Verification

| Deliverable | Video Stream | Audio Stream | Duration | Size |
| :--- | :--- | :--- | :---: | :---: |
| `v1_bio_bilingual.mp4` | `h264`, `1920x1080`, `30/1` | `aac`, `44100 Hz`, stereo | `5.000s` | `1.61 MB` (`1,690,080 B`) |
| `v1_anime_clash.mp4` | `h264`, `1920x1080`, `30/1` | `aac`, `44100 Hz`, stereo | `4.500s` | `2.87 MB` (`3,008,084 B`) |

- **`v1_bio_sheet.png` (`0.6, 2.2, 3.6, 4.7s`):** RBCs & platelet spread evenly across the vessel throughout all panels; `lymph_1` divides at `2.2s` and **persists as two daughter cells** at `3.6s` and `4.7s`; `ab_1` docks on `bac_invader` and **drifts free** after lysis at `4.7s`.
- **Beat boundary frames (`1.35/1.45s`, `3.15/3.25s`):** Smooth continuous zoom and zero cell snap-backs or teleports.
- **`v1_anime_sheet.png` (`0.6, 1.6, 2.8, 3.9s`):** Crisp `tinted_engraving` clash, shatter, dust puffs, screen-pinned bilingual HUD/subtitles, and clean inner-border clipping on `follow(@kaito)`.

---

## 4. Test Breakdown (`42/42` Passed)
- Baseline from Part 7: `32` tests
- New v1.0.0 tests (`+10`):
  - `bio::tests`: `divide_persists_after_completion`, `bind_and_crawl_persist_end_state`, `wrap_flow_is_continuous`
  - `dsl::tests`: `flow_vessel_is_continuous_and_absorbed`, `antibody_drifts_after_lysis`, `aliases_and_at_prefix_tolerated`, `error_mentions_beat_and_label`, `camera_has_no_snaps`
  - `ink::tests`: `streaming_glow_matches_reference`
  - `render::tests`: `single_and_multi_thread_frames_are_bit_identical`

---

## 5. Deliverables (`showcase/v1_release/`)
- `v1_bio_explainer.yaml`, `v1_bio_explainer.json`, `bio_bilingual.srt`, `bio_audio.wav`, `v1_bio_sheet.png`, `v1_bio_bilingual.mp4`
- `v1_anime_clash.yaml`, `v1_anime_clash.json`, `anime_bilingual.srt`, `anime_audio.wav`, `v1_anime_sheet.png`, `v1_anime_clash.mp4`
- `golden_bio.yaml`, `golden_anime.yaml`
- `V1_RELEASE_REPORT.md`
- Root docs: [NEON_DSL_SPEC.md](file:///d:/work/ink%20engine/ink_engine/NEON_DSL_SPEC.md), [ENGINE_REPORT.md](file:///d:/work/ink%20engine/ink_engine/ENGINE_REPORT.md), [AGENTS.md](file:///d:/work/ink%20engine/ink_engine/AGENTS.md)
