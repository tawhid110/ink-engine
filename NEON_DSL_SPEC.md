# `NEON_DSL_SPEC.md` — `ink_engine v3.0.0` Beat-Sheet DSL Reference

Compact system-prompt reference for authoring validated `.yaml` / `.yml` / `.json` Beat-Sheets for **`ink_engine v3.0.0`** (pure-CPU Rust engine + WebAssembly playground, `16:9` / `9:16` / `1:1` responsive layouts, 2.5D parallax, Sakuga VFX, Manhwa panels, 2D bone rigs, 3-track VO+BGM ducking & procedural `--auto-sfx`, hardware `h264_qsv + aac`, Bangla + English `.srt` burn-in).

---

## 1. Top-Level Schema

```yaml
version: 2                 # optional (2 = auto spawn_bio t_in at beat start; omit for v1.1 compat)
title: string              # required
theme: kurzgesagt_vector   # default | tinted_engraving | engraving | blueprint | manga_bw
aspect: landscape          # optional: landscape (16:9) | shorts (9:16) | square (1:1)
width: 1920                # optional override (min 128, max 7680)
height: 1080               # optional override (min 128, max 4320)
fps: 30                    # default (1..=120)
ground_y: 840              # optional override (default: 840 on 16:9/1:1, 1380 on 9:16)
parallax: true             # default true; false renders flat backdrop
depth_preset: auto         # auto | industrial | microscopic | blueprint_cad | none
camera_tracks: {}          # optional continuous Track overrides: { target?, zoom?, shake? }
postfx: {}                 # optional { bloom, chromatic_aberration, zoom_blur, zoom_blur_focal, lens_flare, lens_flare_anchor?, lens_flare_color?, vignette, film_grain, color_grade: { preset: none|teal_orange|cold_storm|sepia_flashback|cyber_neon }, dof: { enabled, max_blur_px } }
lighting: {}               # optional { enabled, light_angle_deg, rim_color, rim_width, rim_intensity, cel_shadow_color, cel_shadow_offset, cel_shadow_opacity, god_rays? }
audio_bindings: []         # optional [{ source: vo|bgm, band: rms|low|mid|high, target, prop: scale|opacity|emissive|camera_zoom|camera_shake|bloom_intensity|storminess, min, max, smooth_ms }]
environment: []            # optional list of EnvProp (tagged by `kind`)
cast: []                   # optional upfront entities (`type: actor` | `type: bio`)
beats: []                  # required (>= 1 beat) for single-scene mode
scenes: []                 # optional multi-scene shots (replaces top-level `beats`/`environment`/`cast`):
                           #   [{ id, duration?, theme?, ground_y?, parallax?, depth_preset?,
                           #      transition_in: { kind, duration?, dir?, center?, focal?, angle_deg?, edge_color? },
                           #      camera_tracks?, postfx?, environment[], cast[], beats[] }]
```

- **Multi-Scene Transitions (`scenes[].transition_in.kind`, v2 Step 1.3):**
  - `hard_cut` (default) | `crossfade` | `flash_white` | `flash_black` | `whip_pan` (`dir: [dx, dy]`) | `iris_wipe` (`center: [x, y]`, normalized `0..=1` or px) | `diagonal_slash_wipe` (`angle_deg`, `edge_color`) | `zoom_through` (`focal: [x, y]`). Default `duration: 0.35s`.
  - Global `.srt` subtitles render continuously across cuts and transitions; `--auto-sfx` extracts and shifts Foley events per shot.

- **`aspect` aliases:**
  - `landscape` (`"16:9"`, `"16x9"`, `"widescreen"`) → `1920×1080`, `ground_y: 840`
  - `shorts` (`"9:16"`, `"9x16"`, `"portrait"`, `"reels"`) → `1080×1920`, `ground_y: 1380`
  - `square` (`"1:1"`, `"1x1"`) → `1080×1080`, `ground_y: 840`
- `verbs` accepts alias `actions`.
- If `at` is omitted, beats chain sequentially from `0.0`. Timestamps are snapped to `1e-4 s`.
- `caption: "text"` renders a top-banner callout; `callout:` renders a screen-pinned HUD card:
  `{ id?, at, title?, lines: [], leader_to?, target_id?, size: [340, 126], color: primary }` (`color` aliases `active_color`).
  - Animates a crisp `0.18s` ease-out wipe-in and `0.18s` exit fade. If tracking a broken entity (`target_id` or `@entity` in `leader_to`), freezes leader endpoint at `break_at` and fades out over `0.45s`.

