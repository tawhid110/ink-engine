# ink_engine v1.1.0 — Headless Pure-CPU 2D Animation & Explainer Engine

Pure-CPU Rust 2D rendering engine (`tiny-skia 0.12`, `fontdue 0.9.5`, `rustybuzz 0.20`, `rayon`, pure-Rust procedural noise/parallax/synth Foley, hardware `h264_qsv` via FFmpeg) tuned for an HP ZBook Firefly G7 (i5 10th Gen, 16 GB RAM, Intel UHD Graphics).

> **Canonical Documentation:**
> - Operator Manual & CLI Reference: [AGENTS.md](file:///d:/work/ink%20engine/ink_engine/AGENTS.md)
> - Compact LLM Beat-Sheet DSL Spec: [NEON_DSL_SPEC.md](file:///d:/work/ink%20engine/ink_engine/NEON_DSL_SPEC.md)
> - Full Architecture & Benchmark History: [ENGINE_REPORT.md](file:///d:/work/ink%20engine/ink_engine/ENGINE_REPORT.md)

## Quick Rules
1. **Pure CPU headless CLI by default** — never add `wgpu`, OpenGL, or external GUI crates. Optional Win32 live preview (`src/preview.rs`) lives behind `--features preview` (enabled on the installed `C:\Users\hp\.cargo\bin\ink_engine.exe`).
2. **Hardware `h264_qsv` only** — zero `libx264` fallback.
3. **Keep `.cargo/config.toml` at `jobs = 4`** (`target-cpu=haswell`).
4. **Always inspect visuals first** (`contact-sheet` / `theme-sheet` / `frame`) before rendering final MP4s.
5. **Determinism** — all noise, 2-bone IK stride phase, parallax, neuro/receptor/DNA animations, and `--auto-sfx` cues are stateless pure functions of time `t`.
6. **Stay inside `d:\work\ink engine\ink_engine`** (and always quote paths containing spaces).

## Key v1.1.0 Capabilities
- **4 Themes:** `kurzgesagt_vector`, `tinted_engraving`, `engraving`, `blueprint`
- **Multi-Aspect Layouts:** `16:9` (`landscape`), `9:16` (`shorts`), `1:1` (`square`) with narrow-canvas HUD anti-collision and responsive Bangla + English `.srt` wrapping / Shorts safe zone
- **2.5D Multi-Plane Parallax (`src/backdrop.rs`):** `0.35x` seamless far layer (`industrial`, `microscopic`, `blueprint_cad`) + `1.0x` stage + `1.25x` foreground depth motes/silhouettes
- **Pure-Rust Procedural Audio (`src/audio.rs`):** `--auto-sfx`, `--sfx-gain <dB>`, `--sfx-out <wav>`, modal glass shatter + shard bounce tinkles, organic rupture pops, neuro/receptor/DNA cues, dual-track FFmpeg mixing
- **Motion & Procedural Noise (`src/noise.rs`, `src/character.rs`):** FBM trauma camera shake, curl-noise scarf/smoke turbulence, scoped 12 FPS ink boil, periodic FBM bio membranes, analytical distance-locked 2-bone IK (`walk`, `run`, `flash_step`)
- **Extended Bio / Neuro / Pharma / Genetics Kit (`src/bio.rs`):** 8 `BioKind`s, `vessel`, `tissue_layer`, `cutaway_lens`, `neuron` (`fire_impulse`), `synapse_receptor` (`agonist`/`antagonist`, `dock_ligand`), `dna_helix` (`unzip_dna`)
