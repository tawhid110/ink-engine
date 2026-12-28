export interface PresetItem {
  id: string;
  label: string;
  srt?: string;
  yaml: string;
}

export const PRESETS: PresetItem[] = [
  {
    id: 'lorenz',
    label: '🦋 Lorenz Butterfly Chaos (9:16)',
    srt: `1
00:00:00,200 --> 00:00:02,600
500 dots start almost identical.

2
00:00:02,600 --> 00:00:05,200
Chaos splits them into a rainbow!`,
    yaml: `version: 2
title: "500-Dot Lorenz Butterfly Chaos"
aspect: shorts
fps: 30
theme: kurzgesagt_vector
parallax: false
postfx:
  bloom:
    enabled: true
    threshold: 0.45
    soft_knee: 0.25
    intensity: 0.85
    radius: 1.25
    mode: screen
  vignette: 0.32
environment:
  - kind: attractor_swarm
    id: butterfly
    attractor: lorenz
    at: [540, 900]
    count: 500
    epsilon: 0.38
    trail_len: 72
    line_width: 3.2
    color_ramp: rainbow_spectrum
    blend_mode: add
    yaw_deg: 18
    yaw_deg_per_s: 22
    pitch_deg: 10
    fov_deg: 46
    scale: 18.5
    time_scale: 1.05
    prewarm_s: 19.0
    emissive: 1.15
  - kind: sfx_text
    id: title_sfx
    at: [540, 310]
    text: "CHAOS!"
    font_size: 112
    tilt_deg: -6
    arc_bend: 0.14
    fill_color: "#FFD166"
    outline_color: "#0A0E1A"
    inner_outline_color: "#FFFFFF"
    t_in: 0.4
    t_out: 5.4
    emissive: 0.45
beats:
  - label: "LOCKSTEP"
    duration: 2.8
    camera: { mode: wide, zoom: 0.96, transition: 0.8 }
  - label: "DIVERGENCE"
    duration: 3.2
    camera: { mode: push_in, target: "@butterfly", zoom: 1.16, tilt_deg: -3.5, fov_deg: 48, transition: 0.9 }
`,
  },
  {
    id: 'sakuga',
    label: '⚔️ Sakuga Sword Clash (16:9)',
    srt: `1
00:00:00,600 --> 00:00:03,800
On-2s anime timing + Kurokoma impact!`,
    yaml: `version: 2
title: "Sakuga Elemental Sword Clash"
aspect: landscape
fps: 30
theme: tinted_engraving
parallax: true
lighting:
  enabled: true
  light_angle_deg: -135
  rim_color: "#38E8FF"
  rim_width: 3.5
  rim_intensity: 0.9
  cel_shadow_color: "#0E1729"
  cel_shadow_offset: 10
  cel_shadow_opacity: 0.45
postfx:
  bloom: { enabled: true, threshold: 0.5, intensity: 0.85, radius: 1.3, mode: screen }
  vignette: 0.25
cast:
  - type: actor
    id: kuro
    at: [560, 840]
    height: 295
    facing: 1.0
    has_blade: true
    style: stylized_ink
    headgear: hood
    accent: cyan
    stepped_fps: 12
  - type: actor
    id: akane
    at: [1360, 840]
    height: 295
    facing: -1.0
    has_blade: true
    style: stylized_ink
    headgear: visor
    accent: crimson
    stepped_fps: 12
environment:
  - kind: action_backdrop
    id: focus
    style: shuchusen
    center: [960, 620]
    inner_radius: 230
    line_count: 110
    thickness: 5.0
    boil_fps: 12
    t_in: 0.7
    t_out: 3.2
    z_index: -5
  - kind: impact_burst
    id: clash_debris
    at: [960, 825]
    style: both
    force: 1.45
    count: 28
    seed: 42
    t_in: 1.35
    t_out: 4.0
beats:
  - label: "DASH"
    duration: 0.9
    camera: { target: [960, 610], zoom: 0.98, easing: ease_out }
    verbs:
      - { verb: dash_to, actor: kuro, to: [850, 840], gait: flash_step }
      - { verb: dash_to, actor: akane, to: [1070, 840], gait: flash_step }
  - label: "CLASH"
    duration: 1.6
    camera: { target: [960, 600], zoom: 1.18, shake: 14, easing: ease_out }
    verbs:
      - verb: slash
        actor: kuro
        target: "@akane"
        angle_deg: -18
        radius: 270
        element: lightning
        smear_echoes: 4
        hitstop_frames: 2
        impact_flash_frames: 2
        impact_style: spot_color_flash
        spot_color: "#38E8FF"
      - verb: block
        actor: akane
        target: "@kuro"
        depth: 0.3
  - label: "AFTERMATH"
    duration: 1.5
    camera: { target: [960, 610], zoom: 1.0, easing: ease_in_out }
`,
  },
  {
    id: 'manhwa',
    label: '📖 Manhwa Panel Pop-Out (9:16)',
    yaml: `version: 2
title: "Manhwa Slanted Panel Pop-Out"
aspect: shorts
fps: 30
theme: manga_bw
parallax: false
environment:
  - kind: action_backdrop
    id: bg_lines
    style: kokasen
    angle_deg: -18
    speed: 600
    density: 0.65
    t_in: 0.0
    t_out: 4.5
    z_index: -4
  - kind: vector_path
    id: blade_pop
    at: [560, 880]
    d: "M -340 220 L 340 -260 L 390 -210 L -290 270 Z"
    fill: "#E63946"
    stroke: { color: "#0A0A0D", width: 8, nib: g_pen }
    z_index: 6
  - kind: sfx_text
    id: sfx_snap
    at: [540, 440]
    text: "CRASH!"
    font_size: 124
    tilt_deg: -14
    arc_bend: 0.2
    fill_color: "#E63946"
    outline_color: "#0A0A0D"
    inner_outline_color: "#FFFFFF"
    t_in: 0.7
    t_out: 4.5
    z_index: 8
  - kind: panel
    id: p1
    polygon: [[70, 300], [1010, 210], [1010, 960], [70, 1080]]
    border_width: 14
    border_color: "#0A0A0D"
    bg_color: "#F7F4EC"
    screentone: { kind: halftone_dot, lpi: 60, angle_deg: 45, density: 0.24 }
    clip_children: ["bg_lines"]
    popout_children: ["blade_pop", "sfx_snap"]
    shatter_at: 2.8
    shatter_force: 1.4
  - kind: speech_bubble
    id: shout
    variant: shout_spiky
    at: [540, 1340]
    text: "BREAK THROUGH!"
    tail_to: [540, 920]
    t_in: 0.9
    t_out: 4.2
beats:
  - label: "IMPACT"
    duration: 4.5
    camera: { mode: push_in, target: [540, 880], zoom: 1.08, transition: 0.8 }
    verbs:
      - { verb: animate, target: blade_pop, prop: scale, from: [0.4, 0.4], to: [1.05, 1.05], curve: overshoot }
`,
  },
  {
    id: 'storm',
    label: '⛈️ Storm & Branching Lightning (16:9)',
    yaml: `version: 2
title: "Anime Storm Clouds & Lightning"
aspect: landscape
fps: 30
theme: tinted_engraving
parallax: false
postfx:
  bloom: { enabled: true, threshold: 0.42, intensity: 0.85, radius: 1.25, mode: screen }
  vignette: 0.36
  color_grade: { preset: cold_storm }
environment:
  - kind: storm_clouds
    id: sky
    storminess: 0.85
    wind_speed: 68
    coverage: 0.88
    sky_height: 0.52
    layers: 4
    seed: 7
    z_index: -3
  - kind: rain
    id: storm_rain
    intensity: 0.85
    angle_deg: -16
    splash_ripples: true
    seed: 19
    z_index: 5
  - kind: lightning
    id: bolt
    from: [980, 120]
    to: [910, 840]
    color: "#7CEBFF"
    strike_at: [0.9, 2.5, 3.6]
    flash_frames: 3
    duration: 0.38
    branch_depth: 3
    jaggedness: 0.36
    width: 6.0
    ambient_flash: 0.52
    seed: 101
    emissive: 1.4
    z_index: 4
  - kind: sakura
    id: embers
    style: embers
    count: 65
    wind_x: 110
    fall_speed: -45
    size: 7.0
    color: "#FF8C42"
    seed: 55
    z_index: 6
beats:
  - label: "TEMPEST"
    duration: 4.5
    camera: { mode: wide, zoom: 1.0, shake: 5, transition: 1.0 }
`,
  },
  {
    id: 'neuro',
    label: '🧬 Bio / Neuro Explainer (1:1)',
    yaml: `version: 2
title: "Synapse Impulse & DNA Unzip"
aspect: square
fps: 30
theme: blueprint
depth_preset: microscopic
parallax: true
postfx:
  bloom: { enabled: true, threshold: 0.5, intensity: 0.55, radius: 1.2, mode: screen }
environment:
  - kind: neuron
    id: n1
    soma: [190, 420]
    axon_end: [890, 420]
    radius: 42
    myelin_segments: 5
    active_color: cyan
    emissive: 0.65
  - kind: synapse_receptor
    id: rec
    at: [540, 640]
    width: 280
    mode: agonist
    active_color: teal
    ligand_color: gold
  - kind: dna_helix
    id: dna
    from: [220, 880]
    to: [860, 880]
    width: 68
    turns: 4.0
    active_color: cyan
    spin_hz: 0.55
    emissive: 0.35
  - kind: waveform
    id: wave
    at: [540, 120]
    size: [520, 86]
    freq_hz: 3.0
    label: "SYNAPSE TRACE"
    active_color: cyan
beats:
  - label: "SIGNAL"
    duration: 1.8
    camera: { target: [540, 540], zoom: 1.0, easing: ease_out }
    verbs:
      - { verb: fire_impulse, target: n1, duration: 1.2 }
  - label: "DOCK"
    duration: 1.8
    camera: { target: [540, 560], zoom: 1.1, easing: ease_in_out }
    verbs:
      - { verb: dock_ligand, target: rec, mode: agonist, open_duration: 1.4 }
  - label: "UNZIP"
    duration: 1.8
    camera: { target: [540, 540], zoom: 1.0, easing: ease_in_out }
    verbs:
      - { verb: unzip_dna, target: dna, duration: 1.5 }
`,
  },
];