---

## 2. Themes & Parallax Depth Presets

| Theme | Style | Glow | Scoped 12 FPS Boil | Best For |
| :--- | :--- | :---: | :---: | :--- |
| `kurzgesagt_vector` | Twilight gradient, 2-tone flat cel vector | On | No | Modern biology, neuro, science & Shorts |
| `tinted_engraving` | Vintage slate-teal paper, ochre/crimson fills, shadow hatching | Off | Foreground ink only | Stylized anime action & documentaries |
| `engraving` | Warm parchment, charcoal ink, full hatching | Off | Foreground ink only | Classic woodcut / history explainers |
| `blueprint` | Deep navy grid, cyan/amber chalk lines, clamped glow | On | No | Engineering, physics & CAD schematics |
| `manga_bw` | Stark `#0A0A0D` ink, `#F7F4EC` paper tooth, `#E63946` spot crimson | Off | Foreground ink only | Shonen/seinen manga, dramatic duels & halftone panels |

- **Action Backdrops (v2 Step 4.3):** `{ kind: action_backdrop, id, style: shuchusen|kokasen|beta_flash|split_tone_shock, center?, inner_radius?, line_count?, thickness?, density_jitter?, boil_fps?, angle_deg?, speed?, spike_count?, color?, bg_color?, divider_width?, z_index? }` — supports live `@entity + [dx, dy]` `center` tracking and 12 fps stepped ink boil.

- `depth_preset: auto` selects:
  - `microscopic` when any `bio_agents`, `vessel`, `tissue_layer`, `neuron`, `synapse_receptor`, or `dna_helix` exist
  - `blueprint_cad` in `blueprint` theme
  - `industrial` otherwise

---

## 3. Anchors & Entity References (`AnchorRef`)

Accepted anywhere a position is expected (`at`, `to`, `target`, `from`, `soma`, `axon_end`, `leader_to`, `points[]`):
- Coordinates: `[x, y]`
- Named anchor (case-insensitive): `"ground_center"`, `"breach_site"`
- Entity reference: `"@hero"` (or bare `"hero"` if it does not collide with a named anchor)
- Offset string (quote inside YAML `{...}` flow maps!): `"@bac + [-130, 0]"`, `"center - [180, 0]"`
- Structured offset: `{ anchor: "@bac", offset: [-130, 0] }`

**Stage anchors:** `center`, `stage_left`, `stage_right`, `top_banner`, `ground_left`, `ground_center`, `ground_right`, `hud_top_left`, `hud_top_right`, `hud_bottom_right`.  
**Bio anchors** *(auto-updated from `vessel`, `tissue_layer`, `cutaway_lens`)*: `vessel_top`, `vessel_left`, `vessel_right`, `tissue_bottom`, `breach_site`, `lens_center`, `lens_left`, `lens_right`.
- On `1920×1080`, anchors match exact v1.0.0 coordinates. On narrow canvases (`w ≤ 1200`), HUD uses `52 px` side margins and automatically clamps/stacks `CalloutBox` vs `Waveform` to avoid overlap.

ID normalization: verb fields `actor`, `agent`, `target`, `a`, `b`, and cast/spawn `id` automatically strip an optional leading `@`.

---

## 4. Environment Kinds (`environment[]`, tagged by `kind`)

All `EnvProp` entries accept `active_color` **or** alias `color`.

