# ink_engine v3.0.0 — Pure-CPU 2D Animation & Explainer Engine (+ WebAssembly)

Pure-CPU deterministic Rust 2D rendering engine (`ink_engine_core`, `ink_engine_cli`, `ink_engine_wasm`, and `web/` browser live playground) using `tiny-skia 0.12`, `fontdue 0.9.5`, `rustybuzz 0.20`, optional `rayon`, pure-Rust procedural noise/parallax/synth Foley, and hardware `h264_qsv` via FFmpeg.

> **Canonical Documentation:**
> - Overview & Showcase Gallery: [README.md](file:///d:/work/ink%20engine/ink_engine/README.md)
> - Operator Manual & CLI Reference: [AGENTS.md](file:///d:/work/ink%20engine/ink_engine/AGENTS.md)
> - Compact LLM Beat-Sheet DSL Spec: [NEON_DSL_SPEC.md](file:///d:/work/ink%20engine/ink_engine/NEON_DSL_SPEC.md)

## Quick Rules
1. **Pure CPU headless CLI by default** — never add `wgpu`, OpenGL, or external GUI crates. Optional Win32 live preview (`crates/ink_engine_cli/src/preview.rs`) lives behind `--features preview` (enabled on the installed `C:\Users\hp\.cargo\bin\ink_engine.exe`).
2. **Hardware `h264_qsv` only** — zero `libx264` fallback.
3. **Keep `.cargo/config.toml` at `jobs = 4`** (`target-cpu=haswell`).
4. **Always inspect visuals first** (`contact-sheet` / `theme-sheet` / `frame`) before rendering final MP4s.
5. **Determinism** — all noise, 2-bone IK stride phase, parallax, neuro/receptor/DNA animations, and `--auto-sfx` cues are stateless pure functions of time `t`.
6. **Stay inside `d:\work\ink engine\ink_engine`** (and always quote paths containing spaces).

## Key v3.0.0 Capabilities
- **5 Themes:** `kurzgesagt_vector`, `tinted_engraving`, `engraving`, `blueprint`, `manga_bw`
- **WebAssembly Playground (`crates/ink_engine_wasm`, `web/`):** `1.43 MB` gzipped `.wasm`, live CodeMirror 6 YAML editing, bundled SIL OFL fonts, drag/drop PNG/SVG/WAV/SRT, instant 5-theme toggle, URL hash sharing, PNG/WebM export
- **Sakuga Anime & Manhwa Panels:** Stepped on-2s/on-3s timing, elemental blade ribbons (`water`/`fire`/`lightning`/`shadow`), Yutapon 3D debris cubes, Kanada 2-tone cel smoke, Kurokoma impact frames, slanted panels with unclipped pop-out layers & Voronoi shatter
- **2D Cutout Rigging & Facial Lip-Sync:** Cycle-checked FK + 2-bone IK `bone_rig`, swappable PNG/vector attachments, LBS triangle mesh deform, fixed-step `60 Hz` Verlet cloth/aura chains, auto-blink & VO lip-sync (`face_rig`)
- **Multi-Aspect Layouts & Subtitles:** `16:9` (`landscape`), `9:16` (`shorts`), `1:1` (`square`) with bold mobile Shorts captions (`pill`, `bold_outline`, `karaoke`, `minimal` + Whisper JSON + Bangla `rustybuzz`)
- **Pro Audio & Reactive Bindings:** 3-track VO + looped/crossfaded BGM sidechain ducking + `--auto-sfx` anime/manhwa Foley pack + causal SVF `audio_bindings`
- **Particles, Lighting & Post-FX:** 2D cel shadows + rim-glow + god-rays, quarter-res HDR bloom, CA/zoom blur/lens flare/color grading, Z-depth DOF rack focus, 5,000-particle engine, 5 RK4 chaos attractors (Lorenz etc.), anime weather (`storm_clouds`, `lightning`, `rain`, `sakura`/`snow`/`embers`)
- **Bio / Neuro / Pharma / Genetics Kit:** 8 `BioKind`s, `vessel`, `tissue_layer`, `cutaway_lens`, `neuron` (`fire_impulse`), `synapse_receptor` (`agonist`/`antagonist`, `dock_ligand`), `dna_helix` (`unzip_dna`)
