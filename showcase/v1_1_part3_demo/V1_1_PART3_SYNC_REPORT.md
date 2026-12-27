# `ink_engine v1.1` — Part 3 Sync Report

**Scope:** Multi-Aspect Responsive Layouts (`16:9` / `9:16` / `1:1`) & Extended Neuro / Pharmacology / Genetics Kit (`neuron`, `synapse_receptor`, `dna_helix`).  
**Installed Binary:** `C:\Users\hp\.cargo\bin\ink_engine.exe` (`ink_engine 1.1.0`, built with `--features preview`).

---

## 1. Build, Test & Compatibility Verification

| Check | Result |
| :--- | :--- |
| `cargo test --release --offline` | **62 passed, 0 failed** (`1.80s`) |
| `cargo build --release --offline` | **OK — 0 `rustc` warnings** (`1m 21s`) |
| `cargo build --release --features preview --offline` | **OK — 0 `rustc` warnings** (`1m 27s`) |
| Backward compatibility corpus | **15 JSON + 8 YAML** legacy scenes deserialize, compile, and validate cleanly |
| Exact `1920×1080` anchor equivalence | Verified (`center=[960,540]`, `hud_top_left=[90,80]`, `hud_top_right=[1450,80]`, `hud_bottom_right=[1450,740]`, `top_banner=[960,120]`, `ground_center=[960,840]`) |
| `9:16` determinism (`1080×1920`, all 3 new presets + `.srt`) | Single-frame vs. 4-thread `rayon` batch **100% byte-identical** |
| Hardware encoder | **`h264_qsv + aac` (0 `libx264` fallbacks)** on `1080×1920`, `1080×1080`, and `1920×1080` |

### New Unit Tests Added (+6 over Part 2's 56 → 62 total)
- `schema::tests::validate_rejects_invalid_neuro_pharma_dna_nodes`
- `dsl::tests::aspect_presets_resolve_dimensions_and_exact_1080p_anchors`
- `dsl::tests::compiles_neuro_pharma_genetics_verbs`
- `subtitles::tests::shorts_portrait_subtitles_fit_safe_zone_and_wrap`
- `render::tests::shorts_9_16_neuro_kit_single_vs_rayon_byte_identical`
- `audio::tests::neuro_pharma_dna_audio_events_and_energy`

---

## 2. Performance & Audio Telemetry Across Aspect Ratios (`--threads 8`, `h264_qsv + aac`)

| Scene / Aspect | Resolution | Frames | Render Time (`wall`) | FPS | ms/frame | Peak RAM | Auto-SFX Events | Synth Time | Peak / RMS dBFS |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `scene_v1_1_part3_shorts_neuro.yaml` (`9:16` Shorts + `--srt`) | `1080×1920` | 180 (`6.0s`) | `5.59s` (`6.22s` bench) | `32.20` (`28.94` bench) | `31.06 ms` (`34.55 ms` bench) | **`167.05 MB`** | 9 | `31.3 ms` | `-11.87 / -35.97 dBFS` |
| `scene_v1_1_part3_square_pharma.yaml` (`1:1` Square) | `1080×1080` | 135 (`4.5s`) | `2.69s` (`2.99s` bench) | `50.19` (`45.18` bench) | `19.93 ms` (`22.13 ms` bench) | **`115.81 MB`** | 6 | `16.9 ms` | `-14.26 / -37.84 dBFS` |
| `scene_v1_1_part3_themes_kit.yaml` (`16:9` Kit Lineup) | `1920×1080` | 60 (`2.0s`) | `2.65s` (`2.73s` bench) | `22.64` (`22.00` bench) | `44.17 ms` (`45.45 ms` bench) | **`166.96 MB`** | 6 | `23.3 ms` | `-8.62 / -29.85 dBFS` |

> **Note:** `16:9 Themes Kit` includes 4 full-complexity world primitives (Neuron + 2 Receptors + DNA Helix) plus 4 brackets in a single 60-frame startup-heavy burst; sustained steady-state throughput at `1080×1920` and `1080×1080` exceeds `28.9–50.2 FPS` with Peak RAM completely flat vs. v1.1 Part 1–2 (`~167 MB` for 2.07 MP frames, `115.8 MB` for 1.17 MP square frames).

### `ffprobe` & `volumedetect` Output Verification
- **`v1_1_part3_shorts_neuro.mp4`** (`1,243,577 bytes`): `h264`, `1080×1920`, `30/1 fps`, `6.000s`, `180 frames`, `aac` `44100 Hz` stereo; WAV `volumedetect`: `mean_volume: -36.0 dB`, `max_volume: -11.9 dB`.
- **`v1_1_part3_square_pharma.mp4`** (`1,075,917 bytes`): `h264`, `1080×1080`, `30/1 fps`, `4.500s`, `135 frames`, `aac` `44100 Hz` stereo; WAV `volumedetect`: `mean_volume: -37.8 dB`, `max_volume: -14.3 dB`.

---

## 3. Modules Changed