| `kind` | Key Fields & Defaults |
| :--- | :--- |
| `sprite` | `id`, `src` (relative PNG path or `mem://` key), `at`, `size?` (`[w, h]`; `0` preserves aspect), `pivot` (`[0.5, 0.5]`), `flip_x` (`false`), `flip_y` (`false`), `rot_deg` (`0`), `tint?`, `tint_amount` (`0`), `shadow?` (`{ offset, color, blur }`), `ken_burns?` (`{ start_scale, end_scale, start_offset, end_offset, t_start?, t_end? }`), `filter_quality` (`nearest` \| `bilinear` \| `bicubic`) |
| `vector_path` | `id`, `d` (full SVG 1.1 path: `M/L/H/V/C/S/Q/T/A/Z`), `at`, `scale` (`1.0` or `[sx, sy]`), `rot_deg` (`0`), `fill?` (`"#hex"` or `{ linear_gradient: { from, to, stops } }` or `{ radial_gradient: { center, radius, focal?, stops } }`), `stroke?` (`{ color, width, line_cap?, line_join?, dash?, nib?: g_pen\|maru_pen\|brush_ink\|dry_brush }`), `clip_to?` (`vector_path` id), `fill_rule` (`winding` \| `even_odd`), `trim_start?`, `trim_end?`, `pen_tip_color?`, `pen_tip_radius?`, `morph_to?`, `morph_t?` |
| `svg_asset` | `id`, `src` (relative `.svg` path), `at`, `scale` (`1.0` or `[sx, sy]`), `rot_deg` (`0`) — flattens `<g id="...">` groups into addressable `"<id>.<group_id>"` layers (`show`/`hide`/`animate` affect every shape in that group around the SVG pivot!) |
| `speech_bubble` | `id`, `at`, `size?` (`[w, h]`; auto-sizes when omitted), `text` (Latin/Bangla wrapped), `variant` (`speech` \| `shout_spiky` \| `thought_cloud` \| `whisper_dashed` \| `narrator_box`), `tail_to?` (`[x, y]` or live `@entity` / `"@id + [dx, dy]"`), `style_color?` (alias `color`), `bg_color?`, `font_size` (`30`) |
| `sfx_text` | `id`, `at`, `text` (Latin / Bangla / CJK with `--font-cjk`), `font_size` (`96`), `tilt_deg` (`0`), `arc_bend` (`0`), `fill_color` (`"#FFD166"`), `fill_color_bottom?` (vertical gradient), `outline_color` (`"#0D1020"`), `inner_outline_color?`, `jitter` (`0.15`), `shake_amp` (`10`), `scale_pop` (`true`), `seed` (`0`) |
| `particle_emitter` | `id`, `at`, `shape` (`point` \| `{ line: { to } }` \| `{ circle: { radius } }` \| `{ rect: { size } }` \| `{ path: { points } }`), `motion` (`burst` \| `fountain` \| `curl_drift` \| `rain` \| `vortex`), `draw_shape` (`soft_dot` \| `sharp_circle` \| `streak` \| `petal` \| `diamond` \| `spark` \| `{ custom_sprite: path }`), `count` (`250`, `1..=10000`), `lifetime` (`1.8`), `size` (`3.5`), `color_stops` (`[]`), `color_ramp` (`thermal`), `seed` (`0`) |
| `attractor_swarm` | `id`, `at`, `attractor` (`lorenz` \| `aizawa` \| `thomas` \| `rossler` \| `double_pendulum`), `count` (`500`, `1..=5000`), `epsilon` (`0.0005`), `trail_len` (`52`, `<=240`), `line_width` (`2.2`), `color_ramp` (`rainbow_spectrum` \| `thermal` \| `cyber_neon` \| `custom_stops`), `custom_stops` (`[]`), `yaw_deg` (`0`), `yaw_deg_per_s` (`12`), `pitch_deg` (`18`), `fov_deg` (`50`), `scale` (`21`), `time_scale` (`1.0`), `prewarm_s` (`0.0`) |
| `storm_clouds` | `id`, `storminess` (`0.75`, `0..=1`, animatable via `animate` `prop: storminess`), `wind_speed` (`38`), `coverage` (`0.78`), `sky_height` (`0.48`), `layers` (`3`, `1..=6`), `seed` (`0`) |
| `lightning` | `id`, `from`, `to`, `color` (`"#A8F0FF"`), `strike_at` (`[]`), `flash_frames` (`2`), `duration` (`0.42`), `branch_depth` (`3`), `jaggedness` (`0.24`), `width` (`7.5`), `ambient_flash` (`0.38`), `seed` (`0`) |
| `rain` | `id`, `intensity` (`0.75`), `angle_deg` (`14`), `ground_y?`, `color` (`"#CFE8FF"`), `splash_ripples` (`true`), `seed` (`0`) |
| `sakura` | `id`, `style` (`sakura` \| `snow` \| `embers`), `count` (`160`, `1..=2000`), `wind_x` (`42`), `fall_speed` (`95`), `size` (`9`), `color` (`"#FFB7D5"`), `secondary_color?` (`"#FFE6F0"`), `dof_foreground` (`true`), `seed` (`0`) |
| `snow` / `embers` | Convenience aliases compiling to `sakura` with tuned defaults (`snow`: `#F0F8FF`, `fall_speed: 62`; `embers`: `#FF6B1A`/`#FFE066`, `fall_speed: -125`) |
| `vessel` | `id`, `points?`, `radius` (`95`), `active_color` (`"crimson"`), `flow_speed` (`0`) |
| `tissue_layer` | `id`, `rect?` or (`at?`, `width?`, `height?`), `rows` (`3`), `active_color` (`"coral"`), `breach_x?`, `breach_width` (`0`) |
| `cutaway_lens` | `id`, `at`, `radius` (`250`), `label` (`""`), `active_color` (`"cyan"`) |
| `neuron` | `id`, `soma`, `axon_end`, `radius` (`42`), `myelin_segments` (`5`), `active_color` (`"cyan"`), `impulse_times` (`[]`), `impulse_duration` (`0.65`) |
| `synapse_receptor` | `id`, `at`, `width` (`220`), `active_color` (`"cyan"`), `ligand_color?`, `mode` (`agonist` \| `antagonist`), `dock_at?`, `open_duration` (`1.2`) |
| `dna_helix` | `id`, `from`, `to`, `width` (`68`), `turns` (`3.5`), `active_color` (`"cyan"`), `spin_hz` (`0.6`), `unzip_at?`, `unzip_duration` (`1.4`) |
| `pipe` | `id`, `points[]`, `radius`, `flow_speed` (`0`), `active_color` (`primary`), `hatch` (`true`) |
| `chamber` | `id`, `at`, `width`, `height`, `pulse_hz` (`0`), `gears` (`0`), `active_color` (`primary`) |
| `glass_bottle` | `id`, `at`, `width`, `height`, `active_color` (`primary`), `fill_level` (`0.65`) |
| `membrane_orb` | `id`, `at`, `radius`, `active_color` (`primary`), `wobble_hz` (`1.4`) |
| `waveform` | `id`, `rect?` or (`at?`, `size?` `[360, 108]`), `freq_hz` (`3.5`), `label?`, `active_color` (`primary`), `spike_at?`, `spikes[]` *(auto-collects `slash`/`clash`/`shatter_prop`/`lyse`/`fire_impulse`/`dock_ligand`)* |
| `bracket` | `id`, `from`, `to`, `offset` (`28`), `label?`, `active_color` (`primary`) |
| `panel` | `id`, `polygon[]` (`>=3` pts), `border_width` (`10`), `border_color`, `gutter_color?`, `bg_color?`, `screentone?`, `clip_children[]`, `popout_children[]`, `scroll_offset?`, `shatter_at?`, `shatter_force` (`1.25`), `seed` |
| `bone_rig` | `id`, `at`, `scale`, `rot_deg`, `bones[]`, `ik_constraints[]`, `attachments[]` (with optional `mesh` deform), `verlet_chains[]` (fixed-step `60 Hz`, optional `emissive_rim`), `face_rig?` (`bone_id`, `local_offset`, `scale`, `auto_blink`, `lip_sync`, `default_eyes`, `default_brows`, `default_mouth`, `eye_color`, `glint_color`, `seed`) |

