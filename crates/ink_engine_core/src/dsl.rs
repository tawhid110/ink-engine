use crate::bio;
use crate::physics::{self, Vec2};
use crate::schema::{
    AccentColor, ActionBackdropStyle, ActionEvent, ActionKind, ActorSpec, ActorStyle, AspectPreset,
    AttractorKind, BioAction, BioAgent, BioKind, BreakEvent, BreakMode, BubbleVariant, CameraBeat,
    CameraTracks, ColorRampKind, DepthPreset, DropShadow, Easing, EmitterShape, GaitMode, Headgear,
    KenBurns, LayerMeta, LightingSpec, NibPreset, ParticleDrawShape, ParticleMotion, PaintSpec,
    PostFxSpec, ReceptorMode, Scene, SceneShot, SchematicNode, ScreentoneKind, SpriteFilterQuality,
    StrokeLineCap, StrokeLineJoin, StrokeSpec, Theme, TransitionSpec, VectorFillRule,
    WeatherDriftStyle,
};
use crate::timeline::{CurveKind, Keyframe, Track};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

fn default_theme() -> Theme {
    Theme::KurzgesagtVector
}
fn default_fps() -> u32 {
    30
}
fn default_42() -> f32 {
    42.0
}
fn default_5_u32() -> u32 {
    5
}
fn default_0_65() -> f32 {
    0.65
}
fn default_220() -> f32 {
    220.0
}
fn default_1_2() -> f32 {
    1.2
}
fn default_particle_count() -> u32 {
    250
}
fn default_1_8() -> f32 {
    1.8
}
fn default_particle_ramp() -> ColorRampKind {
    ColorRampKind::Thermal
}
fn default_attractor_count() -> u32 {
    500
}
fn default_epsilon() -> f32 {
    0.0005
}
fn default_trail_len() -> u32 {
    52
}
fn default_line_width() -> f32 {
    2.2
}
fn default_yaw_deg_per_s() -> f32 {
    12.0
}
fn default_pitch_deg() -> f32 {
    18.0
}
fn default_fov_deg() -> f32 {
    50.0
}
fn default_attractor_scale() -> f32 {
    21.0
}
fn default_one() -> f32 {
    1.0
}
fn default_68() -> f32 {
    68.0
}
fn default_3_5() -> f32 {
    3.5
}
fn default_0_6() -> f32 {
    0.6
}
fn default_1_4() -> f32 {
    1.4
}
fn default_cyan_str() -> String {
    "cyan".to_string()
}
fn default_true() -> bool {
    true
}
fn default_actor_height() -> f32 {
    250.0
}
fn default_facing() -> f32 {
    1.0
}
fn default_scarf_len() -> f32 {
    160.0
}
fn default_bio_radius() -> f32 {
    34.0
}
fn default_vessel_radius() -> f32 {
    95.0
}
fn default_vessel_color() -> String {
    "crimson".to_string()
}
fn default_tissue_rows() -> u32 {
    3
}
fn default_tissue_color() -> String {
    "coral".to_string()
}
fn default_lens_color() -> String {
    "cyan".to_string()
}
fn default_lens_radius() -> f32 {
    250.0
}
fn default_fill_level() -> f32 {
    0.65
}
fn default_wobble_hz() -> f32 {
    1.4
}
fn default_waveform_freq() -> f32 {
    3.5
}
fn default_bracket_offset() -> f32 {
    28.0
}
fn default_callout_size() -> [f32; 2] {
    [340.0, 126.0]
}
fn default_slash_radius() -> f32 {
    220.0
}
fn default_hitstop() -> u32 {
    3
}
fn default_flash() -> u32 {
    2
}
fn default_pivot() -> [f32; 2] {
    [0.5, 0.5]
}
fn default_force() -> f32 {
    1.0
}
fn default_storminess() -> f32 {
    0.75
}
fn default_wind_speed() -> f32 {
    38.0
}
fn default_cloud_coverage() -> f32 {
    0.78
}
fn default_sky_height() -> f32 {
    0.48
}
fn default_cloud_layers() -> u32 {
    3
}
fn default_lightning_color() -> String {
    "#A8F0FF".to_string()
}
fn default_flash_frames() -> u32 {
    2
}
fn default_lightning_duration() -> f32 {
    0.42
}
fn default_branch_depth() -> u32 {
    3
}
fn default_jaggedness() -> f32 {
    0.24
}
fn default_lightning_width() -> f32 {
    7.5
}
fn default_ambient_flash() -> f32 {
    0.38
}
fn default_rain_intensity() -> f32 {
    0.75
}
fn default_rain_angle() -> f32 {
    14.0
}
fn default_rain_color() -> String {
    "#CFE8FF".to_string()
}
fn default_sakura_count() -> u32 {
    160
}
fn default_sakura_fall() -> f32 {
    95.0
}
fn default_sakura_wind() -> f32 {
    42.0
}
fn default_sakura_size() -> f32 {
    9.0
}
fn default_sakura_color() -> String {
    "#FFB7D5".to_string()
}
fn default_sakura_secondary() -> Option<String> {
    Some("#FFE6F0".to_string())
}
fn default_snow_fall() -> f32 {
    62.0
}
fn default_snow_wind() -> f32 {
    18.0
}
fn default_snow_size() -> f32 {
    6.0
}
fn default_snow_color() -> String {
    "#F0F8FF".to_string()
}
fn default_snow_secondary() -> Option<String> {
    Some("#C8E0FA".to_string())
}
fn default_embers_fall() -> f32 {
    -125.0
}
fn default_embers_wind() -> f32 {
    24.0
}
fn default_embers_size() -> f32 {
    5.5
}
fn default_embers_color() -> String {
    "#FF6B1A".to_string()
}
fn default_embers_secondary() -> Option<String> {
    Some("#FFE066".to_string())
}

/// Spatial anchor reference accepted anywhere a position is expected in a Beat-Sheet.
/// Supports:
/// - raw `[x, y]` coordinates
/// - named anchor string `"ground_center"`, `"breach_site"`, `"@hero"`
/// - inline offset string `"@hero + [120, -40]"` or `"center - [180, 0]"`
/// - structured `{ anchor: "@hero", offset: [120, -40] }`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AnchorRef {
    Point([f32; 2]),
    Named(String),
    Offset {
        anchor: String,
        #[serde(default)]
        offset: [f32; 2],
    },
}

/// An independent shot declared inside a multi-scene Beat-Sheet (`scenes:`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeatSheetShot {
    pub id: String,
    #[serde(default)]
    pub duration: Option<f32>,
    #[serde(default)]
    pub theme: Option<Theme>,
    #[serde(default)]
    pub ground_y: Option<f32>,
    #[serde(default)]
    pub parallax: Option<bool>,
    #[serde(default)]
    pub depth_preset: Option<DepthPreset>,
    #[serde(default)]
    pub transition_in: TransitionSpec,
    #[serde(default)]
    pub camera_tracks: CameraTracks,
    #[serde(default)]
    pub postfx: PostFxSpec,
    #[serde(default)]
    pub lighting: LightingSpec,
    #[serde(default)]
    pub audio_bindings: Vec<crate::schema::AudioBinding>,
    #[serde(default)]
    pub environment: Vec<EnvProp>,
    #[serde(default)]
    pub cast: Vec<CastMember>,
    #[serde(default)]
    pub beats: Vec<Beat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeatSheet {
    #[serde(default)]
    pub version: Option<u32>,
    pub title: String,
    #[serde(default = "default_theme")]
    pub theme: Theme,
    #[serde(default)]
    pub aspect: Option<AspectPreset>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default)]
    pub ground_y: Option<f32>,
    #[serde(default = "default_true")]
    pub parallax: bool,
    #[serde(default)]
    pub depth_preset: DepthPreset,
    #[serde(default)]
    pub camera_tracks: CameraTracks,
    #[serde(default)]
    pub postfx: PostFxSpec,
    #[serde(default)]
    pub lighting: LightingSpec,
    #[serde(default)]
    pub audio_bindings: Vec<crate::schema::AudioBinding>,
    #[serde(default)]
    pub environment: Vec<EnvProp>,
    #[serde(default)]
    pub cast: Vec<CastMember>,
    #[serde(default)]
    pub beats: Vec<Beat>,
    #[serde(default)]
    pub scenes: Vec<BeatSheetShot>,
}

