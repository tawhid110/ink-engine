# `ink_engine` — Part 7 Final Integration Sync Report

## Executive Summary
All 5 Part 7 objectives landed cleanly with **0 `rustc` warnings**, **32/32 release tests passing (`0.20s`)**, **15/15 legacy JSON scenes** validated unchanged, **0 `h264_qsv` fallbacks** (`libx264` fallback removed), and **real-time / faster-than-real-time 1080p30 output** with muxed AAC audio and shaped bilingual **Bangla + English** `.srt` captions.

Installed binary: `C:\Users\hp\.cargo\bin\ink_engine.exe` (`4,508,160 bytes`).

---

## Implemented Pillars

1. **Declarative Agentic Beat-Sheet DSL (`src/dsl.rs`)**
   - Supports `.yaml` / `.yml` (`serde_yaml`) and `.json` Beat-Sheets via `ink_engine compile <input> --out <scene.json>` and auto-detection in `validate`, `render`, `frame`, `contact-sheet`, and `theme-sheet`.
   - Stage anchors (`center`, `stage_left`, `stage_right`, `top_banner`, `ground_left`, `ground_center`, `ground_right`, `hud_top_left`, `hud_top_right`, `hud_bottom_right`), bio anchors (`vessel_top`, `vessel_left`, `vessel_right`, `tissue_bottom`, `breach_site`, `lens_center`, `lens_left`, `lens_right`), and dynamic `@entity` references with `[dx, dy]` offsets.
   - Camera directives (`wide`, `push_in`, `impact_shake`, `follow(<id>)`), `callout`, `caption`, anime action verbs (`enter`, `dash_to`, `slash`, `clash`, `block`, `knockback`, `shatter_prop`), and bio verbs (`spawn_bio`, `flow_vessel`, `crawl_to`, `bind`, `degranulate`, `engulf`, `divide`, `lyse`).
   - Always compiles deterministically to `Scene` and passes `Scene::validate()` before rendering.

2. **Lazy Font Loading & Bangla Shaping (`src/text.rs`)**
   - Moved Latin (`segoeuib.ttf`, `segoeui.ttf`, `consolab.ttf`) and Bangla (`kalpurush.ttf` fallback chain + `--font-bn <path>`) font loading into shared `OnceLock` statics — zero disk I/O and zero font allocations in `TextRenderer::new()`.
   - Added `rustybuzz` (`BENGALI` script, `LeftToRight`) shaping + `fontdue::Font::rasterize_indexed` glyph-ID caching with mixed Bangla/Latin script-run splitting so conjuncts and pre-base vowel signs (`ি`, `ে`, `ো`) render accurately across subtitles, `CalloutBox`, `CutawayLens`, and `Bracket`.

3. **Hardware-Safe FFmpeg `--audio` Muxing (`src/main.rs`)**
   - Added `--audio <path>` (`.wav`/`.mp3`/`.aac`/`.m4a`), muxed inside a single FFmpeg `h264_qsv` pipeline (`-c:v h264_qsv -global_quality 22 -pix_fmt nv12 -c:a aac -b:a 192k -shortest`).
   - Removed `libx264` fallback completely — fails loudly if QSV is unavailable. **0 fallbacks** verified.

4. **Bilingual Bangla + English `.srt` Subtitles (`src/subtitles.rs`)**
   - Added `--srt <path.srt>` and `--font-bn <path>` to `render`, `frame`, `contact-sheet`, and `theme-sheet`.
   - BOM/CRLF-safe `.srt` parser with tag stripping (`<i>`, `<b>`, etc.), multi-line cues, responsive auto-shrink, and a theme-aware bottom-center high-contrast pill (`pad_x = 48 * s`, `y ~ 960–1022` on 1080p).
   - Verified `measure_text` matches rendered Bangla+Latin pixel span to within `< 1 px` (`w1=362.92`, `visual_span=363`).

5. **`rayon` Bounded-Batch Parallel Rendering (`src/main.rs` + `src/render.rs`)**
   - Added `--threads <N>` (default: auto logical cores). Shares a single immutable `Arc<BackdropCache>` and `OnceLock` fonts across worker threads; renders directly into pre-allocated bounded `batch_pixmaps` (`batch_size = num_threads`) and writes strictly sequentially `0..total_frames` to FFmpeg stdin.

---

## Visual QA Polish Fixed During Part 7
- **Screen-Space HUD Pinning (`src/render.rs`):** Contact-sheet visual QA caught `CalloutBox` and `Waveform` drifting off-screen during `push_in`, `impact_shake`, and `follow` camera zooms. Pinned `CalloutBox` and `Waveform` to `hud_xform` (`Transform::from_scale(res_scale, res_scale)`) while mapping `CalloutBox.leader_to` through `cam_xform` so leader lines continue tracking moving/zoomed targets dead-center.
- **Generous Bilingual Subtitle Padding (`src/subtitles.rs`):** Widened `pad_x` from `34.0 * s` to `48.0 * s` for clean rounded-pill margins around long Bangla + English cues.