Semantic color strings: `primary`, `cyan`, `amber`, `crimson`, `teal`, `emerald`, `violet`, `coral`, `rose`, `gold`, `ivory`, or `#RRGGBB`.  
Enum accents: `primary`, `cyan`, `amber`, `crimson`.

---

## 5. Cast & Entity Options

- **Actor** (`cast[].type: actor` or `verb: enter`):
  - `style`: `minimal_ink` | `kurzgesagt` | `stylized_ink`
  - `headgear`: `none` | `visor` | `hood` | `helm`
  - `accent`: `primary` | `cyan` | `amber` | `crimson`
  - Defaults: `height: 250`, `facing: 1.0`, `scarf_len: 160`, `has_blade: true`
- **Bio** (`cast[].type: bio` or `verb: spawn_bio`):
  - `kind` (**8 `BioKind`s**): `neutrophil`, `macrophage`, `rbc`, `platelet`, `lymphocyte`, `antibody`, `bacterium`, `virus`
  - Defaults: `radius: 34`, `expressive: false`, `seed: 0`, `color?` (alias `active_color`)

---

## 6. Verbs (`beats[].verbs[]`, tagged by `verb`)

### Layer Lifecycle, Blend Modes & Keyframes (`LayerMeta` — v2 Step 1.1 + 1.2)
Every `environment[]` prop, `cast[]` member, `enter`, and `spawn_bio` accepts optional flattened fields:
- `t_in?`, `t_out?` (visible on `[t_in, t_out)`), `fade_in` (`0.0`), `fade_out` (`0.0`)
- `z_index` (`0`; higher draws on top; preserves v1.1 order on ties)
- `opacity` (`1.0`), `blend_mode` (`normal` | `add` | `screen` | `multiply` | `overlay` | `soft_light` | `darken` | `lighten`), `emissive` (`0.0..=2.0`), `stepped_fps?` (`0<fps<=120`, e.g. `12` on-2s / `8` on-3s; `slash` peak boosts to `>=24` fps)
- `keyframes`: `{ pos?, scale?, rot_deg?, opacity?, emissive? }` where each track accepts `[{ t, value, curve? }]` or `{ keys: [...] }`
- `curve`: `linear` | `ease_in` | `ease_out` | `ease_in_out` | `overshoot` | `hold` | `{ cubic_bezier: { x1, y1, x2, y2 } }` | `{ spring: { stiffness, damping } }`

