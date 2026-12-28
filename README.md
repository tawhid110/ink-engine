<div align="center">

# ◆ `ink_engine` v3.0

**Pure-CPU deterministic Rust 2D filmmaking, Sakuga anime, Manhwa panel & science-explainer engine — running natively via `h264_qsv` AND live in the browser via WebAssembly.**

![Version](https://img.shields.io/badge/version-3.0.0-38e8ff)
![Rust](https://img.shields.io/badge/rust-2021%20edition-orange)
![WASM](https://img.shields.io/badge/wasm-1.43%20MB%20gzipped-a855f7)
![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-34d399)

[**Try Live in Browser →**](https://ink-engine.github.io/ink_engine/) · [**DSL Spec**](NEON_DSL_SPEC.md) · [**Operator Manual**](AGENTS.md) · [**Master Roadmap (37/37)**](NEXT_UPDATE_V2.md) · [**JSON Schema**](schemas/beatsheet_v2.schema.json)

</div>

---

## Why `ink_engine`?

- **Zero GPU rendering dependencies** — 100% pure-CPU `tiny-skia` + `fontdue` + `rustybuzz` (with Bangla shaping & CJK support). Byte-identical output between single-threaded WebAssembly and multi-threaded native `rayon`.
- **Native speed + Browser Playground** — Render hardware-accelerated `h264_qsv` MP4s on an Intel i5 laptop, OR edit Beat-Sheet YAML live in Chrome/Firefox/Safari with zero backend servers (`1.43 MB` gzipped `.wasm`).
- **One YAML Beat-Sheet DSL, every 2D discipline** — Kurzgesagt/3B1B science explainers, Japanese Sakuga anime, Korean Manhwa/Webtoon chapters, viral `9:16` Shorts karaoke subtitles, and broadcast-ready procedural audio with BGM sidechain ducking.

---

## 3-Line Quickstart

```powershell
# Build & install native CLI (with optional Win32 hot-reload preview)
cargo install --path crates/ink_engine_cli --features preview

# Render any Beat-Sheet YAML to H.264 MP4 with procedural Foley & karaoke captions
ink_engine render showcase/v2_flagships/02_sakuga_duel_16x9.yaml --auto-sfx --out duel.mp4

# Launch the interactive WebAssembly playground locally
cd web && npm install && npm run dev
```

---

## 4 Flagship Showcases (`showcase/v2_flagships/`)

| Showcase | Aspect & Theme | Highlighted Capabilities | Preview |
| :--- | :--- | :--- | :---: |
| **[01 — 500-Dot Lorenz Butterfly Chaos](showcase/v2_flagships/01_butterfly_chaos_9x16.yaml)** | `9:16` · `kurzgesagt_vector` → `tinted_engraving` | 500-dot RK4 Lorenz swarm, HDR bloom, multi-scene SVG butterfly overlay, storm clouds & branching lightning finale, karaoke captions | ![Butterfly Chaos Preview](showcase/v2_flagships/previews/01_butterfly_preview.webp) |
| **[02 — Sakuga Elemental Sword Duel](showcase/v2_flagships/02_sakuga_duel_16x9.yaml)** | `16:9` · `tinted_engraving` | Stepped 12 fps → 24 fps slash boost, cel lighting + rim-glow + god-rays, water/fire/lightning/shadow ribbons, Yutapon 3D cubes, Kanada smoke, Kurokoma impact frames | ![Sakuga Duel Preview](showcase/v2_flagships/previews/02_sakuga_preview.webp) |
| **[03 — Animated Manhwa Chapter](showcase/v2_flagships/03_manhwa_chapter_9x16.yaml)** | `9:16` · `manga_bw` | Slanted panels, halftone screentones, pop-out blade & kinetic SFX across gutters, 2D cutout `bone_rig` with mesh-deformed hair/torso & Verlet cape, Voronoi panel shatter, `webtoon_scroll` | ![Manhwa Chapter Preview](showcase/v2_flagships/previews/03_manhwa_preview.webp) |
| **[04 — Science & Neuro Explainer](showcase/v2_flagships/04_science_neuro_1x1.yaml)** | `1:1` · `blueprint` | Animated vector draw-on & circle→hexagon morph, myelinated neuron impulse, agonist receptor docking, DNA helix unzip, audio-reactive glow & auto-ducked mix | ![Science Neuro Preview](showcase/v2_flagships/previews/04_neuro_preview.webp) |

---

## Feature Matrix

| Category | Capabilities |
| :--- | :--- |
| **Director & Camera** | Layer lifecycle (`t_in`/`t_out`, `z_index`, 8 blend modes), keyframe curves (`CubicBezier`, `Spring`, `Hold`), multi-scene cuts & 8 transitions, 2.5D perspective camera (`fov_deg`, `tilt_deg`, `dolly_zoom`, `webtoon_scroll`) |
| **Universal 2D & Mangaka Ink** | Transparent RGBA PNG sprites, full SVG 1.1 paths + multi-stop gradients, animated stroke draw-on & path morphing, multi-layer `.svg` importer with `#id` group targeting, `g_pen`/`maru_pen`/`brush_ink`/`dry_brush`, halftone/hatching screentones, `manga_bw` theme, *shūchūsen*/*kokasen* backdrops |
| **Sakuga & Manhwa** | Stepped on-2s/on-3s timing, elemental blade ribbons (`water`/`fire`/`lightning`/`shadow`), Yutapon 3D debris cubes, Kanada 2-tone cel smoke, Kurokoma impact frames, slanted panels with unclipped pop-out layers & Voronoi shatter |
| **Live2D-Lite Cutout Rigging** | Cycle-checked FK + 2-bone IK `bone_rig`, swappable PNG/vector attachments, LBS triangle mesh deformation (wind/breathing), fixed-step `60 Hz` Verlet cloth/aura chains, facial expression rig with auto-blink & VO lip-sync |
| **Particles, Lighting & Post-FX** | 2D cel shadows + silhouette rim-glow + god-rays, quarter-res HDR bloom, chromatic aberration, zoom blur, lens flares, color grading, Z-depth DOF rack focus, 5,000-particle engine, 5 RK4 chaos attractors, anime weather (`storm_clouds`, `lightning`, `rain`, `sakura`/`snow`/`embers`) |
| **Typography & Pro Audio** | Bold `9:16` Shorts subtitles (`pill`, `bold_outline`, `karaoke`, `minimal` + Whisper JSON + Bangla `rustybuzz`), 5 manga speech bubble variants with live `@entity` tails, kinetic arc-warped SFX text, 3-track VO+BGM+SFX sidechain ducking mixer, causal SVF `audio_bindings`, procedural anime/manhwa Foley |

---

## Workspace Architecture

```text
ink_engine/
├── crates/
│   ├── ink_engine_core/   # 28 pure-CPU deterministic modules (optional `parallel` / rayon feature)
│   ├── ink_engine_cli/    # clap CLI (`ink_engine.exe`), FFmpeg h264_qsv pipe, optional Win32 preview
│   └── ink_engine_wasm/   # wasm-bindgen bindings (`1.43 MB` gzipped) for zero-backend browser execution
├── web/                   # Vite + TypeScript + CodeMirror 6 browser live playground (SIL OFL fonts)
├── schemas/               # beatsheet_v2.schema.json (VS Code YAML hover docs & validation)
├── showcase/              # Flagship showcases, QA sheets, and v1.0–v2.5 demo library
└── .github/workflows/     # CI (Rust, wasm32, web) & Release (Win/macOS/Linux binaries + GitHub Pages)
```

---

## Documentation

- [**`NEON_DSL_SPEC.md`**](NEON_DSL_SPEC.md) — Compact Beat-Sheet YAML DSL reference for creators & AI directors
- [**`AGENTS.md`**](AGENTS.md) — Complete CLI flag reference, workflows, and verification commands
- [**`NEXT_UPDATE_V2.md`**](NEXT_UPDATE_V2.md) — Master `v2.0` → `v3.0` roadmap (**37 / 37 sub-steps complete**)
- [**`schemas/beatsheet_v2.schema.json`**](schemas/beatsheet_v2.schema.json) — JSON Schema for editor autocomplete & validation

## License

Dual-licensed under [**MIT**](LICENSE-MIT) or [**Apache-2.0**](LICENSE-APACHE), at your option.
Bundled playground fonts in `web/public/fonts/` are SIL Open Font License (OFL).