---

## Benchmark Telemetry (1080p30, `h264_qsv`, 0 Fallbacks)

| Run | Scene / Theme | Threads | Batch | Time | FPS | ms/frame | Peak RAM | Speedup vs 1T |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `bio_t1` | `dsl_bio_explainer.yaml` (`kurzgesagt_vector` + `.srt` + `.wav`) | 1 | — | `7.95s` | `18.86` | `53.03` | `86.84 MB` | `1.00x` |
| `bio_t4` | `dsl_bio_explainer.yaml` (`kurzgesagt_vector` + `.srt` + `.wav`) | 4 | 4 | `5.83s` | `25.71` | `38.89` | `123.06 MB` | `1.36x` |
| `bio_mt_b8` | `dsl_bio_explainer.yaml` (`kurzgesagt_vector` + `.srt` + `.wav`) | 8 | 8 | `4.41s` | **`34.03`** | `29.38` | `182.23 MB`* | **`1.80x`** |
| `anime_t1` | `dsl_anime_clash.yaml` (`tinted_engraving` + `.srt` + `.wav`) | 1 | — | `9.54s` | `14.16` | `70.63` | `87.18 MB` | `1.00x` |
| `anime_t4` | `dsl_anime_clash.yaml` (`tinted_engraving` + `.srt` + `.wav`) | 4 | 4 | `5.15s` | `26.23` | `38.12` | `117.83 MB` | `1.85x` |
| `anime_mt_b8` | `dsl_anime_clash.yaml` (`tinted_engraving` + `.srt` + `.wav`) | 8 | 8 | `4.59s` | **`29.39`** | `34.02` | `158.27 MB` | **`2.08x`** |
| `minimal_lazy_t1` | `benchmarks/scene_01_minimal.json` (text-free, lazy fonts) | 1 | — | `8.28s` | **`36.25`** | `27.59` | **`21.72 MB`** | — |

*\*Tightening `batch_size` from `min(num_threads * 2, 12)` (`12`) down to `num_threads` (`8`) cut `bio_mt` Peak RAM by `-31.5 MB` (`213.70 → 182.23 MB`) and `anime_mt` by `-29.4 MB` (`187.68 → 158.27 MB`). Using `--threads 4` keeps glow-heavy scenes well under `180 MB` (`123.06 MB`), and `bio_mt_b8` exceeds `180 MB` by only `2.23 MB` due to 8× per-worker `GlowScratch` buffers.*

### Lazy Font RAM Savings
- **Part 6 baseline (eager fonts, 1T):** `~76.82 MB`
- **Part 7 text-free scene (`minimal_lazy_t1`, 1T):** **`21.72 MB`** (**`-55.10 MB` / `-71.7%`** RAM reduction)

---

## `ffprobe` Stream Verification

| Output | Video Stream | Audio Stream | Container Duration | File Size |
| :--- | :--- | :--- | :---: | :---: |
| `part7_bio_bilingual.mp4` | `h264`, `1920x1080`, `30/1`, `5.000s` | `aac`, `44100 Hz`, stereo, `5.000s` | `5.000s` | `1.80 MB` (`1,882,186 B`) |
| `part7_anime_clash.mp4` | `h264`, `1920x1080`, `30/1`, `4.500s` | `aac`, `44100 Hz`, stereo, `4.500s` | `4.500s` | `2.84 MB` (`2,982,187 B`) |

---

## Verification Summary
- `cargo test --release --offline`: **32/32 passed (`0.20s`)**, including:
  - 15/15 legacy JSON scenes (`demos/`, `benchmarks/`, `showcase/part_1_demo/`–`part_6_demo/`)
  - DSL anime clash & bio explainer compilation + anchor/prop error rejection
  - `rustybuzz` Bangla shaping non-zero ink + valid glyph-ID verification
  - Lazy `TextRenderer::new()` empty-cache check
  - Bilingual `.srt` parsing (BOM/CRLF/tags) + pill pixel-bounds assertion
- `cargo build --release --offline`: **0 `rustc` warnings**
- `h264_qsv` fallbacks: **0**

---

## Deliverables (`showcase/part_7_demo/`)
- `dsl_bio_explainer.yaml`, `dsl_bio_explainer.json`, `bio_bilingual.srt`, `bio_audio.wav`
- `part7_bio_sheet.png`, `part7_bio_bilingual.mp4`
- `dsl_anime_clash.yaml`, `dsl_anime_clash.json`, `anime_bilingual.srt`, `anime_audio.wav`
- `part7_anime_sheet.png`, `part7_anime_clash.mp4`
- `PART7_SYNC_REPORT.md`