### v2 Layer & Keyframe Verbs
| `verb` | Fields & Defaults |
| :--- | :--- |
| `show` | `target`, `fade` (`0.0`) — sets `t_in`/`fade_in` (or fades opacity up) |
| `hide` | `target`, `fade` (`0.0`) — sets `t_out = t_start + fade` and `fade_out = fade` |
| `fade` | `target`, `to`, `from?`, `curve?` (`ease_in_out`) |
| `animate` | `target` (entity id, `"camera"`, `"postfx"`, or `storm_clouds` id), `prop` (`pos` \| `scale` \| `rot_deg` \| `opacity` \| `emissive` \| `tint_amount` \| `bloom_intensity` \| `chromatic_aberration` \| `zoom` \| `shake` \| `storminess`), `to`, `from?`, `curve?` |

### Anime / Mechanical Verbs
| `verb` | Fields & Defaults |
| :--- | :--- |
| `enter` | `actor`, `at`, `to?`, `height` (`250`), `facing` (`1`), `scarf_len` (`160`), `has_blade` (`true`), `accent`, `style?`, `headgear?`, `gait` (`auto`) |
| `dash_to` | `actor`, `to`, `lean?` (`0.46`), `gait` (`auto` \| `walk` \| `run` \| `flash_step`) |
| `slash` | `actor`, `target?`, `angle_deg?`, `radius` (`220`), `hitstop_frames` (`3`), `impact_flash_frames` (`2`), `element` (`none` \| `water` \| `fire` \| `lightning` \| `shadow`), `smear_echoes` (`0..=6`), `trail_dt` (`0.0..=0.5`), `impact_style?`, `spot_color?` |
| `clash` | `a`, `b`, `at?`, `radius` (`220`), `hitstop_frames` (`3`), `impact_flash_frames` (`2`), `element?`, `smear_echoes?`, `trail_dt?`, `impact_style?`, `spot_color?` |
| `block` | `actor`, `target?`, `depth?` (`0.32`) |
| `knockback` | `actor`, `to`, `apex_height?` (`110`) |
| `shatter_prop` | `target` (`glass_bottle` or `chamber`), `crack_lead` (`0`), `force` (`1.0`), `shard_count?`, `seed?`, `impact_style?`, `spot_color?` |
| `impact_burst` | `id?`, `at`, `style` (`yutapon_cubes` \| `kanada_smoke` \| `both`), `force` (`1.2`, `0.1..=5.0`), `count` (`28`, `1..=80`), `seed` (`1337`), `ground_y?` *(also valid in `environment[]`)* |
| `impact_frame` | `style` (`bw_invert` \| `spot_color_flash` \| `halftone_blast` \| `ink_splatter`), `frames` (`2`, `1..=6`), `spot_color?`, `alternating_polarity` (`true`), `ca_decay_frames` (`2`, `<=12`), `center?`, `seed` (`1337`) |
| `shatter_panel` | `target` (`panel` id), `force?` — triggers Voronoi shatter at beat start *(also supported by `shatter_prop`)* |
| `pose_bone` | `rig`, `bone`, `rot_deg?`, `pos?`, `scale?`, `curve?` |
| `swap_attachment` | `rig`, `attachment`, `visible` — seeds initial `t=0` `Hold` key automatically |
| `ik_target` | `rig`, `constraint`, `to` (world anchor, converted to rig-local), `curve?` |
| `expression` | `target` (`bone_rig` id), `eyes?` (`open` \| `half` \| `closed` \| `glow_angry` \| `wide_shock`), `brows?` (`neutral` \| `angry` \| `sad` \| `raised`), `mouth?` (`closed` \| `small_o` \| `mid_open` \| `wide_a` \| `grit`), `eye_glint?` (`bool`, blooms 4-point star flare) |