| Module | Summary |
| :--- | :--- |
| `src/schema.rs` | Added `AspectPreset` (`Landscape`/`16:9`, `Shorts`/`9:16`, `Square`/`1:1`), `ReceptorMode` (`Agonist`, `Antagonist`), `SchematicNode::{Neuron, SynapseReceptor, DnaHelix}`, `resolved_depth_preset` bio detection, strict `validate()` checks, and unit tests. |
| `src/dsl.rs` | Added `aspect` + optional `width`/`height` on `BeatSheet`, narrow-canvas (`w <= 1200`) HUD margins & anti-collision clamping/stacking, exact `1920×1080` anchor preservation, `EnvProp::{Neuron, SynapseReceptor, DnaHelix}`, `BeatVerb::{FireImpulse, DockLigand, UnzipDna}`, waveform spike recording, and unit tests. |
| `src/subtitles.rs` | Scaled by `out_w.min(out_h) / 1080.0`, added whitespace word wrapping (`wrap_lines_to_width`), enforced safe horizontal margins (`<= width - 110*s`), and placed portrait `9:16` captions in the Shorts/Reels safe zone (`bottom_y = 0.82 * height`). |
| `src/backdrop.rs` | Scaled `Industrial` bays/truss thickness, `Microscopic` bokeh/stromal contours, and `BlueprintCad` grid/compass radii by `wf.min(hf) / 1080.0`; adapted foreground industrial post period for narrow/tall frames. |
| `src/bio.rs` | Added zero-`Mask`, stateless, 4-theme renderers: `draw_neuron` (multipolar FBM soma, branching dendrites, myelin sheaths, Nodes of Ranvier, terminal boutons, saltatory action-potential arc), `draw_synapse_receptor` (curved lipid bilayer, 2-lobed pore, agonist opening + ion stream, antagonist wedge + blocked glyph + bounced ions), and `draw_dna_helix` (depth-sorted 2.5D ribbons, A–T/G–C rungs, continuous spin, Y-fork unzip + rotating helicase ring). |
| `src/render.rs` | Dispatched `Neuron`, `SynapseReceptor`, and `DnaHelix` in world space and added `shorts_9_16_neuro_kit_single_vs_rayon_byte_identical`. |
| `src/audio.rs` | Added `NeuronImpulseSnap`, `ReceptorIonChime`, `ReceptorBlockThud`, and `DnaUnzipSweep` procedural Foley voices, event extraction, and `neuro_pharma_dna_audio_events_and_energy` unit test. |

---

## 4. Visual QA Notes & Polish Applied

All 3 contact sheets were visually inspected before and after polish fixes:
1. **`v1_1_part3_shorts_sheet.png` (`9:16`):** Clean top HUD row (`CalloutBox` + `Waveform`, zero overlap), crisp vertical stage hierarchy, readable bilingual English + Bangla safe-zone captions. **Fixes applied:** started agonist ion stream strictly inside the pore neck (`center.y - lobe_h * 0.42`) so the docked gold diamond ligand stays 100% unobstructed; corrected Bangla transliteration `অ্যাগোনেস্ট` → `অ্যাগোনিস্ট`.
2. **`v1_1_part3_square_sheet.png` (`1:1`):** Clean `PHARMA 600x` `CutawayLens`, antagonist blockade X-glyph + bounced ions, clear `CHANNEL CURRENT` waveform spike. **Fix applied:** tightened `chromatin` span (`[295, 665] → [785, 665]`, `width: 62`) and widened lens radius (`345 → 355`) for generous inner clearance during unzip.
3. **`v1_1_part3_themes_sheet.png` (`16:9` 4-Theme Kit):** Confirmed crisp silhouette, readability, contrast, and palette harmony across `Engraving`, `Blueprint`, `Tinted Engraving`, and `Kurzgesagt Vector`. **Fix applied:** shifted `kit_dna` up (`y: 868`) and `tag_dna` up (`y: 952`) for clean breathing room above the floor beam (`ground_y: 1005`).

---

## 5. Showcase Deliverables (`showcase/v1_1_part3_demo/`)

- `scene_v1_1_part3_shorts_neuro.yaml` — `9:16` Shorts (`1080×1920`, `6.0s`, `kurzgesagt_vector`)
- `captions_shorts_bilingual.srt` — English + Bangla safe-zone captions
- `scene_v1_1_part3_square_pharma.yaml` — `1:1` Square (`1080×1080`, `4.5s`, `tinted_engraving`)
- `scene_v1_1_part3_themes_kit.yaml` — `16:9` Landscape (`1920×1080`, `2.0s`, 4-theme comparison)
- `v1_1_part3_shorts_sheet.png` (`518,648 bytes`)
- `v1_1_part3_square_sheet.png` (`994,289 bytes`)
- `v1_1_part3_themes_sheet.png` (`2,486,822 bytes`)
- `v1_1_part3_shorts_neuro.mp4` (`1,243,577 bytes`, `h264_qsv + aac`)
- `v1_1_part3_square_pharma.mp4` (`1,075,917 bytes`, `h264_qsv + aac`)
- `v1_1_part3_shorts_sfx.wav` (`1,058,444 bytes`, 44.1 kHz stereo PCM)
- `v1_1_part3_square_sfx.wav` (`793,844 bytes`, 44.1 kHz stereo PCM)
- `V1_1_PART3_SYNC_REPORT.md` — this report