fn default_vec_scale() -> ScaleArg {
    ScaleArg::Uniform(1.0)
}
fn default_stroke_width() -> f32 {
    3.0
}
fn default_bubble_font_size() -> f32 {
    30.0
}
fn default_sfx_font_size() -> f32 {
    96.0
}
fn default_sfx_fill() -> String {
    "#FFD166".to_string()
}
fn default_sfx_outline() -> String {
    "#0D1020".to_string()
}
fn default_sfx_jitter() -> f32 {
    0.15
}
fn default_sfx_shake() -> f32 {
    10.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ScaleArg {
    Uniform(f32),
    Pair([f32; 2]),
}

impl ScaleArg {
    fn to_pair(&self) -> [f32; 2] {
        match *self {
            ScaleArg::Uniform(s) => [s, s],
            ScaleArg::Pair(p) => p,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DslPaintSpec {
    Solid(String),
    Gradient(DslGradientPaint),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DslGradientPaint {
    Solid(String),
    LinearGradient {
        from: [f32; 2],
        to: [f32; 2],
        stops: Vec<(f32, String)>,
    },
    RadialGradient {
        center: [f32; 2],
        radius: f32,
        #[serde(default)]
        focal: Option<[f32; 2]>,
        stops: Vec<(f32, String)>,
    },
}

impl DslPaintSpec {
    fn to_schema(&self) -> PaintSpec {
        match self {
            DslPaintSpec::Solid(s) => PaintSpec::Solid(s.clone()),
            DslPaintSpec::Gradient(DslGradientPaint::Solid(s)) => PaintSpec::Solid(s.clone()),
            DslPaintSpec::Gradient(DslGradientPaint::LinearGradient { from, to, stops }) => {
                PaintSpec::LinearGradient {
                    from: *from,
                    to: *to,
                    stops: stops.clone(),
                }
            }
            DslPaintSpec::Gradient(DslGradientPaint::RadialGradient {
                center,
                radius,
                focal,
                stops,
            }) => PaintSpec::RadialGradient {
                center: *center,
                radius: *radius,
                focal: *focal,
                stops: stops.clone(),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DslStrokeSpec {
    pub color: DslPaintSpec,
    #[serde(default = "default_stroke_width")]
    pub width: f32,
    #[serde(default)]
    pub line_cap: StrokeLineCap,
    #[serde(default)]
    pub line_join: StrokeLineJoin,
    #[serde(default)]
    pub dash: Vec<f32>,
    #[serde(default)]
    pub nib: Option<NibPreset>,
}

impl DslStrokeSpec {
    fn to_schema(&self) -> StrokeSpec {
        StrokeSpec {
            color: self.color.to_schema(),
            width: self.width,
            line_cap: self.line_cap,
            line_join: self.line_join,
            dash: self.dash.clone(),
            nib: self.nib,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EnvProp {
    Vessel {
        id: String,
        #[serde(default)]
        points: Vec<AnchorRef>,
        #[serde(default = "default_vessel_radius")]
        radius: f32,
        #[serde(default = "default_vessel_color", alias = "color")]
        active_color: String,
        #[serde(default)]
        flow_speed: f32,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    TissueLayer {
        id: String,
        #[serde(default)]
        rect: Option<[f32; 4]>,
        #[serde(default)]
        at: Option<AnchorRef>,
        #[serde(default)]
        width: Option<f32>,
        #[serde(default)]
        height: Option<f32>,
        #[serde(default = "default_tissue_rows")]
        rows: u32,
        #[serde(default = "default_tissue_color", alias = "color")]
        active_color: String,
        #[serde(default)]
        breach_x: Option<f32>,
        #[serde(default)]
        breach_width: f32,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    CutawayLens {
        id: String,
        at: AnchorRef,
        #[serde(default = "default_lens_radius")]
        radius: f32,
        #[serde(default)]
        label: String,
        #[serde(default = "default_lens_color", alias = "color")]
        active_color: String,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Neuron {
        id: String,
        soma: AnchorRef,
        axon_end: AnchorRef,
        #[serde(default = "default_42")]
        radius: f32,
        #[serde(default = "default_5_u32")]
        myelin_segments: u32,
        #[serde(default = "default_cyan_str", alias = "color")]
        active_color: String,
        #[serde(default)]
        impulse_times: Vec<f32>,
        #[serde(default = "default_0_65")]
        impulse_duration: f32,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    SynapseReceptor {
        id: String,
        at: AnchorRef,
        #[serde(default = "default_220")]
        width: f32,
        #[serde(default = "default_cyan_str", alias = "color")]
        active_color: String,
        #[serde(default)]
        ligand_color: Option<String>,
        #[serde(default)]
        mode: ReceptorMode,
        #[serde(default)]
        dock_at: Option<f32>,
        #[serde(default = "default_1_2")]
        open_duration: f32,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    DnaHelix {
        id: String,
        from: AnchorRef,
        to: AnchorRef,
        #[serde(default = "default_68")]
        width: f32,
        #[serde(default = "default_3_5")]
        turns: f32,
        #[serde(default = "default_cyan_str", alias = "color")]
        active_color: String,
        #[serde(default = "default_0_6")]
        spin_hz: f32,
        #[serde(default)]
        unzip_at: Option<f32>,
        #[serde(default = "default_1_4")]
        unzip_duration: f32,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Pipe {
        id: String,
        points: Vec<AnchorRef>,
        radius: f32,
        #[serde(default)]
        flow_speed: f32,
        #[serde(default, alias = "color")]
        active_color: AccentColor,
        #[serde(default = "default_true")]
        hatch: bool,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Chamber {
        id: String,
        at: AnchorRef,
        width: f32,
        height: f32,
        #[serde(default)]
        pulse_hz: f32,
        #[serde(default)]
        gears: u8,
        #[serde(default, alias = "color")]
        active_color: AccentColor,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    GlassBottle {
        id: String,
        at: AnchorRef,
        width: f32,
        height: f32,
        #[serde(default, alias = "color")]
        active_color: AccentColor,
        #[serde(default = "default_fill_level")]
        fill_level: f32,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    MembraneOrb {
        id: String,
        at: AnchorRef,
        radius: f32,
        #[serde(default, alias = "color")]
        active_color: AccentColor,
        #[serde(default = "default_wobble_hz")]
        wobble_hz: f32,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Waveform {
        id: String,
        #[serde(default)]
        rect: Option<[f32; 4]>,
        #[serde(default)]
        at: Option<AnchorRef>,
        #[serde(default)]
        size: Option<[f32; 2]>,
        #[serde(default = "default_waveform_freq")]
        freq_hz: f32,
        #[serde(default)]
        label: Option<String>,
        #[serde(default, alias = "color")]
        active_color: AccentColor,
        #[serde(default)]
        spike_at: Option<f32>,
        #[serde(default)]
        spikes: Vec<f32>,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Bracket {
        id: String,
        from: AnchorRef,
        to: AnchorRef,
        #[serde(default = "default_bracket_offset")]
        offset: f32,
        #[serde(default)]
        label: Option<String>,
        #[serde(default, alias = "color")]
        active_color: AccentColor,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Sprite {
        id: String,
        src: String,
        at: AnchorRef,
        #[serde(default)]
        size: Option<[f32; 2]>,
        #[serde(default = "default_pivot")]
        pivot: [f32; 2],
        #[serde(default)]
        flip_x: bool,
        #[serde(default)]
        flip_y: bool,
        #[serde(default)]
        rot_deg: f32,
        #[serde(default)]
        tint: Option<String>,
        #[serde(default)]
        tint_amount: f32,
        #[serde(default)]
        shadow: Option<DropShadow>,
        #[serde(default)]
        ken_burns: Option<KenBurns>,
        #[serde(default)]
        filter_quality: SpriteFilterQuality,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    ParticleEmitter {
        id: String,
        at: AnchorRef,
        #[serde(default)]
        shape: EmitterShape,
        #[serde(default)]
        motion: ParticleMotion,
        #[serde(default)]
        draw_shape: ParticleDrawShape,
        #[serde(default = "default_particle_count")]
        count: u32,
        #[serde(default = "default_1_8")]
        lifetime: f32,
        #[serde(default = "default_3_5")]
        size: f32,
        #[serde(default)]
        color_stops: Vec<String>,
        #[serde(default = "default_particle_ramp")]
        color_ramp: ColorRampKind,
        #[serde(default)]
        seed: u64,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    AttractorSwarm {
        id: String,
        at: AnchorRef,
        #[serde(default)]
        attractor: AttractorKind,
        #[serde(default = "default_attractor_count")]
        count: u32,
        #[serde(default = "default_epsilon")]
        epsilon: f32,
        #[serde(default = "default_trail_len")]
        trail_len: u32,
        #[serde(default = "default_line_width")]
        line_width: f32,
        #[serde(default)]
        color_ramp: ColorRampKind,
        #[serde(default)]
        custom_stops: Vec<String>,
        #[serde(default)]
        yaw_deg: f32,
        #[serde(default = "default_yaw_deg_per_s")]
        yaw_deg_per_s: f32,
        #[serde(default = "default_pitch_deg")]
        pitch_deg: f32,
        #[serde(default = "default_fov_deg")]
        fov_deg: f32,
        #[serde(default = "default_attractor_scale")]
        scale: f32,
        #[serde(default = "default_one")]
        time_scale: f32,
        #[serde(default)]
        prewarm_s: f32,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    StormClouds {
        id: String,
        #[serde(default = "default_storminess")]
        storminess: f32,
        #[serde(default, skip_serializing_if = "Track::is_empty")]
        storminess_track: crate::timeline::Track<f32>,
        #[serde(default = "default_wind_speed")]
        wind_speed: f32,
        #[serde(default = "default_cloud_coverage")]
        coverage: f32,
        #[serde(default = "default_sky_height")]
        sky_height: f32,
        #[serde(default = "default_cloud_layers")]
        layers: u32,
        #[serde(default)]
        seed: u64,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Lightning {
        id: String,
        from: AnchorRef,
        to: AnchorRef,
        #[serde(default = "default_lightning_color")]
        color: String,
        #[serde(default)]
        strike_at: Vec<f32>,
        #[serde(default = "default_flash_frames")]
        flash_frames: u32,
        #[serde(default = "default_lightning_duration")]
        duration: f32,
        #[serde(default = "default_branch_depth")]
        branch_depth: u32,
        #[serde(default = "default_jaggedness")]
        jaggedness: f32,
        #[serde(default = "default_lightning_width")]
        width: f32,
        #[serde(default = "default_ambient_flash")]
        ambient_flash: f32,
        #[serde(default)]
        seed: u64,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Rain {
        id: String,
        #[serde(default = "default_rain_intensity")]
        intensity: f32,
        #[serde(default = "default_rain_angle")]
        angle_deg: f32,
        #[serde(default)]
        ground_y: Option<f32>,
        #[serde(default = "default_rain_color")]
        color: String,
        #[serde(default = "default_true")]
        splash_ripples: bool,
        #[serde(default)]
        seed: u64,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Sakura {
        id: String,
        #[serde(default)]
        style: WeatherDriftStyle,
        #[serde(default = "default_sakura_count")]
        count: u32,
        #[serde(default = "default_sakura_wind")]
        wind_x: f32,
        #[serde(default = "default_sakura_fall")]
        fall_speed: f32,
        #[serde(default = "default_sakura_size")]
        size: f32,
        #[serde(default = "default_sakura_color")]
        color: String,
        #[serde(default = "default_sakura_secondary")]
        secondary_color: Option<String>,
        #[serde(default = "default_true")]
        dof_foreground: bool,
        #[serde(default)]
        seed: u64,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Snow {
        id: String,
        #[serde(default = "default_sakura_count")]
        count: u32,
        #[serde(default = "default_snow_wind")]
        wind_x: f32,
        #[serde(default = "default_snow_fall")]
        fall_speed: f32,
        #[serde(default = "default_snow_size")]
        size: f32,
        #[serde(default = "default_snow_color")]
        color: String,
        #[serde(default = "default_snow_secondary")]
        secondary_color: Option<String>,
        #[serde(default = "default_true")]
        dof_foreground: bool,
        #[serde(default)]
        seed: u64,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Embers {
        id: String,
        #[serde(default = "default_sakura_count")]
        count: u32,
        #[serde(default = "default_embers_wind")]
        wind_x: f32,
        #[serde(default = "default_embers_fall")]
        fall_speed: f32,
        #[serde(default = "default_embers_size")]
        size: f32,
        #[serde(default = "default_embers_color")]
        color: String,
        #[serde(default = "default_embers_secondary")]
        secondary_color: Option<String>,
        #[serde(default = "default_true")]
        dof_foreground: bool,
        #[serde(default)]
        seed: u64,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    VectorPath {
        id: String,
        d: String,
        at: AnchorRef,
        #[serde(default = "default_vec_scale")]
        scale: ScaleArg,
        #[serde(default)]
        rot_deg: f32,
        #[serde(default)]
        fill: Option<DslPaintSpec>,
        #[serde(default)]
        stroke: Option<DslStrokeSpec>,
        #[serde(default)]
        clip_to: Option<String>,
        #[serde(default)]
        fill_rule: VectorFillRule,
        #[serde(default)]
        trim_start: Track<f32>,
        #[serde(default)]
        trim_end: Track<f32>,
        #[serde(default)]
        pen_tip_color: Option<String>,
        #[serde(default)]
        pen_tip_radius: f32,
        #[serde(default)]
        morph_to: Option<String>,
        #[serde(default)]
        morph_t: Track<f32>,
        #[serde(default)]
        screentone: Option<ScreentoneKind>,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    SvgAsset {
        id: String,
        src: String,
        at: AnchorRef,
        #[serde(default = "default_vec_scale")]
        scale: ScaleArg,
        #[serde(default)]
        rot_deg: f32,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    SpeechBubble {
        id: String,
        at: AnchorRef,
        #[serde(default)]
        size: Option<[f32; 2]>,
        text: String,
        #[serde(default)]
        variant: BubbleVariant,
        #[serde(default)]
        tail_to: Option<AnchorRef>,
        #[serde(default, alias = "color")]
        style_color: Option<String>,
        #[serde(default)]
        bg_color: Option<String>,
        #[serde(default = "default_bubble_font_size")]
        font_size: f32,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    SfxText {
        id: String,
        at: AnchorRef,
        text: String,
        #[serde(default = "default_sfx_font_size")]
        font_size: f32,
        #[serde(default)]
        tilt_deg: f32,
        #[serde(default)]
        arc_bend: f32,
        #[serde(default = "default_sfx_fill")]
        fill_color: String,
        #[serde(default)]
        fill_color_bottom: Option<String>,
        #[serde(default = "default_sfx_outline")]
        outline_color: String,
        #[serde(default)]
        inner_outline_color: Option<String>,
        #[serde(default = "default_sfx_jitter")]
        jitter: f32,
        #[serde(default = "default_sfx_shake")]
        shake_amp: f32,
        #[serde(default = "default_true")]
        scale_pop: bool,
        #[serde(default)]
        seed: u64,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    ActionBackdrop {
        id: String,
        #[serde(default)]
        style: ActionBackdropStyle,
        #[serde(default)]
        center: Option<AnchorRef>,
        #[serde(default = "default_backdrop_inner_radius")]
        inner_radius: f32,
        #[serde(default = "default_backdrop_line_count")]
        line_count: u32,
        #[serde(default = "default_backdrop_thickness")]
        thickness: f32,
        #[serde(default = "default_backdrop_jitter")]
        density_jitter: f32,
        #[serde(default = "default_backdrop_boil_fps")]
        boil_fps: f32,
        #[serde(default = "default_backdrop_angle")]
        angle_deg: f32,
        #[serde(default = "default_backdrop_speed")]
        speed: f32,
        #[serde(default = "default_backdrop_spikes")]
        spike_count: u32,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        bg_color: Option<String>,
        #[serde(default = "default_backdrop_divider")]
        divider_width: f32,
        #[serde(default)]
        seed: u64,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    ImpactBurst {
        id: String,
        at: AnchorRef,
        #[serde(default)]
        t_trigger: f32,
        #[serde(default)]
        style: crate::schema::ImpactBurstStyle,
        #[serde(default = "default_burst_force")]
        force: f32,
        #[serde(default = "default_burst_count")]
        count: u32,
        #[serde(default = "default_burst_seed")]
        seed: u64,
        #[serde(default)]
        ground_y: Option<f32>,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Panel {
        id: String,
        polygon: Vec<AnchorRef>,
        #[serde(default = "default_panel_border_width_dsl")]
        border_width: f32,
        #[serde(default = "default_panel_border_color_dsl")]
        border_color: String,
        #[serde(default)]
        gutter_color: Option<String>,
        #[serde(default)]
        bg_color: Option<String>,
        #[serde(default)]
        screentone: Option<crate::schema::ScreentoneKind>,
        #[serde(default)]
        clip_children: Vec<String>,
        #[serde(default)]
        popout_children: Vec<String>,
        #[serde(default)]
        scroll_offset: Track<[f32; 2]>,
        #[serde(default)]
        shatter_at: Option<f32>,
        #[serde(default = "default_panel_shatter_force_dsl")]
        shatter_force: f32,
        #[serde(default = "default_burst_seed")]
        seed: u64,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    BoneRig {
        id: String,
        at: AnchorRef,
        #[serde(default = "default_vec_scale_dsl")]
        scale: [f32; 2],
        #[serde(default)]
        rot_deg: f32,
        #[serde(default)]
        bones: Vec<crate::schema::BoneDef>,
        #[serde(default)]
        ik_constraints: Vec<crate::schema::RigIkConstraint>,
        #[serde(default)]
        attachments: Vec<crate::schema::RigAttachment>,
        #[serde(default)]
        verlet_chains: Vec<crate::schema::RigVerletChainSpec>,
        #[serde(default)]
        face_rig: Option<crate::schema::FaceRigSpec>,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
}

fn default_vec_scale_dsl() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_panel_border_width_dsl() -> f32 {
    10.0
}
fn default_panel_border_color_dsl() -> String {
    "#0A0A0D".to_string()
}
fn default_panel_shatter_force_dsl() -> f32 {
    1.25
}

fn default_burst_force() -> f32 {
    1.2
}
fn default_burst_count() -> u32 {
    28
}
fn default_burst_seed() -> u64 {
    1337
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CastMember {
    Actor {
        id: String,
        at: AnchorRef,
        #[serde(default = "default_actor_height")]
        height: f32,
        #[serde(default = "default_facing")]
        facing: f32,
        #[serde(default = "default_scarf_len")]
        scarf_len: f32,
        #[serde(default = "default_true")]
        has_blade: bool,
        #[serde(default)]
        accent: AccentColor,
        #[serde(default)]
        style: Option<ActorStyle>,
        #[serde(default)]
        headgear: Option<Headgear>,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Bio {
        id: String,
        kind: BioKind,
        at: AnchorRef,
        #[serde(default = "default_bio_radius")]
        radius: f32,
        #[serde(default, alias = "active_color")]
        color: Option<String>,
        #[serde(default)]
        expressive: bool,
        #[serde(default)]
        seed: u64,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
}

fn default_backdrop_inner_radius() -> f32 {
    180.0
}
fn default_backdrop_line_count() -> u32 {
    140
}
fn default_backdrop_thickness() -> f32 {
    8.0
}
fn default_backdrop_jitter() -> f32 {
    0.45
}
fn default_backdrop_boil_fps() -> f32 {
    12.0
}
fn default_backdrop_angle() -> f32 {
    -18.0
}
fn default_backdrop_speed() -> f32 {
    2400.0
}
fn default_backdrop_spikes() -> u32 {
    42
}
fn default_backdrop_divider() -> f32 {
    14.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CameraDirective {
    Preset(String),
    Detailed {
        #[serde(default)]
        mode: Option<String>,
        #[serde(default)]
        target: Option<AnchorRef>,
        #[serde(default)]
        zoom: Option<f32>,
        #[serde(default)]
        shake: Option<f32>,
        #[serde(default)]
        easing: Option<Easing>,
        #[serde(default)]
        curve: Option<CurveKind>,
        #[serde(default)]
        transition: Option<f32>,
        #[serde(default)]
        fov_deg: Option<f32>,
        #[serde(default)]
        cam_z: Option<f32>,
        #[serde(default)]
        tilt_deg: Option<f32>,
        #[serde(default)]
        focus_z: Option<f32>,
        #[serde(default)]
        aperture: Option<f32>,
        #[serde(default)]
        path: Option<Track<[f32; 3]>>,
        #[serde(default)]
        dolly_zoom: Option<bool>,
        #[serde(default)]
        from_y: Option<f32>,
        #[serde(default)]
        to_y: Option<f32>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimProp {
    Pos,
    Scale,
    #[serde(alias = "rot", alias = "rotation")]
    RotDeg,
    Opacity,
    Emissive,
    #[serde(alias = "tint")]
    TintAmount,
    #[serde(alias = "bloom")]
    BloomIntensity,
    #[serde(alias = "rgb_split")]
    ChromaticAberration,
    ZoomBlur,
    LensFlare,
    Vignette,
    FilmGrain,
    Zoom,
    Shake,
    FovDeg,
    CamZ,
    TiltDeg,
    FocusZ,
    Aperture,
    TrimStart,
    TrimEnd,
    MorphT,
    #[serde(alias = "storm")]
    Storminess,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AnimValue {
    Scalar(f32),
    Anchor(AnchorRef),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalloutDirective {
    #[serde(default)]
    pub id: Option<String>,
    pub at: AnchorRef,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub lines: Vec<String>,
    #[serde(default)]
    pub leader_to: Option<AnchorRef>,
    #[serde(default = "default_callout_size")]
    pub size: [f32; 2],
    #[serde(default, alias = "active_color")]
    pub color: AccentColor,
    #[serde(default)]
    pub target_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Beat {
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub at: Option<f32>,
    pub duration: f32,
    #[serde(default)]
    pub camera: Option<CameraDirective>,
    #[serde(default)]
    pub caption: Option<String>,
    #[serde(default)]
    pub callout: Option<CalloutDirective>,
    #[serde(default, alias = "actions")]
    pub verbs: Vec<BeatVerb>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "verb", rename_all = "snake_case")]
pub enum BeatVerb {
    // --- Anime Action Verbs ---
    Enter {
        actor: String,
        at: AnchorRef,
        #[serde(default)]
        to: Option<AnchorRef>,
        #[serde(default = "default_actor_height")]
        height: f32,
        #[serde(default = "default_facing")]
        facing: f32,
        #[serde(default = "default_scarf_len")]
        scarf_len: f32,
        #[serde(default = "default_true")]
        has_blade: bool,
        #[serde(default)]
        accent: AccentColor,
        #[serde(default)]
        style: Option<ActorStyle>,
        #[serde(default)]
        headgear: Option<Headgear>,
        #[serde(default)]
        gait: GaitMode,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    DashTo {
        actor: String,
        to: AnchorRef,
        #[serde(default)]
        lean: Option<f32>,
        #[serde(default)]
        gait: GaitMode,
    },
    Slash {
        actor: String,
        #[serde(default)]
        target: Option<AnchorRef>,
        #[serde(default)]
        angle_deg: Option<f32>,
        #[serde(default = "default_slash_radius")]
        radius: f32,
        #[serde(default = "default_hitstop")]
        hitstop_frames: u32,
        #[serde(default = "default_flash")]
        impact_flash_frames: u32,
        #[serde(default)]
        element: crate::schema::ElementKind,
        #[serde(default)]
        smear_echoes: u8,
        #[serde(default)]
        trail_dt: Option<f32>,
        #[serde(default)]
        impact_style: Option<crate::schema::ImpactFrameStyle>,
        #[serde(default)]
        spot_color: Option<String>,
    },
    Clash {
        a: String,
        b: String,
        #[serde(default)]
        at: Option<AnchorRef>,
        #[serde(default = "default_slash_radius")]
        radius: f32,
        #[serde(default = "default_hitstop")]
        hitstop_frames: u32,
        #[serde(default = "default_flash")]
        impact_flash_frames: u32,
        #[serde(default)]
        element: crate::schema::ElementKind,
        #[serde(default)]
        smear_echoes: u8,
        #[serde(default)]
        trail_dt: Option<f32>,
        #[serde(default)]
        impact_style: Option<crate::schema::ImpactFrameStyle>,
        #[serde(default)]
        spot_color: Option<String>,
    },
    Block {
        actor: String,
        #[serde(default)]
        target: Option<AnchorRef>,
        #[serde(default)]
        depth: Option<f32>,
    },
    Knockback {
        actor: String,
        to: AnchorRef,
        #[serde(default)]
        apex_height: Option<f32>,
    },
    ShatterProp {
        target: String,
        #[serde(default)]
        crack_lead: f32,
        #[serde(default = "default_force")]
        force: f32,
        #[serde(default)]
        shard_count: Option<u8>,
        #[serde(default)]
        seed: Option<u64>,
        #[serde(default)]
        impact_style: Option<crate::schema::ImpactFrameStyle>,
        #[serde(default)]
        spot_color: Option<String>,
    },

    // --- Bio Explainer Verbs ---
    SpawnBio {
        id: String,
        kind: BioKind,
        at: AnchorRef,
        #[serde(default = "default_bio_radius")]
        radius: f32,
        #[serde(default, alias = "active_color")]
        color: Option<String>,
        #[serde(default)]
        expressive: bool,
        #[serde(default)]
        seed: u64,
        #[serde(default)]
        appear_at_beat: Option<bool>,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    #[serde(alias = "flow_along")]
    FlowVessel {
        agent: String,
        #[serde(default)]
        points: Vec<AnchorRef>,
        #[serde(default)]
        y_offset: f32,
        #[serde(default)]
        spin_deg_s: f32,
        #[serde(default)]
        continuous: Option<bool>,
        #[serde(default)]
        speed: Option<f32>,
    },
    CrawlTo {
        agent: String,
        to: AnchorRef,
        #[serde(default)]
        wobble: f32,
    },
    Bind {
        agent: String,
        target: AnchorRef,
    },
    Degranulate {
        agent: String,
        target: AnchorRef,
        #[serde(default)]
        count: u32,
    },
    Engulf {
        agent: String,
        target: AnchorRef,
        #[serde(default)]
        reach: f32,
    },
    Divide {
        agent: String,
        split_offset: [f32; 2],
    },
    Lyse {
        target: String,
        #[serde(default)]
        crack_lead: f32,
        #[serde(default = "default_force")]
        force: f32,
        #[serde(default)]
        shard_count: Option<u8>,
        #[serde(default)]
        seed: Option<u64>,
        #[serde(default)]
        impact_style: Option<crate::schema::ImpactFrameStyle>,
        #[serde(default)]
        spot_color: Option<String>,
    },

    // --- Neuro / Pharmacology / Genetics Verbs ---
    FireImpulse {
        target: String,
        #[serde(default)]
        duration: Option<f32>,
    },
    DockLigand {
        target: String,
        #[serde(default)]
        mode: Option<ReceptorMode>,
        #[serde(default)]
        open_duration: Option<f32>,
    },
    UnzipDna {
        target: String,
        #[serde(default)]
        duration: Option<f32>,
    },

    // --- v2 Layer Lifecycle & Keyframe Verbs ---
    Show {
        target: String,
        #[serde(default)]
        fade: f32,
    },
    Hide {
        target: String,
        #[serde(default)]
        fade: f32,
    },
    Fade {
        target: String,
        to: f32,
        #[serde(default)]
        from: Option<f32>,
        #[serde(default)]
        curve: Option<CurveKind>,
        #[serde(default)]
        easing: Option<Easing>,
    },
    Animate {
        target: String,
        prop: AnimProp,
        to: AnimValue,
        #[serde(default)]
        from: Option<AnimValue>,
        #[serde(default)]
        curve: Option<CurveKind>,
        #[serde(default)]
        easing: Option<Easing>,
    },
    DrawOn {
        target: String,
        #[serde(default)]
        from: Option<f32>,
        #[serde(default = "default_one")]
        to: f32,
        #[serde(default)]
        curve: Option<CurveKind>,
        #[serde(default)]
        easing: Option<Easing>,
    },
    Morph {
        target: String,
        to_d: String,
        #[serde(default)]
        from: Option<f32>,
        #[serde(default = "default_one")]
        to: f32,
        #[serde(default)]
        curve: Option<CurveKind>,
        #[serde(default)]
        easing: Option<Easing>,
    },
    ImpactBurst {
        #[serde(default)]
        id: Option<String>,
        at: AnchorRef,
        #[serde(default)]
        style: crate::schema::ImpactBurstStyle,
        #[serde(default = "default_burst_force")]
        force: f32,
        #[serde(default = "default_burst_count")]
        count: u32,
        #[serde(default = "default_burst_seed")]
        seed: u64,
        #[serde(default)]
        ground_y: Option<f32>,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    ImpactFrame {
        #[serde(default)]
        style: crate::schema::ImpactFrameStyle,
        #[serde(default = "default_impact_frames_dsl")]
        frames: u32,
        #[serde(default)]
        spot_color: Option<String>,
        #[serde(default = "default_true")]
        alternating_polarity: bool,
        #[serde(default = "default_impact_ca_decay_dsl")]
        ca_decay_frames: u32,
        #[serde(default)]
        center: Option<AnchorRef>,
        #[serde(default = "default_burst_seed")]
        seed: u64,
    },
    ShatterPanel {
        target: String,
        #[serde(default)]
        force: Option<f32>,
    },
    PoseBone {
        rig: String,
        bone: String,
        #[serde(default)]
        rot_deg: Option<f32>,
        #[serde(default)]
        pos: Option<[f32; 2]>,
        #[serde(default)]
        scale: Option<[f32; 2]>,
        #[serde(default)]
        curve: Option<CurveKind>,
        #[serde(default)]
        easing: Option<Easing>,
    },
    SwapAttachment {
        rig: String,
        attachment: String,
        visible: bool,
    },
    IkTarget {
        rig: String,
        constraint: String,
        to: AnchorRef,
        #[serde(default)]
        curve: Option<CurveKind>,
        #[serde(default)]
        easing: Option<Easing>,
    },
    Expression {
        target: String,
        #[serde(default)]
        eyes: Option<crate::schema::EyeExpression>,
        #[serde(default)]
        brows: Option<crate::schema::BrowExpression>,
        #[serde(default)]
        mouth: Option<crate::schema::MouthViseme>,
        #[serde(default)]
        eye_glint: bool,
    },
}

fn default_impact_frames_dsl() -> u32 {
    2
}
fn default_impact_ca_decay_dsl() -> u32 {
    2
}

#[inline]
fn snap_t(t: f32) -> f32 {
    (t * 10000.0).round() / 10000.0
}

#[inline]
fn id_key(s: &str) -> &str {
    s.trim().trim_start_matches('@')
}

fn verb_name(verb: &BeatVerb) -> &'static str {
    match verb {
        BeatVerb::Enter { .. } => "enter",
        BeatVerb::DashTo { .. } => "dash_to",
        BeatVerb::Slash { .. } => "slash",
        BeatVerb::Clash { .. } => "clash",
        BeatVerb::Block { .. } => "block",
        BeatVerb::Knockback { .. } => "knockback",
        BeatVerb::ShatterProp { .. } => "shatter_prop",
        BeatVerb::SpawnBio { .. } => "spawn_bio",
        BeatVerb::FlowVessel { .. } => "flow_vessel",
        BeatVerb::CrawlTo { .. } => "crawl_to",
        BeatVerb::Bind { .. } => "bind",
        BeatVerb::Degranulate { .. } => "degranulate",
        BeatVerb::Engulf { .. } => "engulf",
        BeatVerb::Divide { .. } => "divide",
        BeatVerb::Lyse { .. } => "lyse",
        BeatVerb::FireImpulse { .. } => "fire_impulse",
        BeatVerb::DockLigand { .. } => "dock_ligand",
        BeatVerb::UnzipDna { .. } => "unzip_dna",
        BeatVerb::Show { .. } => "show",
        BeatVerb::Hide { .. } => "hide",
        BeatVerb::Fade { .. } => "fade",
        BeatVerb::Animate { .. } => "animate",
        BeatVerb::DrawOn { .. } => "draw_on",
        BeatVerb::Morph { .. } => "morph",
        BeatVerb::ImpactBurst { .. } => "impact_burst",
        BeatVerb::ImpactFrame { .. } => "impact_frame",
        BeatVerb::ShatterPanel { .. } => "shatter_panel",
        BeatVerb::PoseBone { .. } => "pose_bone",
        BeatVerb::SwapAttachment { .. } => "swap_attachment",
        BeatVerb::IkTarget { .. } => "ik_target",
        BeatVerb::Expression { .. } => "expression",
    }
}

fn extract_entity_tail_ref(aref: &AnchorRef) -> Option<(String, [f32; 2])> {
    match aref {
        AnchorRef::Point(_) => None,
        AnchorRef::Offset { anchor, offset } => {
            anchor.trim().strip_prefix('@').map(|id| (id.trim().to_string(), *offset))
        }
        AnchorRef::Named(s) => {
            let trimmed = s.trim();
            if let Some(pos) = trimmed.find('+') {
                let lhs = trimmed[..pos].trim();
                let rhs = trimmed[pos + 1..].trim();
                let id = lhs.strip_prefix('@')?.trim();
                let off = SpatialContext::parse_offset_pair(rhs).ok()?;
                Some((id.to_string(), off))
            } else if let Some(pos) = trimmed.rfind(" - ") {
                let lhs = trimmed[..pos].trim();
                let rhs = trimmed[pos + 3..].trim();
                let id = lhs.strip_prefix('@')?.trim();
                let off = SpatialContext::parse_offset_pair(rhs).ok()?;
                Some((id.to_string(), [-off[0], -off[1]]))
            } else {
                trimmed
                    .strip_prefix('@')
                    .map(|id| (id.trim().to_string(), [0.0, 0.0]))
            }
        }
    }
}

fn anchor_base_entity(aref: &AnchorRef) -> Option<&str> {
    match aref {
        AnchorRef::Point(_) => None,
        AnchorRef::Offset { anchor, .. } => Some(id_key(anchor)),
        AnchorRef::Named(s) => {
            let base = if let Some(idx) = s.find('+') {
                &s[..idx]
            } else if let Some(idx) = s.rfind(" - ") {
                &s[..idx]
            } else {
                s.as_str()
            };
            let key = id_key(base);
            if key.is_empty() {
                None
            } else {
                Some(key)
            }
        }
    }
}

struct SpatialContext {
    w: f32,
    h: f32,
    named_anchors: HashMap<String, [f32; 2]>,
    entity_pos: HashMap<String, [f32; 2]>,
}

impl SpatialContext {
    fn new(w: u32, h: u32, ground_y: f32) -> Self {
        let sx = w as f32 / 1920.0;
        let sy = h as f32 / 1080.0;
        let mut named_anchors = HashMap::new();
        // Stage anchors
        named_anchors.insert("center".into(), [960.0 * sx, 540.0 * sy]);
        named_anchors.insert("stage_left".into(), [420.0 * sx, 540.0 * sy]);
        named_anchors.insert("stage_right".into(), [1500.0 * sx, 540.0 * sy]);
        named_anchors.insert("ground_left".into(), [420.0 * sx, ground_y]);
        named_anchors.insert("ground_center".into(), [960.0 * sx, ground_y]);
        named_anchors.insert("ground_right".into(), [1500.0 * sx, ground_y]);
        if w <= 1200 {
            let wf = w as f32;
            let hf = h as f32;
            let margin_x = 52.0;
            let margin_y = if h > w { 68.0 } else { 54.0 };
            named_anchors.insert("top_banner".into(), [wf * 0.5, margin_y + 50.0]);
            named_anchors.insert("hud_top_left".into(), [margin_x, margin_y]);
            named_anchors.insert(
                "hud_top_right".into(),
                [(wf - margin_x - 360.0).max(margin_x), margin_y],
            );
            named_anchors.insert(
                "hud_bottom_right".into(),
                [
                    (wf - margin_x - 360.0).max(margin_x),
                    (ground_y - 140.0).max(hf * 0.62),
                ],
            );
        } else {
            named_anchors.insert("top_banner".into(), [960.0 * sx, 120.0 * sy]);
            named_anchors.insert("hud_top_left".into(), [90.0 * sx, 80.0 * sy]);
            named_anchors.insert("hud_top_right".into(), [1450.0 * sx, 80.0 * sy]);
            named_anchors.insert("hud_bottom_right".into(), [1450.0 * sx, 740.0 * sy]);
        }

        // Bio / anatomical defaults
        named_anchors.insert("vessel_top".into(), [960.0 * sx, 260.0 * sy]);
        named_anchors.insert("vessel_left".into(), [260.0 * sx, 260.0 * sy]);
        named_anchors.insert("vessel_right".into(), [1660.0 * sx, 260.0 * sy]);
        named_anchors.insert("tissue_bottom".into(), [960.0 * sx, 760.0 * sy]);
        named_anchors.insert("breach_site".into(), [960.0 * sx, 690.0 * sy]);
        named_anchors.insert("lens_center".into(), [960.0 * sx, 500.0 * sy]);
        named_anchors.insert("lens_left".into(), [700.0 * sx, 500.0 * sy]);
        named_anchors.insert("lens_right".into(), [1220.0 * sx, 500.0 * sy]);

        Self {
            w: w as f32,
            h: h as f32,
            named_anchors,
            entity_pos: HashMap::new(),
        }
    }

    fn parse_offset_pair(raw: &str) -> Result<[f32; 2], String> {
        let inner = raw.trim().trim_start_matches('[').trim_end_matches(']');
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() != 2 {
            return Err(format!("Invalid anchor offset '[{}]'", inner));
        }
        let dx: f32 = parts[0]
            .trim()
            .parse()
            .map_err(|_| format!("Invalid dx in anchor offset '{}'", raw))?;
        let dy: f32 = parts[1]
            .trim()
            .parse()
            .map_err(|_| format!("Invalid dy in anchor offset '{}'", raw))?;
        Ok([dx, dy])
    }

    fn resolve_token(&self, token: &str) -> Result<[f32; 2], String> {
        let t = token.trim();
        if let Some(entity_id) = t.strip_prefix('@') {
            let key = entity_id.trim();
            return self.entity_pos.get(key).copied().ok_or_else(|| {
                let mut entities: Vec<&str> = self.entity_pos.keys().map(String::as_str).collect();
                entities.sort_unstable();
                format!(
                    "Unknown entity anchor '@{}'. Known entities: [{}]",
                    key,
                    entities.join(", ")
                )
            });
        }
        let lower = t.to_ascii_lowercase();
        if let Some(&pos) = self.named_anchors.get(&lower) {
            return Ok(pos);
        }
        if let Some(&pos) = self.entity_pos.get(t) {
            return Ok(pos);
        }
        let mut anchors: Vec<&str> = self.named_anchors.keys().map(String::as_str).collect();
        anchors.sort_unstable();
        let mut entities: Vec<&str> = self.entity_pos.keys().map(String::as_str).collect();
        entities.sort_unstable();
        Err(format!(
            "Unknown anchor '{}'. Valid anchors: [{}]; known entities: [{}]",
            t,
            anchors.join(", "),
            entities.join(", ")
        ))
    }

    fn resolve(&self, aref: &AnchorRef) -> Result<[f32; 2], String> {
        match aref {
            AnchorRef::Point(p) => Ok(*p),
            AnchorRef::Offset { anchor, offset } => {
                let base = self.resolve_token(anchor)?;
                Ok([base[0] + offset[0], base[1] + offset[1]])
            }
            AnchorRef::Named(s) => {
                if let Some(idx) = s.find('+') {
                    let base = self.resolve_token(&s[..idx])?;
                    let off = Self::parse_offset_pair(&s[idx + 1..])?;
                    Ok([base[0] + off[0], base[1] + off[1]])
                } else if let Some(idx) = s.rfind(" - ") {
                    let base = self.resolve_token(&s[..idx])?;
                    let off = Self::parse_offset_pair(&s[idx + 3..])?;
                    Ok([base[0] - off[0], base[1] - off[1]])
                } else {
                    self.resolve_token(s)
                }
            }
        }
    }
}

fn record_waveform_spike(schematics: &mut [SchematicNode], t: f32) {
    for node in schematics {
        if let SchematicNode::Waveform {
            spike_at, spikes, ..
        } = node
        {
            if spike_at.is_none() {
                *spike_at = Some(t);
            }
            if !spikes.iter().any(|&s| (s - t).abs() < 0.15) {
                spikes.push(t);
            }
        }
    }
}

fn push_actor_action(
    actor: &mut ActorSpec,
    t_start: f32,
    t_end: f32,
    facing: Option<f32>,
    kind: ActionKind,
) -> Result<(), String> {
    if t_end <= t_start {
        return Err(format!(
            "Actor '{}' action has invalid window ({:.3}s..{:.3}s)",
            actor.id, t_start, t_end
        ));
    }
    let start = if let Some(prev) = actor.actions.last() {
        if t_start < prev.t_end - 1e-4 {
            return Err(format!(
                "Actor '{}' action overlap: starts at {:.3}s before previous ends at {:.3}s",
                actor.id, t_start, prev.t_end
            ));
        }
        t_start.max(prev.t_end)
    } else {
        t_start
    };
    if t_end <= start + 1e-4 {
        return Err(format!(
            "Actor '{}' action collapsed after clamping ({:.3}s..{:.3}s)",
            actor.id, start, t_end
        ));
    }
    actor.actions.push(ActionEvent {
        t_start: start,
        t_end,
        facing,
        stepped_fps: None,
        kind,
    });
    Ok(())
}

fn find_target_meta_and_origin<'a>(
    schematics: &'a mut [SchematicNode],
    actors: &'a mut [ActorSpec],
    bio_agents: &'a mut [BioAgent],
    target_key: &str,
) -> Option<(&'a mut LayerMeta, [f32; 2])> {
    if let Some(node) = schematics.iter_mut().find(|n| n.id() == target_key) {
        let origin = node.anchor_origin();
        return Some((node.meta_mut(), origin));
    }
    if let Some(actor) = actors.iter_mut().find(|a| a.id == target_key) {
        let origin = actor.base_pos;
        return Some((&mut actor.meta, origin));
    }
    if let Some(agent) = bio_agents.iter_mut().find(|b| b.id == target_key) {
        let origin = agent.pos;
        return Some((&mut agent.meta, origin));
    }
    None
}

/// Finds all matching targets for `target_key`, including multi-shape SVG group members
/// keyed as `"<target_key>#1"`, `"<target_key>#2"`, etc.
fn find_all_target_metas<'a>(
    schematics: &'a mut [SchematicNode],
    actors: &'a mut [ActorSpec],
    bio_agents: &'a mut [BioAgent],
    target_key: &str,
) -> Vec<(&'a mut LayerMeta, [f32; 2])> {
    let prefix = format!("{}#", target_key);
    let mut out = Vec::new();
    for node in schematics.iter_mut() {
        let id = node.id();
        if id == target_key || id.starts_with(&prefix) {
            let origin = node.anchor_origin();
            out.push((node.meta_mut(), origin));
        }
    }
    if !out.is_empty() {
        return out;
    }
    if let Some(actor) = actors.iter_mut().find(|a| a.id == target_key) {
        let origin = actor.base_pos;
        out.push((&mut actor.meta, origin));
        return out;
    }
    if let Some(agent) = bio_agents.iter_mut().find(|b| b.id == target_key) {
        let origin = agent.pos;
        out.push((&mut agent.meta, origin));
    }
    out
}

fn anim_value_to_scalar(val: &AnimValue, name: &str) -> Result<f32, String> {
    match val {
        AnimValue::Scalar(v) => Ok(*v),
        _ => Err(format!("animate '{}': expected scalar number", name)),
    }
}

fn anim_value_to_vec2(val: &AnimValue, spatial: &SpatialContext, name: &str) -> Result<[f32; 2], String> {
    match val {
        AnimValue::Scalar(s) => Ok([*s, *s]),
        AnimValue::Anchor(aref) => spatial.resolve(aref),
    }
    .map_err(|e| format!("animate '{}': {}", name, e))
}

fn anim_value_to_pos(val: &AnimValue, spatial: &SpatialContext, name: &str) -> Result<[f32; 2], String> {
    match val {
        AnimValue::Anchor(aref) => spatial.resolve(aref),
        AnimValue::Scalar(_) => Err(format!("animate '{}': expected [x, y] or anchor reference for pos", name)),
    }
}

/// Compiles a declarative `BeatSheet` into a strictly validated `Scene`.
#[allow(dead_code)]
pub fn compile_beatsheet(sheet: &BeatSheet) -> Result<Scene, String> {
    compile_beatsheet_with_base_dir(sheet, None)
}

/// Compiles a declarative `BeatSheet` resolving relative asset paths against `base_dir`.
pub fn compile_beatsheet_with_base_dir(
    sheet: &BeatSheet,
    base_dir: Option<&Path>,
) -> Result<Scene, String> {
    if !sheet.scenes.is_empty() {
        let preset = sheet.aspect.unwrap_or(AspectPreset::Landscape);
        let (def_w, def_h, def_ground_y) = preset.dimensions();
        let width = sheet.width.unwrap_or(def_w);
        let height = sheet.height.unwrap_or(def_h);
        let ground_y = sheet.ground_y.unwrap_or_else(|| {
            if sheet.height.is_some() && sheet.aspect.is_none() {
                840.0 * (height as f32 / 1080.0)
            } else {
                def_ground_y * (height as f32 / def_h as f32)
            }
        });

        let mut cursor = 0.0f32;
        let mut compiled_shots: Vec<SceneShot> = Vec::with_capacity(sheet.scenes.len());
        for shot in &sheet.scenes {
            let mut local_beats = shot.beats.clone();
            if local_beats.is_empty() {
                let d = shot.duration.ok_or_else(|| {
                    format!(
                        "Shot '{}' must provide either non-empty 'beats' or a positive 'duration'",
                        shot.id
                    )
                })?;
                if !d.is_finite() || d <= 0.0 {
                    return Err(format!(
                        "Shot '{}': duration must be finite and > 0.0 (got {})",
                        shot.id, d
                    ));
                }
                local_beats.push(Beat {
                    label: Some("HOLD".to_string()),
                    at: Some(0.0),
                    duration: d,
                    camera: None,
                    caption: None,
                    callout: None,
                    verbs: Vec::new(),
                });
            }
            let local_sheet = BeatSheet {
                version: sheet.version,
                title: format!("{} / {}", sheet.title, shot.id),
                theme: shot.theme.unwrap_or(sheet.theme),
                aspect: sheet.aspect,
                width: Some(width),
                height: Some(height),
                fps: sheet.fps,
                ground_y: Some(shot.ground_y.unwrap_or(ground_y)),
                parallax: shot.parallax.unwrap_or(sheet.parallax),
                depth_preset: shot.depth_preset.unwrap_or(sheet.depth_preset),
                camera_tracks: shot.camera_tracks.clone(),
                postfx: shot.postfx.clone(),
                lighting: shot.lighting.clone(),
                audio_bindings: shot.audio_bindings.clone(),
                environment: shot.environment.clone(),
                cast: shot.cast.clone(),
                beats: local_beats,
                scenes: Vec::new(),
            };
            let local_scene = compile_beatsheet_with_base_dir(&local_sheet, base_dir)
                .map_err(|e| format!("Shot '{}': {}", shot.id, e))?;
            let shot_dur = match shot.duration {
                Some(d) if d.is_finite() && d > 0.0 => d.max(local_scene.duration),
                _ => local_scene.duration,
            };
            let t_start = (cursor * 10_000.0).round() / 10_000.0;
            let t_end = ((cursor + shot_dur) * 10_000.0).round() / 10_000.0;
            cursor = t_end;
            compiled_shots.push(SceneShot {
                id: shot.id.clone(),
                t_start,
                t_end,
                theme: shot.theme,
                ground_y: shot.ground_y,
                parallax: shot.parallax,
                depth_preset: shot.depth_preset,
                transition_in: shot.transition_in.clone(),
                camera: local_scene.camera,
                camera_tracks: local_scene.camera_tracks,
                schematics: local_scene.schematics,
                actors: local_scene.actors,
                bio_agents: local_scene.bio_agents,
                postfx: local_scene.postfx,
                lighting: local_scene.lighting,
                impact_frames: local_scene.impact_frames,
                audio_bindings: local_scene.audio_bindings,
            });
        }

        let scene = Scene {
            title: sheet.title.clone(),
            width,
            height,
            fps: sheet.fps,
            duration: cursor.max(0.01),
            theme: sheet.theme,
            ground_y,
            parallax: sheet.parallax,
            depth_preset: sheet.depth_preset,
            camera: Vec::new(),
            camera_tracks: CameraTracks::default(),
            schematics: Vec::new(),
            actors: Vec::new(),
            bio_agents: Vec::new(),
            postfx: PostFxSpec::default(),
            lighting: LightingSpec::default(),
            impact_frames: Vec::new(),
            audio_bindings: Vec::new(),
            scenes: compiled_shots,
            base_dir: base_dir.map(Path::to_path_buf),
        };
        if let Err(errs) = scene.validate() {
            return Err(format!(
                "Compiled multi-scene BeatSheet '{}' failed Scene::validate():\n  - {}",
                scene.title,
                errs.join("\n  - ")
            ));
        }
        return Ok(scene);
    }

    if sheet.beats.is_empty() {
        return Err("BeatSheet must contain at least one beat".to_string());
    }
    let preset = sheet.aspect.unwrap_or(AspectPreset::Landscape);
    let (def_w, def_h, def_ground_y) = preset.dimensions();
    let width = sheet.width.unwrap_or(def_w);
    let height = sheet.height.unwrap_or(def_h);
    let ground_y = sheet.ground_y.unwrap_or_else(|| {
        if sheet.height.is_some() && sheet.aspect.is_none() {
            840.0 * (height as f32 / 1080.0)
        } else {
            def_ground_y * (height as f32 / def_h as f32)
        }
    });
    let mut spatial = SpatialContext::new(width, height, ground_y);

    let mut schematics: Vec<SchematicNode> = Vec::new();
    let mut camera_tracks: CameraTracks = sheet.camera_tracks.clone();
    let mut postfx: PostFxSpec = sheet.postfx.clone();
    let lighting: LightingSpec = sheet.lighting.clone();
    let mut primary_vessel_points: Option<Vec<[f32; 2]>> = None;
    let mut primary_vessel_flow_speed: f32 = 0.0;

    // 1. Compile environment props first so anatomical anchors (`breach_site`, `lens_center`, etc.) update.
    for prop in &sheet.environment {
        match prop {
            EnvProp::Vessel {
                id,
                points,
                radius,
                active_color,
                flow_speed,
                meta,
            } => {
                let resolved = if points.is_empty() {
                    let sx = spatial.w / 1920.0;
                    let sy = spatial.h / 1080.0;
                    vec![
                        [-60.0 * sx, 260.0 * sy],
                        [640.0 * sx, 240.0 * sy],
                        [1280.0 * sx, 275.0 * sy],
                        [1980.0 * sx, 255.0 * sy],
                    ]
                } else {
                    points
                        .iter()
                        .map(|p| spatial.resolve(p))
                        .collect::<Result<Vec<_>, _>>()?
                };
                if primary_vessel_points.is_none() && resolved.len() >= 2 {
                    primary_vessel_points = Some(resolved.clone());
                    primary_vessel_flow_speed = *flow_speed;
                    let first = resolved[0];
                    let last = resolved[resolved.len() - 1];
                    let mid = resolved[resolved.len() / 2];
                    spatial.named_anchors.insert("vessel_left".into(), first);
                    spatial.named_anchors.insert("vessel_right".into(), last);
                    spatial.named_anchors.insert("vessel_top".into(), mid);
                }
                spatial
                    .entity_pos
                    .insert(id_key(id).to_string(), resolved[resolved.len() / 2]);
                schematics.push(SchematicNode::Vessel {
                    id: id.clone(),
                    points: resolved,
                    radius: *radius,
                    active_color: active_color.clone(),
                    flow_speed: *flow_speed,
                    meta: meta.clone(),
                });
            }
            EnvProp::TissueLayer {
                id,
                rect,
                at,
                width,
                height,
                rows,
                active_color,
                breach_x,
                breach_width,
                meta,
            } => {
                let r = if let Some(explicit) = rect {
                    *explicit
                } else {
                    let center = match at {
                        Some(a) => spatial.resolve(a)?,
                        None => spatial.named_anchors["tissue_bottom"],
                    };
                    let rw = width.unwrap_or(spatial.w);
                    let rh = height.unwrap_or(200.0 * (spatial.h / 1080.0));
                    [center[0] - rw * 0.5, center[1] - rh * 0.5, rw, rh]
                };
                let cx = r[0] + r[2] * 0.5;
                let top_y = r[1];
                spatial
                    .named_anchors
                    .insert("tissue_bottom".into(), [cx, r[1] + r[3] * 0.5]);
                if let Some(bx) = breach_x {
                    spatial
                        .named_anchors
                        .insert("breach_site".into(), [*bx, top_y - 10.0]);
                }
                spatial.entity_pos.insert(id.clone(), [cx, top_y]);
                schematics.push(SchematicNode::TissueLayer {
                    id: id.clone(),
                    rect: r,
                    rows: *rows,
                    active_color: active_color.clone(),
                    breach_x: *breach_x,
                    breach_width: *breach_width,
                    meta: meta.clone(),
                });
            }
            EnvProp::CutawayLens {
                id,
                at,
                radius,
                label,
                active_color,
                meta,
            } => {
                let c = spatial.resolve(at)?;
                spatial.named_anchors.insert("lens_center".into(), c);
                spatial
                    .named_anchors
                    .insert("lens_left".into(), [c[0] - radius * 0.65, c[1]]);
                spatial
                    .named_anchors
                    .insert("lens_right".into(), [c[0] + radius * 0.65, c[1]]);
                spatial.entity_pos.insert(id.clone(), c);
                schematics.push(SchematicNode::CutawayLens {
                    id: id.clone(),
                    center: c,
                    radius: *radius,
                    label: label.clone(),
                    active_color: active_color.clone(),
                    meta: meta.clone(),
                });
            }
            EnvProp::Neuron {
                id,
                soma,
                axon_end,
                radius,
                myelin_segments,
                active_color,
                impulse_times,
                impulse_duration,
                meta,
            } => {
                let s_pt = spatial.resolve(soma)?;
                let e_pt = spatial.resolve(axon_end)?;
                spatial.entity_pos.insert(
                    id_key(id).to_string(),
                    [(s_pt[0] + e_pt[0]) * 0.5, (s_pt[1] + e_pt[1]) * 0.5],
                );
                schematics.push(SchematicNode::Neuron {
                    id: id_key(id).to_string(),
                    soma: s_pt,
                    axon_end: e_pt,
                    radius: *radius,
                    myelin_segments: *myelin_segments,
                    active_color: active_color.clone(),
                    impulse_times: impulse_times.clone(),
                    impulse_duration: *impulse_duration,
                    meta: meta.clone(),
                });
            }
            EnvProp::SynapseReceptor {
                id,
                at,
                width,
                active_color,
                ligand_color,
                mode,
                dock_at,
                open_duration,
                meta,
            } => {
                let c = spatial.resolve(at)?;
                spatial.entity_pos.insert(id_key(id).to_string(), c);
                schematics.push(SchematicNode::SynapseReceptor {
                    id: id_key(id).to_string(),
                    center: c,
                    width: *width,
                    active_color: active_color.clone(),
                    ligand_color: ligand_color.clone(),
                    mode: *mode,
                    dock_at: *dock_at,
                    open_duration: *open_duration,
                    meta: meta.clone(),
                });
            }
            EnvProp::DnaHelix {
                id,
                from,
                to,
                width,
                turns,
                active_color,
                spin_hz,
                unzip_at,
                unzip_duration,
                meta,
            } => {
                let p0 = spatial.resolve(from)?;
                let p1 = spatial.resolve(to)?;
                spatial.entity_pos.insert(
                    id_key(id).to_string(),
                    [(p0[0] + p1[0]) * 0.5, (p0[1] + p1[1]) * 0.5],
                );
                schematics.push(SchematicNode::DnaHelix {
                    id: id_key(id).to_string(),
                    from: p0,
                    to: p1,
                    width: *width,
                    turns: *turns,
                    active_color: active_color.clone(),
                    spin_hz: *spin_hz,
                    unzip_at: *unzip_at,
                    unzip_duration: *unzip_duration,
                    meta: meta.clone(),
                });
            }
            EnvProp::Pipe {
                id,
                points,
                radius,
                flow_speed,
                active_color,
                hatch,
                meta,
            } => {
                let resolved = points
                    .iter()
                    .map(|p| spatial.resolve(p))
                    .collect::<Result<Vec<_>, _>>()?;
                if !resolved.is_empty() {
                    spatial.entity_pos.insert(id.clone(), resolved[resolved.len() / 2]);
                }
                schematics.push(SchematicNode::Pipe {
                    id: id.clone(),
                    points: resolved,
                    radius: *radius,
                    flow_speed: *flow_speed,
                    active_color: *active_color,
                    hatch: *hatch,
                    meta: meta.clone(),
                });
            }
            EnvProp::Chamber {
                id,
                at,
                width,
                height,
                pulse_hz,
                gears,
                active_color,
                meta,
            } => {
                let c = spatial.resolve(at)?;
                spatial.entity_pos.insert(id.clone(), c);
                schematics.push(SchematicNode::Chamber {
                    id: id.clone(),
                    center: c,
                    width: *width,
                    height: *height,
                    pulse_hz: *pulse_hz,
                    gears: *gears,
                    active_color: *active_color,
                    break_event: None,
                    meta: meta.clone(),
                });
            }
            EnvProp::GlassBottle {
                id,
                at,
                width,
                height,
                active_color,
                fill_level,
                meta,
            } => {
                let c = spatial.resolve(at)?;
                spatial.entity_pos.insert(id.clone(), c);
                schematics.push(SchematicNode::GlassBottle {
                    id: id.clone(),
                    center: c,
                    width: *width,
                    height: *height,
                    active_color: *active_color,
                    fill_level: *fill_level,
                    break_event: None,
                    meta: meta.clone(),
                });
            }
            EnvProp::MembraneOrb {
                id,
                at,
                radius,
                active_color,
                wobble_hz,
                meta,
            } => {
                let c = spatial.resolve(at)?;
                spatial.entity_pos.insert(id.clone(), c);
                schematics.push(SchematicNode::MembraneOrb {
                    id: id.clone(),
                    center: c,
                    radius: *radius,
                    active_color: *active_color,
                    wobble_hz: *wobble_hz,
                    break_event: None,
                    meta: meta.clone(),
                });
            }
            EnvProp::Waveform {
                id,
                rect,
                at,
                size,
                freq_hz,
                label,
                active_color,
                spike_at,
                spikes,
                meta,
            } => {
                let r = if let Some(explicit) = rect {
                    *explicit
                } else {
                    let pos = match at {
                        Some(a) => spatial.resolve(a)?,
                        None => spatial.named_anchors["hud_top_right"],
                    };
                    let sz = size.unwrap_or([360.0, 108.0]);
                    [pos[0], pos[1], sz[0], sz[1]]
                };
                spatial
                    .entity_pos
                    .insert(id.clone(), [r[0] + r[2] * 0.5, r[1] + r[3] * 0.5]);
                schematics.push(SchematicNode::Waveform {
                    id: id.clone(),
                    rect: r,
                    freq_hz: *freq_hz,
                    label: label.clone(),
                    active_color: *active_color,
                    spike_at: *spike_at,
                    spikes: spikes.clone(),
                    meta: meta.clone(),
                });
            }
            EnvProp::Bracket {
                id,
                from,
                to,
                offset,
                label,
                active_color,
                meta,
            } => {
                let p0 = spatial.resolve(from)?;
                let p1 = spatial.resolve(to)?;
                spatial
                    .entity_pos
                    .insert(id.clone(), [(p0[0] + p1[0]) * 0.5, (p0[1] + p1[1]) * 0.5]);
                schematics.push(SchematicNode::Bracket {
                    id: id.clone(),
                    from: p0,
                    to: p1,
                    offset: *offset,
                    label: label.clone(),
                    active_color: *active_color,
                    meta: meta.clone(),
                });
            }
            EnvProp::Sprite {
                id,
                src,
                at,
                size,
                pivot,
                flip_x,
                flip_y,
                rot_deg,
                tint,
                tint_amount,
                shadow,
                ken_burns,
                filter_quality,
                meta,
            } => {
                let c = spatial.resolve(at)?;
                spatial.entity_pos.insert(id_key(id).to_string(), c);
                schematics.push(SchematicNode::Sprite {
                    id: id_key(id).to_string(),
                    src: src.clone(),
                    center: c,
                    size: *size,
                    pivot: *pivot,
                    flip_x: *flip_x,
                    flip_y: *flip_y,
                    rot_deg: *rot_deg,
                    tint: tint.clone(),
                    tint_amount: *tint_amount,
                    shadow: shadow.clone(),
                    ken_burns: ken_burns.clone(),
                    filter_quality: *filter_quality,
                    meta: meta.clone(),
                });
            }
            EnvProp::ParticleEmitter {
                id,
                at,
                shape,
                motion,
                draw_shape,
                count,
                lifetime,
                size,
                color_stops,
                color_ramp,
                seed,
                meta,
            } => {
                let c = spatial.resolve(at)?;
                spatial.entity_pos.insert(id_key(id).to_string(), c);
                schematics.push(SchematicNode::ParticleEmitter {
                    id: id_key(id).to_string(),
                    center: c,
                    shape: shape.clone(),
                    motion: motion.clone(),
                    draw_shape: draw_shape.clone(),
                    count: *count,
                    lifetime: *lifetime,
                    size: *size,
                    color_stops: color_stops.clone(),
                    color_ramp: *color_ramp,
                    seed: *seed,
                    meta: meta.clone(),
                });
            }
            EnvProp::AttractorSwarm {
                id,
                at,
                attractor,
                count,
                epsilon,
                trail_len,
                line_width,
                color_ramp,
                custom_stops,
                yaw_deg,
                yaw_deg_per_s,
                pitch_deg,
                fov_deg,
                scale,
                time_scale,
                prewarm_s,
                meta,
            } => {
                let c = spatial.resolve(at)?;
                spatial.entity_pos.insert(id_key(id).to_string(), c);
                schematics.push(SchematicNode::AttractorSwarm {
                    id: id_key(id).to_string(),
                    center: c,
                    attractor: *attractor,
                    count: *count,
                    epsilon: *epsilon,
                    trail_len: *trail_len,
                    line_width: *line_width,
                    color_ramp: *color_ramp,
                    custom_stops: custom_stops.clone(),
                    yaw_deg: *yaw_deg,
                    yaw_deg_per_s: *yaw_deg_per_s,
                    pitch_deg: *pitch_deg,
                    fov_deg: *fov_deg,
                    scale: *scale,
                    time_scale: *time_scale,
                    prewarm_s: *prewarm_s,
                    meta: meta.clone(),
                });
            }
            EnvProp::StormClouds {
                id,
                storminess,
                storminess_track,
                wind_speed,
                coverage,
                sky_height,
                layers,
                seed,
                meta,
            } => {
                let key = id_key(id).to_string();
                spatial
                    .entity_pos
                    .insert(key.clone(), [spatial.w * 0.5, spatial.h * 0.22]);
                schematics.push(SchematicNode::StormClouds {
                    id: key,
                    storminess: *storminess,
                    storminess_track: storminess_track.clone(),
                    wind_speed: *wind_speed,
                    coverage: *coverage,
                    sky_height: *sky_height,
                    layers: *layers,
                    seed: *seed,
                    meta: meta.clone(),
                });
            }
            EnvProp::Lightning {
                id,
                from,
                to,
                color,
                strike_at,
                flash_frames,
                duration,
                branch_depth,
                jaggedness,
                width,
                ambient_flash,
                seed,
                meta,
            } => {
                let p0 = spatial.resolve(from)?;
                let p1 = spatial.resolve(to)?;
                let key = id_key(id).to_string();
                spatial
                    .entity_pos
                    .insert(key.clone(), [(p0[0] + p1[0]) * 0.5, (p0[1] + p1[1]) * 0.5]);
                schematics.push(SchematicNode::Lightning {
                    id: key,
                    from: p0,
                    to: p1,
                    color: color.clone(),
                    strike_at: strike_at.clone(),
                    flash_frames: *flash_frames,
                    duration: *duration,
                    branch_depth: *branch_depth,
                    jaggedness: *jaggedness,
                    width: *width,
                    ambient_flash: *ambient_flash,
                    seed: *seed,
                    meta: meta.clone(),
                });
            }
            EnvProp::Rain {
                id,
                intensity,
                angle_deg,
                ground_y,
                color,
                splash_ripples,
                seed,
                meta,
            } => {
                let key = id_key(id).to_string();
                spatial
                    .entity_pos
                    .insert(key.clone(), [spatial.w * 0.5, spatial.h * 0.5]);
                schematics.push(SchematicNode::Rain {
                    id: key,
                    intensity: *intensity,
                    angle_deg: *angle_deg,
                    ground_y: *ground_y,
                    color: color.clone(),
                    splash_ripples: *splash_ripples,
                    seed: *seed,
                    meta: meta.clone(),
                });
            }
            EnvProp::Sakura {
                id,
                style,
                count,
                wind_x,
                fall_speed,
                size,
                color,
                secondary_color,
                dof_foreground,
                seed,
                meta,
            } => {
                let key = id_key(id).to_string();
                spatial
                    .entity_pos
                    .insert(key.clone(), [spatial.w * 0.5, spatial.h * 0.5]);
                schematics.push(SchematicNode::Sakura {
                    id: key,
                    style: *style,
                    count: *count,
                    wind_x: *wind_x,
                    fall_speed: *fall_speed,
                    size: *size,
                    color: color.clone(),
                    secondary_color: secondary_color.clone(),
                    dof_foreground: *dof_foreground,
                    seed: *seed,
                    meta: meta.clone(),
                });
            }
            EnvProp::Snow {
                id,
                count,
                wind_x,
                fall_speed,
                size,
                color,
                secondary_color,
                dof_foreground,
                seed,
                meta,
            } => {
                let key = id_key(id).to_string();
                spatial
                    .entity_pos
                    .insert(key.clone(), [spatial.w * 0.5, spatial.h * 0.5]);
                schematics.push(SchematicNode::Sakura {
                    id: key,
                    style: WeatherDriftStyle::Snow,
                    count: *count,
                    wind_x: *wind_x,
                    fall_speed: *fall_speed,
                    size: *size,
                    color: color.clone(),
                    secondary_color: secondary_color.clone(),
                    dof_foreground: *dof_foreground,
                    seed: *seed,
                    meta: meta.clone(),
                });
            }
            EnvProp::Embers {
                id,
                count,
                wind_x,
                fall_speed,
                size,
                color,
                secondary_color,
                dof_foreground,
                seed,
                meta,
            } => {
                let key = id_key(id).to_string();
                spatial
                    .entity_pos
                    .insert(key.clone(), [spatial.w * 0.5, spatial.h * 0.5]);
                schematics.push(SchematicNode::Sakura {
                    id: key,
                    style: WeatherDriftStyle::Embers,
                    count: *count,
                    wind_x: *wind_x,
                    fall_speed: *fall_speed,
                    size: *size,
                    color: color.clone(),
                    secondary_color: secondary_color.clone(),
                    dof_foreground: *dof_foreground,
                    seed: *seed,
                    meta: meta.clone(),
                });
            }
            EnvProp::VectorPath {
                id,
                d,
                at,
                scale,
                rot_deg,
                fill,
                stroke,
                clip_to,
                fill_rule,
                trim_start,
                trim_end,
                pen_tip_color,
                pen_tip_radius,
                morph_to,
                morph_t,
                screentone,
                meta,
            } => {
                let pos = spatial.resolve(at)?;
                let key = id_key(id).to_string();
                spatial.entity_pos.insert(key.clone(), pos);
                schematics.push(SchematicNode::VectorPath {
                    id: key,
                    d: d.clone(),
                    at: pos,
                    scale: scale.to_pair(),
                    rot_deg: *rot_deg,
                    fill: fill.as_ref().map(DslPaintSpec::to_schema),
                    stroke: stroke.as_ref().map(DslStrokeSpec::to_schema),
                    clip_to: clip_to.as_ref().map(|c| id_key(c).to_string()),
                    fill_rule: *fill_rule,
                    trim_start: trim_start.clone(),
                    trim_end: trim_end.clone(),
                    pen_tip_color: pen_tip_color.clone(),
                    pen_tip_radius: *pen_tip_radius,
                    morph_to: morph_to.clone(),
                    morph_t: morph_t.clone(),
                    screentone: screentone.clone(),
                    meta: meta.clone(),
                });
            }
            EnvProp::SvgAsset {
                id,
                src,
                at,
                scale,
                rot_deg,
                meta,
            } => {
                let pos = spatial.resolve(at)?;
                let key = id_key(id).to_string();
                let mem_svg = MEM_SVGS
                    .get()
                    .and_then(|m| m.read().ok())
                    .and_then(|g| g.get(src).or_else(|| g.get(src.strip_prefix("mem://").unwrap_or(src))).cloned());
                let imported = if let Some(svg_raw) = mem_svg {
                    crate::svg_import::import_svg_str(
                        &svg_raw,
                        &key,
                        pos,
                        scale.to_pair(),
                        *rot_deg,
                        meta,
                    )?
                } else {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        crate::svg_import::import_svg_file(
                            src,
                            base_dir,
                            &key,
                            pos,
                            scale.to_pair(),
                            *rot_deg,
                            meta,
                        )?
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        return Err(format!(
                            "SVG asset '{}' not registered in browser memory; upload it in the Assets tab",
                            src
                        ));
                    }
                };
                spatial.entity_pos.insert(key, pos);
                schematics.extend(imported);
            }
            EnvProp::SpeechBubble {
                id,
                at,
                size,
                text,
                variant,
                tail_to,
                style_color,
                bg_color,
                font_size,
                meta,
            } => {
                let pos = spatial.resolve(at)?;
                let key = id_key(id).to_string();
                spatial.entity_pos.insert(key.clone(), pos);
                let (tail_pt, tail_target_id, tail_offset) = match tail_to {
                    None => (None, None, None),
                    Some(tref) => {
                        if let Some((tid, off)) = extract_entity_tail_ref(tref) {
                            let resolved = spatial
                                .entity_pos
                                .get(&tid)
                                .map(|ep| [ep[0] + off[0], ep[1] + off[1]]);
                            (resolved, Some(tid), Some(off))
                        } else {
                            (Some(spatial.resolve(tref)?), None, None)
                        }
                    }
                };
                schematics.push(SchematicNode::SpeechBubble {
                    id: key,
                    at: pos,
                    size: *size,
                    text: text.clone(),
                    variant: *variant,
                    tail_to: tail_pt,
                    tail_target_id,
                    tail_offset,
                    style_color: style_color.clone(),
                    bg_color: bg_color.clone(),
                    font_size: *font_size,
                    meta: meta.clone(),
                });
            }
            EnvProp::ActionBackdrop {
                id,
                style,
                center,
                inner_radius,
                line_count,
                thickness,
                density_jitter,
                boil_fps,
                angle_deg,
                speed,
                spike_count,
                color,
                bg_color,
                divider_width,
                seed,
                meta,
            } => {
                let default_c = [spatial.w * 0.5, spatial.h * 0.5];
                let (c_pt, center_target_id, center_offset) = match center {
                    None => (default_c, None, None),
                    Some(cref) => {
                        if let Some((tid, off)) = extract_entity_tail_ref(cref) {
                            let resolved = spatial
                                .entity_pos
                                .get(&tid)
                                .map(|ep| [ep[0] + off[0], ep[1] + off[1]])
                                .unwrap_or(default_c);
                            (resolved, Some(tid), Some(off))
                        } else {
                            (spatial.resolve(cref)?, None, None)
                        }
                    }
                };
                let key = id_key(id).to_string();
                spatial.entity_pos.insert(key.clone(), c_pt);
                schematics.push(SchematicNode::ActionBackdrop {
                    id: key,
                    style: *style,
                    center: c_pt,
                    center_target_id,
                    center_offset,
                    inner_radius: *inner_radius,
                    line_count: *line_count,
                    thickness: *thickness,
                    density_jitter: *density_jitter,
                    boil_fps: *boil_fps,
                    angle_deg: *angle_deg,
                    speed: *speed,
                    spike_count: *spike_count,
                    color: color.clone(),
                    bg_color: bg_color.clone(),
                    divider_width: *divider_width,
                    seed: *seed,
                    meta: meta.clone(),
                });
            }
            EnvProp::ImpactBurst {
                id,
                at,
                t_trigger,
                style,
                force,
                count,
                seed,
                ground_y,
                meta,
            } => {
                let pos = spatial.resolve(at)?;
                let key = id_key(id).to_string();
                spatial.entity_pos.insert(key.clone(), pos);
                schematics.push(SchematicNode::ImpactBurst {
                    id: key,
                    at: pos,
                    t_trigger: *t_trigger,
                    style: *style,
                    force: *force,
                    count: *count,
                    seed: *seed,
                    ground_y: *ground_y,
                    meta: meta.clone(),
                });
            }
            EnvProp::Panel {
                id,
                polygon,
                border_width,
                border_color,
                gutter_color,
                bg_color,
                screentone,
                clip_children,
                popout_children,
                scroll_offset,
                shatter_at,
                shatter_force,
                seed,
                meta,
            } => {
                let mut pts = Vec::with_capacity(polygon.len());
                for p in polygon {
                    pts.push(spatial.resolve(p)?);
                }
                let cx = if pts.is_empty() {
                    0.0
                } else {
                    pts.iter().map(|p| p[0]).sum::<f32>() / pts.len() as f32
                };
                let cy = if pts.is_empty() {
                    0.0
                } else {
                    pts.iter().map(|p| p[1]).sum::<f32>() / pts.len() as f32
                };
                let key = id_key(id).to_string();
                spatial.entity_pos.insert(key.clone(), [cx, cy]);
                schematics.push(SchematicNode::Panel {
                    id: key,
                    polygon: pts,
                    border_width: *border_width,
                    border_color: border_color.clone(),
                    gutter_color: gutter_color.clone(),
                    bg_color: bg_color.clone(),
                    screentone: screentone.clone(),
                    clip_children: clip_children.iter().map(|c| id_key(c).to_string()).collect(),
                    popout_children: popout_children.iter().map(|c| id_key(c).to_string()).collect(),
                    scroll_offset: scroll_offset.clone(),
                    shatter_at: *shatter_at,
                    shatter_force: *shatter_force,
                    seed: *seed,
                    meta: meta.clone(),
                });
            }
            EnvProp::BoneRig {
                id,
                at,
                scale,
                rot_deg,
                bones,
                ik_constraints,
                attachments,
                verlet_chains,
                face_rig,
                meta,
            } => {
                let pos = spatial.resolve(at)?;
                let key = id_key(id).to_string();
                spatial.entity_pos.insert(key.clone(), pos);
                schematics.push(SchematicNode::BoneRig {
                    id: key,
                    at: pos,
                    scale: *scale,
                    rot_deg: *rot_deg,
                    bones: bones.clone(),
                    ik_constraints: ik_constraints.clone(),
                    attachments: attachments.clone(),
                    verlet_chains: verlet_chains.clone(),
                    face_rig: face_rig.clone(),
                    meta: meta.clone(),
                });
            }
            EnvProp::SfxText {
                id,
                at,
                text,
                font_size,
                tilt_deg,
                arc_bend,
                fill_color,
                fill_color_bottom,
                outline_color,
                inner_outline_color,
                jitter,
                shake_amp,
                scale_pop,
                seed,
                meta,
            } => {
                let pos = spatial.resolve(at)?;
                let key = id_key(id).to_string();
                spatial.entity_pos.insert(key.clone(), pos);
                schematics.push(SchematicNode::SfxText {
                    id: key,
                    at: pos,
                    text: text.clone(),
                    font_size: *font_size,
                    tilt_deg: *tilt_deg,
                    arc_bend: *arc_bend,
                    fill_color: fill_color.clone(),
                    fill_color_bottom: fill_color_bottom.clone(),
                    outline_color: outline_color.clone(),
                    inner_outline_color: inner_outline_color.clone(),
                    jitter: *jitter,
                    shake_amp: *shake_amp,
                    scale_pop: *scale_pop,
                    seed: *seed,
                    meta: meta.clone(),
                });
            }
        }
    }

    // 2. Register upfront cast members
    let mut actors: Vec<ActorSpec> = Vec::new();
    let mut actor_idx_map: HashMap<String, usize> = HashMap::new();
    let mut bio_agents: Vec<BioAgent> = Vec::new();
    let mut bio_idx_map: HashMap<String, usize> = HashMap::new();

    for member in &sheet.cast {
        match member {
            CastMember::Actor {
                id,
                at,
                height,
                facing,
                scarf_len,
                has_blade,
                accent,
                style,
                headgear,
                meta,
            } => {
                let pos = spatial.resolve(at)?;
                let key = id_key(id).to_string();
                spatial.entity_pos.insert(key.clone(), pos);
                let idx = actors.len();
                actor_idx_map.insert(key.clone(), idx);
                actors.push(ActorSpec {
                    id: key,
                    base_pos: pos,
                    height: *height,
                    facing: *facing,
                    scarf_len: *scarf_len,
                    has_blade: *has_blade,
                    accent: *accent,
                    style: *style,
                    headgear: *headgear,
                    actions: Vec::new(),
                    meta: meta.clone(),
                });
            }
            CastMember::Bio {
                id,
                kind,
                at,
                radius,
                color,
                expressive,
                seed,
                meta,
            } => {
                let pos = spatial.resolve(at)?;
                let key = id_key(id).to_string();
                spatial.entity_pos.insert(key.clone(), pos);
                let idx = bio_agents.len();
                bio_idx_map.insert(key.clone(), idx);
                bio_agents.push(BioAgent {
                    id: key,
                    kind: *kind,
                    pos,
                    radius: *radius,
                    color: color.clone(),
                    expressive: *expressive,
                    seed: *seed,
                    break_event: None,
                    actions: Vec::new(),
                    meta: meta.clone(),
                });
            }
        }
    }

    // Resolve deferred `@entity` tail targets for speech bubbles & action backdrops now that upfront `cast` is registered.
    for node in &mut schematics {
        match node {
            SchematicNode::SpeechBubble {
                tail_to,
                tail_target_id: Some(ref tid),
                tail_offset,
                ..
            } => {
                if tail_to.is_none() {
                    if let Some(&ep) = spatial.entity_pos.get(tid) {
                        let off = tail_offset.unwrap_or([0.0, 0.0]);
                        *tail_to = Some([ep[0] + off[0], ep[1] + off[1]]);
                    }
                }
            }
            SchematicNode::ActionBackdrop {
                center,
                center_target_id: Some(ref tid),
                center_offset,
                ..
            } => {
                if let Some(&ep) = spatial.entity_pos.get(tid) {
                    let off = center_offset.unwrap_or([0.0, 0.0]);
                    *center = [ep[0] + off[0], ep[1] + off[1]];
                }
            }
            _ => {}
        }
    }

    // 3. Compile beats sequentially or via explicit `at` timestamps
    let mut camera_beats: Vec<CameraBeat> = Vec::new();
    let mut impact_frames: Vec<crate::schema::ImpactFrameEvent> = Vec::new();
    let mut bound_to: HashMap<String, String> = HashMap::new();
    let mut cursor_t = 0.0f32;
    let mut total_duration = 0.0f32;
    let mut callout_counter = 0usize;

    for (beat_idx, beat) in sheet.beats.iter().enumerate() {
        let beat_label = beat.label.as_deref().unwrap_or("unnamed");
        if !beat.duration.is_finite() || beat.duration <= 0.0 {
            return Err(format!(
                "Beat {} ('{}') must have finite duration > 0.0 (got {})",
                beat_idx + 1,
                beat_label,
                beat.duration
            ));
        }
        let t_start = snap_t(beat.at.unwrap_or(cursor_t));
        if !t_start.is_finite() || t_start < 0.0 {
            return Err(format!(
                "Beat {} ('{}') has invalid start time {}",
                beat_idx + 1,
                beat_label,
                t_start
            ));
        }
        let t_end = snap_t(t_start + beat.duration);
        cursor_t = cursor_t.max(t_end);
        total_duration = total_duration.max(t_end);

        // Compile verbs
        for (v_idx, verb) in beat.verbs.iter().enumerate() {
            let vname = verb_name(verb);
            (|| -> Result<(), String> {
                match verb {
                BeatVerb::Enter {
                    actor,
                    at,
                    to,
                    height,
                    facing,
                    scarf_len,
                    has_blade,
                    accent,
                    style,
                    headgear,
                    gait,
                    meta,
                } => {
                    let key = id_key(actor);
                    let start_pos = spatial.resolve(at)?;
                    let idx = if let Some(&existing) = actor_idx_map.get(key) {
                        existing
                    } else {
                        let new_idx = actors.len();
                        actor_idx_map.insert(key.to_string(), new_idx);
                        actors.push(ActorSpec {
                            id: key.to_string(),
                            base_pos: start_pos,
                            height: *height,
                            facing: *facing,
                            scarf_len: *scarf_len,
                            has_blade: *has_blade,
                            accent: *accent,
                            style: *style,
                            headgear: *headgear,
                            actions: Vec::new(),
                            meta: meta.clone(),
                        });
                        new_idx
                    };
                    spatial.entity_pos.insert(key.to_string(), start_pos);
                    if let Some(dest_ref) = to {
                        let dest = spatial.resolve(dest_ref)?;
                        let f = if dest[0] >= start_pos[0] { 1.0 } else { -1.0 };
                        push_actor_action(
                            &mut actors[idx],
                            t_start,
                            t_end,
                            Some(f),
                            ActionKind::Dash {
                                to: dest,
                                lean: 0.42,
                                gait: *gait,
                            },
                        )?;
                        spatial.entity_pos.insert(key.to_string(), dest);
                    }
                }
                BeatVerb::DashTo {
                    actor,
                    to,
                    lean,
                    gait,
                } => {
                    let key = id_key(actor);
                    let idx = *actor_idx_map
                        .get(key)
                        .ok_or_else(|| format!("dash_to: unknown actor '{}'", key))?;
                    let cur = *spatial
                        .entity_pos
                        .get(key)
                        .ok_or_else(|| format!("dash_to: actor '{}' has no position", key))?;
                    let dest = spatial.resolve(to)?;
                    let f = if (dest[0] - cur[0]).abs() > 1.0 {
                        Some(if dest[0] >= cur[0] { 1.0 } else { -1.0 })
                    } else {
                        None
                    };
                    push_actor_action(
                        &mut actors[idx],
                        t_start,
                        t_end,
                        f,
                        ActionKind::Dash {
                            to: dest,
                            lean: lean.unwrap_or(0.46),
                            gait: *gait,
                        },
                    )?;
                    spatial.entity_pos.insert(key.to_string(), dest);
                }
                BeatVerb::Slash {
                    actor,
                    target,
                    angle_deg,
                    radius,
                    hitstop_frames,
                    impact_flash_frames,
                    element,
                    smear_echoes,
                    trail_dt,
                    impact_style,
                    spot_color,
                } => {
                    let key = id_key(actor);
                    let idx = *actor_idx_map
                        .get(key)
                        .ok_or_else(|| format!("slash: unknown actor '{}'", key))?;
                    let cur = *spatial
                        .entity_pos
                        .get(key)
                        .ok_or_else(|| format!("slash: actor '{}' has no position", key))?;
                    let (computed_angle, facing) = if let Some(tref) = target {
                        let tp = spatial.resolve(tref)?;
                        let dx = tp[0] - cur[0];
                        let dy = tp[1] - (cur[1] - actors[idx].height * 0.55);
                        let deg = dy.atan2(dx).to_degrees();
                        let f = if dx >= 0.0 { 1.0 } else { -1.0 };
                        (angle_deg.unwrap_or(deg), Some(f))
                    } else {
                        let f = actors[idx].facing;
                        (angle_deg.unwrap_or(if f >= 0.0 { -18.0 } else { 198.0 }), None)
                    };
                    let eff_flash = if impact_style.is_some() {
                        (*impact_flash_frames).max(2)
                    } else {
                        *impact_flash_frames
                    };
                    push_actor_action(
                        &mut actors[idx],
                        t_start,
                        t_end,
                        facing,
                        ActionKind::Slash {
                            angle_deg: computed_angle,
                            radius: *radius,
                            hitstop_frames: *hitstop_frames,
                            impact_flash_frames: eff_flash,
                            element: *element,
                            smear_echoes: *smear_echoes,
                            trail_dt: *trail_dt,
                            impact_frame_style: *impact_style,
                            impact_spot_color: spot_color.clone(),
                        },
                    )?;
                    // Collect every slash impact into waveform spikes (multi-spike support).
                    let impact_t = snap_t(t_start + (t_end - t_start) * 0.42);
                    record_waveform_spike(&mut schematics, impact_t);
                }
                BeatVerb::Clash {
                    a,
                    b,
                    at,
                    radius,
                    hitstop_frames,
                    impact_flash_frames,
                    element,
                    smear_echoes,
                    trail_dt,
                    impact_style,
                    spot_color,
                } => {
                    let key_a = id_key(a);
                    let key_b = id_key(b);
                    let idx_a = *actor_idx_map
                        .get(key_a)
                        .ok_or_else(|| format!("clash: unknown actor '{}'", key_a))?;
                    let idx_b = *actor_idx_map
                        .get(key_b)
                        .ok_or_else(|| format!("clash: unknown actor '{}'", key_b))?;
                    let pos_a = *spatial
                        .entity_pos
                        .get(key_a)
                        .ok_or_else(|| format!("clash: actor '{}' has no position", key_a))?;
                    let pos_b = *spatial
                        .entity_pos
                        .get(key_b)
                        .ok_or_else(|| format!("clash: actor '{}' has no position", key_b))?;
                    let center = match at {
                        Some(aref) => spatial.resolve(aref)?,
                        None => [(pos_a[0] + pos_b[0]) * 0.5, (pos_a[1] + pos_b[1]) * 0.5],
                    };
                    let gap = 95.0;
                    let a_left = pos_a[0] <= pos_b[0];
                    let dest_a = [
                        center[0] + if a_left { -gap } else { gap },
                        center[1],
                    ];
                    let dest_b = [
                        center[0] + if a_left { gap } else { -gap },
                        center[1],
                    ];
                    let split_t = snap_t(t_start + (t_end - t_start) * 0.48);
                    let fa = if a_left { 1.0 } else { -1.0 };
                    let fb = -fa;
                    push_actor_action(
                        &mut actors[idx_a],
                        t_start,
                        split_t,
                        Some(fa),
                        ActionKind::Dash {
                            to: dest_a,
                            lean: 0.52,
                            gait: GaitMode::Auto,
                        },
                    )?;
                    push_actor_action(
                        &mut actors[idx_a],
                        split_t,
                        t_end,
                        Some(fa),
                        ActionKind::Slash {
                            angle_deg: if a_left { -16.0 } else { 196.0 },
                            radius: *radius,
                            hitstop_frames: *hitstop_frames,
                            impact_flash_frames: if impact_style.is_some() {
                                (*impact_flash_frames).max(2)
                            } else {
                                *impact_flash_frames
                            },
                            element: *element,
                            smear_echoes: *smear_echoes,
                            trail_dt: *trail_dt,
                            impact_frame_style: *impact_style,
                            impact_spot_color: spot_color.clone(),
                        },
                    )?;
                    push_actor_action(
                        &mut actors[idx_b],
                        t_start,
                        split_t,
                        Some(fb),
                        ActionKind::Dash {
                            to: dest_b,
                            lean: 0.52,
                            gait: GaitMode::Auto,
                        },
                    )?;
                    push_actor_action(
                        &mut actors[idx_b],
                        split_t,
                        t_end,
                        Some(fb),
                        ActionKind::Slash {
                            angle_deg: if a_left { 196.0 } else { -16.0 },
                            radius: *radius,
                            hitstop_frames: *hitstop_frames,
                            impact_flash_frames: if impact_style.is_some() {
                                (*impact_flash_frames).max(2)
                            } else {
                                *impact_flash_frames
                            },
                            element: *element,
                            smear_echoes: *smear_echoes,
                            trail_dt: *trail_dt,
                            impact_frame_style: *impact_style,
                            impact_spot_color: spot_color.clone(),
                        },
                    )?;
                    spatial.entity_pos.insert(key_a.to_string(), dest_a);
                    spatial.entity_pos.insert(key_b.to_string(), dest_b);
                    let impact_t = snap_t(split_t + (t_end - split_t) * 0.42);
                    record_waveform_spike(&mut schematics, impact_t);
                }
                BeatVerb::Block {
                    actor,
                    target,
                    depth,
                } => {
                    let key = id_key(actor);
                    let idx = *actor_idx_map
                        .get(key)
                        .ok_or_else(|| format!("block: unknown actor '{}'", key))?;
                    let cur = *spatial
                        .entity_pos
                        .get(key)
                        .ok_or_else(|| format!("block: actor '{}' has no position", key))?;
                    let facing = if let Some(tref) = target {
                        let tp = spatial.resolve(tref)?;
                        Some(if tp[0] >= cur[0] { 1.0 } else { -1.0 })
                    } else {
                        None
                    };
                    push_actor_action(
                        &mut actors[idx],
                        t_start,
                        t_end,
                        facing,
                        ActionKind::Crouch {
                            depth: depth.unwrap_or(0.32),
                        },
                    )?;
                }
                BeatVerb::Knockback {
                    actor,
                    to,
                    apex_height,
                } => {
                    let key = id_key(actor);
                    let idx = *actor_idx_map
                        .get(key)
                        .ok_or_else(|| format!("knockback: unknown actor '{}'", key))?;
                    let dest = spatial.resolve(to)?;
                    let split_t = snap_t(t_start + (t_end - t_start) * 0.72);
                    push_actor_action(
                        &mut actors[idx],
                        t_start,
                        split_t,
                        None,
                        ActionKind::JumpArc {
                            to: dest,
                            apex_height: apex_height.unwrap_or(110.0),
                            squash: 0.30,
                        },
                    )?;
                    push_actor_action(
                        &mut actors[idx],
                        split_t,
                        t_end,
                        None,
                        ActionKind::LandSlam {
                            squash: 0.34,
                            dust_count: 18,
                        },
                    )?;
                    spatial.entity_pos.insert(key.to_string(), dest);
                }
                BeatVerb::ShatterProp {
                    target,
                    crack_lead,
                    force,
                    shard_count,
                    seed,
                    impact_style,
                    spot_color,
                } => {
                    let target_key = id_key(target);
                    let crack_at = snap_t((t_start - (*crack_lead).max(0.0)).max(0.0));
                    let break_at = snap_t(t_start + (t_end - t_start) * 0.38);
                    let be = BreakEvent {
                        mode: BreakMode::Shatter,
                        crack_at,
                        break_at,
                        impact_point: Some([0.0, -0.1]),
                        shard_count: *shard_count,
                        force: Some(*force),
                        seed: *seed,
                    };
                    let mut found = false;
                    for node in &mut schematics {
                        match node {
                            SchematicNode::GlassBottle {
                                id, break_event, ..
                            }
                            | SchematicNode::Chamber {
                                id, break_event, ..
                            } if id == target_key => {
                                *break_event = Some(be.clone());
                                found = true;
                            }
                            SchematicNode::Panel {
                                id,
                                shatter_at,
                                shatter_force,
                                ..
                            } if id == target_key => {
                                *shatter_at = Some(break_at);
                                *shatter_force = *force;
                                found = true;
                            }
                            _ => {}
                        }
                    }
                    if !found {
                        return Err(format!(
                            "shatter_prop: unknown shatterable prop '{}' (must be glass_bottle or chamber)",
                            target_key
                        ));
                    }
                    if let Some(style) = impact_style {
                        impact_frames.push(crate::schema::ImpactFrameEvent {
                            t: break_at,
                            style: *style,
                            frames: 2,
                            spot_color: spot_color.clone(),
                            alternating_polarity: true,
                            ca_decay_frames: 2,
                            center: spatial.entity_pos.get(target_key).copied(),
                            seed: seed.unwrap_or(1337),
                        });
                    }
                    record_waveform_spike(&mut schematics, break_at);
                }

                // --- Bio Verbs ---
                BeatVerb::SpawnBio {
                    id,
                    kind,
                    at,
                    radius,
                    color,
                    expressive,
                    seed,
                    appear_at_beat,
                    meta,
                } => {
                    let key = id_key(id);
                    let pos = spatial.resolve(at)?;
                    spatial.entity_pos.insert(key.to_string(), pos);
                    if let Some(&existing) = bio_idx_map.get(key) {
                        bio_agents[existing].pos = pos;
                    } else {
                        let mut resolved_meta = meta.clone();
                        let auto_appear =
                            appear_at_beat.unwrap_or(sheet.version.unwrap_or(1) >= 2);
                        if auto_appear && resolved_meta.t_in.is_none() {
                            resolved_meta.t_in = Some(t_start);
                        }
                        let idx = bio_agents.len();
                        bio_idx_map.insert(key.to_string(), idx);
                        bio_agents.push(BioAgent {
                            id: key.to_string(),
                            kind: *kind,
                            pos,
                            radius: *radius,
                            color: color.clone(),
                            expressive: *expressive,
                            seed: *seed,
                            break_event: None,
                            actions: Vec::new(),
                            meta: resolved_meta,
                        });
                    }
                }
                BeatVerb::FlowVessel {
                    agent,
                    points,
                    y_offset,
                    spin_deg_s,
                    continuous,
                    speed,
                } => {
                    let key = id_key(agent);
                    let idx = *bio_idx_map
                        .get(key)
                        .ok_or_else(|| format!("flow_vessel: unknown bio agent '{}'", key))?;
                    let pts = if !points.is_empty() {
                        points
                            .iter()
                            .map(|p| {
                                let mut r = spatial.resolve(p)?;
                                r[1] += y_offset;
                                Ok::<[f32; 2], String>(r)
                            })
                            .collect::<Result<Vec<_>, _>>()?
                    } else if let Some(ref vpts) = primary_vessel_points {
                        vpts.iter().map(|p| [p[0], p[1] + y_offset]).collect()
                    } else {
                        let sy = spatial.h / 1080.0;
                        vec![
                            [0.0, 260.0 * sy + y_offset],
                            [spatial.w, 260.0 * sy + y_offset],
                        ]
                    };
                    let is_cont = continuous.unwrap_or(true);
                    if is_cont {
                        let absorbed_pos = match bio_agents[idx].actions.last() {
                            Some(BioAction::FlowAlong {
                                t_start: fts,
                                points: fpts,
                                wrap: true,
                                start_s: fss,
                                speed: fspd,
                                ..
                            }) => {
                                let dur = (t_end - *fts).max(1e-4);
                                let (p, _) = bio::flow_sample(fpts, dur, dur, true, *fss, *fspd);
                                Some([p.x, p.y])
                            }
                            _ => None,
                        };
                        if let Some(p) = absorbed_pos {
                            spatial.entity_pos.insert(key.to_string(), p);
                        } else {
                            let cur_pos = spatial
                                .entity_pos
                                .get(key)
                                .copied()
                                .unwrap_or(bio_agents[idx].pos);
                            let start_s = bio::project_arc_length(&pts, cur_pos);
                            let base_speed = speed.unwrap_or_else(|| {
                                if primary_vessel_flow_speed > 0.0 {
                                    primary_vessel_flow_speed
                                } else {
                                    150.0
                                }
                            });
                            let jitter =
                                1.0 + ((bio_agents[idx].seed % 7) as f32 - 3.0) * 0.03;
                            let spd = (base_speed * jitter).max(1.0);
                            let dur = (t_end - t_start).max(1e-4);
                            let (end_p, _) =
                                bio::flow_sample(&pts, dur, dur, true, Some(start_s), Some(spd));
                            spatial.entity_pos.insert(key.to_string(), [end_p.x, end_p.y]);
                            bio_agents[idx].actions.push(BioAction::FlowAlong {
                                t_start,
                                t_end,
                                points: pts,
                                spin_deg_s: *spin_deg_s,
                                wrap: true,
                                start_s: Some(start_s),
                                speed: Some(spd),
                            });
                        }
                    } else {
                        if let Some(last) = pts.last() {
                            spatial.entity_pos.insert(key.to_string(), *last);
                        }
                        bio_agents[idx].actions.push(BioAction::FlowAlong {
                            t_start,
                            t_end,
                            points: pts,
                            spin_deg_s: *spin_deg_s,
                            wrap: false,
                            start_s: None,
                            speed: None,
                        });
                    }
                }
                BeatVerb::CrawlTo { agent, to, wobble } => {
                    let key = id_key(agent);
                    let idx = *bio_idx_map
                        .get(key)
                        .ok_or_else(|| format!("crawl_to: unknown bio agent '{}'", key))?;
                    let dest = spatial.resolve(to)?;
                    bio_agents[idx].actions.push(BioAction::CrawlTo {
                        t_start,
                        t_end,
                        to: dest,
                        wobble: *wobble,
                    });
                    spatial.entity_pos.insert(key.to_string(), dest);
                }
                BeatVerb::Bind { agent, target } => {
                    let key = id_key(agent);
                    let idx = *bio_idx_map
                        .get(key)
                        .ok_or_else(|| format!("bind: unknown bio agent '{}'", key))?;
                    let cur = spatial
                        .entity_pos
                        .get(key)
                        .copied()
                        .unwrap_or(bio_agents[idx].pos);
                    let tp = spatial.resolve(target)?;
                    if let Some(base_id) = anchor_base_entity(target) {
                        if spatial.entity_pos.contains_key(base_id)
                            && !spatial.named_anchors.contains_key(&base_id.to_ascii_lowercase())
                        {
                            bound_to.insert(key.to_string(), base_id.to_string());
                        }
                    }
                    let cur_v = Vec2::from_arr(cur);
                    let tgt_v = Vec2::from_arr(tp);
                    let diff = tgt_v.sub(cur_v);
                    let dist = diff.len().max(1.0);
                    let dock_dist = (dist - bio_agents[idx].radius * 1.15).max(0.0);
                    let docked = cur_v.add(diff.scale(dock_dist / dist));
                    bio_agents[idx].actions.push(BioAction::Bind {
                        t_start,
                        t_end,
                        target: tp,
                    });
                    spatial
                        .entity_pos
                        .insert(key.to_string(), [docked.x, docked.y]);
                }
                BeatVerb::Degranulate {
                    agent,
                    target,
                    count,
                } => {
                    let key = id_key(agent);
                    let idx = *bio_idx_map
                        .get(key)
                        .ok_or_else(|| format!("degranulate: unknown bio agent '{}'", key))?;
                    let tp = spatial.resolve(target)?;
                    bio_agents[idx].actions.push(BioAction::Degranulate {
                        t_start,
                        t_end,
                        target: tp,
                        count: *count,
                    });
                }
                BeatVerb::Engulf {
                    agent,
                    target,
                    reach,
                } => {
                    let key = id_key(agent);
                    let idx = *bio_idx_map
                        .get(key)
                        .ok_or_else(|| format!("engulf: unknown bio agent '{}'", key))?;
                    let cur = spatial
                        .entity_pos
                        .get(key)
                        .copied()
                        .unwrap_or(bio_agents[idx].pos);
                    let tp = spatial.resolve(target)?;
                    let end_p = Vec2::from_arr(cur).lerp(Vec2::from_arr(tp), 0.36);
                    bio_agents[idx].actions.push(BioAction::Engulf {
                        t_start,
                        t_end,
                        target: tp,
                        reach: *reach,
                    });
                    spatial
                        .entity_pos
                        .insert(key.to_string(), [end_p.x, end_p.y]);
                }
                BeatVerb::Divide {
                    agent,
                    split_offset,
                } => {
                    let key = id_key(agent);
                    let idx = *bio_idx_map
                        .get(key)
                        .ok_or_else(|| format!("divide: unknown bio agent '{}'", key))?;
                    bio_agents[idx].actions.push(BioAction::Divide {
                        t_start,
                        t_end,
                        split_offset: *split_offset,
                    });
                }
                BeatVerb::Lyse {
                    target,
                    crack_lead,
                    force,
                    shard_count,
                    seed,
                    impact_style,
                    spot_color,
                } => {
                    let target_key = id_key(target);
                    let crack_at = snap_t((t_start - (*crack_lead).max(0.0)).max(0.0));
                    let break_at = snap_t(t_start + (t_end - t_start) * 0.45);
                    let be = BreakEvent {
                        mode: BreakMode::Rupture,
                        crack_at,
                        break_at,
                        impact_point: Some([0.2, -0.2]),
                        shard_count: *shard_count,
                        force: Some(*force),
                        seed: *seed,
                    };
                    let mut found = false;
                    if let Some(&idx) = bio_idx_map.get(target_key) {
                        bio_agents[idx].break_event = Some(be.clone());
                        found = true;
                    }
                    for node in &mut schematics {
                        if let SchematicNode::MembraneOrb {
                            id, break_event, ..
                        } = node
                        {
                            if id == target_key {
                                *break_event = Some(be.clone());
                                found = true;
                            }
                        }
                    }
                    if !found {
                        return Err(format!(
                            "lyse: unknown target '{}' (must be a bio agent or membrane_orb)",
                            target_key
                        ));
                    }
                    if let Some(style) = impact_style {
                        impact_frames.push(crate::schema::ImpactFrameEvent {
                            t: break_at,
                            style: *style,
                            frames: 2,
                            spot_color: spot_color.clone(),
                            alternating_polarity: true,
                            ca_decay_frames: 2,
                            center: spatial.entity_pos.get(target_key).copied(),
                            seed: seed.unwrap_or(1337),
                        });
                    }
                    // Bound antibodies/agents drift free slightly after target lysis.
                    let drift_end = snap_t((break_at + 1.2).min(t_end));
                    if drift_end - break_at >= 0.1 {
                        let target_pos = spatial
                            .entity_pos
                            .get(target_key)
                            .copied()
                            .unwrap_or([0.0, 0.0]);
                        let mut binders: Vec<String> = bound_to
                            .iter()
                            .filter(|(_, bt)| bt.as_str() == target_key)
                            .map(|(bid, _)| bid.clone())
                            .collect();
                        binders.sort();
                        for binder_id in binders {
                            if let Some(&b_idx) = bio_idx_map.get(&binder_id) {
                                let last_end = bio_agents[b_idx]
                                    .actions
                                    .last()
                                    .map(|a| a.time_window().1)
                                    .unwrap_or(0.0);
                                if last_end <= break_at + 1e-4 {
                                    let docked = spatial
                                        .entity_pos
                                        .get(&binder_id)
                                        .copied()
                                        .unwrap_or(bio_agents[b_idx].pos);
                                    let dv = Vec2::from_arr(docked).sub(Vec2::from_arr(target_pos));
                                    let away = if dv.len_sq() > 1e-4 {
                                        dv.norm()
                                    } else {
                                        Vec2::new(0.0, -1.0)
                                    };
                                    let drift_to = [
                                        docked[0] + away.x * 48.0,
                                        docked[1] + away.y * 48.0 - 18.0,
                                    ];
                                    bio_agents[b_idx].actions.push(BioAction::CrawlTo {
                                        t_start: break_at,
                                        t_end: drift_end,
                                        to: drift_to,
                                        wobble: 0.3,
                                    });
                                    spatial.entity_pos.insert(binder_id, drift_to);
                                }
                            }
                        }
                    }
                    record_waveform_spike(&mut schematics, break_at);
                }
                BeatVerb::FireImpulse { target, duration } => {
                    let target_key = id_key(target);
                    let fire_t = snap_t(t_start);
                    let mut found = false;
                    for node in &mut schematics {
                        if let SchematicNode::Neuron {
                            id,
                            impulse_times,
                            impulse_duration,
                            ..
                        } = node
                        {
                            if id == target_key {
                                impulse_times.push(fire_t);
                                impulse_times.sort_by(|a, b| a.total_cmp(b));
                                if let Some(d) = duration {
                                    *impulse_duration = *d;
                                }
                                found = true;
                            }
                        }
                    }
                    if !found {
                        return Err(format!("fire_impulse: unknown neuron '{}'", target_key));
                    }
                    record_waveform_spike(&mut schematics, fire_t);
                }
                BeatVerb::DockLigand {
                    target,
                    mode,
                    open_duration,
                } => {
                    let target_key = id_key(target);
                    let dock_t = snap_t(t_start + (t_end - t_start) * 0.35);
                    let mut found = false;
                    for node in &mut schematics {
                        if let SchematicNode::SynapseReceptor {
                            id,
                            mode: r_mode,
                            dock_at,
                            open_duration: r_open,
                            ..
                        } = node
                        {
                            if id == target_key {
                                *dock_at = Some(dock_t);
                                if let Some(m) = mode {
                                    *r_mode = *m;
                                }
                                if let Some(od) = open_duration {
                                    *r_open = *od;
                                }
                                found = true;
                            }
                        }
                    }
                    if !found {
                        return Err(format!(
                            "dock_ligand: unknown synapse_receptor '{}'",
                            target_key
                        ));
                    }
                    record_waveform_spike(&mut schematics, dock_t);
                }
                BeatVerb::UnzipDna { target, duration } => {
                    let target_key = id_key(target);
                    let mut found = false;
                    for node in &mut schematics {
                        if let SchematicNode::DnaHelix {
                            id,
                            unzip_at,
                            unzip_duration,
                            ..
                        } = node
                        {
                            if id == target_key {
                                *unzip_at = Some(t_start);
                                *unzip_duration =
                                    duration.unwrap_or((t_end - t_start).max(0.4));
                                found = true;
                            }
                        }
                    }
                    if !found {
                        return Err(format!("unzip_dna: unknown dna_helix '{}'", target_key));
                    }
                }
                BeatVerb::Show { target, fade } => {
                    let key = id_key(target);
                    let targets = find_all_target_metas(
                        &mut schematics,
                        &mut actors,
                        &mut bio_agents,
                        key,
                    );
                    if targets.is_empty() {
                        return Err(format!("show: unknown target '{}'", key));
                    }
                    let fade_s = (*fade).max(0.0);
                    for (meta, _) in targets {
                        if meta.t_in.is_none() {
                            meta.t_in = Some(t_start);
                            meta.fade_in = fade_s;
                        } else {
                            let target_op = meta.opacity.clamp(0.0, 1.0);
                            let end_fade = snap_t(t_start + fade_s);
                            if fade_s > 1e-4 {
                                meta.keyframes.opacity.upsert_key(Keyframe {
                                    t: t_start,
                                    value: 0.0,
                                    curve: CurveKind::EaseInOut,
                                });
                                meta.keyframes.opacity.upsert_key(Keyframe {
                                    t: end_fade,
                                    value: target_op,
                                    curve: CurveKind::Linear,
                                });
                            } else {
                                meta.keyframes.opacity.upsert_key(Keyframe {
                                    t: t_start,
                                    value: target_op,
                                    curve: CurveKind::Hold,
                                });
                            }
                        }
                    }
                }
                BeatVerb::Hide { target, fade } => {
                    let key = id_key(target);
                    let targets = find_all_target_metas(
                        &mut schematics,
                        &mut actors,
                        &mut bio_agents,
                        key,
                    );
                    if targets.is_empty() {
                        return Err(format!("hide: unknown target '{}'", key));
                    }
                    let fade_s = (*fade).max(0.0);
                    for (meta, _) in targets {
                        meta.fade_out = fade_s;
                        meta.t_out = Some(snap_t(t_start + fade_s));
                    }
                }
                BeatVerb::DrawOn {
                    target,
                    from,
                    to,
                    curve,
                    easing,
                } => {
                    let key = id_key(target);
                    let c = curve
                        .or_else(|| easing.map(Into::into))
                        .unwrap_or(CurveKind::EaseInOut);
                    let node = schematics
                        .iter_mut()
                        .find(|n| n.id() == key)
                        .ok_or_else(|| format!("draw_on: unknown target '{}'", key))?;
                    let SchematicNode::VectorPath { trim_end, .. } = node else {
                        return Err(format!("draw_on: target '{}' must be a vector_path", key));
                    };
                    let start_v = from
                        .unwrap_or_else(|| {
                            if trim_end.is_empty() {
                                0.0
                            } else {
                                trim_end.eval(t_start, 0.0)
                            }
                        })
                        .clamp(0.0, 1.0);
                    let end_v = (*to).clamp(0.0, 1.0);
                    trim_end.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                    trim_end.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                }
                BeatVerb::Morph {
                    target,
                    to_d,
                    from,
                    to,
                    curve,
                    easing,
                } => {
                    let key = id_key(target);
                    let c = curve
                        .or_else(|| easing.map(Into::into))
                        .unwrap_or(CurveKind::EaseInOut);
                    let node = schematics
                        .iter_mut()
                        .find(|n| n.id() == key)
                        .ok_or_else(|| format!("morph: unknown target '{}'", key))?;
                    let SchematicNode::VectorPath { morph_to, morph_t, .. } = node else {
                        return Err(format!("morph: target '{}' must be a vector_path", key));
                    };
                    *morph_to = Some(to_d.clone());
                    let start_v = from
                        .unwrap_or_else(|| morph_t.eval(t_start, 0.0))
                        .clamp(0.0, 1.0);
                    let end_v = (*to).clamp(0.0, 1.0);
                    morph_t.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                    morph_t.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                }
                BeatVerb::ImpactBurst {
                    id,
                    at,
                    style,
                    force,
                    count,
                    seed,
                    ground_y,
                    meta,
                } => {
                    let pos = spatial.resolve(at)?;
                    let bid = id
                        .as_deref()
                        .map(|s| id_key(s).to_string())
                        .unwrap_or_else(|| format!("impact_burst_{}", schematics.len()));
                    let mut m = meta.clone();
                    if m.t_in.is_none() {
                        m.t_in = Some(t_start);
                    }
                    schematics.push(SchematicNode::ImpactBurst {
                        id: bid,
                        at: pos,
                        t_trigger: t_start,
                        style: *style,
                        force: *force,
                        count: *count,
                        seed: *seed,
                        ground_y: *ground_y,
                        meta: m,
                    });
                    record_waveform_spike(&mut schematics, t_start);
                }
                BeatVerb::ImpactFrame {
                    style,
                    frames,
                    spot_color,
                    alternating_polarity,
                    ca_decay_frames,
                    center,
                    seed,
                } => {
                    let c_pt = match center {
                        Some(aref) => Some(spatial.resolve(aref)?),
                        None => None,
                    };
                    impact_frames.push(crate::schema::ImpactFrameEvent {
                        t: t_start,
                        style: *style,
                        frames: *frames,
                        spot_color: spot_color.clone(),
                        alternating_polarity: *alternating_polarity,
                        ca_decay_frames: *ca_decay_frames,
                        center: c_pt,
                        seed: *seed,
                    });
                    record_waveform_spike(&mut schematics, t_start);
                }
                BeatVerb::ShatterPanel { target, force } => {
                    let target_key = id_key(target);
                    let mut found = false;
                    for node in &mut schematics {
                        if let SchematicNode::Panel {
                            id,
                            shatter_at,
                            shatter_force,
                            ..
                        } = node
                        {
                            if id == target_key {
                                *shatter_at = Some(t_start);
                                if let Some(f) = force {
                                    *shatter_force = *f;
                                }
                                found = true;
                            }
                        }
                    }
                    if !found {
                        return Err(format!("shatter_panel: unknown panel '{}'", target_key));
                    }
                    record_waveform_spike(&mut schematics, t_start);
                }
                BeatVerb::PoseBone {
                    rig,
                    bone,
                    rot_deg,
                    pos,
                    scale,
                    curve,
                    easing,
                } => {
                    let rkey = id_key(rig);
                    let bkey = id_key(bone);
                    let c = curve
                        .or_else(|| easing.map(Into::into))
                        .unwrap_or(CurveKind::EaseInOut);
                    let mut found = false;
                    for node in &mut schematics {
                        if let SchematicNode::BoneRig { id, bones, .. } = node {
                            if id == rkey {
                                let b = bones
                                    .iter_mut()
                                    .find(|bn| bn.id == bkey)
                                    .ok_or_else(|| format!("pose_bone: unknown bone '{}' on rig '{}'", bkey, rkey))?;
                                if let Some(r) = rot_deg {
                                    let prev = b.rot_track.eval(t_start, b.rest_local_rot_deg);
                                    b.rot_track.upsert_key(Keyframe { t: t_start, value: prev, curve: c });
                                    b.rot_track.upsert_key(Keyframe { t: t_end, value: *r, curve: CurveKind::Linear });
                                }
                                if let Some(p) = pos {
                                    let prev = b.pos_track.eval(t_start, b.rest_local_pos);
                                    b.pos_track.upsert_key(Keyframe { t: t_start, value: prev, curve: c });
                                    b.pos_track.upsert_key(Keyframe { t: t_end, value: *p, curve: CurveKind::Linear });
                                }
                                if let Some(s) = scale {
                                    let prev = b.scale_track.eval(t_start, [1.0, 1.0]);
                                    b.scale_track.upsert_key(Keyframe { t: t_start, value: prev, curve: c });
                                    b.scale_track.upsert_key(Keyframe { t: t_end, value: *s, curve: CurveKind::Linear });
                                }
                                found = true;
                            }
                        }
                    }
                    if !found {
                        return Err(format!("pose_bone: unknown bone_rig '{}'", rkey));
                    }
                }
                BeatVerb::SwapAttachment {
                    rig,
                    attachment,
                    visible,
                } => {
                    let rkey = id_key(rig);
                    let akey = id_key(attachment);
                    let mut found = false;
                    for node in &mut schematics {
                        if let SchematicNode::BoneRig { id, attachments, .. } = node {
                            if id == rkey {
                                let att = attachments
                                    .iter_mut()
                                    .find(|a| a.id == akey)
                                    .ok_or_else(|| format!("swap_attachment: unknown attachment '{}' on rig '{}'", akey, rkey))?;
                                if att.visible_track.keys.is_empty() && t_start > 1e-4 {
                                    att.visible_track.upsert_key(Keyframe {
                                        t: 0.0,
                                        value: att.visible,
                                        curve: CurveKind::Hold,
                                    });
                                }
                                att.visible_track.upsert_key(Keyframe {
                                    t: t_start,
                                    value: if *visible { 1.0 } else { 0.0 },
                                    curve: CurveKind::Hold,
                                });
                                found = true;
                            }
                        }
                    }
                    if !found {
                        return Err(format!("swap_attachment: unknown bone_rig '{}'", rkey));
                    }
                }
                BeatVerb::IkTarget {
                    rig,
                    constraint,
                    to,
                    curve,
                    easing,
                } => {
                    let rkey = id_key(rig);
                    let ckey = id_key(constraint);
                    let dest = spatial.resolve(to)?;
                    let c = curve
                        .or_else(|| easing.map(Into::into))
                        .unwrap_or(CurveKind::EaseInOut);
                    let mut found = false;
                    for node in &mut schematics {
                        if let SchematicNode::BoneRig {
                            id,
                            at,
                            ik_constraints,
                            ..
                        } = node
                        {
                            if id == rkey {
                                let local_dest = [dest[0] - at[0], dest[1] - at[1]];
                                let ik = ik_constraints
                                    .iter_mut()
                                    .find(|k| k.id == ckey)
                                    .ok_or_else(|| format!("ik_target: unknown constraint '{}' on rig '{}'", ckey, rkey))?;
                                let prev = ik.target_track.eval(t_start, ik.target);
                                ik.target_track.upsert_key(Keyframe { t: t_start, value: prev, curve: c });
                                ik.target_track.upsert_key(Keyframe { t: t_end, value: local_dest, curve: CurveKind::Linear });
                                found = true;
                            }
                        }
                    }
                    if !found {
                        return Err(format!("ik_target: unknown bone_rig '{}'", rkey));
                    }
                }
                BeatVerb::Expression {
                    target,
                    eyes,
                    brows,
                    mouth,
                    eye_glint,
                } => {
                    let rkey = id_key(target);
                    let mut found = false;
                    for node in &mut schematics {
                        if let SchematicNode::BoneRig {
                            id,
                            bones,
                            face_rig,
                            ..
                        } = node
                        {
                            if id == rkey {
                                let fr = face_rig.get_or_insert_with(|| {
                                    let bone_id = bones
                                        .iter()
                                        .find(|b| b.id == "head")
                                        .or_else(|| bones.first())
                                        .map(|b| b.id.clone())
                                        .unwrap_or_else(|| "head".to_string());
                                    crate::schema::FaceRigSpec {
                                        bone_id,
                                        local_offset: [0.0, 0.0],
                                        scale: 1.0,
                                        auto_blink: true,
                                        lip_sync: true,
                                        default_eyes: crate::schema::EyeExpression::Open,
                                        default_brows: crate::schema::BrowExpression::Neutral,
                                        default_mouth: crate::schema::MouthViseme::Closed,
                                        eye_color: "#38BDF8".to_string(),
                                        glint_color: "#FF3B5C".to_string(),
                                        seed: 13,
                                        events: Vec::new(),
                                    }
                                });
                                fr.events.push(crate::schema::ExpressionEvent {
                                    t: t_start,
                                    eyes: *eyes,
                                    brows: *brows,
                                    mouth: *mouth,
                                    eye_glint: *eye_glint,
                                    glint_duration: (t_end - t_start).clamp(0.25, 0.8),
                                });
                                found = true;
                            }
                        }
                    }
                    if !found {
                        return Err(format!("expression: unknown bone_rig '{}'", rkey));
                    }
                }
                BeatVerb::Fade {
                    target,
                    to,
                    from,
                    curve,
                    easing,
                } => {
                    let key = id_key(target);
                    let (meta, _) =
                        find_target_meta_and_origin(&mut schematics, &mut actors, &mut bio_agents, key)
                            .ok_or_else(|| format!("fade: unknown target '{}'", key))?;
                    let c = curve
                        .or_else(|| easing.map(Into::into))
                        .unwrap_or(CurveKind::EaseInOut);
                    let start_val = from
                        .unwrap_or_else(|| meta.keyframes.opacity.eval(t_start, meta.opacity))
                        .clamp(0.0, 1.0);
                    let end_val = (*to).clamp(0.0, 1.0);
                    meta.keyframes.opacity.upsert_key(Keyframe {
                        t: t_start,
                        value: start_val,
                        curve: c,
                    });
                    meta.keyframes.opacity.upsert_key(Keyframe {
                        t: t_end,
                        value: end_val,
                        curve: CurveKind::Linear,
                    });
                }
                BeatVerb::Animate {
                    target,
                    prop,
                    to,
                    from,
                    curve,
                    easing,
                } => {
                    let key = id_key(target);
                    let c = curve
                        .or_else(|| easing.map(Into::into))
                        .unwrap_or(CurveKind::EaseInOut);
                    if key.eq_ignore_ascii_case("postfx") {
                        match prop {
                            AnimProp::BloomIntensity => {
                                let start_v = match from {
                                    Some(fv) => anim_value_to_scalar(fv, "postfx.bloom_intensity")?,
                                    None => postfx.effective_bloom_intensity(t_start),
                                }
                                .max(0.0);
                                let end_v = anim_value_to_scalar(to, "postfx.bloom_intensity")?.max(0.0);
                                postfx.bloom_intensity_track.upsert_key(Keyframe {
                                    t: t_start,
                                    value: start_v,
                                    curve: c,
                                });
                                postfx.bloom_intensity_track.upsert_key(Keyframe {
                                    t: t_end,
                                    value: end_v,
                                    curve: CurveKind::Linear,
                                });
                            }
                            AnimProp::ChromaticAberration => {
                                let start_v = match from {
                                    Some(fv) => anim_value_to_scalar(fv, "postfx.chromatic_aberration")?,
                                    None => postfx
                                        .chromatic_aberration_track
                                        .eval(t_start, postfx.chromatic_aberration),
                                }
                                .max(0.0);
                                let end_v = anim_value_to_scalar(to, "postfx.chromatic_aberration")?.max(0.0);
                                postfx.chromatic_aberration_track.upsert_key(Keyframe {
                                    t: t_start,
                                    value: start_v,
                                    curve: c,
                                });
                                postfx.chromatic_aberration_track.upsert_key(Keyframe {
                                    t: t_end,
                                    value: end_v,
                                    curve: CurveKind::Linear,
                                });
                            }
                            AnimProp::ZoomBlur => {
                                let start_v = match from {
                                    Some(fv) => anim_value_to_scalar(fv, "postfx.zoom_blur")?,
                                    None => postfx.zoom_blur_track.eval(t_start, postfx.zoom_blur),
                                }
                                .max(0.0);
                                let end_v = anim_value_to_scalar(to, "postfx.zoom_blur")?.max(0.0);
                                postfx.zoom_blur_track.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                                postfx.zoom_blur_track.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                            }
                            AnimProp::LensFlare => {
                                let start_v = match from {
                                    Some(fv) => anim_value_to_scalar(fv, "postfx.lens_flare")?,
                                    None => postfx.lens_flare_track.eval(t_start, postfx.lens_flare),
                                }
                                .max(0.0);
                                let end_v = anim_value_to_scalar(to, "postfx.lens_flare")?.max(0.0);
                                postfx.lens_flare_track.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                                postfx.lens_flare_track.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                            }
                            AnimProp::Vignette => {
                                let start_v = match from {
                                    Some(fv) => anim_value_to_scalar(fv, "postfx.vignette")?,
                                    None => postfx.vignette_track.eval(t_start, postfx.vignette),
                                }
                                .max(0.0);
                                let end_v = anim_value_to_scalar(to, "postfx.vignette")?.max(0.0);
                                postfx.vignette_track.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                                postfx.vignette_track.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                            }
                            AnimProp::FilmGrain => {
                                let start_v = match from {
                                    Some(fv) => anim_value_to_scalar(fv, "postfx.film_grain")?,
                                    None => postfx.film_grain_track.eval(t_start, postfx.film_grain),
                                }
                                .max(0.0);
                                let end_v = anim_value_to_scalar(to, "postfx.film_grain")?.max(0.0);
                                postfx.film_grain_track.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                                postfx.film_grain_track.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                            }
                            other => {
                                return Err(format!(
                                    "animate: property '{:?}' is not supported on postfx (use bloom_intensity, chromatic_aberration, zoom_blur, lens_flare, vignette, or film_grain)",
                                    other
                                ));
                            }
                        }
                    } else if key.eq_ignore_ascii_case("camera") {
                        match prop {
                            AnimProp::Pos => {
                                let center = spatial.named_anchors["center"];
                                let start_v = match from {
                                    Some(fv) => anim_value_to_pos(fv, &spatial, "camera.pos")?,
                                    None => camera_tracks.target.eval(t_start, center),
                                };
                                let end_v = anim_value_to_pos(to, &spatial, "camera.pos")?;
                                camera_tracks.target.upsert_key(Keyframe {
                                    t: t_start,
                                    value: start_v,
                                    curve: c,
                                });
                                camera_tracks.target.upsert_key(Keyframe {
                                    t: t_end,
                                    value: end_v,
                                    curve: CurveKind::Linear,
                                });
                            }
                            AnimProp::Zoom => {
                                let start_v = match from {
                                    Some(fv) => anim_value_to_scalar(fv, "camera.zoom")?,
                                    None => camera_tracks.zoom.eval(t_start, 1.0),
                                };
                                let end_v = anim_value_to_scalar(to, "camera.zoom")?;
                                camera_tracks.zoom.upsert_key(Keyframe {
                                    t: t_start,
                                    value: start_v,
                                    curve: c,
                                });
                                camera_tracks.zoom.upsert_key(Keyframe {
                                    t: t_end,
                                    value: end_v,
                                    curve: CurveKind::Linear,
                                });
                            }
                            AnimProp::Shake => {
                                let start_v = match from {
                                    Some(fv) => anim_value_to_scalar(fv, "camera.shake")?,
                                    None => camera_tracks.shake.eval(t_start, 0.0),
                                };
                                let end_v = anim_value_to_scalar(to, "camera.shake")?;
                                camera_tracks.shake.upsert_key(Keyframe {
                                    t: t_start,
                                    value: start_v,
                                    curve: c,
                                });
                                camera_tracks.shake.upsert_key(Keyframe {
                                    t: t_end,
                                    value: end_v,
                                    curve: CurveKind::Linear,
                                });
                            }
                            AnimProp::FovDeg => {
                                let start_v = match from {
                                    Some(fv) => anim_value_to_scalar(fv, "camera.fov_deg")?,
                                    None => camera_tracks.fov_deg.eval(t_start, 50.0),
                                };
                                let end_v = anim_value_to_scalar(to, "camera.fov_deg")?;
                                camera_tracks.fov_deg.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                                camera_tracks.fov_deg.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                            }
                            AnimProp::CamZ => {
                                let start_v = match from {
                                    Some(fv) => anim_value_to_scalar(fv, "camera.cam_z")?,
                                    None => camera_tracks.cam_z.eval(t_start, 0.0),
                                };
                                let end_v = anim_value_to_scalar(to, "camera.cam_z")?;
                                camera_tracks.cam_z.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                                camera_tracks.cam_z.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                            }
                            AnimProp::TiltDeg => {
                                let start_v = match from {
                                    Some(fv) => anim_value_to_scalar(fv, "camera.tilt_deg")?,
                                    None => camera_tracks.tilt_deg.eval(t_start, 0.0),
                                };
                                let end_v = anim_value_to_scalar(to, "camera.tilt_deg")?;
                                camera_tracks.tilt_deg.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                                camera_tracks.tilt_deg.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                            }
                            AnimProp::FocusZ => {
                                let start_v = match from {
                                    Some(fv) => anim_value_to_scalar(fv, "camera.focus_z")?,
                                    None => camera_tracks.focus_z.eval(t_start, 0.0),
                                };
                                let end_v = anim_value_to_scalar(to, "camera.focus_z")?;
                                camera_tracks.focus_z.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                                camera_tracks.focus_z.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                            }
                            AnimProp::Aperture => {
                                let start_v = match from {
                                    Some(fv) => anim_value_to_scalar(fv, "camera.aperture")?,
                                    None => camera_tracks.aperture.eval(t_start, 0.0),
                                };
                                let end_v = anim_value_to_scalar(to, "camera.aperture")?;
                                camera_tracks.aperture.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                                camera_tracks.aperture.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                            }
                            other => {
                                return Err(format!(
                                    "animate: property '{:?}' is not supported on camera (use pos, zoom, shake, fov_deg, cam_z, tilt_deg, focus_z, or aperture)",
                                    other
                                ));
                            }
                        }
                    } else if matches!(
                        *prop,
                        AnimProp::TrimStart | AnimProp::TrimEnd | AnimProp::MorphT
                    ) {
                        let node = schematics
                            .iter_mut()
                            .find(|n| n.id() == key)
                            .ok_or_else(|| format!("animate: unknown target '{}'", key))?;
                        let SchematicNode::VectorPath {
                            trim_start,
                            trim_end,
                            morph_t,
                            ..
                        } = node
                        else {
                            return Err(format!(
                                "animate: property '{:?}' is only supported on vector_path targets (got '{}')",
                                prop, key
                            ));
                        };
                        let c = curve
                            .or_else(|| easing.map(Into::into))
                            .unwrap_or(CurveKind::EaseInOut);
                        let (tr, def_v) = match prop {
                            AnimProp::TrimStart => (trim_start, 0.0),
                            AnimProp::TrimEnd => (trim_end, 1.0),
                            _ => (morph_t, 0.0),
                        };
                        let start_v = match from {
                            Some(fv) => anim_value_to_scalar(fv, key)?,
                            None => tr.eval(t_start, def_v),
                        }
                        .clamp(0.0, 1.0);
                        let end_v = anim_value_to_scalar(to, key)?.clamp(0.0, 1.0);
                        tr.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                        tr.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                    } else if *prop == AnimProp::Storminess {
                        let node = schematics
                            .iter_mut()
                            .find(|n| n.id() == key)
                            .ok_or_else(|| format!("animate: unknown target '{}'", key))?;
                        let SchematicNode::StormClouds {
                            storminess,
                            storminess_track,
                            ..
                        } = node
                        else {
                            return Err(format!(
                                "animate: property 'storminess' is only valid on storm_clouds target '{}'",
                                key
                            ));
                        };
                        let start_v = match from {
                            Some(fv) => anim_value_to_scalar(fv, key)?,
                            None => storminess_track.eval(t_start, *storminess),
                        }
                        .clamp(0.0, 1.0);
                        let end_v = anim_value_to_scalar(to, key)?.clamp(0.0, 1.0);
                        storminess_track.upsert_key(Keyframe {
                            t: t_start,
                            value: start_v,
                            curve: c,
                        });
                        storminess_track.upsert_key(Keyframe {
                            t: t_end,
                            value: end_v,
                            curve: CurveKind::Linear,
                        });
                    } else {
                        let targets = find_all_target_metas(
                            &mut schematics,
                            &mut actors,
                            &mut bio_agents,
                            key,
                        );
                        if targets.is_empty() {
                            return Err(format!("animate: unknown target '{}'", key));
                        }
                        let mut last_end_pos: Option<[f32; 2]> = None;
                        for (meta, origin) in targets {
                            match prop {
                                AnimProp::Pos => {
                                    let start_v = match from {
                                        Some(fv) => anim_value_to_pos(fv, &spatial, key)?,
                                        None => meta.keyframes.pos.eval(t_start, origin),
                                    };
                                    let end_v = anim_value_to_pos(to, &spatial, key)?;
                                    meta.keyframes.pos.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                                    meta.keyframes.pos.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                                    last_end_pos = Some(end_v);
                                }
                                AnimProp::Scale => {
                                    let start_v = match from {
                                        Some(fv) => anim_value_to_vec2(fv, &spatial, key)?,
                                        None => meta.keyframes.scale.eval(t_start, [1.0, 1.0]),
                                    };
                                    let end_v = anim_value_to_vec2(to, &spatial, key)?;
                                    meta.keyframes.scale.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                                    meta.keyframes.scale.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                                }
                                AnimProp::RotDeg => {
                                    let start_v = match from {
                                        Some(fv) => anim_value_to_scalar(fv, key)?,
                                        None => meta.keyframes.rot_deg.eval(t_start, 0.0),
                                    };
                                    let end_v = anim_value_to_scalar(to, key)?;
                                    meta.keyframes.rot_deg.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                                    meta.keyframes.rot_deg.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                                }
                                AnimProp::Opacity => {
                                    let start_v = match from {
                                        Some(fv) => anim_value_to_scalar(fv, key)?,
                                        None => meta.keyframes.opacity.eval(t_start, meta.opacity),
                                    }
                                    .clamp(0.0, 1.0);
                                    let end_v = anim_value_to_scalar(to, key)?.clamp(0.0, 1.0);
                                    meta.keyframes.opacity.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                                    meta.keyframes.opacity.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                                }
                                AnimProp::Emissive => {
                                    let start_v = match from {
                                        Some(fv) => anim_value_to_scalar(fv, key)?,
                                        None => meta.keyframes.emissive.eval(t_start, meta.emissive),
                                    }
                                    .max(0.0);
                                    let end_v = anim_value_to_scalar(to, key)?.max(0.0);
                                    meta.keyframes.emissive.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                                    meta.keyframes.emissive.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                                }
                                AnimProp::TintAmount => {
                                    let start_v = match from {
                                        Some(fv) => anim_value_to_scalar(fv, key)?,
                                        None => meta.keyframes.tint_amount.eval(t_start, 0.0),
                                    }
                                    .clamp(0.0, 1.0);
                                    let end_v = anim_value_to_scalar(to, key)?.clamp(0.0, 1.0);
                                    meta.keyframes.tint_amount.upsert_key(Keyframe { t: t_start, value: start_v, curve: c });
                                    meta.keyframes.tint_amount.upsert_key(Keyframe { t: t_end, value: end_v, curve: CurveKind::Linear });
                                }
                                other => {
                                    return Err(format!(
                                        "animate: property '{:?}' is only valid on target 'camera'",
                                        other
                                    ));
                                }
                            }
                        }
                        if let Some(ep) = last_end_pos {
                            spatial.entity_pos.insert(key.to_string(), ep);
                        }
                    }
                }
                }
                Ok(())
            })()
            .map_err(|e| {
                format!(
                    "Beat {} ('{}'), verb #{} `{}`: {}",
                    beat_idx + 1,
                    beat_label,
                    v_idx + 1,
                    vname,
                    e
                )
            })?;
        }

        // Camera directive
        if let Some(ref cam_dir) = beat.camera {
            let center = spatial.named_anchors["center"];
            let (target, zoom, shake, easing, curve, transition, follow_actor, fov_deg, cam_z, tilt_deg, focus_z, aperture, path, dolly_zoom) = (|| -> Result<([f32; 2], f32, f32, Easing, Option<CurveKind>, Option<f32>, Option<String>, f32, f32, f32, f32, f32, Option<Track<[f32; 3]>>, bool), String> {
                match cam_dir {
                    CameraDirective::Preset(s) => {
                        let raw = s.trim();
                        let lower = raw.to_ascii_lowercase();
                        let norm = lower.replace(['-', ' '], "_");
                        if norm == "wide" {
                            Ok((center, 0.90, 0.0, Easing::EaseInOut, None, Some(1.0), None, 0.0, 0.0, 0.0, 0.0, 0.0, None, false))
                        } else if norm == "push_in" {
                            Ok((center, 1.18, 0.0, Easing::EaseOut, None, Some(1.0), None, 0.0, 0.0, 0.0, 0.0, 0.0, None, false))
                        } else if norm == "impact_shake" {
                            Ok((center, 1.12, 16.0, Easing::EaseOut, None, Some(0.3), None, 0.0, 0.0, 0.0, 0.0, 0.0, None, false))
                        } else if norm == "dolly_zoom" {
                            Ok((center, 1.0, 0.0, Easing::EaseInOut, None, None, None, 50.0, -240.0, 0.0, 0.0, 0.0, None, true))
                        } else if let Some(inner) = lower
                            .strip_prefix("follow(")
                            .and_then(|r| r.strip_suffix(')'))
                            .or_else(|| lower.strip_prefix("follow:"))
                            .or_else(|| lower.strip_prefix("follow "))
                        {
                            let key = id_key(inner);
                            let tp = spatial.entity_pos.get(key).copied().ok_or_else(|| {
                                let mut entities: Vec<&str> =
                                    spatial.entity_pos.keys().map(String::as_str).collect();
                                entities.sort_unstable();
                                format!(
                                    "camera follow({}): unknown entity '{}'. Known: [{}]",
                                    key,
                                    key,
                                    entities.join(", ")
                                )
                            })?;
                            let zoom = 1.14;
                            if let Some(&a_idx) = actor_idx_map.get(key) {
                                let ft = physics::smart_follow_camera_target(
                                    Vec2::from_arr(tp),
                                    actors[a_idx].height,
                                    ground_y,
                                    spatial.h,
                                    zoom,
                                );
                                Ok((
                                    [ft.x, ft.y],
                                    zoom,
                                    0.0,
                                    Easing::EaseInOut,
                                    None,
                                    Some(0.55),
                                    Some(key.to_string()),
                                    0.0,
                                    0.0,
                                    0.0,
                                    0.0,
                                    0.0,
                                    None,
                                    false,
                                ))
                            } else {
                                Ok((tp, zoom, 0.0, Easing::EaseInOut, None, Some(1.0), None, 0.0, 0.0, 0.0, 0.0, 0.0, None, false))
                            }
                        } else {
                            Err(format!(
                                "Unknown camera preset '{}' (expected wide, push_in, impact_shake, dolly_zoom, or follow(@id))",
                                raw
                            ))
                        }
                    }
                    CameraDirective::Detailed {
                        mode,
                        target,
                        zoom,
                        shake,
                        easing,
                        curve,
                        transition,
                        fov_deg,
                        cam_z,
                        tilt_deg,
                        focus_z,
                        aperture,
                        path,
                        dolly_zoom,
                        from_y,
                        to_y,
                    } => {
                        let norm_mode = mode
                            .as_deref()
                            .map(|m| m.trim().to_ascii_lowercase().replace(['-', ' '], "_"));
                        if norm_mode.as_deref() == Some("webtoon_scroll")
                            || (from_y.is_some() && to_y.is_some())
                        {
                            let fy = from_y.unwrap_or(center[1]);
                            let ty = to_y.unwrap_or(center[1] + 900.0);
                            let sc_curve = curve.unwrap_or(CurveKind::EaseInOut);
                            let x = target
                                .as_ref()
                                .and_then(|a| spatial.resolve(a).ok())
                                .map(|p| p[0])
                                .unwrap_or(center[0]);
                            camera_tracks.target.upsert_key(Keyframe {
                                t: t_start,
                                value: [x, fy],
                                curve: sc_curve,
                            });
                            camera_tracks.target.upsert_key(Keyframe {
                                t: t_end,
                                value: [x, ty],
                                curve: CurveKind::Linear,
                            });
                        }
                        let (def_zoom, def_shake, def_tr, def_dz) = match norm_mode.as_deref() {
                            Some("wide") => (0.90, 0.0, Some(1.0), false),
                            Some("push_in") => (1.18, 0.0, Some(1.0), false),
                            Some("impact_shake") => (1.12, 16.0, Some(0.3), false),
                            Some("follow") => (1.14, 0.0, Some(0.55), false),
                            Some("dolly_zoom") => (1.0, 0.0, None, true),
                            _ => (1.0, 0.0, Some(1.0), false),
                        };
                        let z = zoom.unwrap_or(def_zoom);
                        let is_dz = dolly_zoom.unwrap_or(def_dz);
                        let (tp, follow_actor) = if norm_mode.as_deref() == Some("follow") {
                            if let Some(a) = target {
                                let raw_tp = spatial.resolve(a)?;
                                if let Some(key) = anchor_base_entity(a) {
                                    if let Some(&a_idx) = actor_idx_map.get(key) {
                                        let ft = physics::smart_follow_camera_target(
                                            Vec2::from_arr(raw_tp),
                                            actors[a_idx].height,
                                            ground_y,
                                            spatial.h,
                                            z,
                                        );
                                        ([ft.x, ft.y], Some(key.to_string()))
                                    } else {
                                        (raw_tp, None)
                                    }
                                } else {
                                    (raw_tp, None)
                                }
                            } else {
                                (center, None)
                            }
                        } else {
                            let tp = match target {
                                Some(a) => spatial.resolve(a)?,
                                None => center,
                            };
                            (tp, None)
                        };
                        let out_fov = fov_deg.unwrap_or(if is_dz { 50.0 } else { 0.0 });
                        let out_cz = cam_z.unwrap_or(if is_dz { -240.0 } else { 0.0 });
                        Ok((
                            tp,
                            z,
                            shake.unwrap_or(def_shake),
                            easing.unwrap_or(Easing::EaseInOut),
                            *curve,
                            transition.or(def_tr),
                            follow_actor,
                            out_fov,
                            out_cz,
                            tilt_deg.unwrap_or(0.0),
                            focus_z.unwrap_or(0.0),
                            aperture.unwrap_or(0.0),
                            path.clone(),
                            is_dz,
                        ))
                    }
                }
            })()
            .map_err(|e| {
                format!(
                    "Beat {} ('{}'), camera: {}",
                    beat_idx + 1,
                    beat_label,
                    e
                )
            })?;
            camera_beats.push(CameraBeat {
                t_start,
                t_end,
                target,
                zoom,
                shake,
                easing,
                curve,
                transition,
                follow_actor,
                fov_deg,
                cam_z,
                tilt_deg,
                focus_z,
                aperture,
                path,
                dolly_zoom,
            });
        }

        // Optional callout panel
        if let Some(ref co) = beat.callout {
            callout_counter += 1;
            let (pos, leader_to) = (|| -> Result<([f32; 2], Option<[f32; 2]>), String> {
                let p = spatial.resolve(&co.at)?;
                let lt = match &co.leader_to {
                    Some(aref) => Some(spatial.resolve(aref)?),
                    None => None,
                };
                Ok((p, lt))
            })()
            .map_err(|e| {
                format!(
                    "Beat {} ('{}'), callout: {}",
                    beat_idx + 1,
                    beat_label,
                    e
                )
            })?;
            let target_id = co.target_id.clone().map(|s| id_key(&s).to_string()).or_else(|| {
                co.leader_to
                    .as_ref()
                    .and_then(anchor_base_entity)
                    .filter(|k| {
                        spatial.entity_pos.contains_key(*k)
                            && !spatial.named_anchors.contains_key(&k.to_ascii_lowercase())
                    })
                    .map(str::to_string)
            });
            schematics.push(SchematicNode::CalloutBox {
                id: co
                    .id
                    .clone()
                    .unwrap_or_else(|| format!("dsl_callout_{}", callout_counter)),
                rect: [pos[0], pos[1], co.size[0], co.size[1]],
                title: co.title.clone(),
                lines: co.lines.clone(),
                leader_to,
                active_color: co.color,
                t_start: Some(t_start),
                t_end: Some(t_end),
                target_id,
                meta: LayerMeta::default(),
            });
        }

        // Optional top-banner caption box
        if let Some(ref cap) = beat.caption {
            callout_counter += 1;
            let banner = spatial.named_anchors["top_banner"];
            let bw = 560.0 * (spatial.w / 1920.0);
            let bh = 74.0 * (spatial.h / 1080.0);
            schematics.push(SchematicNode::CalloutBox {
                id: format!("dsl_caption_{}", callout_counter),
                rect: [banner[0] - bw * 0.5, banner[1] - bh * 0.5, bw, bh],
                title: beat.label.clone(),
                lines: vec![cap.clone()],
                leader_to: None,
                active_color: AccentColor::Cyan,
                t_start: Some(t_start),
                t_end: Some(t_end),
                target_id: None,
                meta: LayerMeta::default(),
            });
        }
    }

    // 4. Sort bio actions, extend continuous wrap flows to the next action / scene end, and warn on overlaps.
    for agent in &mut bio_agents {
        agent
            .actions
            .sort_by(|a, b| a.time_window().0.total_cmp(&b.time_window().0));
        let len = agent.actions.len();
        for i in 0..len {
            let next_start = if i + 1 < len {
                agent.actions[i + 1].time_window().0
            } else {
                total_duration
            };
            if let BioAction::FlowAlong {
                t_start,
                t_end,
                wrap: true,
                ..
            } = &mut agent.actions[i]
            {
                if next_start > *t_start {
                    *t_end = next_start;
                }
            }
        }
        for pair in agent.actions.windows(2) {
            let (_, prev_end) = pair[0].time_window();
            let (next_start, _) = pair[1].time_window();
            if prev_end > next_start + 1e-4 {
                eprintln!(
                    "Warning: bio agent '{}' has overlapping actions ({:.3}s > {:.3}s)",
                    agent.id, prev_end, next_start
                );
            }
        }
    }

    // Narrow-canvas (9:16 / 1:1) HUD anti-collision clamping and stacking
    if width <= 1200 {
        let wf = width as f32;
        let hf = height as f32;
        let margin_x = 52.0f32;
        let max_w = (wf - margin_x * 2.0).max(160.0);
        let mut wf_rects: Vec<[f32; 4]> = Vec::new();
        for node in &mut schematics {
            if let SchematicNode::Waveform { rect, .. } = node {
                rect[2] = rect[2].min(max_w);
                rect[0] = rect[0].clamp(margin_x, (wf - margin_x - rect[2]).max(margin_x));
                wf_rects.push(*rect);
            }
        }
        for node in &mut schematics {
            if let SchematicNode::CalloutBox { rect, .. } = node {
                rect[2] = rect[2].min(max_w);
                rect[0] = rect[0].clamp(margin_x, (wf - margin_x - rect[2]).max(margin_x));
                for wfr in &wf_rects {
                    let overlap_x = rect[0] < wfr[0] + wfr[2] + 12.0
                        && rect[0] + rect[2] > wfr[0] - 12.0;
                    let overlap_y = rect[1] < wfr[1] + wfr[3] + 8.0
                        && rect[1] + rect[3] > wfr[1] - 8.0;
                    if overlap_x && overlap_y {
                        let avail_left = wfr[0] - rect[0] - 18.0;
                        if rect[0] < wfr[0] && avail_left >= 280.0 {
                            rect[2] = rect[2].min(avail_left);
                        } else {
                            rect[1] = (wfr[1] + wfr[3] + 16.0).min((hf - rect[3] - 24.0).max(0.0));
                        }
                    }
                }
            }
        }
    }

    let scene = Scene {
        title: sheet.title.clone(),
        width,
        height,
        fps: sheet.fps,
        duration: total_duration,
        theme: sheet.theme,
        ground_y,
        parallax: sheet.parallax,
        depth_preset: sheet.depth_preset,
        camera: camera_beats,
        camera_tracks,
        schematics,
        actors,
        bio_agents,
        postfx,
        lighting,
        impact_frames,
        audio_bindings: sheet
            .audio_bindings
            .iter()
            .map(|b| {
                let mut c = b.clone();
                c.target = id_key(&c.target).to_string();
                c
            })
            .collect(),
        scenes: Vec::new(),
        base_dir: base_dir.map(Path::to_path_buf),
    };

    if let Err(errs) = scene.validate() {
        return Err(format!(
            "Compiled BeatSheet '{}' failed Scene::validate():\n  - {}",
            scene.title,
            errs.join("\n  - ")
        ));
    }

    Ok(scene)
}

static MEM_SVGS: std::sync::OnceLock<
    std::sync::RwLock<std::collections::HashMap<String, std::sync::Arc<String>>>,
> = std::sync::OnceLock::new();

/// Compiles a Beat-Sheet YAML string completely in memory (with optional pre-loaded SVG strings).
/// Returns `Ok(Scene)` or `Err((message, line, column))`.
pub fn compile_beatsheet_yaml_in_memory(
    raw: &str,
    svgs: &std::collections::HashMap<String, std::sync::Arc<String>>,
) -> Result<Scene, (String, Option<usize>, Option<usize>)> {
    let lock = MEM_SVGS.get_or_init(|| std::sync::RwLock::new(std::collections::HashMap::new()));
    if let Ok(mut g) = lock.write() {
        g.clear();
        for (k, v) in svgs {
            g.insert(k.clone(), std::sync::Arc::clone(v));
        }
    }
    let sheet: BeatSheet = serde_yaml::from_str(raw).map_err(|e| {
        let loc = e.location();
        (e.to_string(), loc.as_ref().map(|l| l.line()), loc.as_ref().map(|l| l.column()))
    })?;
    let res = compile_beatsheet_with_base_dir(&sheet, None)
        .map_err(|msg| (msg, None, None));
    if let Ok(mut g) = lock.write() {
        g.clear();
    }
    res
}

/// Compiles a Beat-Sheet YAML string into a validated `Scene` without touching the filesystem.
pub fn compile_beatsheet_yaml_str(raw: &str) -> Result<Scene, String> {
    compile_beatsheet_yaml_in_memory(raw, &std::collections::HashMap::new()).map_err(|(m, _, _)| m)
}

/// Parses a `.yaml`/`.yml` or `.json` BeatSheet file and compiles it into a validated `Scene`.
pub fn load_beatsheet(path: &Path) -> Result<Scene, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read '{}': {}", path.display(), e))?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let sheet: BeatSheet = if ext == "yaml" || ext == "yml" {
        serde_yaml::from_str(&raw)
            .map_err(|e| format!("YAML BeatSheet parse error in '{}': {}", path.display(), e))?
    } else {
        serde_json::from_str(&raw)
            .map_err(|e| format!("JSON BeatSheet parse error in '{}': {}", path.display(), e))?
    };
    let base_dir = path.parent().filter(|p| !p.as_os_str().is_empty());
    compile_beatsheet_with_base_dir(&sheet, base_dir)
}

/// Auto-detects raw `Scene` JSON vs BeatSheet YAML/JSON and returns a strictly validated `Scene`.
pub fn load_scene_or_beatsheet(path: &Path) -> Result<Scene, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "yaml" || ext == "yml" {
        return load_beatsheet(path);
    }

    let base_dir = path.parent().filter(|p| !p.as_os_str().is_empty());
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read '{}': {}", path.display(), e))?;
    let val: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| format!("JSON parse error in '{}': {}", path.display(), e))?;
    let is_dsl_scenes = val
        .get("scenes")
        .and_then(|s| s.as_array())
        .map(|arr| {
            arr.iter()
                .any(|item| item.get("beats").is_some() || item.get("environment").is_some())
        })
        .unwrap_or(false);
    if val.get("beats").is_some() || is_dsl_scenes {
        let sheet: BeatSheet = serde_json::from_value(val)
            .map_err(|e| format!("JSON BeatSheet parse error in '{}': {}", path.display(), e))?;
        return compile_beatsheet_with_base_dir(&sheet, base_dir);
    }

    let mut scene: Scene = serde_json::from_value(val)
        .map_err(|e| format!("Scene JSON parse error in '{}': {}", path.display(), e))?;
    scene.base_dir = base_dir.map(Path::to_path_buf);
    if let Err(errs) = scene.validate() {
        return Err(format!("Validation failed:\n  - {}", errs.join("\n  - ")));
    }
    Ok(scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_anime_clash_dsl_with_anchors_and_shatter() {
        let yaml = r#"
title: "DSL Anime Clash Test"
theme: tinted_engraving
environment:
  - kind: glass_bottle
    id: vial
    at: ground_center + [0, -90]
    width: 72
    height: 120
    active_color: cyan
  - kind: waveform
    id: wave
    at: hud_top_right
    size: [340, 100]
    label: "ENERGY"
beats:
  - label: "OPENING"
    duration: 1.0
    camera: wide
    verbs:
      - verb: enter
        actor: hero
        at: ground_left
        to: ground_center + [-220, 0]
        style: stylized_ink
        headgear: hood
        accent: crimson
      - verb: enter
        actor: rival
        at: ground_right
        to: ground_center + [220, 0]
        facing: -1.0
        style: stylized_ink
        headgear: helm
        accent: cyan
  - label: "CLASH"
    duration: 1.2
    camera: impact_shake
    verbs:
      - verb: clash
        a: hero
        b: rival
        at: ground_center
      - verb: shatter_prop
        target: vial
        crack_lead: 0.25
        force: 1.3
  - label: "FINISH"
    duration: 1.0
    camera: "follow(@hero)"
    verbs:
      - verb: block
        actor: hero
        target: "@rival"
      - verb: knockback
        actor: rival
        to: ground_right
"#;
        let sheet: BeatSheet = serde_yaml::from_str(yaml).expect("valid anime DSL YAML");
        let scene = compile_beatsheet(&sheet).expect("compiled anime scene must validate");
        assert_eq!(scene.actors.len(), 2);
        assert!((scene.duration - 3.2).abs() < 1e-4);
        assert_eq!(scene.camera.len(), 3);
        assert!(scene.schematics.iter().any(|n| matches!(
            n,
            SchematicNode::GlassBottle {
                break_event: Some(_),
                ..
            }
        )));
        assert!(scene
            .schematics
            .iter()
            .any(|n| matches!(n, SchematicNode::Waveform { spike_at: Some(_), .. })));
    }

    #[test]
    fn compiles_bio_explainer_dsl_with_all_bio_verbs() {
        let yaml = r#"
title: "DSL Bio Explainer Test"
theme: kurzgesagt_vector
environment:
  - kind: vessel
    id: main_vessel
    radius: 90
    flow_speed: 140
  - kind: tissue_layer
    id: epi
    at: tissue_bottom
    breach_x: 960
    breach_width: 240
  - kind: cutaway_lens
    id: scope
    at: center + [0, -20]
    radius: 260
    label: "400x"
beats:
  - label: "SPAWN"
    duration: 1.0
    verbs:
      - verb: spawn_bio
        id: rbc1
        kind: rbc
        at: vessel_left
        radius: 28
      - verb: spawn_bio
        id: b1
        kind: bacterium
        at: breach_site
        radius: 42
      - verb: spawn_bio
        id: n1
        kind: neutrophil
        at: lens_left
        radius: 44
        expressive: true
      - verb: spawn_bio
        id: m1
        kind: macrophage
        at: lens_right
        radius: 50
      - verb: spawn_bio
        id: ab1
        kind: antibody
        at: lens_center + [0, -90]
        radius: 24
  - label: "RESPONSE"
    duration: 1.5
    callout:
      at: hud_top_left
      title: "IMMUNE ALERT"
      lines: ["Neutrophil engaging pathogen"]
      leader_to: "@b1"
    verbs:
      - verb: flow_vessel
        agent: rbc1
        spin_deg_s: 45
      - verb: crawl_to
        agent: n1
        to: "@b1 + [-90, 0]"
      - verb: bind
        agent: ab1
        target: "@b1"
      - verb: degranulate
        agent: n1
        target: "@b1"
        count: 14
  - label: "CLEARANCE"
    duration: 1.5
    verbs:
      - verb: engulf
        agent: m1
        target: "@b1"
      - verb: divide
        agent: n1
        split_offset: [60, -20]
      - verb: lyse
        target: b1
        crack_lead: 0.2
        force: 1.2
"#;
        let sheet: BeatSheet = serde_yaml::from_str(yaml).expect("valid bio DSL YAML");
        let scene = compile_beatsheet(&sheet).expect("compiled bio scene must validate");
        assert_eq!(scene.bio_agents.len(), 5);
        assert!((scene.duration - 4.0).abs() < 1e-4);
        assert!(scene
            .bio_agents
            .iter()
            .any(|b| b.id == "b1" && b.break_event.is_some()));
    }

    #[test]
    fn rejects_invalid_anchor_and_unknown_prop() {
        let bad_anchor = r#"
title: "Bad Anchor"
beats:
  - duration: 1.0
    verbs:
      - verb: enter
        actor: hero
        at: "@ghost"
"#;
        let sheet: BeatSheet = serde_yaml::from_str(bad_anchor).unwrap();
        assert!(compile_beatsheet(&sheet).is_err());

        let bad_prop = r#"
title: "Bad Prop"
beats:
  - duration: 1.0
    verbs:
      - verb: shatter_prop
        target: nonexistent_bottle
"#;
        let sheet: BeatSheet = serde_yaml::from_str(bad_prop).unwrap();
        assert!(compile_beatsheet(&sheet).is_err());
    }

    #[test]
    fn flow_vessel_is_continuous_and_absorbed() {
        let yaml = r#"
title: "Continuous Flow Test"
environment:
  - kind: vessel
    id: v1
    points: [[-80, 200], [2000, 200]]
    radius: 80
    flow_speed: 180
cast:
  - type: bio
    id: rbc1
    kind: rbc
    at: [300, 200]
    radius: 26
beats:
  - label: "B1"
    duration: 1.5
    verbs:
      - verb: flow_vessel
        agent: rbc1
  - label: "B2"
    duration: 1.5
    verbs: []
  - label: "B3"
    duration: 2.0
    verbs:
      - verb: flow_vessel
        agent: rbc1
"#;
        let sheet: BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = compile_beatsheet(&sheet).expect("valid continuous flow");
        let rbc = scene.bio_agents.iter().find(|b| b.id == "rbc1").unwrap();
        assert_eq!(rbc.actions.len(), 1, "repeated flow_vessel must be absorbed");
        match &rbc.actions[0] {
            BioAction::FlowAlong {
                t_start,
                t_end,
                wrap,
                start_s,
                speed,
                ..
            } => {
                assert!(*wrap);
                assert!((*t_start - 0.0).abs() < 1e-4);
                assert!((*t_end - 5.0).abs() < 1e-4);
                assert!(start_s.unwrap() > 300.0);
                assert!(speed.unwrap() > 100.0);
            }
            _ => panic!("expected FlowAlong"),
        }
    }

    #[test]
    fn antibody_drifts_after_lysis() {
        let yaml = r#"
title: "Antibody Drift"
cast:
  - type: bio
    id: bac
    kind: bacterium
    at: [960, 540]
    radius: 40
  - type: bio
    id: ab
    kind: antibody
    at: [900, 420]
    radius: 22
beats:
  - label: "BIND"
    duration: 1.2
    verbs:
      - verb: bind
        agent: ab
        target: "@bac"
  - label: "LYSE"
    duration: 1.8
    verbs:
      - verb: lyse
        target: bac
        crack_lead: 0.3
"#;
        let sheet: BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = compile_beatsheet(&sheet).expect("valid drift scene");
        let bac = scene.bio_agents.iter().find(|b| b.id == "bac").unwrap();
        let break_at = bac.break_event.as_ref().unwrap().break_at;
        let ab = scene.bio_agents.iter().find(|b| b.id == "ab").unwrap();
        assert_eq!(ab.actions.len(), 2, "expected Bind + trailing drift CrawlTo");
        match &ab.actions[1] {
            BioAction::CrawlTo { t_start, .. } => {
                assert!((*t_start - break_at).abs() < 1e-3);
            }
            _ => panic!("expected trailing CrawlTo drift after lysis"),
        }
    }

    #[test]
    fn aliases_and_at_prefix_tolerated() {
        let yaml = r#"
title: "LLM Aliases"
environment:
  - kind: vessel
    id: v1
    color: crimson
cast:
  - type: bio
    id: rbc1
    kind: rbc
    at: vessel_left
    radius: 25
  - type: bio
    id: b1
    kind: bacterium
    at: center
    radius: 36
beats:
  - label: "TEST"
    duration: 2.0
    camera: "push-in"
    callout:
      at: hud_top_left
      title: "TEST"
      active_color: amber
      leader_to: "b1 + [10, 0]"
    verbs:
      - verb: flow_along
        agent: "@rbc1"
"#;
        let sheet: BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = compile_beatsheet(&sheet).expect("aliases & @ prefix must compile");
        assert_eq!(scene.bio_agents.len(), 2);
        assert_eq!(scene.camera.len(), 1);
        assert!((scene.camera[0].zoom - 1.18).abs() < 1e-4);
    }

    #[test]
    fn error_mentions_beat_and_label() {
        let yaml = r#"
title: "Error Context"
beats:
  - label: "INTRO"
    duration: 1.0
    verbs: []
  - label: "ENGAGE"
    duration: 1.0
    verbs:
      - verb: crawl_to
        agent: missing_cell
        to: center
"#;
        let sheet: BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let err = compile_beatsheet(&sheet).expect_err("must fail for missing_cell");
        assert!(err.contains("Beat 2"), "error missing Beat 2: {}", err);
        assert!(err.contains("ENGAGE"), "error missing ENGAGE: {}", err);
    }

    #[test]
    fn camera_has_no_snaps() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let path = root
            .join("showcase")
            .join("part_7_demo")
            .join("dsl_bio_explainer.yaml");
        let scene = load_scene_or_beatsheet(&path).expect("part 7 bio yaml compiles");
        let total_f = (scene.duration * 30.0).ceil() as u32;
        let mut prev = crate::physics::evaluate_camera(&scene, 0.0, 0, false);
        for f in 1..total_f {
            let t = f as f32 / 30.0;
            let cur = crate::physics::evaluate_camera(&scene, t, f, false);
            let dz = (cur.zoom - prev.zoom).abs();
            let dt = cur.target.sub(prev.target).len();
            assert!(dz < 0.03, "camera zoom snap dz={} at f={} (t={})", dz, f, t);
            assert!(dt < 40.0, "camera target snap dt={} at f={} (t={})", dt, f, t);
            prev = cur;
        }
    }

    #[test]
    fn aspect_presets_resolve_dimensions_and_exact_1080p_anchors() {
        // Exact v1.0.0 1080p anchor equivalence
        let ctx1080 = SpatialContext::new(1920, 1080, 840.0);
        assert_eq!(ctx1080.named_anchors["center"], [960.0, 540.0]);
        assert_eq!(ctx1080.named_anchors["hud_top_left"], [90.0, 80.0]);
        assert_eq!(ctx1080.named_anchors["hud_top_right"], [1450.0, 80.0]);
        assert_eq!(ctx1080.named_anchors["hud_bottom_right"], [1450.0, 740.0]);
        assert_eq!(ctx1080.named_anchors["top_banner"], [960.0, 120.0]);
        assert_eq!(ctx1080.named_anchors["ground_center"], [960.0, 840.0]);

        // Shorts 9:16 preset
        let shorts_yaml = r#"
title: "Shorts Layout"
aspect: "9:16"
environment:
  - kind: waveform
    id: wf
    at: hud_top_right
    size: [360, 108]
beats:
  - label: "HOOK"
    duration: 2.0
    callout:
      at: hud_top_left
      title: "TEST"
      lines: ["Line 1"]
      size: [560, 120]
    verbs: []
"#;
        let ss: BeatSheet = serde_yaml::from_str(shorts_yaml).unwrap();
        let sc = compile_beatsheet(&ss).unwrap();
        assert_eq!((sc.width, sc.height), (1080, 1920));
        assert!((sc.ground_y - 1380.0).abs() < 1e-3);
        let wf_r = sc
            .schematics
            .iter()
            .find_map(|n| match n {
                SchematicNode::Waveform { rect, .. } => Some(*rect),
                _ => None,
            })
            .unwrap();
        let co_r = sc
            .schematics
            .iter()
            .find_map(|n| match n {
                SchematicNode::CalloutBox { rect, .. } => Some(*rect),
                _ => None,
            })
            .unwrap();
        assert!(wf_r[0] >= 52.0 && wf_r[0] + wf_r[2] <= 1028.0);
        assert!(co_r[0] >= 52.0 && co_r[0] + co_r[2] <= 1028.0);
        let overlaps = co_r[0] < wf_r[0] + wf_r[2]
            && co_r[0] + co_r[2] > wf_r[0]
            && co_r[1] < wf_r[1] + wf_r[3]
            && co_r[1] + co_r[3] > wf_r[1];
        assert!(!overlaps, "narrow HUD callout {:?} overlapped waveform {:?}", co_r, wf_r);

        // Square 1:1 preset alias
        let sq_yaml = r#"
title: "Square Layout"
aspect: square
beats:
  - duration: 1.5
    verbs: []
"#;
        let sqs: BeatSheet = serde_yaml::from_str(sq_yaml).unwrap();
        let sq = compile_beatsheet(&sqs).unwrap();
        assert_eq!((sq.width, sq.height), (1080, 1080));
        assert!((sq.ground_y - 840.0).abs() < 1e-3);
    }

    #[test]
    fn compiles_neuro_pharma_genetics_verbs() {
        let yaml = r#"
title: "Neuro Kit Compile"
aspect: shorts
environment:
  - kind: waveform
    id: wf
    at: hud_top_right
    size: [360, 104]
  - kind: neuron
    id: n1
    soma: [200, 620]
    axon_end: [880, 620]
    radius: 44
    myelin_segments: 5
  - kind: synapse_receptor
    id: r1
    at: [540, 960]
    width: 240
    mode: agonist
  - kind: dna_helix
    id: d1
    from: [220, 1260]
    to: [860, 1260]
    turns: 4.0
beats:
  - label: "FIRE"
    duration: 1.2
    verbs:
      - verb: fire_impulse
        target: n1
        duration: 0.7
  - label: "DOCK"
    duration: 1.4
    verbs:
      - verb: dock_ligand
        target: r1
        mode: antagonist
        open_duration: 1.0
  - label: "UNZIP"
    duration: 1.5
    verbs:
      - verb: unzip_dna
        target: d1
        duration: 1.3
"#;
        let sheet: BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = compile_beatsheet(&sheet).unwrap();
        assert_eq!(scene.resolved_depth_preset(scene.theme), DepthPreset::Microscopic);
        assert!(scene.schematics.iter().any(|n| matches!(
            n,
            SchematicNode::Neuron { impulse_times, .. } if impulse_times.len() == 1
        )));
        assert!(scene.schematics.iter().any(|n| matches!(
            n,
            SchematicNode::SynapseReceptor {
                mode: ReceptorMode::Antagonist,
                dock_at: Some(_),
                ..
            }
        )));
        assert!(scene.schematics.iter().any(|n| matches!(
            n,
            SchematicNode::DnaHelix { unzip_at: Some(_), .. }
        )));
        assert!(scene.schematics.iter().any(|n| matches!(
            n,
            SchematicNode::Waveform { spikes, .. } if spikes.len() >= 2
        )));
    }

    #[test]
    fn compiles_show_hide_fade_and_animate_verbs_with_curves() {
        let yaml = r#"
title: "Keyframe Verbs Test"
version: 2
theme: kurzgesagt_vector
environment:
  - kind: membrane_orb
    id: sun
    at: [540, 540]
    radius: 80
    z_index: 5
    blend_mode: screen
    emissive: 0.8
    keyframes:
      pos:
        - { t: 0.0, value: [300, 540], curve: hold }
        - { t: 1.0, value: [700, 540], curve: linear }
beats:
  - label: "REVEAL"
    duration: 1.5
    verbs:
      - { verb: show, target: sun, fade: 0.25 }
      - { verb: animate, target: sun, prop: scale, from: [0.2, 0.2], to: [1.0, 1.0], curve: overshoot }
      - { verb: animate, target: sun, prop: rot_deg, from: -12, to: 0, curve: { spring: { stiffness: 220, damping: 14 } } }
      - { verb: animate, target: camera, prop: zoom, from: 1.0, to: 1.15, curve: { cubic_bezier: { x1: 0.25, y1: 0.1, x2: 0.25, y2: 1.0 } } }
  - label: "EXIT"
    duration: 1.0
    verbs:
      - { verb: fade, target: sun, to: 0.3, curve: ease_in_out }
      - { verb: hide, target: sun, fade: 0.4 }
"#;
        let sheet: BeatSheet = serde_yaml::from_str(yaml).expect("valid v2 yaml");
        let scene = compile_beatsheet(&sheet).expect("compiled v2 scene");
        let sun = scene.schematics.iter().find(|n| n.id() == "sun").unwrap();
        let meta = sun.meta();
        assert_eq!(meta.z_index, 5);
        assert_eq!(meta.blend_mode, crate::schema::BlendMode2D::Screen);
        assert_eq!(meta.t_in, Some(0.0));
        assert_eq!(meta.t_out, Some(1.9));
        assert_eq!(meta.keyframes.pos.keys.len(), 2);
        assert_eq!(meta.keyframes.scale.keys.len(), 2);
        assert_eq!(meta.keyframes.rot_deg.keys.len(), 2);
        assert_eq!(meta.keyframes.opacity.keys.len(), 2);
        assert_eq!(scene.camera_tracks.zoom.keys.len(), 2);
        assert!((sun.meta().effective_alpha(0.0) - 0.0).abs() < 1e-4);
        assert!(sun.meta().effective_alpha(0.5) > 0.9);
        assert_eq!(sun.meta().effective_alpha(2.0), 0.0);
    }

    #[test]
    fn spawn_bio_v2_version_defaults_t_in_while_v1_preserves_compat() {
        let base_body = r#"
beats:
  - label: "WAIT"
    duration: 1.0
    verbs: []
  - label: "SPAWN"
    duration: 1.0
    verbs:
      - { verb: spawn_bio, id: b1, kind: bacterium, at: [500, 500], radius: 30 }
"#;
        let v1_sheet: BeatSheet =
            serde_yaml::from_str(&format!("title: \"V1\"\n{}", base_body)).unwrap();
        let v1_scene = compile_beatsheet(&v1_sheet).unwrap();
        assert_eq!(v1_scene.bio_agents[0].meta.t_in, None);

        let v2_sheet: BeatSheet =
            serde_yaml::from_str(&format!("title: \"V2\"\nversion: 2\n{}", base_body)).unwrap();
        let v2_scene = compile_beatsheet(&v2_sheet).unwrap();
        assert_eq!(v2_scene.bio_agents[0].meta.t_in, Some(1.0));
    }

    #[test]
    fn multi_scene_compiles_themes_and_validates_transitions() {
        let yaml = r##"
title: "Multi-Scene Cuts"
aspect: landscape
theme: kurzgesagt_vector
scenes:
  - id: intro
    duration: 2.0
    theme: kurzgesagt_vector
    environment:
      - { kind: membrane_orb, id: orb, at: [500, 500], radius: 90, color: cyan }
    beats:
      - { label: "HOLD", duration: 2.0, verbs: [] }
  - id: slash_cut
    duration: 2.0
    theme: tinted_engraving
    transition_in: { kind: diagonal_slash_wipe, duration: 0.4, angle_deg: -28, edge_color: "#38E8FF" }
    environment:
      - { kind: chamber, id: ch, at: [960, 560], width: 280, height: 180, color: crimson }
    beats:
      - { label: "HOLD", duration: 2.0, verbs: [] }
  - id: bp_cut
    duration: 2.0
    theme: blueprint
    transition_in: { kind: whip_pan, duration: 0.35, dir: [1.0, 0.0] }
    environment:
      - { kind: dna_helix, id: d1, from: [460, 540], to: [1460, 540], color: cyan }
    beats:
      - { label: "HOLD", duration: 2.0, verbs: [] }
"##;
        let sheet: BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = compile_beatsheet(&sheet).unwrap();
        assert_eq!(scene.scenes.len(), 3);
        assert!((scene.duration - 6.0).abs() < 1e-3);
        assert_eq!(scene.scenes[0].theme, Some(Theme::KurzgesagtVector));
        assert_eq!(scene.scenes[1].theme, Some(Theme::TintedEngraving));
        assert_eq!(scene.scenes[2].theme, Some(Theme::Blueprint));
        assert!((scene.scenes[1].t_start - 2.0).abs() < 1e-3);
        assert!((scene.scenes[2].t_start - 4.0).abs() < 1e-3);

        // Reject duplicate shot IDs
        let mut dup = scene.clone();
        dup.scenes[1].id = "intro".to_string();
        assert!(dup.validate().is_err());

        // Reject overlapping shots
        let mut overlap = scene.clone();
        overlap.scenes[1].t_start = 1.0;
        assert!(overlap.validate().is_err());
    }

    #[test]
    fn vector_path_dsl_compiles_gradients_and_validates_clip_to() {
        let yaml = r##"
title: "Vector Path DSL"
aspect: square
theme: kurzgesagt_vector
environment:
  - kind: vector_path
    id: wing_l
    at: [540, 540]
    scale: 1.2
    d: "M 0 0 C -180 -220 -380 -120 -260 40 C -320 140 -140 240 0 40 Z"
    fill:
      linear_gradient:
        from: [-300, -180]
        to: [0, 200]
        stops: [[0.0, "#38E8FF"], [0.5, "#6366F1"], [1.0, "#FF3B7F"]]
    stroke: { color: "#FFFFFF", width: 4 }
  - kind: vector_path
    id: sheen
    at: [540, 540]
    clip_to: wing_l
    d: "M -360 -20 L 0 -160 L 0 -90 L -360 50 Z"
    fill: "#FFFFFF"
    opacity: 0.35
beats:
  - { label: "HOLD", duration: 1.0, verbs: [] }
"##;
        let sheet: BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = compile_beatsheet(&sheet).unwrap();
        assert_eq!(scene.schematics.len(), 2);

        let mut bad_clip = scene.clone();
        if let SchematicNode::VectorPath { clip_to, .. } = &mut bad_clip.schematics[1] {
            *clip_to = Some("missing_path".to_string());
        }
        assert!(bad_clip.validate().is_err());
    }

    #[test]
    fn speech_bubble_dsl_defers_actor_tail_and_validates() {
        let yaml = r##"
title: "Speech Bubble DSL"
aspect: shorts
theme: tinted_engraving
environment:
  - kind: speech_bubble
    id: b1
    variant: shout_spiky
    at: [420, 620]
    text: "RUN! NOW!"
    tail_to: "@kuro + [0, -10]"
    t_in: 0.2
    t_out: 2.0
cast:
  - type: actor
    id: kuro
    at: [540, 1380]
    height: 280
beats:
  - { label: "HOLD", duration: 2.0, verbs: [] }
"##;
        let sheet: BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let scene = compile_beatsheet(&sheet).unwrap();
        match &scene.schematics[0] {
            SchematicNode::SpeechBubble {
                tail_target_id,
                tail_offset,
                tail_to,
                ..
            } => {
                assert_eq!(tail_target_id.as_deref(), Some("kuro"));
                assert_eq!(*tail_offset, Some([0.0, -10.0]));
                assert!(tail_to.is_some());
            }
            _ => panic!("expected speech_bubble"),
        }
    }
}