### Bio / Immunology Verbs
| `verb` | Fields & Defaults |
| :--- | :--- |
| `spawn_bio` | `id`, `kind`, `at`, `radius` (`34`), `color?`, `expressive` (`false`), `seed` (`0`) |
| `flow_vessel` *(alias `flow_along`)* | `agent`, `points?`, `y_offset` (`0`), `spin_deg_s` (`0`), `continuous?` (`true`), `speed?` |
| `crawl_to` | `agent`, `to`, `wobble` (`0`) |
| `bind` | `agent`, `target` *(auto-drifts free after target `lyse`)* |
| `degranulate` | `agent`, `target`, `count` (`0` → `14`) |
| `engulf` | `agent`, `target`, `reach` (`0`) |
| `divide` | `agent`, `split_offset: [dx, dy]` *(persists permanently)* |
| `lyse` | `target` (`bio_agent` or `membrane_orb`), `crack_lead` (`0`), `force` (`1.0`), `shard_count?`, `seed?`, `impact_style?`, `spot_color?` |

### Neuro / Pharmacology / Genetics Verbs
| `verb` | Fields & Defaults |
| :--- | :--- |
| `fire_impulse` | `target` (`neuron` id), `duration?` — appends saltatory impulse timestamp & spikes `waveform` |
| `dock_ligand` | `target` (`synapse_receptor` id), `mode?` (`agonist` \| `antagonist`), `open_duration?` — docks at `35%` of beat & spikes `waveform` |
| `unzip_dna` | `target` (`dna_helix` id), `duration?` — starts Y-fork replication unzip from `from` |

**Timing rule:** Give each actor **at most one** movement/combat verb per beat (strictly non-overlapping, enforced by `Scene::validate()`).

---

## 7. Camera Directives (`beat.camera`)

- **Presets** *(case-insensitive, `-`/space normalized to `_`)*:
  - `wide` → `zoom: 0.90`, `shake: 0`, `ease_in_out`, `transition: 1.0s`
  - `push_in` → `zoom: 1.18`, `shake: 0`, `ease_out`, `transition: 1.0s`
  - `impact_shake` → `zoom: 1.12`, FBM trauma `shake: 16`, `ease_out`, `transition: 0.3s`
  - `follow(@id)` → tracks live entity; for actors uses smart chest/shoulder framing (`base_y - height * 0.62`) keeping floor in lower ~18–22% of frame.
- **Structured:** `{ mode?, target?, zoom?, shake?, easing?, curve?, transition?, fov_deg?, cam_z?, tilt_deg?, focus_z?, aperture?, path?, dolly_zoom? }`
  - `easing`: `linear` | `ease_in` | `ease_out` | `ease_in_out` | `overshoot`
  - **2.5D Perspective Rig (v2 Step 1.4):** Add `z` (default `0.0`; positive = far, negative = close) to any `LayerMeta` entity. Set `fov_deg` (`10..=140`; `0` = orthographic v1.1 compat), `cam_z`, `tilt_deg` (Dutch roll), `focus_z`/`aperture` (reserved for DOF), `path` (Catmull-Rom `[x, y, z]` `Track`), or `mode: dolly_zoom` (`dolly_zoom: true`) to keep `focus_z` constant width while background warps. Screen-pinned HUD (`CalloutBox`, `Waveform`, subtitles) bypasses perspective and tilt.
  - `camera` `animate` props also accept `fov_deg`, `cam_z`, `tilt_deg`, `focus_z`, `aperture`.

---

## 8. CLI Invocation (Auto-SFX + Bilingual `.srt` + Audio)

```powershell
# 1. Validate / compile Beat-Sheet YAML to Scene JSON
ink_engine validate scene.yaml
ink_engine compile scene.yaml --out scene.json

# 2. Fast visual QA (always inspect before final MP4!; supports --audio/--bgm for reactive & lip-sync preview)
ink_engine contact-sheet scene.yaml --times 0.6,2.0,3.4,4.5 --audio vo.wav --bgm music.wav --srt subs.srt --out qa.png
ink_engine preview scene.yaml --srt subs.srt --scale 0.5   # live Win32 hot-reload

# 3. Final hardware h264_qsv + AAC render (solo --auto-sfx or 3-track VO + ducked BGM + Foley)
ink_engine render scene.yaml --auto-sfx --srt subs.srt --srt-style karaoke --srt-scale 1.0 --out final.mp4
ink_engine render scene.yaml --audio vo.wav --bgm music.wav --bgm-gain -16 --bgm-duck-db -10 --bgm-fade-out 1.5 --auto-sfx --sfx-gain -14.0 --srt subs.srt --srt-style bold_outline --srt-scale 1.15 --out final_vo.mp4
```

- **Subtitle flags (available on `render`, `frame`, `contact-sheet`, `theme-sheet`, `preview`):**
  - `--srt-style <pill|bold_outline|karaoke|minimal>` (default `pill`; `bold-outline` alias accepted)
  - `--srt-scale <f32>` (default `1.0`) · `--srt-y <0.0..=1.0>` (overrides vertical anchor)
  - `--srt-words <words.json>` (Whisper nested/flat word timestamps; auto punctuation-weighted timing when omitted)
  - `--srt-highlight <color>` (`#RRGGBB`, `#RRGGBBAA`, or named color; default `#FFD166` gold)
- Portrait `9:16` captions use bold mobile sizing (`52px` single-line / `46px` multi-line × `srt_scale` at 1080p width), wrap cleanly inside safe margins, and sit at `bottom_y = 0.82 * H` (YouTube Shorts / Reels safe zone).

---

## 9. Minimal `9:16` Shorts Neuro/Receptor/DNA Example

See full validated showcase scenes:
- [scene_v1_1_part3_shorts_neuro.yaml](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part3_demo/scene_v1_1_part3_shorts_neuro.yaml)
- [scene_v1_1_part3_square_pharma.yaml](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part3_demo/scene_v1_1_part3_square_pharma.yaml)
- [scene_v1_1_part3_themes_kit.yaml](file:///d:/work/ink%20engine/ink_engine/showcase/v1_1_part3_demo/scene_v1_1_part3_themes_kit.yaml)

```yaml
title: "Quick Shorts Neuro Clip"
theme: kurzgesagt_vector
aspect: shorts
environment:
  - { kind: waveform, id: wf, at: hud_top_right, size: [360, 108], label: "TRACE", color: cyan }
  - { kind: neuron, id: n1, soma: [215, 495], axon_end: [865, 495], radius: 44 }
  - { kind: synapse_receptor, id: r1, at: [540, 865], width: 300, mode: agonist }
  - { kind: dna_helix, id: d1, from: [175, 1185], to: [905, 1185], turns: 4.0 }
beats:
  - { label: "IMPULSE", duration: 1.8, verbs: [{ verb: fire_impulse, target: n1, duration: 1.15 }] }
  - { label: "DOCK", duration: 2.0, verbs: [{ verb: dock_ligand, target: r1, mode: agonist }] }
  - { label: "UNZIP", duration: 2.2, verbs: [{ verb: unzip_dna, target: d1, duration: 1.85 }] }
```
