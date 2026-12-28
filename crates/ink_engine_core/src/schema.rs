use crate::timeline::{CurveKind, Track, TransformTrack};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode2D {
    #[default]
    Normal,
    Add,
    Screen,
    Multiply,
    Overlay,
    SoftLight,
    Darken,
    Lighten,
}

impl BlendMode2D {
    #[inline]
    pub fn is_normal(&self) -> bool {
        *self == BlendMode2D::Normal
    }

    #[inline]
    pub fn to_skia(self) -> tiny_skia::BlendMode {
        match self {
            BlendMode2D::Normal => tiny_skia::BlendMode::SourceOver,
            BlendMode2D::Add => tiny_skia::BlendMode::Plus,
            BlendMode2D::Screen => tiny_skia::BlendMode::Screen,
            BlendMode2D::Multiply => tiny_skia::BlendMode::Multiply,
            BlendMode2D::Overlay => tiny_skia::BlendMode::Overlay,
            BlendMode2D::SoftLight => tiny_skia::BlendMode::SoftLight,
            BlendMode2D::Darken => tiny_skia::BlendMode::Darken,
            BlendMode2D::Lighten => tiny_skia::BlendMode::Lighten,
        }
    }
}

fn default_one() -> f32 {
    1.0
}
fn is_zero_f32(v: &f32) -> bool {
    *v == 0.0
}
fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}
fn is_one_f32(v: &f32) -> bool {
    (*v - 1.0).abs() < 1e-6
}

/// Shared layer lifecycle, stacking order, blend mode, emissive intensity, and keyframe tracks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t_in: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t_out: Option<f32>,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub fade_in: f32,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub fade_out: f32,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub z_index: i32,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub z: f32,
    #[serde(default = "default_one", skip_serializing_if = "is_one_f32")]
    pub opacity: f32,
    #[serde(default, skip_serializing_if = "BlendMode2D::is_normal")]
    pub blend_mode: BlendMode2D,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub emissive: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stepped_fps: Option<f32>,
    #[serde(default, skip_serializing_if = "TransformTrack::is_empty")]
    pub keyframes: TransformTrack,
}

impl Default for LayerMeta {
    fn default() -> Self {
        Self {
            t_in: None,
            t_out: None,
            fade_in: 0.0,
            fade_out: 0.0,
            z_index: 0,
            z: 0.0,
            opacity: 1.0,
            blend_mode: BlendMode2D::Normal,
            emissive: 0.0,
            stepped_fps: None,
            keyframes: TransformTrack::default(),
        }
    }
}

impl LayerMeta {
    /// Returns effective opacity in `[0.0, 1.0]` at time `t`, enforcing `[t_in, t_out)` and smoothstep fades.
    pub fn effective_alpha(&self, t: f32) -> f32 {
        if let Some(tin) = self.t_in {
            if t < tin {
                return 0.0;
            }
        }
        if let Some(tout) = self.t_out {
            if t >= tout {
                return 0.0;
            }
        }
        let mut a = self.keyframes.opacity.eval(t, self.opacity).clamp(0.0, 1.0);
        if self.fade_in > 1e-5 {
            if let Some(tin) = self.t_in {
                let u = ((t - tin) / self.fade_in).clamp(0.0, 1.0);
                a *= u * u * (3.0 - 2.0 * u);
            }
        }
        if self.fade_out > 1e-5 {
            if let Some(tout) = self.t_out {
                let u = ((tout - t) / self.fade_out).clamp(0.0, 1.0);
                a *= u * u * (3.0 - 2.0 * u);
            }
        }
        a.clamp(0.0, 1.0)
    }

    #[allow(dead_code)]
    pub fn effective_emissive(&self, t: f32) -> f32 {
        self.keyframes.emissive.eval(t, self.emissive).max(0.0)
    }

    /// Quantizes continuous time `t` to this layer's stepped FPS (on-2s/on-3s), if set.
    #[inline]
    pub fn quantize_time(&self, t: f32) -> f32 {
        crate::physics::quantize_stepped_time(t, self.stepped_fps)
    }

    pub fn validate(&self, label: &str, errs: &mut Vec<String>) {
        if let Some(tin) = self.t_in {
            if !tin.is_finite() || tin < 0.0 {
                errs.push(format!(
                    "{}: t_in must be finite and >= 0.0 (got {})",
                    label, tin
                ));
            }
        }
        if let Some(tout) = self.t_out {
            if !tout.is_finite() || tout < 0.0 {
                errs.push(format!(
                    "{}: t_out must be finite and >= 0.0 (got {})",
                    label, tout
                ));
            }
        }
        if let (Some(tin), Some(tout)) = (self.t_in, self.t_out) {
            if tin.is_finite() && tout.is_finite() && tout <= tin {
                errs.push(format!(
                    "{}: t_out ({}) must be > t_in ({})",
                    label, tout, tin
                ));
            }
        }
        if !self.fade_in.is_finite() || self.fade_in < 0.0 {
            errs.push(format!(
                "{}: fade_in must be finite and >= 0.0 (got {})",
                label, self.fade_in
            ));
        }
        if !self.fade_out.is_finite() || self.fade_out < 0.0 {
            errs.push(format!(
                "{}: fade_out must be finite and >= 0.0 (got {})",
                label, self.fade_out
            ));
        }
        if !self.z.is_finite() {
            errs.push(format!(
                "{}: z must be finite (got {})",
                label, self.z
            ));
        }
        if !self.opacity.is_finite() || !(0.0..=1.0).contains(&self.opacity) {
            errs.push(format!(
                "{}: opacity must be finite and in 0.0..=1.0 (got {})",
                label, self.opacity
            ));
        }
        if !self.emissive.is_finite() || !(0.0..=2.0).contains(&self.emissive) {
            errs.push(format!(
                "{}: emissive must be finite and in 0.0..=2.0 (got {})",
                label, self.emissive
            ));
        }
        if let Some(sfps) = self.stepped_fps {
            if !sfps.is_finite() || sfps <= 0.0 || sfps > 120.0 {
                errs.push(format!(
                    "{}: stepped_fps must be finite and in (0.0, 120.0] (got {})",
                    label, sfps
                ));
            }
        }
        self.keyframes.validate(label, errs);
    }
}

/// Optional scene-level keyframe tracks overriding camera parameters continuously.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CameraTracks {
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub target: Track<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub zoom: Track<f32>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub shake: Track<f32>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub fov_deg: Track<f32>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub cam_z: Track<f32>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub tilt_deg: Track<f32>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub focus_z: Track<f32>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub aperture: Track<f32>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub path: Track<[f32; 3]>,
}

impl CameraTracks {
    pub fn is_empty(&self) -> bool {
        self.target.is_empty()
            && self.zoom.is_empty()
            && self.shake.is_empty()
            && self.fov_deg.is_empty()
            && self.cam_z.is_empty()
            && self.tilt_deg.is_empty()
            && self.focus_z.is_empty()
            && self.aperture.is_empty()
            && self.path.is_empty()
    }

    pub fn validate(&self, errs: &mut Vec<String>) {
        self.target.validate_finite(
            "camera_tracks.target",
            |v| v[0].is_finite() && v[1].is_finite(),
            errs,
        );
        self.zoom.validate_finite(
            "camera_tracks.zoom",
            |v| v.is_finite() && *v >= 0.1 && *v <= 10.0,
            errs,
        );
        self.shake.validate_finite(
            "camera_tracks.shake",
            |v| v.is_finite() && *v >= 0.0,
            errs,
        );
        self.fov_deg.validate_finite(
            "camera_tracks.fov_deg",
            |v| v.is_finite() && (*v == 0.0 || (10.0..=140.0).contains(v)),
            errs,
        );
        self.cam_z
            .validate_finite("camera_tracks.cam_z", |v| v.is_finite(), errs);
        self.tilt_deg
            .validate_finite("camera_tracks.tilt_deg", |v| v.is_finite(), errs);
        self.focus_z
            .validate_finite("camera_tracks.focus_z", |v| v.is_finite(), errs);
        self.aperture.validate_finite(
            "camera_tracks.aperture",
            |v| v.is_finite() && *v >= 0.0,
            errs,
        );
        self.path.validate_finite(
            "camera_tracks.path",
            |v| v[0].is_finite() && v[1].is_finite() && v[2].is_finite(),
            errs,
        );
    }
}

fn default_pivot() -> [f32; 2] {
    [0.5, 0.5]
}
fn default_shadow_color() -> String {
    "#050712A0".to_string()
}
fn default_shadow_blur() -> f32 {
    6.0
}
fn default_180() -> f32 {
    180.0
}
fn default_260() -> f32 {
    260.0
}
fn default_360() -> f32 {
    360.0
}
fn default_curl_freq() -> f32 {
    0.008
}
fn default_rise() -> f32 {
    45.0
}
fn default_rain_speed() -> f32 {
    900.0
}
fn default_rain_angle() -> f32 {
    14.0
}
fn default_rain_width() -> f32 {
    1200.0
}
fn default_rain_height() -> f32 {
    1920.0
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

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmitterShape {
    #[default]
    Point,
    Line {
        to: [f32; 2],
    },
    Circle {
        #[serde(default = "default_42")]
        radius: f32,
    },
    Rect {
        size: [f32; 2],
    },
    Path {
        points: Vec<[f32; 2]>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParticleMotion {
    Burst {
        #[serde(default = "default_220")]
        speed: f32,
        #[serde(default = "default_360")]
        spread_deg: f32,
        #[serde(default = "default_180")]
        gravity: f32,
    },
    Fountain {
        #[serde(default = "default_220")]
        speed: f32,
        #[serde(default = "default_68")]
        spread_deg: f32,
        #[serde(default = "default_260")]
        gravity: f32,
    },
    CurlDrift {
        #[serde(default = "default_68")]
        speed: f32,
        #[serde(default = "default_curl_freq")]
        freq: f32,
        #[serde(default = "default_rise")]
        rise: f32,
    },
    Rain {
        #[serde(default = "default_rain_speed")]
        speed: f32,
        #[serde(default = "default_rain_angle")]
        angle_deg: f32,
        #[serde(default = "default_rain_width")]
        width: f32,
        #[serde(default = "default_rain_height")]
        height: f32,
    },
    Vortex {
        #[serde(default = "default_180")]
        swirl_speed: f32,
        #[serde(default = "default_42")]
        radial_pull: f32,
    },
}

impl Default for ParticleMotion {
    fn default() -> Self {
        ParticleMotion::Burst {
            speed: 220.0,
            spread_deg: 360.0,
            gravity: 180.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParticleDrawShape {
    #[default]
    SoftDot,
    SharpCircle,
    Streak,
    Petal,
    Diamond,
    Spark,
    CustomSprite(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttractorKind {
    #[default]
    Lorenz,
    Aizawa,
    Thomas,
    Rossler,
    DoublePendulum,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorRampKind {
    #[default]
    RainbowSpectrum,
    Thermal,
    CyberNeon,
    CustomStops,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeatherDriftStyle {
    #[default]
    Sakura,
    Snow,
    Embers,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BloomCompositeMode {
    #[default]
    Screen,
    Add,
}

fn default_bloom_threshold() -> f32 {
    0.72
}
fn default_bloom_soft_knee() -> f32 {
    0.25
}
fn default_bloom_intensity() -> f32 {
    0.85
}
fn default_bloom_radius() -> f32 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BloomSpec {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_bloom_threshold")]
    pub threshold: f32,
    #[serde(default = "default_bloom_soft_knee")]
    pub soft_knee: f32,
    #[serde(default = "default_bloom_intensity")]
    pub intensity: f32,
    #[serde(default = "default_bloom_radius")]
    pub radius: f32,
    #[serde(default)]
    pub mode: BloomCompositeMode,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub intensity_track: Track<f32>,
}

impl Default for BloomSpec {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold: default_bloom_threshold(),
            soft_knee: default_bloom_soft_knee(),
            intensity: default_bloom_intensity(),
            radius: default_bloom_radius(),
            mode: BloomCompositeMode::Screen,
            intensity_track: Track::default(),
        }
    }
}

/// Scene-level post-processing pipeline settings (Step 5.1 bloom + reserved slots for 5.2/5.3).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PostFxSpec {
    #[serde(default)]
    pub bloom: BloomSpec,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub chromatic_aberration: f32,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub zoom_blur: f32,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub lens_flare: f32,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub vignette: f32,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub film_grain: f32,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub bloom_intensity_track: Track<f32>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub chromatic_aberration_track: Track<f32>,
    #[serde(default = "default_zoom_blur_focal")]
    pub zoom_blur_focal: [f32; 2],
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub zoom_blur_track: Track<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lens_flare_anchor: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lens_flare_color: Option<String>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub lens_flare_track: Track<f32>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub vignette_track: Track<f32>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub film_grain_track: Track<f32>,
    #[serde(default, skip_serializing_if = "ColorGradeSpec::is_identity")]
    pub color_grade: ColorGradeSpec,
    #[serde(default, skip_serializing_if = "DofSpec::is_default")]
    pub dof: DofSpec,
}

fn default_dof_max_blur() -> f32 {
    18.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DofSpec {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_dof_max_blur")]
    pub max_blur_px: f32,
}

impl Default for DofSpec {
    fn default() -> Self {
        Self {
            enabled: false,
            max_blur_px: default_dof_max_blur(),
        }
    }
}

impl DofSpec {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn validate(&self, errs: &mut Vec<String>) {
        if !self.max_blur_px.is_finite() || !(0.0..=64.0).contains(&self.max_blur_px) {
            errs.push(format!(
                "postfx.dof.max_blur_px must be in 0.0..=64.0 (got {})",
                self.max_blur_px
            ));
        }
    }
}

fn default_zoom_blur_focal() -> [f32; 2] {
    [0.5, 0.5]
}
fn default_ones_rgb() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
fn default_one_grade() -> f32 {
    1.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorGradePreset {
    #[default]
    None,
    TealOrange,
    ColdStorm,
    SepiaFlashback,
    CyberNeon,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColorGradeSpec {
    #[serde(default)]
    pub preset: ColorGradePreset,
    #[serde(default)]
    pub lift: [f32; 3],
    #[serde(default = "default_ones_rgb")]
    pub gamma: [f32; 3],
    #[serde(default = "default_ones_rgb")]
    pub gain: [f32; 3],
    #[serde(default = "default_one_grade")]
    pub saturation: f32,
    #[serde(default = "default_one_grade")]
    pub contrast: f32,
    #[serde(default)]
    pub temperature: f32,
    #[serde(default)]
    pub tint: f32,
}

impl Default for ColorGradeSpec {
    fn default() -> Self {
        Self {
            preset: ColorGradePreset::None,
            lift: [0.0, 0.0, 0.0],
            gamma: [1.0, 1.0, 1.0],
            gain: [1.0, 1.0, 1.0],
            saturation: 1.0,
            contrast: 1.0,
            temperature: 0.0,
            tint: 0.0,
        }
    }
}

impl ColorGradeSpec {
    pub fn is_identity(&self) -> bool {
        self.preset == ColorGradePreset::None
            && self.lift == [0.0, 0.0, 0.0]
            && self.gamma == [1.0, 1.0, 1.0]
            && self.gain == [1.0, 1.0, 1.0]
            && (self.saturation - 1.0).abs() <= 1e-4
            && (self.contrast - 1.0).abs() <= 1e-4
            && self.temperature.abs() <= 1e-4
            && self.tint.abs() <= 1e-4
    }

    pub fn validate(&self, errs: &mut Vec<String>) {
        if !self.lift.iter().all(|v| v.is_finite()) {
            errs.push("postfx.color_grade.lift must be finite".to_string());
        }
        if !self.gamma.iter().all(|v| v.is_finite() && *v > 0.0) {
            errs.push("postfx.color_grade.gamma must be finite and > 0".to_string());
        }
        if !self.gain.iter().all(|v| v.is_finite() && *v >= 0.0) {
            errs.push("postfx.color_grade.gain must be finite and >= 0".to_string());
        }
        if !self.saturation.is_finite() || self.saturation < 0.0 {
            errs.push("postfx.color_grade.saturation must be finite and >= 0".to_string());
        }
        if !self.contrast.is_finite() || self.contrast < 0.0 {
            errs.push("postfx.color_grade.contrast must be finite and >= 0".to_string());
        }
        if !self.temperature.is_finite() || !self.tint.is_finite() {
            errs.push("postfx.color_grade.temperature/tint must be finite".to_string());
        }
    }
}

impl PostFxSpec {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn effective_bloom_intensity(&self, t: f32) -> f32 {
        let base = if !self.bloom.intensity_track.is_empty() {
            self.bloom.intensity_track.eval(t, self.bloom.intensity)
        } else {
            self.bloom.intensity
        };
        if !self.bloom_intensity_track.is_empty() {
            self.bloom_intensity_track.eval(t, base).max(0.0)
        } else {
            base.max(0.0)
        }
    }

    pub fn effective_ca(&self, t: f32) -> f32 {
        self.chromatic_aberration_track
            .eval(t, self.chromatic_aberration)
            .max(0.0)
    }

    pub fn effective_zoom_blur(&self, t: f32) -> f32 {
        self.zoom_blur_track.eval(t, self.zoom_blur).max(0.0)
    }

    pub fn effective_lens_flare(&self, t: f32) -> f32 {
        self.lens_flare_track.eval(t, self.lens_flare).max(0.0)
    }

    pub fn effective_vignette(&self, t: f32) -> f32 {
        self.vignette_track.eval(t, self.vignette).clamp(0.0, 1.5)
    }

    pub fn effective_film_grain(&self, t: f32) -> f32 {
        self.film_grain_track.eval(t, self.film_grain).clamp(0.0, 0.35)
    }

    pub fn has_cinema_fx(&self, t: f32) -> bool {
        self.effective_ca(t) > 1e-4
            || self.effective_zoom_blur(t) > 1e-4
            || self.effective_lens_flare(t) > 1e-4
            || self.effective_vignette(t) > 1e-4
            || self.effective_film_grain(t) > 1e-4
            || !self.color_grade.is_identity()
    }

    pub fn validate(&self, errs: &mut Vec<String>) {
        let b = &self.bloom;
        if !b.threshold.is_finite() || !(0.0..=1.0).contains(&b.threshold) {
            errs.push(format!(
                "postfx.bloom.threshold must be in 0.0..=1.0 (got {})",
                b.threshold
            ));
        }
        if !b.soft_knee.is_finite() || !(0.0..=1.0).contains(&b.soft_knee) {
            errs.push(format!(
                "postfx.bloom.soft_knee must be in 0.0..=1.0 (got {})",
                b.soft_knee
            ));
        }
        if !b.intensity.is_finite() || b.intensity < 0.0 {
            errs.push(format!(
                "postfx.bloom.intensity must be finite and >= 0.0 (got {})",
                b.intensity
            ));
        }
        if !b.radius.is_finite() || !(0.1..=4.0).contains(&b.radius) {
            errs.push(format!(
                "postfx.bloom.radius must be in 0.1..=4.0 (got {})",
                b.radius
            ));
        }
        if !self.zoom_blur_focal[0].is_finite() || !self.zoom_blur_focal[1].is_finite() {
            errs.push("postfx.zoom_blur_focal must be finite".to_string());
        }
        if let Some(a) = self.lens_flare_anchor {
            if !a[0].is_finite() || !a[1].is_finite() {
                errs.push("postfx.lens_flare_anchor must be finite".to_string());
            }
        }
        if let Some(ref c) = self.lens_flare_color {
            if let Err(e) = crate::vector::resolve_paint_color(c) {
                errs.push(format!("postfx.lens_flare_color: invalid color '{}' ({})", c, e));
            }
        }
        self.color_grade.validate(errs);
        self.dof.validate(errs);
        self.bloom.intensity_track.validate_finite(
            "postfx.bloom.intensity_track",
            |v| v.is_finite() && *v >= 0.0,
            errs,
        );
        self.bloom_intensity_track.validate_finite(
            "postfx.bloom_intensity_track",
            |v| v.is_finite() && *v >= 0.0,
            errs,
        );
        self.chromatic_aberration_track.validate_finite(
            "postfx.chromatic_aberration_track",
            |v| v.is_finite() && *v >= 0.0,
            errs,
        );
        self.zoom_blur_track.validate_finite(
            "postfx.zoom_blur_track",
            |v| v.is_finite() && *v >= 0.0,
            errs,
        );
        self.lens_flare_track.validate_finite(
            "postfx.lens_flare_track",
            |v| v.is_finite() && *v >= 0.0,
            errs,
        );
        self.vignette_track.validate_finite(
            "postfx.vignette_track",
            |v| v.is_finite() && *v >= 0.0,
            errs,
        );
        self.film_grain_track.validate_finite(
            "postfx.film_grain_track",
            |v| v.is_finite() && *v >= 0.0,
            errs,
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpriteFilterQuality {
    Nearest,
    #[default]
    Bilinear,
    Bicubic,
}

impl SpriteFilterQuality {
    #[inline]
    pub fn to_skia(self) -> tiny_skia::FilterQuality {
        match self {
            SpriteFilterQuality::Nearest => tiny_skia::FilterQuality::Nearest,
            SpriteFilterQuality::Bilinear => tiny_skia::FilterQuality::Bilinear,
            SpriteFilterQuality::Bicubic => tiny_skia::FilterQuality::Bicubic,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DropShadow {
    #[serde(default)]
    pub offset: [f32; 2],
    #[serde(default = "default_shadow_color")]
    pub color: String,
    #[serde(default = "default_shadow_blur")]
    pub blur: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KenBurns {
    #[serde(default = "default_one")]
    pub start_scale: f32,
    #[serde(default = "default_one")]
    pub end_scale: f32,
    #[serde(default)]
    pub start_offset: [f32; 2],
    #[serde(default)]
    pub end_offset: [f32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t_start: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t_end: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AspectPreset {
    #[default]
    #[serde(alias = "16:9", alias = "16x9", alias = "widescreen")]
    Landscape,
    #[serde(alias = "9:16", alias = "9x16", alias = "portrait", alias = "reels")]
    Shorts,
    #[serde(alias = "1:1", alias = "1x1")]
    Square,
}

impl AspectPreset {
    /// Returns `(width, height, default_ground_y)`.
    pub fn dimensions(self) -> (u32, u32, f32) {
        match self {
            AspectPreset::Landscape => (1920, 1080, 840.0),
            AspectPreset::Shorts => (1080, 1920, 1380.0),
            AspectPreset::Square => (1080, 1080, 840.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceptorMode {
    #[default]
    Agonist,
    Antagonist,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    Engraving,
    Blueprint,
    TintedEngraving,
    KurzgesagtVector,
    MangaBw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Easing {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    Overshoot,
}

impl Default for Easing {
    fn default() -> Self {
        Easing::EaseInOut
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccentColor {
    Primary,
    Cyan,
    Amber,
    Crimson,
}

impl Default for AccentColor {
    fn default() -> Self {
        AccentColor::Primary
    }
}

fn default_width() -> u32 {
    1920
}
fn default_height() -> u32 {
    1080
}
fn default_fps() -> u32 {
    30
}
fn default_ground_y() -> f32 {
    840.0
}
fn default_facing() -> f32 {
    1.0
}
fn default_zoom() -> f32 {
    1.0
}
fn default_true() -> bool {
    true
}
fn default_waveform_freq() -> f32 {
    3.0
}
fn default_bracket_offset() -> f32 {
    28.0
}
fn default_fill_level() -> f32 {
    0.62
}
fn default_wobble_hz() -> f32 {
    1.4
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BioKind {
    Neutrophil,
    Macrophage,
    Rbc,
    Platelet,
    Lymphocyte,
    Antibody,
    Bacterium,
    Virus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum BioAction {
    Idle {
        t_start: f32,
        t_end: f32,
    },
    CrawlTo {
        t_start: f32,
        t_end: f32,
        to: [f32; 2],
        #[serde(default)]
        wobble: f32,
    },
    FlowAlong {
        t_start: f32,
        t_end: f32,
        points: Vec<[f32; 2]>,
        #[serde(default)]
        spin_deg_s: f32,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        wrap: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start_s: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        speed: Option<f32>,
    },
    Engulf {
        t_start: f32,
        t_end: f32,
        target: [f32; 2],
        #[serde(default)]
        reach: f32,
    },
    Bind {
        t_start: f32,
        t_end: f32,
        target: [f32; 2],
    },
    Degranulate {
        t_start: f32,
        t_end: f32,
        target: [f32; 2],
        #[serde(default)]
        count: u32,
    },
    Divide {
        t_start: f32,
        t_end: f32,
        split_offset: [f32; 2],
    },
}

impl BioAction {
    pub fn time_window(&self) -> (f32, f32) {
        match self {
            BioAction::Idle { t_start, t_end }
            | BioAction::CrawlTo { t_start, t_end, .. }
            | BioAction::FlowAlong { t_start, t_end, .. }
            | BioAction::Engulf { t_start, t_end, .. }
            | BioAction::Bind { t_start, t_end, .. }
            | BioAction::Degranulate { t_start, t_end, .. }
            | BioAction::Divide { t_start, t_end, .. } => (*t_start, *t_end),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BioAgent {
    pub id: String,
    pub kind: BioKind,
    pub pos: [f32; 2],
    pub radius: f32,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub expressive: bool,
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub break_event: Option<BreakEvent>,
    #[serde(default)]
    pub actions: Vec<BioAction>,
    #[serde(default, flatten)]
    pub meta: LayerMeta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BreakMode {
    Shatter,
    Rupture,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BreakEvent {
    pub mode: BreakMode,
    pub crack_at: f32,
    pub break_at: f32,
    #[serde(default)]
    pub impact_point: Option<[f32; 2]>,
    #[serde(default)]
    pub shard_count: Option<u8>,
    #[serde(default)]
    pub force: Option<f32>,
    #[serde(default)]
    pub seed: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DepthPreset {
    #[default]
    Auto,
    Industrial,
    Microscopic,
    BlueprintCad,
    None,
}

fn default_trans_dur() -> f32 {
    0.35
}
fn default_whip_dir() -> [f32; 2] {
    [1.0, 0.0]
}
fn default_iris_center() -> [f32; 2] {
    [0.5, 0.5]
}
fn default_slash_angle() -> f32 {
    -28.0
}
fn default_slash_edge() -> String {
    "#38E8FF".to_string()
}

/// Transition effect composited between consecutive `SceneShot`s in multi-scene mode.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TransitionSpec {
    #[default]
    HardCut,
    Crossfade {
        #[serde(default = "default_trans_dur")]
        duration: f32,
    },
    FlashWhite {
        #[serde(default = "default_trans_dur")]
        duration: f32,
    },
    FlashBlack {
        #[serde(default = "default_trans_dur")]
        duration: f32,
    },
    WhipPan {
        #[serde(default = "default_trans_dur")]
        duration: f32,
        #[serde(default = "default_whip_dir")]
        dir: [f32; 2],
    },
    IrisWipe {
        #[serde(default = "default_trans_dur")]
        duration: f32,
        #[serde(default = "default_iris_center")]
        center: [f32; 2],
    },
    DiagonalSlashWipe {
        #[serde(default = "default_trans_dur")]
        duration: f32,
        #[serde(default = "default_slash_angle")]
        angle_deg: f32,
        #[serde(default = "default_slash_edge")]
        edge_color: String,
    },
    ZoomThrough {
        #[serde(default = "default_trans_dur")]
        duration: f32,
        #[serde(default = "default_iris_center")]
        focal: [f32; 2],
    },
}

impl TransitionSpec {
    pub fn duration(&self) -> f32 {
        match self {
            TransitionSpec::HardCut => 0.0,
            TransitionSpec::Crossfade { duration }
            | TransitionSpec::FlashWhite { duration }
            | TransitionSpec::FlashBlack { duration }
            | TransitionSpec::WhipPan { duration, .. }
            | TransitionSpec::IrisWipe { duration, .. }
            | TransitionSpec::DiagonalSlashWipe { duration, .. }
            | TransitionSpec::ZoomThrough { duration, .. } => *duration,
        }
    }

    pub fn validate(&self, label: &str, errs: &mut Vec<String>) {
        if matches!(self, TransitionSpec::HardCut) {
            return;
        }
        let d = self.duration();
        if !d.is_finite() || d <= 0.0 {
            errs.push(format!(
                "{}: transition_in.duration must be finite and > 0.0 (got {})",
                label, d
            ));
        }
        match self {
            TransitionSpec::WhipPan { dir, .. } => {
                if !dir[0].is_finite() || !dir[1].is_finite() || dir[0].hypot(dir[1]) <= 1e-4 {
                    errs.push(format!(
                        "{}: transition_in.dir must be finite and non-zero (got {:?})",
                        label, dir
                    ));
                }
            }
            TransitionSpec::IrisWipe { center, .. } => {
                if !center[0].is_finite() || !center[1].is_finite() {
                    errs.push(format!(
                        "{}: transition_in.center must be finite (got {:?})",
                        label, center
                    ));
                }
            }
            TransitionSpec::DiagonalSlashWipe {
                angle_deg,
                edge_color,
                ..
            } => {
                if !angle_deg.is_finite() {
                    errs.push(format!(
                        "{}: transition_in.angle_deg must be finite (got {})",
                        label, angle_deg
                    ));
                }
                if let Err(e) = crate::subtitles::parse_subtitle_color(edge_color) {
                    errs.push(format!(
                        "{}: transition_in.edge_color '{}' invalid ({})",
                        label, edge_color, e
                    ));
                }
            }
            TransitionSpec::ZoomThrough { focal, .. } => {
                if !focal[0].is_finite() || !focal[1].is_finite() {
                    errs.push(format!(
                        "{}: transition_in.focal must be finite (got {:?})",
                        label, focal
                    ));
                }
            }
            _ => {}
        }
    }
}

/// An independent shot inside a multi-scene `Scene`.
fn default_light_angle() -> f32 {
    -135.0
}
fn default_ambient_color() -> String {
    "#0F172A".to_string()
}
fn default_rim_color() -> String {
    "#38E8FF".to_string()
}
fn default_rim_width() -> f32 {
    6.0
}
fn default_rim_intensity() -> f32 {
    0.9
}
fn default_cel_shadow_color() -> String {
    "#0B1228".to_string()
}
fn default_cel_shadow_offset() -> f32 {
    12.0
}
fn default_cel_shadow_opacity() -> f32 {
    0.48
}
fn default_godray_origin() -> [f32; 2] {
    [0.14, -0.04]
}
fn default_godray_color() -> String {
    "#FFE8B8".to_string()
}
fn default_godray_intensity() -> f32 {
    0.32
}
fn default_godray_count() -> u32 {
    9
}
fn default_godray_spread() -> f32 {
    68.0
}
fn default_godray_angle() -> f32 {
    55.0
}
fn default_godray_length() -> f32 {
    1600.0
}
fn default_godray_drift() -> f32 {
    0.35
}
fn default_godray_motes() -> u32 {
    24
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GodRaySpec {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_godray_origin")]
    pub origin: [f32; 2],
    #[serde(default = "default_godray_color")]
    pub color: String,
    #[serde(default = "default_godray_intensity")]
    pub intensity: f32,
    #[serde(default = "default_godray_count")]
    pub ray_count: u32,
    #[serde(default = "default_godray_spread")]
    pub spread_deg: f32,
    #[serde(default = "default_godray_angle")]
    pub angle_deg: f32,
    #[serde(default = "default_godray_length")]
    pub length: f32,
    #[serde(default = "default_godray_drift")]
    pub drift_speed: f32,
    #[serde(default)]
    pub seed: u64,
    #[serde(default = "default_godray_motes")]
    pub dust_motes: u32,
}

impl Default for GodRaySpec {
    fn default() -> Self {
        Self {
            enabled: true,
            origin: default_godray_origin(),
            color: default_godray_color(),
            intensity: default_godray_intensity(),
            ray_count: default_godray_count(),
            spread_deg: default_godray_spread(),
            angle_deg: default_godray_angle(),
            length: default_godray_length(),
            drift_speed: default_godray_drift(),
            seed: 42,
            dust_motes: default_godray_motes(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LightingSpec {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_light_angle")]
    pub light_angle_deg: f32,
    #[serde(default = "default_ambient_color")]
    pub ambient_color: String,
    #[serde(default)]
    pub ambient_strength: f32,
    #[serde(default = "default_rim_color")]
    pub rim_color: String,
    #[serde(default = "default_rim_width")]
    pub rim_width: f32,
    #[serde(default = "default_rim_intensity")]
    pub rim_intensity: f32,
    #[serde(default = "default_cel_shadow_color")]
    pub cel_shadow_color: String,
    #[serde(default = "default_cel_shadow_offset")]
    pub cel_shadow_offset: f32,
    #[serde(default = "default_cel_shadow_opacity")]
    pub cel_shadow_opacity: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub god_rays: Option<GodRaySpec>,
}

impl Default for LightingSpec {
    fn default() -> Self {
        Self {
            enabled: false,
            light_angle_deg: default_light_angle(),
            ambient_color: default_ambient_color(),
            ambient_strength: 0.0,
            rim_color: default_rim_color(),
            rim_width: default_rim_width(),
            rim_intensity: default_rim_intensity(),
            cel_shadow_color: default_cel_shadow_color(),
            cel_shadow_offset: default_cel_shadow_offset(),
            cel_shadow_opacity: default_cel_shadow_opacity(),
            god_rays: None,
        }
    }
}

impl LightingSpec {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn validate(&self, errs: &mut Vec<String>) {
        if !self.light_angle_deg.is_finite() {
            errs.push("lighting.light_angle_deg must be finite".to_string());
        }
        if !self.ambient_strength.is_finite() || !(0.0..=1.0).contains(&self.ambient_strength) {
            errs.push(format!("lighting.ambient_strength must be in 0.0..=1.0 (got {})", self.ambient_strength));
        }
        if !self.rim_width.is_finite() || self.rim_width < 0.0 {
            errs.push(format!("lighting.rim_width must be finite and >= 0.0 (got {})", self.rim_width));
        }
        if !self.rim_intensity.is_finite() || !(0.0..=3.0).contains(&self.rim_intensity) {
            errs.push(format!("lighting.rim_intensity must be in 0.0..=3.0 (got {})", self.rim_intensity));
        }
        if !self.cel_shadow_offset.is_finite() || self.cel_shadow_offset < 0.0 {
            errs.push(format!("lighting.cel_shadow_offset must be finite and >= 0.0 (got {})", self.cel_shadow_offset));
        }
        if !self.cel_shadow_opacity.is_finite() || !(0.0..=1.0).contains(&self.cel_shadow_opacity) {
            errs.push(format!("lighting.cel_shadow_opacity must be in 0.0..=1.0 (got {})", self.cel_shadow_opacity));
        }
        for (lbl, col) in [
            ("lighting.ambient_color", &self.ambient_color),
            ("lighting.rim_color", &self.rim_color),
            ("lighting.cel_shadow_color", &self.cel_shadow_color),
        ] {
            if let Err(e) = crate::vector::resolve_paint_color(col) {
                errs.push(format!("{}: invalid color '{}' ({})", lbl, col, e));
            }
        }
        if let Some(ref gr) = self.god_rays {
            if !gr.origin[0].is_finite() || !gr.origin[1].is_finite() {
                errs.push("lighting.god_rays.origin must be finite".to_string());
            }
            if !gr.intensity.is_finite() || !(0.0..=1.5).contains(&gr.intensity) {
                errs.push(format!("lighting.god_rays.intensity must be in 0.0..=1.5 (got {})", gr.intensity));
            }
            if gr.ray_count > 64 {
                errs.push(format!("lighting.god_rays.ray_count must be <= 64 (got {})", gr.ray_count));
            }
            if !gr.spread_deg.is_finite() || !gr.angle_deg.is_finite() || !gr.length.is_finite() || gr.length < 0.0 {
                errs.push("lighting.god_rays geometry fields must be finite and length >= 0".to_string());
            }
            if !gr.drift_speed.is_finite() {
                errs.push("lighting.god_rays.drift_speed must be finite".to_string());
            }
            if let Err(e) = crate::vector::resolve_paint_color(&gr.color) {
                errs.push(format!("lighting.god_rays.color: invalid color '{}' ({})", gr.color, e));
            }
        }
    }
}

/// Kurokoma anime impact frame style (Step 7.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImpactFrameStyle {
    #[default]
    BwInvert,
    SpotColorFlash,
    HalftoneBlast,
    InkSplatter,
}

fn default_impact_frames() -> u32 {
    2
}
fn default_impact_ca_decay() -> u32 {
    2
}

/// Standalone or verb-emitted Kurokoma impact frame event (Step 7.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImpactFrameEvent {
    pub t: f32,
    #[serde(default)]
    pub style: ImpactFrameStyle,
    #[serde(default = "default_impact_frames")]
    pub frames: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spot_color: Option<String>,
    #[serde(default = "default_true")]
    pub alternating_polarity: bool,
    #[serde(default = "default_impact_ca_decay")]
    pub ca_decay_frames: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<[f32; 2]>,
    #[serde(default = "default_burst_seed")]
    pub seed: u64,
}

/// Audio source for reactive animation bindings & lip-sync (Step 9.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioSourceKind {
    #[default]
    Vo,
    Bgm,
}

/// Frequency band for audio-reactive animation bindings (Step 9.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioBand {
    #[default]
    Rms,
    Low,
    Mid,
    High,
}

/// Target visual property modulated by an audio envelope (Step 9.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioReactiveProp {
    Scale,
    Opacity,
    Emissive,
    CameraZoom,
    CameraShake,
    BloomIntensity,
    Storminess,
}

fn default_audio_smooth_ms() -> f32 {
    60.0
}

/// Maps a smoothed frequency-band energy from VO or BGM onto a visual property (Step 9.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioBinding {
    #[serde(default)]
    pub source: AudioSourceKind,
    #[serde(default)]
    pub band: AudioBand,
    pub target: String,
    pub prop: AudioReactiveProp,
    pub min: f32,
    pub max: f32,
    #[serde(default = "default_audio_smooth_ms")]
    pub smooth_ms: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneShot {
    pub id: String,
    pub t_start: f32,
    pub t_end: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground_y: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallax: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth_preset: Option<DepthPreset>,
    #[serde(default)]
    pub transition_in: TransitionSpec,
    #[serde(default)]
    pub camera: Vec<CameraBeat>,
    #[serde(default, skip_serializing_if = "CameraTracks::is_empty")]
    pub camera_tracks: CameraTracks,
    #[serde(default)]
    pub schematics: Vec<SchematicNode>,
    #[serde(default)]
    pub actors: Vec<ActorSpec>,
    #[serde(default)]
    pub bio_agents: Vec<BioAgent>,
    #[serde(default, skip_serializing_if = "PostFxSpec::is_default")]
    pub postfx: PostFxSpec,
    #[serde(default, skip_serializing_if = "LightingSpec::is_default")]
    pub lighting: LightingSpec,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub impact_frames: Vec<ImpactFrameEvent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio_bindings: Vec<AudioBinding>,
}

impl SceneShot {
    pub fn duration(&self) -> f32 {
        (self.t_end - self.t_start).max(0.0)
    }

    pub fn as_local_scene(&self, parent: &Scene) -> Scene {
        Scene {
            title: format!("{} / {}", parent.title, self.id),
            width: parent.width,
            height: parent.height,
            fps: parent.fps,
            duration: self.duration(),
            theme: self.theme.unwrap_or(parent.theme),
            ground_y: self.ground_y.unwrap_or(parent.ground_y),
            parallax: self.parallax.unwrap_or(parent.parallax),
            depth_preset: self.depth_preset.unwrap_or(parent.depth_preset),
            camera: self.camera.clone(),
            camera_tracks: self.camera_tracks.clone(),
            schematics: self.schematics.clone(),
            actors: self.actors.clone(),
            bio_agents: self.bio_agents.clone(),
            postfx: self.postfx.clone(),
            lighting: self.lighting.clone(),
            impact_frames: self.impact_frames.clone(),
            audio_bindings: self.audio_bindings.clone(),
            scenes: Vec::new(),
            base_dir: parent.base_dir.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene {
    pub title: String,
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    #[serde(default = "default_fps")]
    pub fps: u32,
    pub duration: f32,
    pub theme: Theme,
    #[serde(default = "default_ground_y")]
    pub ground_y: f32,
    #[serde(default = "default_true")]
    pub parallax: bool,
    #[serde(default)]
    pub depth_preset: DepthPreset,
    #[serde(default)]
    pub camera: Vec<CameraBeat>,
    #[serde(default, skip_serializing_if = "CameraTracks::is_empty")]
    pub camera_tracks: CameraTracks,
    #[serde(default)]
    pub schematics: Vec<SchematicNode>,
    #[serde(default)]
    pub actors: Vec<ActorSpec>,
    #[serde(default)]
    pub bio_agents: Vec<BioAgent>,
    #[serde(default, skip_serializing_if = "PostFxSpec::is_default")]
    pub postfx: PostFxSpec,
    #[serde(default, skip_serializing_if = "LightingSpec::is_default")]
    pub lighting: LightingSpec,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub impact_frames: Vec<ImpactFrameEvent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio_bindings: Vec<AudioBinding>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<SceneShot>,
    #[serde(skip)]
    pub base_dir: Option<std::path::PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraBeat {
    pub t_start: f32,
    pub t_end: f32,
    pub target: [f32; 2],
    #[serde(default = "default_zoom")]
    pub zoom: f32,
    #[serde(default)]
    pub shake: f32,
    #[serde(default)]
    pub easing: Easing,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<CurveKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_actor: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub fov_deg: f32,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub cam_z: f32,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub tilt_deg: f32,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub focus_z: f32,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub aperture: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<Track<[f32; 3]>>,
    #[serde(default)]
    pub dolly_zoom: bool,
}

fn default_vec_scale() -> [f32; 2] {
    [1.0, 1.0]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BubbleVariant {
    #[default]
    Speech,
    ShoutSpiky,
    ThoughtCloud,
    WhisperDashed,
    NarratorBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VectorFillRule {
    #[default]
    Winding,
    EvenOdd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrokeLineCap {
    Butt,
    #[default]
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrokeLineJoin {
    Miter,
    #[default]
    Round,
    Bevel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaintSpec {
    Solid(String),
    LinearGradient {
        from: [f32; 2],
        to: [f32; 2],
        stops: Vec<(f32, String)>,
    },
    RadialGradient {
        center: [f32; 2],
        radius: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        focal: Option<[f32; 2]>,
        stops: Vec<(f32, String)>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NibPreset {
    #[default]
    GPen,
    MaruPen,
    BrushInk,
    DryBrush,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StrokeSpec {
    pub color: PaintSpec,
    #[serde(default = "default_stroke_width")]
    pub width: f32,
    #[serde(default)]
    pub line_cap: StrokeLineCap,
    #[serde(default)]
    pub line_join: StrokeLineJoin,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dash: Vec<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nib: Option<NibPreset>,
}

fn default_tone_lpi() -> f32 {
    60.0
}
fn default_tone_angle() -> f32 {
    45.0
}
fn default_tone_density() -> f32 {
    0.35
}
fn default_tone_ink() -> String {
    "#0A0A0D".to_string()
}
fn default_hatch_angle() -> f32 {
    35.0
}
fn default_hatch_spacing() -> f32 {
    8.0
}
fn default_hatch_wobble() -> f32 {
    0.35
}
fn default_sand_grain() -> f32 {
    2.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionBackdropStyle {
    Shuchusen,
    Kokasen,
    BetaFlash,
    SplitToneShock,
}

impl Default for ActionBackdropStyle {
    fn default() -> Self {
        ActionBackdropStyle::Shuchusen
    }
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScreentoneKind {
    HalftoneDot {
        #[serde(default = "default_tone_lpi")]
        lpi: f32,
        #[serde(default = "default_tone_angle")]
        angle_deg: f32,
        #[serde(default = "default_tone_density")]
        density: f32,
        #[serde(default = "default_tone_ink")]
        color: String,
    },
    GradientTone {
        from: [f32; 2],
        to: [f32; 2],
        start_density: f32,
        end_density: f32,
        #[serde(default = "default_tone_lpi")]
        lpi: f32,
        #[serde(default = "default_tone_angle")]
        angle_deg: f32,
        #[serde(default = "default_tone_ink")]
        color: String,
    },
    CrossHatch {
        #[serde(default = "default_hatch_angle")]
        angle_a: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        angle_b: Option<f32>,
        #[serde(default = "default_hatch_spacing")]
        spacing: f32,
        #[serde(default = "default_hatch_wobble")]
        wobble: f32,
        #[serde(default = "default_tone_ink")]
        color: String,
    },
    SandNoiseTone {
        #[serde(default = "default_tone_density")]
        density: f32,
        #[serde(default = "default_sand_grain")]
        grain_size: f32,
        #[serde(default = "default_tone_ink")]
        color: String,
        #[serde(default)]
        seed: u64,
    },
}

/// Destruction FX style for Sakuga impact bursts (Step 7.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImpactBurstStyle {
    YutaponCubes,
    KanadaSmoke,
    #[default]
    Both,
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

/// Hierarchical 2D bone definition for `SchematicNode::BoneRig` (Step 8.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoneDef {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default)]
    pub rest_local_pos: [f32; 2],
    #[serde(default)]
    pub rest_local_rot_deg: f32,
    #[serde(default)]
    pub length: f32,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub rot_track: Track<f32>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub pos_track: Track<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub scale_track: Track<[f32; 2]>,
}

/// 2-bone analytical IK constraint targeting a rig-space point (Step 8.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RigIkConstraint {
    pub id: String,
    pub upper_bone: String,
    pub lower_bone: String,
    #[serde(default)]
    pub target: [f32; 2],
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub target_track: Track<[f32; 2]>,
    #[serde(default = "default_facing")]
    pub bend_sign: f32,
    #[serde(default = "default_one")]
    pub mix: f32,
}

fn default_pivot_center() -> [f32; 2] {
    [0.5, 0.5]
}
fn default_mesh_cols() -> u32 {
    6
}
fn default_mesh_rows() -> u32 {
    8
}
fn default_wind_freq() -> f32 {
    1.8
}
fn default_breathe_hz() -> f32 {
    0.45
}

/// Optional 2D triangle-mesh deformation settings for a PNG `RigAttachment` (Step 8.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RigMeshSpec {
    #[serde(default = "default_mesh_cols")]
    pub cols: u32,
    #[serde(default = "default_mesh_rows")]
    pub rows: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub influence_bones: Vec<String>,
    #[serde(default)]
    pub wind_amp: f32,
    #[serde(default = "default_wind_freq")]
    pub wind_freq: f32,
    #[serde(default)]
    pub breathe_amp: f32,
    #[serde(default = "default_breathe_hz")]
    pub breathe_hz: f32,
    #[serde(default = "default_true")]
    pub pin_top: bool,
    #[serde(default)]
    pub seed: u64,
}

fn default_verlet_nodes() -> usize {
    9
}
fn default_verlet_len() -> f32 {
    180.0
}
fn default_verlet_w_start() -> f32 {
    34.0
}
fn default_verlet_w_end() -> f32 {
    8.0
}
fn default_verlet_gravity() -> f32 {
    680.0
}
fn default_verlet_turb() -> f32 {
    120.0
}
fn default_verlet_damping() -> f32 {
    0.94
}
fn default_verlet_color() -> String {
    "#1E1B2E".to_string()
}

/// Multi-chain Verlet secondary physics attachment (cape, hair locks, shadow aura) (Step 8.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RigVerletChainSpec {
    pub id: String,
    pub bone_id: String,
    #[serde(default)]
    pub local_offset: [f32; 2],
    #[serde(default = "default_verlet_nodes")]
    pub node_count: usize,
    #[serde(default = "default_verlet_len")]
    pub length: f32,
    #[serde(default = "default_verlet_w_start")]
    pub width_start: f32,
    #[serde(default = "default_verlet_w_end")]
    pub width_end: f32,
    #[serde(default = "default_verlet_gravity")]
    pub gravity: f32,
    #[serde(default)]
    pub wind: [f32; 2],
    #[serde(default = "default_verlet_turb")]
    pub turbulence: f32,
    #[serde(default = "default_verlet_damping")]
    pub damping: f32,
    #[serde(default = "default_verlet_color")]
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline_color: Option<String>,
    #[serde(default)]
    pub emissive_rim: bool,
    #[serde(default)]
    pub z_offset: i32,
    #[serde(default)]
    pub seed: u64,
}

/// Eye expression state for `FaceRigSpec` (Step 8.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EyeExpression {
    #[default]
    Open,
    Half,
    Closed,
    GlowAngry,
    WideShock,
}

/// Eyebrow expression state for `FaceRigSpec` (Step 8.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowExpression {
    #[default]
    Neutral,
    Angry,
    Sad,
    Raised,
}

/// Mouth viseme shape for dialogue lip-sync & expressions (Step 8.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouthViseme {
    #[default]
    Closed,
    SmallO,
    MidOpen,
    WideA,
    Grit,
}

fn default_glint_dur() -> f32 {
    0.35
}
fn default_eye_color() -> String {
    "#38BDF8".to_string()
}
fn default_glint_color() -> String {
    "#FF3B5C".to_string()
}

/// Timed expression override or eye-glint flare on a `FaceRigSpec` (Step 8.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExpressionEvent {
    pub t: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eyes: Option<EyeExpression>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brows: Option<BrowExpression>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mouth: Option<MouthViseme>,
    #[serde(default)]
    pub eye_glint: bool,
    #[serde(default = "default_glint_dur")]
    pub glint_duration: f32,
}

/// Facial expression rig with deterministic auto-blinking & audio-driven lip-sync (Step 8.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FaceRigSpec {
    pub bone_id: String,
    #[serde(default)]
    pub local_offset: [f32; 2],
    #[serde(default = "default_one")]
    pub scale: f32,
    #[serde(default = "default_true")]
    pub auto_blink: bool,
    #[serde(default = "default_true")]
    pub lip_sync: bool,
    #[serde(default)]
    pub default_eyes: EyeExpression,
    #[serde(default)]
    pub default_brows: BrowExpression,
    #[serde(default)]
    pub default_mouth: MouthViseme,
    #[serde(default = "default_eye_color")]
    pub eye_color: String,
    #[serde(default = "default_glint_color")]
    pub glint_color: String,
    #[serde(default)]
    pub seed: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<ExpressionEvent>,
}

/// Vector or transparent PNG cutout attachment mounted on a bone (Step 8.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RigAttachment {
    pub id: String,
    pub bone_id: String,
    #[serde(default)]
    pub z_offset: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vector_d: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<PaintSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<StrokeSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f32; 2]>,
    #[serde(default = "default_pivot_center")]
    pub pivot: [f32; 2],
    #[serde(default)]
    pub local_offset: [f32; 2],
    #[serde(default)]
    pub local_rot_deg: f32,
    #[serde(default = "default_one")]
    pub visible: f32,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub visible_track: Track<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<RigMeshSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SchematicNode {
    Pipe {
        id: String,
        points: Vec<[f32; 2]>,
        radius: f32,
        #[serde(default)]
        flow_speed: f32,
        #[serde(default)]
        active_color: AccentColor,
        #[serde(default = "default_true")]
        hatch: bool,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Chamber {
        id: String,
        center: [f32; 2],
        width: f32,
        height: f32,
        #[serde(default)]
        pulse_hz: f32,
        #[serde(default)]
        gears: u8,
        #[serde(default)]
        active_color: AccentColor,
        #[serde(default)]
        break_event: Option<BreakEvent>,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    GlassBottle {
        id: String,
        center: [f32; 2],
        width: f32,
        height: f32,
        #[serde(default)]
        active_color: AccentColor,
        #[serde(default = "default_fill_level")]
        fill_level: f32,
        #[serde(default)]
        break_event: Option<BreakEvent>,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    MembraneOrb {
        id: String,
        center: [f32; 2],
        radius: f32,
        #[serde(default)]
        active_color: AccentColor,
        #[serde(default = "default_wobble_hz")]
        wobble_hz: f32,
        #[serde(default)]
        break_event: Option<BreakEvent>,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Vessel {
        id: String,
        points: Vec<[f32; 2]>,
        radius: f32,
        #[serde(default = "default_vessel_color")]
        active_color: String,
        #[serde(default)]
        flow_speed: f32,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    TissueLayer {
        id: String,
        rect: [f32; 4],
        #[serde(default = "default_tissue_rows")]
        rows: u32,
        #[serde(default = "default_tissue_color")]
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
        center: [f32; 2],
        radius: f32,
        #[serde(default)]
        label: String,
        #[serde(default = "default_lens_color")]
        active_color: String,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Neuron {
        id: String,
        soma: [f32; 2],
        axon_end: [f32; 2],
        #[serde(default = "default_42")]
        radius: f32,
        #[serde(default = "default_5_u32")]
        myelin_segments: u32,
        #[serde(default = "default_cyan_str")]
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
        center: [f32; 2],
        #[serde(default = "default_220")]
        width: f32,
        #[serde(default = "default_cyan_str")]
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
        from: [f32; 2],
        to: [f32; 2],
        #[serde(default = "default_68")]
        width: f32,
        #[serde(default = "default_3_5")]
        turns: f32,
        #[serde(default = "default_cyan_str")]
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
    Arrow {
        id: String,
        from: [f32; 2],
        to: [f32; 2],
        #[serde(default)]
        pulse: bool,
        #[serde(default)]
        active_color: AccentColor,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    CalloutBox {
        id: String,
        rect: [f32; 4], // x, y, w, h
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        lines: Vec<String>,
        #[serde(default)]
        leader_to: Option<[f32; 2]>,
        #[serde(default)]
        active_color: AccentColor,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        t_start: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        t_end: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target_id: Option<String>,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Waveform {
        id: String,
        rect: [f32; 4], // x, y, w, h
        #[serde(default = "default_waveform_freq")]
        freq_hz: f32,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        active_color: AccentColor,
        #[serde(default)]
        spike_at: Option<f32>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        spikes: Vec<f32>,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Bracket {
        id: String,
        from: [f32; 2],
        to: [f32; 2],
        #[serde(default = "default_bracket_offset")]
        offset: f32,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        active_color: AccentColor,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Sprite {
        id: String,
        src: String,
        center: [f32; 2],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<[f32; 2]>,
        #[serde(default = "default_pivot")]
        pivot: [f32; 2],
        #[serde(default)]
        flip_x: bool,
        #[serde(default)]
        flip_y: bool,
        #[serde(default)]
        rot_deg: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tint: Option<String>,
        #[serde(default)]
        tint_amount: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shadow: Option<DropShadow>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ken_burns: Option<KenBurns>,
        #[serde(default)]
        filter_quality: SpriteFilterQuality,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    ParticleEmitter {
        id: String,
        center: [f32; 2],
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
        center: [f32; 2],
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
        storminess_track: Track<f32>,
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
        from: [f32; 2],
        to: [f32; 2],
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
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
        at: [f32; 2],
        #[serde(default = "default_vec_scale")]
        scale: [f32; 2],
        #[serde(default)]
        rot_deg: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<PaintSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<StrokeSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clip_to: Option<String>,
        #[serde(default)]
        fill_rule: VectorFillRule,
        #[serde(default, skip_serializing_if = "Track::is_empty")]
        trim_start: Track<f32>,
        #[serde(default, skip_serializing_if = "Track::is_empty")]
        trim_end: Track<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pen_tip_color: Option<String>,
        #[serde(default, skip_serializing_if = "is_zero_f32")]
        pen_tip_radius: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        morph_to: Option<String>,
        #[serde(default, skip_serializing_if = "Track::is_empty")]
        morph_t: Track<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        screentone: Option<ScreentoneKind>,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    SpeechBubble {
        id: String,
        at: [f32; 2],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<[f32; 2]>,
        text: String,
        #[serde(default)]
        variant: BubbleVariant,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tail_to: Option<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tail_target_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tail_offset: Option<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style_color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bg_color: Option<String>,
        #[serde(default = "default_bubble_font_size")]
        font_size: f32,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    SfxText {
        id: String,
        at: [f32; 2],
        text: String,
        #[serde(default = "default_sfx_font_size")]
        font_size: f32,
        #[serde(default)]
        tilt_deg: f32,
        #[serde(default)]
        arc_bend: f32,
        #[serde(default = "default_sfx_fill")]
        fill_color: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill_color_bottom: Option<String>,
        #[serde(default = "default_sfx_outline")]
        outline_color: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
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
        center: [f32; 2],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        center_target_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        center_offset: Option<[f32; 2]>,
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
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
        at: [f32; 2],
        #[serde(default)]
        t_trigger: f32,
        #[serde(default)]
        style: ImpactBurstStyle,
        #[serde(default = "default_burst_force")]
        force: f32,
        #[serde(default = "default_burst_count")]
        count: u32,
        #[serde(default = "default_burst_seed")]
        seed: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ground_y: Option<f32>,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    Panel {
        id: String,
        polygon: Vec<[f32; 2]>,
        #[serde(default = "default_panel_border_width")]
        border_width: f32,
        #[serde(default = "default_panel_border_color")]
        border_color: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gutter_color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bg_color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        screentone: Option<ScreentoneKind>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        clip_children: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        popout_children: Vec<String>,
        #[serde(default, skip_serializing_if = "Track::is_empty")]
        scroll_offset: Track<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shatter_at: Option<f32>,
        #[serde(default = "default_panel_shatter_force")]
        shatter_force: f32,
        #[serde(default = "default_burst_seed")]
        seed: u64,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
    BoneRig {
        id: String,
        at: [f32; 2],
        #[serde(default = "default_vec_scale")]
        scale: [f32; 2],
        #[serde(default)]
        rot_deg: f32,
        #[serde(default)]
        bones: Vec<BoneDef>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ik_constraints: Vec<RigIkConstraint>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attachments: Vec<RigAttachment>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        verlet_chains: Vec<RigVerletChainSpec>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        face_rig: Option<FaceRigSpec>,
        #[serde(default, flatten)]
        meta: LayerMeta,
    },
}

fn default_panel_border_width() -> f32 {
    10.0
}
fn default_panel_border_color() -> String {
    "#0A0A0D".to_string()
}
fn default_panel_shatter_force() -> f32 {
    1.25
}

impl SchematicNode {
    pub fn id(&self) -> &str {
        match self {
            SchematicNode::Pipe { id, .. }
            | SchematicNode::Chamber { id, .. }
            | SchematicNode::GlassBottle { id, .. }
            | SchematicNode::MembraneOrb { id, .. }
            | SchematicNode::Vessel { id, .. }
            | SchematicNode::TissueLayer { id, .. }
            | SchematicNode::CutawayLens { id, .. }
            | SchematicNode::Neuron { id, .. }
            | SchematicNode::SynapseReceptor { id, .. }
            | SchematicNode::DnaHelix { id, .. }
            | SchematicNode::Arrow { id, .. }
            | SchematicNode::CalloutBox { id, .. }
            | SchematicNode::Waveform { id, .. }
            | SchematicNode::Bracket { id, .. }
            | SchematicNode::Sprite { id, .. }
            | SchematicNode::ParticleEmitter { id, .. }
            | SchematicNode::AttractorSwarm { id, .. }
            | SchematicNode::StormClouds { id, .. }
            | SchematicNode::Lightning { id, .. }
            | SchematicNode::Rain { id, .. }
            | SchematicNode::Sakura { id, .. }
            | SchematicNode::VectorPath { id, .. }
            | SchematicNode::SpeechBubble { id, .. }
            | SchematicNode::SfxText { id, .. }
            | SchematicNode::ActionBackdrop { id, .. }
            | SchematicNode::ImpactBurst { id, .. }
            | SchematicNode::Panel { id, .. }
            | SchematicNode::BoneRig { id, .. } => id.as_str(),
        }
    }

    pub fn meta(&self) -> &LayerMeta {
        match self {
            SchematicNode::Pipe { meta, .. }
            | SchematicNode::Chamber { meta, .. }
            | SchematicNode::GlassBottle { meta, .. }
            | SchematicNode::MembraneOrb { meta, .. }
            | SchematicNode::Vessel { meta, .. }
            | SchematicNode::TissueLayer { meta, .. }
            | SchematicNode::CutawayLens { meta, .. }
            | SchematicNode::Neuron { meta, .. }
            | SchematicNode::SynapseReceptor { meta, .. }
            | SchematicNode::DnaHelix { meta, .. }
            | SchematicNode::Arrow { meta, .. }
            | SchematicNode::CalloutBox { meta, .. }
            | SchematicNode::Waveform { meta, .. }
            | SchematicNode::Bracket { meta, .. }
            | SchematicNode::Sprite { meta, .. }
            | SchematicNode::ParticleEmitter { meta, .. }
            | SchematicNode::AttractorSwarm { meta, .. }
            | SchematicNode::StormClouds { meta, .. }
            | SchematicNode::Lightning { meta, .. }
            | SchematicNode::Rain { meta, .. }
            | SchematicNode::Sakura { meta, .. }
            | SchematicNode::VectorPath { meta, .. }
            | SchematicNode::SpeechBubble { meta, .. }
            | SchematicNode::SfxText { meta, .. }
            | SchematicNode::ActionBackdrop { meta, .. }
            | SchematicNode::ImpactBurst { meta, .. }
            | SchematicNode::Panel { meta, .. }
            | SchematicNode::BoneRig { meta, .. } => meta,
        }
    }

    pub fn meta_mut(&mut self) -> &mut LayerMeta {
        match self {
            SchematicNode::Pipe { meta, .. }
            | SchematicNode::Chamber { meta, .. }
            | SchematicNode::GlassBottle { meta, .. }
            | SchematicNode::MembraneOrb { meta, .. }
            | SchematicNode::Vessel { meta, .. }
            | SchematicNode::TissueLayer { meta, .. }
            | SchematicNode::CutawayLens { meta, .. }
            | SchematicNode::Neuron { meta, .. }
            | SchematicNode::SynapseReceptor { meta, .. }
            | SchematicNode::DnaHelix { meta, .. }
            | SchematicNode::Arrow { meta, .. }
            | SchematicNode::CalloutBox { meta, .. }
            | SchematicNode::Waveform { meta, .. }
            | SchematicNode::Bracket { meta, .. }
            | SchematicNode::Sprite { meta, .. }
            | SchematicNode::ParticleEmitter { meta, .. }
            | SchematicNode::AttractorSwarm { meta, .. }
            | SchematicNode::StormClouds { meta, .. }
            | SchematicNode::Lightning { meta, .. }
            | SchematicNode::Rain { meta, .. }
            | SchematicNode::Sakura { meta, .. }
            | SchematicNode::VectorPath { meta, .. }
            | SchematicNode::SpeechBubble { meta, .. }
            | SchematicNode::SfxText { meta, .. }
            | SchematicNode::ActionBackdrop { meta, .. }
            | SchematicNode::ImpactBurst { meta, .. }
            | SchematicNode::Panel { meta, .. }
            | SchematicNode::BoneRig { meta, .. } => meta,
        }
    }

    /// Returns the default geometric pivot / anchor origin used by `TransformTrack`.
    pub fn anchor_origin(&self) -> [f32; 2] {
        match self {
            SchematicNode::Chamber { center, .. }
            | SchematicNode::GlassBottle { center, .. }
            | SchematicNode::MembraneOrb { center, .. }
            | SchematicNode::CutawayLens { center, .. }
            | SchematicNode::SynapseReceptor { center, .. }
            | SchematicNode::Sprite { center, .. }
            | SchematicNode::ParticleEmitter { center, .. }
            | SchematicNode::AttractorSwarm { center, .. }
            | SchematicNode::VectorPath { at: center, .. }
            | SchematicNode::SpeechBubble { at: center, .. }
            | SchematicNode::SfxText { at: center, .. }
            | SchematicNode::ActionBackdrop { center, .. }
            | SchematicNode::ImpactBurst { at: center, .. }
            | SchematicNode::BoneRig { at: center, .. } => *center,
            SchematicNode::Panel { polygon, .. } => {
                if polygon.is_empty() {
                    [0.0, 0.0]
                } else {
                    let sx: f32 = polygon.iter().map(|p| p[0]).sum();
                    let sy: f32 = polygon.iter().map(|p| p[1]).sum();
                    [sx / polygon.len() as f32, sy / polygon.len() as f32]
                }
            }
            SchematicNode::StormClouds { .. }
            | SchematicNode::Rain { .. }
            | SchematicNode::Sakura { .. } => [0.0, 0.0],
            SchematicNode::Pipe { points, .. } | SchematicNode::Vessel { points, .. } => {
                if points.is_empty() {
                    [0.0, 0.0]
                } else {
                    let sx: f32 = points.iter().map(|p| p[0]).sum();
                    let sy: f32 = points.iter().map(|p| p[1]).sum();
                    [sx / points.len() as f32, sy / points.len() as f32]
                }
            }
            SchematicNode::TissueLayer { rect, .. }
            | SchematicNode::CalloutBox { rect, .. }
            | SchematicNode::Waveform { rect, .. } => [rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5],
            SchematicNode::Neuron { soma, axon_end, .. } => {
                [(soma[0] + axon_end[0]) * 0.5, (soma[1] + axon_end[1]) * 0.5]
            }
            SchematicNode::DnaHelix { from, to, .. }
            | SchematicNode::Arrow { from, to, .. }
            | SchematicNode::Bracket { from, to, .. }
            | SchematicNode::Lightning { from, to, .. } => {
                [(from[0] + to[0]) * 0.5, (from[1] + to[1]) * 0.5]
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorStyle {
    MinimalInk,
    Kurzgesagt,
    StylizedInk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Headgear {
    None,
    Visor,
    Hood,
    Helm,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActorSpec {
    pub id: String,
    pub base_pos: [f32; 2], // foot center on floor
    pub height: f32,        // e.g. 260.0 px
    #[serde(default = "default_facing")]
    pub facing: f32, // 1.0 = right, -1.0 = left
    #[serde(default)]
    pub scarf_len: f32, // e.g. 170.0 px
    #[serde(default)]
    pub has_blade: bool,
    #[serde(default)]
    pub accent: AccentColor,
    #[serde(default)]
    pub style: Option<ActorStyle>,
    #[serde(default)]
    pub headgear: Option<Headgear>,
    #[serde(default)]
    pub actions: Vec<ActionEvent>,
    #[serde(default, flatten)]
    pub meta: LayerMeta,
}

impl ActorSpec {
    pub fn resolved_style(&self) -> ActorStyle {
        self.style.unwrap_or(ActorStyle::MinimalInk)
    }

    pub fn resolved_headgear(&self) -> Headgear {
        match self.headgear {
            Some(hg) => hg,
            None => match self.resolved_style() {
                ActorStyle::MinimalInk => Headgear::None,
                ActorStyle::Kurzgesagt | ActorStyle::StylizedInk => Headgear::Visor,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionEvent {
    pub t_start: f32,
    pub t_end: f32,
    #[serde(default)]
    pub facing: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stepped_fps: Option<f32>,
    #[serde(flatten)]
    pub kind: ActionKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GaitMode {
    #[default]
    Auto,
    Walk,
    Run,
    FlashStep,
}

/// Elemental VFX style for Sakuga blade slashes (Step 7.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElementKind {
    #[default]
    None,
    Water,
    Fire,
    Lightning,
    Shadow,
}

impl ElementKind {
    pub fn is_none(&self) -> bool {
        matches!(self, ElementKind::None)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ActionKind {
    Idle,
    Crouch {
        #[serde(default = "default_crouch_depth")]
        depth: f32,
    },
    JumpArc {
        to: [f32; 2],
        apex_height: f32,
        #[serde(default = "default_squash")]
        squash: f32,
    },
    Dash {
        to: [f32; 2],
        #[serde(default = "default_lean")]
        lean: f32,
        #[serde(default)]
        gait: GaitMode,
    },
    Slash {
        angle_deg: f32,
        #[serde(default = "default_slash_radius")]
        radius: f32,
        #[serde(default)]
        hitstop_frames: u32,
        #[serde(default)]
        impact_flash_frames: u32,
        #[serde(default, skip_serializing_if = "ElementKind::is_none")]
        element: ElementKind,
        #[serde(default, skip_serializing_if = "is_zero_u8")]
        smear_echoes: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trail_dt: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        impact_frame_style: Option<ImpactFrameStyle>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        impact_spot_color: Option<String>,
    },
    LandSlam {
        #[serde(default = "default_squash")]
        squash: f32,
        #[serde(default = "default_dust")]
        dust_count: u32,
    },
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}
fn default_crouch_depth() -> f32 {
    0.38
}
fn default_squash() -> f32 {
    0.32
}
fn default_lean() -> f32 {
    0.45
}
fn default_slash_radius() -> f32 {
    210.0
}
fn default_dust() -> u32 {
    18
}

fn validate_break_event(be: &BreakEvent, label: &str, errs: &mut Vec<String>) {
    if !be.crack_at.is_finite() || be.crack_at < 0.0 {
        errs.push(format!(
            "{}: break_event.crack_at must be finite and >= 0.0 (got {})",
            label, be.crack_at
        ));
    }
    if !be.break_at.is_finite() || be.break_at < be.crack_at {
        errs.push(format!(
            "{}: break_event.break_at ({}) must be finite and >= crack_at ({})",
            label, be.break_at, be.crack_at
        ));
    }
    if let Some(f) = be.force {
        if !f.is_finite() || f <= 0.0 {
            errs.push(format!(
                "{}: break_event.force must be finite and > 0.0 (got {})",
                label, f
            ));
        }
    }
    if let Some([ix, iy]) = be.impact_point {
        if !ix.is_finite() || !iy.is_finite() {
            errs.push(format!(
                "{}: break_event.impact_point must be finite (got [{}, {}])",
                label, ix, iy
            ));
        }
    }
}

impl Scene {
    /// Resolves the active 2.5D parallax depth preset for `theme`.
    pub fn resolved_depth_preset(&self, theme: Theme) -> DepthPreset {
        if !self.parallax {
            return DepthPreset::None;
        }
        match self.depth_preset {
            DepthPreset::Auto => {
                let has_bio = !self.bio_agents.is_empty()
                    || self.schematics.iter().any(|n| {
                        matches!(
                            n,
                            SchematicNode::Vessel { .. }
                                | SchematicNode::TissueLayer { .. }
                                | SchematicNode::Neuron { .. }
                                | SchematicNode::SynapseReceptor { .. }
                                | SchematicNode::DnaHelix { .. }
                        )
                    });
                if has_bio {
                    DepthPreset::Microscopic
                } else if theme == Theme::Blueprint {
                    DepthPreset::BlueprintCad
                } else {
                    DepthPreset::Industrial
                }
            }
            other => other,
        }
    }

    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errs = Vec::new();
        if self.width < 128 || self.height < 128 {
            errs.push(format!(
                "Invalid resolution {}x{} (must be >= 128x128)",
                self.width, self.height
            ));
        }
        if self.width > 7680 || self.height > 4320 {
            errs.push(format!(
                "Invalid resolution {}x{} (must be <= 7680x4320)",
                self.width, self.height
            ));
        }
        if self.fps == 0 || self.fps > 120 {
            errs.push(format!("Invalid fps {} (must be 1..=120)", self.fps));
        }
        if !self.duration.is_finite() || self.duration <= 0.0 {
            errs.push(format!("Invalid duration {} (must be > 0)", self.duration));
        }

        for (i, cam) in self.camera.iter().enumerate() {
            if cam.t_start < 0.0 || cam.t_end <= cam.t_start {
                errs.push(format!(
                    "camera[{}]: invalid time range {}..{}",
                    i, cam.t_start, cam.t_end
                ));
            }
            if !cam.zoom.is_finite() || cam.zoom < 0.1 || cam.zoom > 10.0 {
                errs.push(format!(
                    "camera[{}]: invalid zoom {} (must be 0.1..=10.0)",
                    i, cam.zoom
                ));
            }
            if !cam.fov_deg.is_finite() || (cam.fov_deg != 0.0 && !(10.0..=140.0).contains(&cam.fov_deg)) {
                errs.push(format!(
                    "camera[{}]: invalid fov_deg {} (must be 0.0 or 10.0..=140.0)",
                    i, cam.fov_deg
                ));
            }
            if !cam.cam_z.is_finite() || !cam.tilt_deg.is_finite() || !cam.focus_z.is_finite() {
                errs.push(format!("camera[{}]: cam_z/tilt_deg/focus_z must be finite", i));
            }
            if !cam.aperture.is_finite() || cam.aperture < 0.0 {
                errs.push(format!("camera[{}]: aperture must be finite and >= 0.0 (got {})", i, cam.aperture));
            }
            if let Some(ref p) = cam.path {
                p.validate_finite(
                    &format!("camera[{}].path", i),
                    |v| v[0].is_finite() && v[1].is_finite() && v[2].is_finite(),
                    &mut errs,
                );
            }
        }

        for (i, node) in self.schematics.iter().enumerate() {
            match node {
                SchematicNode::Pipe {
                    id, points, radius, ..
                } => {
                    if points.len() < 2 {
                        errs.push(format!("schematics[{}] pipe '{}': needs >= 2 points", i, id));
                    }
                    if *radius <= 1.0 {
                        errs.push(format!("schematics[{}] pipe '{}': radius must be > 1.0", i, id));
                    }
                }
                SchematicNode::Chamber {
                    id,
                    width,
                    height,
                    break_event,
                    ..
                } => {
                    if *width <= 4.0 || *height <= 4.0 {
                        errs.push(format!(
                            "schematics[{}] chamber '{}': width/height must be > 4.0",
                            i, id
                        ));
                    }
                    if let Some(be) = break_event {
                        validate_break_event(
                            be,
                            &format!("schematics[{}] chamber '{}'", i, id),
                            &mut errs,
                        );
                    }
                }
                SchematicNode::GlassBottle {
                    id,
                    width,
                    height,
                    fill_level,
                    break_event,
                    ..
                } => {
                    if *width <= 4.0 || *height <= 4.0 {
                        errs.push(format!(
                            "schematics[{}] glass_bottle '{}': width/height must be > 4.0",
                            i, id
                        ));
                    }
                    if !fill_level.is_finite() || !(0.0..=1.0).contains(fill_level) {
                        errs.push(format!(
                            "schematics[{}] glass_bottle '{}': fill_level must be in 0.0..=1.0 (got {})",
                            i, id, fill_level
                        ));
                    }
                    if let Some(be) = break_event {
                        validate_break_event(
                            be,
                            &format!("schematics[{}] glass_bottle '{}'", i, id),
                            &mut errs,
                        );
                    }
                }
                SchematicNode::MembraneOrb {
                    id,
                    radius,
                    wobble_hz,
                    break_event,
                    ..
                } => {
                    if *radius <= 4.0 {
                        errs.push(format!(
                            "schematics[{}] membrane_orb '{}': radius must be > 4.0",
                            i, id
                        ));
                    }
                    if !wobble_hz.is_finite() || *wobble_hz < 0.0 {
                        errs.push(format!(
                            "schematics[{}] membrane_orb '{}': wobble_hz must be finite and >= 0.0",
                            i, id
                        ));
                    }
                    if let Some(be) = break_event {
                        validate_break_event(
                            be,
                            &format!("schematics[{}] membrane_orb '{}'", i, id),
                            &mut errs,
                        );
                    }
                }
                SchematicNode::CalloutBox {
                    id,
                    rect,
                    t_start,
                    t_end,
                    ..
                } => {
                    if rect[2] <= 4.0 || rect[3] <= 4.0 {
                        errs.push(format!(
                            "schematics[{}] callout_box '{}': w/h must be > 4.0",
                            i, id
                        ));
                    }
                    if let Some(ts) = t_start {
                        if !ts.is_finite() || *ts < 0.0 {
                            errs.push(format!(
                                "schematics[{}] callout_box '{}': t_start must be finite and >= 0.0 (got {})",
                                i, id, ts
                            ));
                        }
                    }
                    if let Some(te) = t_end {
                        if !te.is_finite() || *te < 0.0 {
                            errs.push(format!(
                                "schematics[{}] callout_box '{}': t_end must be finite and >= 0.0 (got {})",
                                i, id, te
                            ));
                        }
                    }
                    if let (Some(ts), Some(te)) = (t_start, t_end) {
                        if ts.is_finite() && te.is_finite() && *te <= *ts {
                            errs.push(format!(
                                "schematics[{}] callout_box '{}': t_end ({}) must be > t_start ({})",
                                i, id, te, ts
                            ));
                        }
                    }
                }
                SchematicNode::Waveform {
                    id,
                    rect,
                    freq_hz,
                    spike_at,
                    spikes,
                    ..
                } => {
                    if rect[2] <= 4.0 || rect[3] <= 4.0 {
                        errs.push(format!(
                            "schematics[{}] waveform '{}': w/h must be > 4.0",
                            i, id
                        ));
                    }
                    if !freq_hz.is_finite() || *freq_hz < 0.0 {
                        errs.push(format!(
                            "schematics[{}] waveform '{}': freq_hz must be finite and >= 0.0",
                            i, id
                        ));
                    }
                    if let Some(t) = spike_at {
                        if !t.is_finite() || *t < 0.0 {
                            errs.push(format!(
                                "schematics[{}] waveform '{}': spike_at must be finite and >= 0.0 (got {})",
                                i, id, t
                            ));
                        }
                    }
                    for (si, &t) in spikes.iter().enumerate() {
                        if !t.is_finite() || t < 0.0 {
                            errs.push(format!(
                                "schematics[{}] waveform '{}': spikes[{}] must be finite and >= 0.0 (got {})",
                                i, id, si, t
                            ));
                        }
                    }
                }
                SchematicNode::Bracket {
                    id,
                    from,
                    to,
                    offset,
                    ..
                } => {
                    let span = (to[0] - from[0]).hypot(to[1] - from[1]);
                    if !span.is_finite() || span <= 1.0 {
                        errs.push(format!(
                            "schematics[{}] bracket '{}': span must be > 1.0",
                            i, id
                        ));
                    }
                    if !offset.is_finite() {
                        errs.push(format!(
                            "schematics[{}] bracket '{}': offset must be finite",
                            i, id
                        ));
                    }
                }
                SchematicNode::Vessel {
                    id, points, radius, ..
                } => {
                    if points.len() < 2 {
                        errs.push(format!(
                            "schematics[{}] vessel '{}': needs >= 2 points",
                            i, id
                        ));
                    }
                    if points
                        .iter()
                        .any(|p| !p[0].is_finite() || !p[1].is_finite())
                    {
                        errs.push(format!(
                            "schematics[{}] vessel '{}': points must be finite",
                            i, id
                        ));
                    }
                    if !radius.is_finite() || *radius <= 2.0 {
                        errs.push(format!(
                            "schematics[{}] vessel '{}': radius must be finite and > 2.0",
                            i, id
                        ));
                    }
                }
                SchematicNode::TissueLayer {
                    id,
                    rect,
                    rows,
                    breach_x,
                    breach_width,
                    ..
                } => {
                    if !rect.iter().all(|v| v.is_finite()) || rect[2] <= 4.0 || rect[3] <= 4.0 {
                        errs.push(format!(
                            "schematics[{}] tissue_layer '{}': rect w/h must be finite and > 4.0",
                            i, id
                        ));
                    }
                    if *rows == 0 {
                        errs.push(format!(
                            "schematics[{}] tissue_layer '{}': rows must be >= 1",
                            i, id
                        ));
                    }
                    if let Some(bx) = breach_x {
                        if !bx.is_finite() {
                            errs.push(format!(
                                "schematics[{}] tissue_layer '{}': breach_x must be finite",
                                i, id
                            ));
                        }
                    }
                    if !breach_width.is_finite() || *breach_width < 0.0 {
                        errs.push(format!(
                            "schematics[{}] tissue_layer '{}': breach_width must be finite and >= 0.0",
                            i, id
                        ));
                    }
                }
                SchematicNode::CutawayLens {
                    id, center, radius, ..
                } => {
                    if !center[0].is_finite() || !center[1].is_finite() {
                        errs.push(format!(
                            "schematics[{}] cutaway_lens '{}': center must be finite",
                            i, id
                        ));
                    }
                    if !radius.is_finite() || *radius <= 4.0 {
                        errs.push(format!(
                            "schematics[{}] cutaway_lens '{}': radius must be finite and > 4.0",
                            i, id
                        ));
                    }
                }
                SchematicNode::Neuron {
                    id,
                    soma,
                    axon_end,
                    radius,
                    myelin_segments,
                    impulse_times,
                    impulse_duration,
                    ..
                } => {
                    if !soma[0].is_finite()
                        || !soma[1].is_finite()
                        || !axon_end[0].is_finite()
                        || !axon_end[1].is_finite()
                    {
                        errs.push(format!(
                            "schematics[{}] neuron '{}': soma/axon_end must be finite",
                            i, id
                        ));
                    } else {
                        let span = (axon_end[0] - soma[0]).hypot(axon_end[1] - soma[1]);
                        if !span.is_finite() || span <= 20.0 {
                            errs.push(format!(
                                "schematics[{}] neuron '{}': axon span must be > 20.0 (got {})",
                                i, id, span
                            ));
                        }
                    }
                    if !radius.is_finite() || *radius <= 8.0 {
                        errs.push(format!(
                            "schematics[{}] neuron '{}': radius must be finite and > 8.0 (got {})",
                            i, id, radius
                        ));
                    }
                    if *myelin_segments < 1 {
                        errs.push(format!(
                            "schematics[{}] neuron '{}': myelin_segments must be >= 1",
                            i, id
                        ));
                    }
                    if !impulse_duration.is_finite() || *impulse_duration <= 0.0 {
                        errs.push(format!(
                            "schematics[{}] neuron '{}': impulse_duration must be finite and > 0.0 (got {})",
                            i, id, impulse_duration
                        ));
                    }
                    for (ti, &it) in impulse_times.iter().enumerate() {
                        if !it.is_finite() || it < 0.0 {
                            errs.push(format!(
                                "schematics[{}] neuron '{}': impulse_times[{}] must be finite and >= 0.0 (got {})",
                                i, id, ti, it
                            ));
                        }
                    }
                }
                SchematicNode::SynapseReceptor {
                    id,
                    center,
                    width,
                    dock_at,
                    open_duration,
                    ..
                } => {
                    if !center[0].is_finite() || !center[1].is_finite() {
                        errs.push(format!(
                            "schematics[{}] synapse_receptor '{}': center must be finite",
                            i, id
                        ));
                    }
                    if !width.is_finite() || *width <= 40.0 {
                        errs.push(format!(
                            "schematics[{}] synapse_receptor '{}': width must be finite and > 40.0 (got {})",
                            i, id, width
                        ));
                    }
                    if !open_duration.is_finite() || *open_duration <= 0.0 {
                        errs.push(format!(
                            "schematics[{}] synapse_receptor '{}': open_duration must be finite and > 0.0 (got {})",
                            i, id, open_duration
                        ));
                    }
                    if let Some(da) = dock_at {
                        if !da.is_finite() || *da < 0.0 {
                            errs.push(format!(
                                "schematics[{}] synapse_receptor '{}': dock_at must be finite and >= 0.0 (got {})",
                                i, id, da
                            ));
                        }
                    }
                }
                SchematicNode::DnaHelix {
                    id,
                    from,
                    to,
                    width,
                    turns,
                    spin_hz,
                    unzip_at,
                    unzip_duration,
                    ..
                } => {
                    if !from[0].is_finite()
                        || !from[1].is_finite()
                        || !to[0].is_finite()
                        || !to[1].is_finite()
                    {
                        errs.push(format!(
                            "schematics[{}] dna_helix '{}': from/to must be finite",
                            i, id
                        ));
                    } else {
                        let span = (to[0] - from[0]).hypot(to[1] - from[1]);
                        if !span.is_finite() || span <= 24.0 {
                            errs.push(format!(
                                "schematics[{}] dna_helix '{}': span must be > 24.0 (got {})",
                                i, id, span
                            ));
                        }
                    }
                    if !width.is_finite() || *width <= 12.0 {
                        errs.push(format!(
                            "schematics[{}] dna_helix '{}': width must be finite and > 12.0 (got {})",
                            i, id, width
                        ));
                    }
                    if !turns.is_finite() || *turns <= 0.25 {
                        errs.push(format!(
                            "schematics[{}] dna_helix '{}': turns must be finite and > 0.25 (got {})",
                            i, id, turns
                        ));
                    }
                    if !spin_hz.is_finite() {
                        errs.push(format!(
                            "schematics[{}] dna_helix '{}': spin_hz must be finite (got {})",
                            i, id, spin_hz
                        ));
                    }
                    if !unzip_duration.is_finite() || *unzip_duration <= 0.0 {
                        errs.push(format!(
                            "schematics[{}] dna_helix '{}': unzip_duration must be finite and > 0.0 (got {})",
                            i, id, unzip_duration
                        ));
                    }
                    if let Some(ua) = unzip_at {
                        if !ua.is_finite() || *ua < 0.0 {
                            errs.push(format!(
                                "schematics[{}] dna_helix '{}': unzip_at must be finite and >= 0.0 (got {})",
                                i, id, ua
                            ));
                        }
                    }
                }
                SchematicNode::Arrow { .. } => {}
                SchematicNode::Sprite {
                    id,
                    src,
                    center,
                    size,
                    pivot,
                    rot_deg,
                    tint,
                    tint_amount,
                    shadow,
                    ken_burns,
                    ..
                } => {
                    let lbl = format!("schematics[{}] sprite '{}'", i, id);
                    if !center[0].is_finite() || !center[1].is_finite() {
                        errs.push(format!("{}: center must be finite", lbl));
                    }
                    if !pivot[0].is_finite() || !pivot[1].is_finite() {
                        errs.push(format!("{}: pivot must be finite", lbl));
                    }
                    if !rot_deg.is_finite() {
                        errs.push(format!("{}: rot_deg must be finite", lbl));
                    }
                    if !tint_amount.is_finite() || !(0.0..=1.0).contains(tint_amount) {
                        errs.push(format!("{}: tint_amount must be in 0.0..=1.0 (got {})", lbl, tint_amount));
                    }
                    if let Some([w, h]) = size {
                        if !w.is_finite() || !h.is_finite() || *w < 0.0 || *h < 0.0 || (*w <= 0.0 && *h <= 0.0) {
                            errs.push(format!("{}: size must be finite, non-negative, with at least one axis > 0", lbl));
                        }
                    }
                    if let Some(tc) = tint {
                        if let Err(e) = crate::subtitles::parse_subtitle_color(tc) {
                            errs.push(format!("{}: invalid tint color ({})", lbl, e));
                        }
                    }
                    if let Some(sh) = shadow {
                        if !sh.offset[0].is_finite() || !sh.offset[1].is_finite() {
                            errs.push(format!("{}: shadow.offset must be finite", lbl));
                        }
                        if !sh.blur.is_finite() || sh.blur < 0.0 {
                            errs.push(format!("{}: shadow.blur must be finite and >= 0.0", lbl));
                        }
                        if let Err(e) = crate::subtitles::parse_subtitle_color(&sh.color) {
                            errs.push(format!("{}: invalid shadow.color ({})", lbl, e));
                        }
                    }
                    if let Some(kb) = ken_burns {
                        if !kb.start_scale.is_finite()
                            || kb.start_scale <= 0.0
                            || !kb.end_scale.is_finite()
                            || kb.end_scale <= 0.0
                        {
                            errs.push(format!("{}: ken_burns start_scale/end_scale must be finite and > 0.0", lbl));
                        }
                        if !kb.start_offset[0].is_finite()
                            || !kb.start_offset[1].is_finite()
                            || !kb.end_offset[0].is_finite()
                            || !kb.end_offset[1].is_finite()
                        {
                            errs.push(format!("{}: ken_burns offsets must be finite", lbl));
                        }
                    }
                    if let Err(e) = crate::assets::validate_png_source(src, self.base_dir.as_deref()) {
                        errs.push(format!("{}: {}", lbl, e));
                    }
                }
                SchematicNode::ParticleEmitter {
                    id,
                    center,
                    draw_shape,
                    count,
                    lifetime,
                    size,
                    color_stops,
                    ..
                } => {
                    let lbl = format!("schematics[{}] particle_emitter '{}'", i, id);
                    if !center[0].is_finite() || !center[1].is_finite() {
                        errs.push(format!("{}: center must be finite", lbl));
                    }
                    if *count == 0 || *count > 10_000 {
                        errs.push(format!("{}: count must be in 1..=10000 (got {})", lbl, count));
                    }
                    if !lifetime.is_finite() || *lifetime <= 0.0 {
                        errs.push(format!("{}: lifetime must be finite and > 0.0 (got {})", lbl, lifetime));
                    }
                    if !size.is_finite() || *size <= 0.0 {
                        errs.push(format!("{}: size must be finite and > 0.0 (got {})", lbl, size));
                    }
                    for cs in color_stops {
                        if let Err(e) = crate::subtitles::parse_subtitle_color(cs) {
                            errs.push(format!("{}: invalid color_stop '{}' ({})", lbl, cs, e));
                        }
                    }
                    if let ParticleDrawShape::CustomSprite(src) = draw_shape {
                        if let Err(e) = crate::assets::validate_png_source(src, self.base_dir.as_deref()) {
                            errs.push(format!("{}: custom_sprite {}", lbl, e));
                        }
                    }
                }
                SchematicNode::AttractorSwarm {
                    id,
                    center,
                    count,
                    epsilon,
                    trail_len,
                    line_width,
                    custom_stops,
                    yaw_deg,
                    yaw_deg_per_s,
                    pitch_deg,
                    fov_deg,
                    scale,
                    time_scale,
                    prewarm_s,
                    ..
                } => {
                    let lbl = format!("schematics[{}] attractor_swarm '{}'", i, id);
                    if !center[0].is_finite() || !center[1].is_finite() {
                        errs.push(format!("{}: center must be finite", lbl));
                    }
                    if *count == 0 || *count > 5_000 {
                        errs.push(format!("{}: count must be in 1..=5000 (got {})", lbl, count));
                    }
                    if !epsilon.is_finite() || *epsilon < 0.0 {
                        errs.push(format!("{}: epsilon must be finite and >= 0.0 (got {})", lbl, epsilon));
                    }
                    if *trail_len > 240 {
                        errs.push(format!("{}: trail_len must be <= 240 (got {})", lbl, trail_len));
                    }
                    if !line_width.is_finite() || *line_width <= 0.0 {
                        errs.push(format!("{}: line_width must be finite and > 0.0 (got {})", lbl, line_width));
                    }
                    if !scale.is_finite() || *scale <= 0.0 {
                        errs.push(format!("{}: scale must be finite and > 0.0 (got {})", lbl, scale));
                    }
                    if !time_scale.is_finite() || *time_scale <= 0.0 {
                        errs.push(format!("{}: time_scale must be finite and > 0.0 (got {})", lbl, time_scale));
                    }
                    if !prewarm_s.is_finite() || !(0.0..=300.0).contains(prewarm_s) {
                        errs.push(format!("{}: prewarm_s must be finite and in 0.0..=300.0 (got {})", lbl, prewarm_s));
                    }
                    if !yaw_deg.is_finite() || !yaw_deg_per_s.is_finite() || !pitch_deg.is_finite() || !fov_deg.is_finite() {
                        errs.push(format!("{}: yaw/pitch/fov must be finite", lbl));
                    }
                    for cs in custom_stops {
                        if let Err(e) = crate::subtitles::parse_subtitle_color(cs) {
                            errs.push(format!("{}: invalid custom_stop '{}' ({})", lbl, cs, e));
                        }
                    }
                }
                SchematicNode::StormClouds {
                    id,
                    storminess,
                    storminess_track,
                    wind_speed,
                    coverage,
                    sky_height,
                    layers,
                    ..
                } => {
                    let lbl = format!("schematics[{}] storm_clouds '{}'", i, id);
                    if !storminess.is_finite() || !(0.0..=1.0).contains(storminess) {
                        errs.push(format!("{}: storminess must be in 0.0..=1.0 (got {})", lbl, storminess));
                    }
                    if !wind_speed.is_finite() {
                        errs.push(format!("{}: wind_speed must be finite (got {})", lbl, wind_speed));
                    }
                    if !coverage.is_finite() || !(0.1..=1.0).contains(coverage) {
                        errs.push(format!("{}: coverage must be in 0.1..=1.0 (got {})", lbl, coverage));
                    }
                    if !sky_height.is_finite() || !(0.15..=1.0).contains(sky_height) {
                        errs.push(format!("{}: sky_height must be in 0.15..=1.0 (got {})", lbl, sky_height));
                    }
                    if *layers == 0 || *layers > 6 {
                        errs.push(format!("{}: layers must be in 1..=6 (got {})", lbl, layers));
                    }
                    storminess_track.validate_finite(
                        &format!("{}.storminess_track", lbl),
                        |v| v.is_finite() && (0.0..=1.0).contains(v),
                        &mut errs,
                    );
                }
                SchematicNode::Lightning {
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
                    ..
                } => {
                    let lbl = format!("schematics[{}] lightning '{}'", i, id);
                    if !from[0].is_finite() || !from[1].is_finite() || !to[0].is_finite() || !to[1].is_finite() {
                        errs.push(format!("{}: from/to must be finite", lbl));
                    }
                    if let Err(e) = crate::subtitles::parse_subtitle_color(color) {
                        errs.push(format!("{}: invalid color '{}' ({})", lbl, color, e));
                    }
                    for (si, ts) in strike_at.iter().enumerate() {
                        if !ts.is_finite() || *ts < 0.0 {
                            errs.push(format!("{}: strike_at[{}] must be finite and >= 0.0 (got {})", lbl, si, ts));
                        }
                    }
                    if *flash_frames > 30 {
                        errs.push(format!("{}: flash_frames must be <= 30 (got {})", lbl, flash_frames));
                    }
                    if !duration.is_finite() || !(0.05..=5.0).contains(duration) {
                        errs.push(format!("{}: duration must be in 0.05..=5.0 (got {})", lbl, duration));
                    }
                    if *branch_depth > 5 {
                        errs.push(format!("{}: branch_depth must be <= 5 (got {})", lbl, branch_depth));
                    }
                    if !jaggedness.is_finite() || !(0.01..=1.0).contains(jaggedness) {
                        errs.push(format!("{}: jaggedness must be in 0.01..=1.0 (got {})", lbl, jaggedness));
                    }
                    if !width.is_finite() || !(0.5..=40.0).contains(width) {
                        errs.push(format!("{}: width must be in 0.5..=40.0 (got {})", lbl, width));
                    }
                    if !ambient_flash.is_finite() || !(0.0..=1.0).contains(ambient_flash) {
                        errs.push(format!("{}: ambient_flash must be in 0.0..=1.0 (got {})", lbl, ambient_flash));
                    }
                }
                SchematicNode::Rain {
                    id,
                    intensity,
                    angle_deg,
                    ground_y,
                    color,
                    ..
                } => {
                    let lbl = format!("schematics[{}] rain '{}'", i, id);
                    if !intensity.is_finite() || !(0.0..=2.5).contains(intensity) {
                        errs.push(format!("{}: intensity must be in 0.0..=2.5 (got {})", lbl, intensity));
                    }
                    if !angle_deg.is_finite() || !(-70.0..=70.0).contains(angle_deg) {
                        errs.push(format!("{}: angle_deg must be in -70.0..=70.0 (got {})", lbl, angle_deg));
                    }
                    if let Some(gy) = ground_y {
                        if !gy.is_finite() {
                            errs.push(format!("{}: ground_y must be finite (got {})", lbl, gy));
                        }
                    }
                    if let Err(e) = crate::subtitles::parse_subtitle_color(color) {
                        errs.push(format!("{}: invalid color '{}' ({})", lbl, color, e));
                    }
                }
                SchematicNode::VectorPath {
                    id,
                    d,
                    at,
                    scale,
                    rot_deg,
                    fill,
                    stroke,
                    clip_to,
                    trim_start,
                    trim_end,
                    pen_tip_color,
                    pen_tip_radius,
                    morph_to,
                    morph_t,
                    screentone,
                    ..
                } => {
                    let lbl = format!("schematics[{}] vector_path '{}'", i, id);
                    if let Err(e) = crate::vector::parse_svg_path(d) {
                        errs.push(format!("{}: {}", lbl, e));
                    }
                    if let Some(ref md) = morph_to {
                        if let Err(e) = crate::vector::parse_svg_path(md) {
                            errs.push(format!("{}.morph_to: {}", lbl, e));
                        }
                    }
                    if let Some(ref pc) = pen_tip_color {
                        if let Err(e) = crate::vector::resolve_paint_color(pc) {
                            errs.push(format!("{}.pen_tip_color: {}", lbl, e));
                        }
                    }
                    if !pen_tip_radius.is_finite() || *pen_tip_radius < 0.0 {
                        errs.push(format!("{}: pen_tip_radius must be finite and >= 0.0", lbl));
                    }
                    trim_start.validate_finite(&format!("{}.trim_start", lbl), |v| v.is_finite() && (0.0..=1.0).contains(v), &mut errs);
                    trim_end.validate_finite(&format!("{}.trim_end", lbl), |v| v.is_finite() && (0.0..=1.0).contains(v), &mut errs);
                    morph_t.validate_finite(&format!("{}.morph_t", lbl), |v| v.is_finite() && (0.0..=1.0).contains(v), &mut errs);
                    if !at[0].is_finite() || !at[1].is_finite() {
                        errs.push(format!("{}: at must be finite", lbl));
                    }
                    if !scale[0].is_finite() || !scale[1].is_finite() {
                        errs.push(format!("{}: scale must be finite", lbl));
                    }
                    if !rot_deg.is_finite() {
                        errs.push(format!("{}: rot_deg must be finite", lbl));
                    }
                    if let Some(f) = fill {
                        crate::vector::validate_paint_spec(f, &format!("{}.fill", lbl), &mut errs);
                    }
                    if let Some(st) = stroke {
                        crate::vector::validate_paint_spec(&st.color, &format!("{}.stroke.color", lbl), &mut errs);
                        if !st.width.is_finite() || st.width <= 0.0 {
                            errs.push(format!("{}: stroke.width must be finite and > 0.0 (got {})", lbl, st.width));
                        }
                    }
                    if let Some(st_kind) = screentone {
                        match st_kind {
                            ScreentoneKind::HalftoneDot { lpi, angle_deg, density, color } => {
                                if !lpi.is_finite() || *lpi <= 0.0 {
                                    errs.push(format!("{}.screentone.lpi must be finite and > 0.0", lbl));
                                }
                                if !angle_deg.is_finite() {
                                    errs.push(format!("{}.screentone.angle_deg must be finite", lbl));
                                }
                                if !density.is_finite() || !(0.0..=1.0).contains(density) {
                                    errs.push(format!("{}.screentone.density must be in 0.0..=1.0", lbl));
                                }
                                if let Err(e) = crate::vector::resolve_paint_color(color) {
                                    errs.push(format!("{}.screentone.color: {}", lbl, e));
                                }
                            }
                            ScreentoneKind::GradientTone {
                                from,
                                to,
                                start_density,
                                end_density,
                                lpi,
                                angle_deg,
                                color,
                            } => {
                                if !from[0].is_finite() || !from[1].is_finite() || !to[0].is_finite() || !to[1].is_finite() {
                                    errs.push(format!("{}.screentone endpoints must be finite", lbl));
                                }
                                if !start_density.is_finite() || !(0.0..=1.0).contains(start_density) {
                                    errs.push(format!("{}.screentone.start_density must be in 0.0..=1.0", lbl));
                                }
                                if !end_density.is_finite() || !(0.0..=1.0).contains(end_density) {
                                    errs.push(format!("{}.screentone.end_density must be in 0.0..=1.0", lbl));
                                }
                                if !lpi.is_finite() || *lpi <= 0.0 {
                                    errs.push(format!("{}.screentone.lpi must be finite and > 0.0", lbl));
                                }
                                if !angle_deg.is_finite() {
                                    errs.push(format!("{}.screentone.angle_deg must be finite", lbl));
                                }
                                if let Err(e) = crate::vector::resolve_paint_color(color) {
                                    errs.push(format!("{}.screentone.color: {}", lbl, e));
                                }
                            }
                            ScreentoneKind::CrossHatch { angle_a, angle_b, spacing, wobble, color } => {
                                if !angle_a.is_finite() {
                                    errs.push(format!("{}.screentone.angle_a must be finite", lbl));
                                }
                                if let Some(b) = angle_b {
                                    if !b.is_finite() {
                                        errs.push(format!("{}.screentone.angle_b must be finite", lbl));
                                    }
                                }
                                if !spacing.is_finite() || *spacing <= 0.0 {
                                    errs.push(format!("{}.screentone.spacing must be finite and > 0.0", lbl));
                                }
                                if !wobble.is_finite() || *wobble < 0.0 {
                                    errs.push(format!("{}.screentone.wobble must be finite and >= 0.0", lbl));
                                }
                                if let Err(e) = crate::vector::resolve_paint_color(color) {
                                    errs.push(format!("{}.screentone.color: {}", lbl, e));
                                }
                            }
                            ScreentoneKind::SandNoiseTone { density, grain_size, color, .. } => {
                                if !density.is_finite() || !(0.0..=1.0).contains(density) {
                                    errs.push(format!("{}.screentone.density must be in 0.0..=1.0", lbl));
                                }
                                if !grain_size.is_finite() || *grain_size <= 0.0 {
                                    errs.push(format!("{}.screentone.grain_size must be finite and > 0.0", lbl));
                                }
                                if let Err(e) = crate::vector::resolve_paint_color(color) {
                                    errs.push(format!("{}.screentone.color: {}", lbl, e));
                                }
                            }
                        }
                    }
                    if let Some(cid) = clip_to {
                        if cid == id {
                            errs.push(format!("{}: clip_to cannot reference itself ('{}')", lbl, cid));
                        } else {
                            let exists = self.schematics.iter().any(|n| {
                                matches!(n, SchematicNode::VectorPath { id: nid, .. } if nid == cid)
                            });
                            if !exists {
                                errs.push(format!("{}: clip_to target '{}' is not an existing vector_path id", lbl, cid));
                            }
                        }
                    }
                }
                SchematicNode::SpeechBubble {
                    id,
                    at,
                    size,
                    style_color,
                    bg_color,
                    font_size,
                    tail_to,
                    ..
                } => {
                    let lbl = format!("schematics[{}] speech_bubble '{}'", i, id);
                    if !at[0].is_finite() || !at[1].is_finite() {
                        errs.push(format!("{}: at must be finite", lbl));
                    }
                    if let Some(sz) = size {
                        if !sz[0].is_finite() || !sz[1].is_finite() || sz[0] <= 4.0 || sz[1] <= 4.0 {
                            errs.push(format!("{}: size must be finite and > 4.0 (got {:?})", lbl, sz));
                        }
                    }
                    if !font_size.is_finite() || *font_size <= 4.0 {
                        errs.push(format!("{}: font_size must be finite and > 4.0 (got {})", lbl, font_size));
                    }
                    if let Some(tt) = tail_to {
                        if !tt[0].is_finite() || !tt[1].is_finite() {
                            errs.push(format!("{}: tail_to must be finite", lbl));
                        }
                    }
                    if let Some(sc) = style_color {
                        if let Err(e) = crate::subtitles::parse_subtitle_color(sc) {
                            errs.push(format!("{}: invalid style_color '{}' ({})", lbl, sc, e));
                        }
                    }
                    if let Some(bc) = bg_color {
                        if let Err(e) = crate::subtitles::parse_subtitle_color(bc) {
                            errs.push(format!("{}: invalid bg_color '{}' ({})", lbl, bc, e));
                        }
                    }
                }
                SchematicNode::SfxText {
                    id,
                    at,
                    font_size,
                    tilt_deg,
                    arc_bend,
                    fill_color,
                    fill_color_bottom,
                    outline_color,
                    inner_outline_color,
                    jitter,
                    shake_amp,
                    ..
                } => {
                    let lbl = format!("schematics[{}] sfx_text '{}'", i, id);
                    if !at[0].is_finite() || !at[1].is_finite() {
                        errs.push(format!("{}: at must be finite", lbl));
                    }
                    if !font_size.is_finite() || !(8.0..=400.0).contains(font_size) {
                        errs.push(format!("{}: font_size must be in 8.0..=400.0 (got {})", lbl, font_size));
                    }
                    if !tilt_deg.is_finite() || !arc_bend.is_finite() || !jitter.is_finite() || !shake_amp.is_finite() {
                        errs.push(format!("{}: tilt_deg/arc_bend/jitter/shake_amp must be finite", lbl));
                    }
                    if let Err(e) = crate::vector::resolve_paint_color(fill_color) {
                        errs.push(format!("{}: invalid fill_color '{}' ({})", lbl, fill_color, e));
                    }
                    if let Some(fb) = fill_color_bottom {
                        if let Err(e) = crate::vector::resolve_paint_color(fb) {
                            errs.push(format!("{}: invalid fill_color_bottom '{}' ({})", lbl, fb, e));
                        }
                    }
                    if let Err(e) = crate::vector::resolve_paint_color(outline_color) {
                        errs.push(format!("{}: invalid outline_color '{}' ({})", lbl, outline_color, e));
                    }
                    if let Some(ic) = inner_outline_color {
                        if let Err(e) = crate::vector::resolve_paint_color(ic) {
                            errs.push(format!("{}: invalid inner_outline_color '{}' ({})", lbl, ic, e));
                        }
                    }
                }
                SchematicNode::Sakura {
                    id,
                    count,
                    wind_x,
                    fall_speed,
                    size,
                    color,
                    secondary_color,
                    ..
                } => {
                    let lbl = format!("schematics[{}] sakura '{}'", i, id);
                    if *count == 0 || *count > 2000 {
                        errs.push(format!("{}: count must be in 1..=2000 (got {})", lbl, count));
                    }
                    if !wind_x.is_finite() || !fall_speed.is_finite() {
                        errs.push(format!("{}: wind_x/fall_speed must be finite", lbl));
                    }
                    if !size.is_finite() || !(0.5..=80.0).contains(size) {
                        errs.push(format!("{}: size must be in 0.5..=80.0 (got {})", lbl, size));
                    }
                    if let Err(e) = crate::subtitles::parse_subtitle_color(color) {
                        errs.push(format!("{}: invalid color '{}' ({})", lbl, color, e));
                    }
                    if let Some(sc) = secondary_color {
                        if let Err(e) = crate::subtitles::parse_subtitle_color(sc) {
                            errs.push(format!("{}: invalid secondary_color '{}' ({})", lbl, sc, e));
                        }
                    }
                }
                SchematicNode::ActionBackdrop {
                    id,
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
                    ..
                } => {
                    let lbl = format!("schematics[{}] action_backdrop '{}'", i, id);
                    if !center[0].is_finite() || !center[1].is_finite() {
                        errs.push(format!("{}: center must be finite", lbl));
                    }
                    if !inner_radius.is_finite() || *inner_radius < 0.0 {
                        errs.push(format!("{}: inner_radius must be finite and >= 0.0", lbl));
                    }
                    if *line_count == 0 || *line_count > 1000 {
                        errs.push(format!("{}: line_count must be in 1..=1000 (got {})", lbl, line_count));
                    }
                    if !thickness.is_finite() || *thickness <= 0.0 {
                        errs.push(format!("{}: thickness must be finite and > 0.0", lbl));
                    }
                    if !density_jitter.is_finite() || !(0.0..=1.0).contains(density_jitter) {
                        errs.push(format!("{}: density_jitter must be in 0.0..=1.0", lbl));
                    }
                    if !boil_fps.is_finite() || *boil_fps < 0.0 {
                        errs.push(format!("{}: boil_fps must be finite and >= 0.0", lbl));
                    }
                    if !angle_deg.is_finite() || !speed.is_finite() {
                        errs.push(format!("{}: angle_deg/speed must be finite", lbl));
                    }
                    if *spike_count < 4 || *spike_count > 500 {
                        errs.push(format!("{}: spike_count must be in 4..=500 (got {})", lbl, spike_count));
                    }
                    if !divider_width.is_finite() || *divider_width < 0.0 {
                        errs.push(format!("{}: divider_width must be finite and >= 0.0", lbl));
                    }
                    if let Some(c) = color {
                        if let Err(e) = crate::vector::resolve_paint_color(c) {
                            errs.push(format!("{}: invalid color '{}' ({})", lbl, c, e));
                        }
                    }
                    if let Some(bc) = bg_color {
                        if let Err(e) = crate::vector::resolve_paint_color(bc) {
                            errs.push(format!("{}: invalid bg_color '{}' ({})", lbl, bc, e));
                        }
                    }
                }
                SchematicNode::ImpactBurst {
                    id,
                    at,
                    t_trigger,
                    force,
                    count,
                    ground_y,
                    ..
                } => {
                    let lbl = format!("schematics[{}] impact_burst '{}'", i, id);
                    if !at[0].is_finite() || !at[1].is_finite() {
                        errs.push(format!("{}: at must be finite", lbl));
                    }
                    if !t_trigger.is_finite() || *t_trigger < 0.0 {
                        errs.push(format!(
                            "{}: t_trigger must be finite and >= 0.0 (got {})",
                            lbl, t_trigger
                        ));
                    }
                    if !force.is_finite() || !(0.1..=5.0).contains(force) {
                        errs.push(format!(
                            "{}: force must be finite and in 0.1..=5.0 (got {})",
                            lbl, force
                        ));
                    }
                    if *count == 0 || *count > 80 {
                        errs.push(format!(
                            "{}: count must be in 1..=80 (got {})",
                            lbl, count
                        ));
                    }
                    if let Some(gy) = ground_y {
                        if !gy.is_finite() {
                            errs.push(format!("{}: ground_y must be finite", lbl));
                        }
                    }
                }
                SchematicNode::Panel {
                    id,
                    polygon,
                    border_width,
                    border_color,
                    gutter_color,
                    bg_color,
                    screentone,
                    scroll_offset,
                    shatter_at,
                    shatter_force,
                    ..
                } => {
                    let lbl = format!("schematics[{}] panel '{}'", i, id);
                    if polygon.len() < 3 {
                        errs.push(format!("{}: polygon must have >= 3 vertices (got {})", lbl, polygon.len()));
                    }
                    if polygon.iter().any(|p| !p[0].is_finite() || !p[1].is_finite()) {
                        errs.push(format!("{}: polygon vertices must be finite", lbl));
                    }
                    if !border_width.is_finite() || *border_width < 0.0 {
                        errs.push(format!("{}: border_width must be finite and >= 0.0", lbl));
                    }
                    if let Err(e) = crate::vector::resolve_paint_color(border_color) {
                        errs.push(format!("{}: invalid border_color '{}' ({})", lbl, border_color, e));
                    }
                    if let Some(gc) = gutter_color {
                        if let Err(e) = crate::vector::resolve_paint_color(gc) {
                            errs.push(format!("{}: invalid gutter_color '{}' ({})", lbl, gc, e));
                        }
                    }
                    if let Some(bc) = bg_color {
                        if let Err(e) = crate::vector::resolve_paint_color(bc) {
                            errs.push(format!("{}: invalid bg_color '{}' ({})", lbl, bc, e));
                        }
                    }
                    if let Some(st_kind) = screentone {
                        if let ScreentoneKind::HalftoneDot { color, lpi, density, .. } = st_kind {
                            if !lpi.is_finite() || *lpi <= 0.0 || !(0.0..=1.0).contains(density) {
                                errs.push(format!("{}.screentone: invalid halftone parameters", lbl));
                            }
                            if let Err(e) = crate::vector::resolve_paint_color(color) {
                                errs.push(format!("{}.screentone.color: {}", lbl, e));
                            }
                        }
                    }
                    scroll_offset.validate_finite(
                        &format!("{}.scroll_offset", lbl),
                        |v| v[0].is_finite() && v[1].is_finite(),
                        &mut errs,
                    );
                    if let Some(sat) = shatter_at {
                        if !sat.is_finite() || *sat < 0.0 {
                            errs.push(format!("{}: shatter_at must be finite and >= 0.0", lbl));
                        }
                    }
                    if !shatter_force.is_finite() || *shatter_force <= 0.0 {
                        errs.push(format!("{}: shatter_force must be finite and > 0.0", lbl));
                    }
                }
                SchematicNode::BoneRig {
                    id,
                    at,
                    scale,
                    rot_deg,
                    bones,
                    ik_constraints,
                    attachments,
                    verlet_chains,
                    face_rig,
                    ..
                } => {
                    let lbl = format!("schematics[{}] bone_rig '{}'", i, id);
                    if !at[0].is_finite() || !at[1].is_finite() {
                        errs.push(format!("{}: at must be finite", lbl));
                    }
                    if !scale[0].is_finite() || !scale[1].is_finite() || !rot_deg.is_finite() {
                        errs.push(format!("{}: scale/rot_deg must be finite", lbl));
                    }
                    crate::rig::validate_bone_rig(
                        bones,
                        ik_constraints,
                        attachments,
                        verlet_chains,
                        face_rig.as_ref(),
                        self.base_dir.as_deref(),
                        &lbl,
                        &mut errs,
                    );
                }
            }
            node.meta()
                .validate(&format!("schematics[{}] '{}'", i, node.id()), &mut errs);
        }

        self.camera_tracks.validate(&mut errs);
        self.postfx.validate(&mut errs);
        for (i, ev) in self.impact_frames.iter().enumerate() {
            if !ev.t.is_finite() || ev.t < 0.0 {
                errs.push(format!(
                    "impact_frames[{}]: t must be finite and >= 0.0 (got {})",
                    i, ev.t
                ));
            }
            if ev.frames == 0 || ev.frames > 6 {
                errs.push(format!(
                    "impact_frames[{}]: frames must be in 1..=6 (got {})",
                    i, ev.frames
                ));
            }
            if ev.ca_decay_frames > 12 {
                errs.push(format!(
                    "impact_frames[{}]: ca_decay_frames must be <= 12 (got {})",
                    i, ev.ca_decay_frames
                ));
            }
            if let Some(ref sc) = ev.spot_color {
                if let Err(e) = crate::vector::resolve_paint_color(sc) {
                    errs.push(format!(
                        "impact_frames[{}]: invalid spot_color '{}' ({})",
                        i, sc, e
                    ));
                }
            }
        }
        for (i, ab) in self.audio_bindings.iter().enumerate() {
            if ab.target.trim().is_empty() {
                errs.push(format!("audio_bindings[{}]: target must not be empty", i));
            }
            if !ab.min.is_finite() || !ab.max.is_finite() || !ab.smooth_ms.is_finite() || ab.smooth_ms < 0.0 {
                errs.push(format!(
                    "audio_bindings[{}]: min/max/smooth_ms must be finite and smooth_ms >= 0.0",
                    i
                ));
            }
        }
        self.lighting.validate(&mut errs);

        let mut bio_ids = HashSet::new();
        for (i, agent) in self.bio_agents.iter().enumerate() {
            if !bio_ids.insert(agent.id.clone()) {
                errs.push(format!("Duplicate bio_agent id '{}'", agent.id));
            }
            if !agent.pos[0].is_finite() || !agent.pos[1].is_finite() {
                errs.push(format!(
                    "bio_agents[{}] '{}': pos must be finite",
                    i, agent.id
                ));
            }
            if !agent.radius.is_finite() || agent.radius <= 1.0 {
                errs.push(format!(
                    "bio_agents[{}] '{}': radius must be finite and > 1.0 (got {})",
                    i, agent.id, agent.radius
                ));
            }
            if let Some(be) = &agent.break_event {
                validate_break_event(
                    be,
                    &format!("bio_agents[{}] '{}'", i, agent.id),
                    &mut errs,
                );
            }
            agent
                .meta
                .validate(&format!("bio_agents[{}] '{}'", i, agent.id), &mut errs);
            for (j, act) in agent.actions.iter().enumerate() {
                let (ts, te) = act.time_window();
                if !ts.is_finite() || !te.is_finite() || ts < 0.0 || te < ts {
                    errs.push(format!(
                        "bio_agent '{}' action[{}]: invalid time window {}..{}",
                        agent.id, j, ts, te
                    ));
                }
                match act {
                    BioAction::CrawlTo { to, wobble, .. } => {
                        if !to[0].is_finite() || !to[1].is_finite() || !wobble.is_finite() {
                            errs.push(format!(
                                "bio_agent '{}' action[{}] crawl_to: non-finite parameter",
                                agent.id, j
                            ));
                        }
                    }
                    BioAction::FlowAlong {
                        points,
                        spin_deg_s,
                        start_s,
                        speed,
                        ..
                    } => {
                        if points.len() < 2 {
                            errs.push(format!(
                                "bio_agent '{}' action[{}] flow_along: needs >= 2 points",
                                agent.id, j
                            ));
                        }
                        if points.iter().any(|p| !p[0].is_finite() || !p[1].is_finite())
                            || !spin_deg_s.is_finite()
                        {
                            errs.push(format!(
                                "bio_agent '{}' action[{}] flow_along: non-finite parameter",
                                agent.id, j
                            ));
                        }
                        if let Some(s) = speed {
                            if !s.is_finite() || *s <= 0.0 {
                                errs.push(format!(
                                    "bio_agent '{}' action[{}] flow_along: speed must be finite and > 0.0 (got {})",
                                    agent.id, j, s
                                ));
                            }
                        }
                        if let Some(ss) = start_s {
                            if !ss.is_finite() {
                                errs.push(format!(
                                    "bio_agent '{}' action[{}] flow_along: start_s must be finite (got {})",
                                    agent.id, j, ss
                                ));
                            }
                        }
                    }
                    BioAction::Engulf { target, reach, .. } => {
                        if !target[0].is_finite() || !target[1].is_finite() || !reach.is_finite() {
                            errs.push(format!(
                                "bio_agent '{}' action[{}] engulf: non-finite parameter",
                                agent.id, j
                            ));
                        }
                    }
                    BioAction::Bind { target, .. } | BioAction::Degranulate { target, .. } => {
                        if !target[0].is_finite() || !target[1].is_finite() {
                            errs.push(format!(
                                "bio_agent '{}' action[{}]: target must be finite",
                                agent.id, j
                            ));
                        }
                    }
                    BioAction::Divide { split_offset, .. } => {
                        if !split_offset[0].is_finite() || !split_offset[1].is_finite() {
                            errs.push(format!(
                                "bio_agent '{}' action[{}] divide: split_offset must be finite",
                                agent.id, j
                            ));
                        }
                    }
                    BioAction::Idle { .. } => {}
                }
            }
        }

        let mut actor_ids = HashSet::new();
        for (i, actor) in self.actors.iter().enumerate() {
            if !actor_ids.insert(actor.id.clone()) {
                errs.push(format!("Duplicate actor id '{}'", actor.id));
            }
            if actor.height < 40.0 {
                errs.push(format!(
                    "actors[{}] '{}': height {} is too small (min 40.0)",
                    i, actor.id, actor.height
                ));
            }
            if !actor.facing.is_finite() || actor.facing == 0.0 {
                errs.push(format!(
                    "actors[{}] '{}': facing must be finite and non-zero (got {})",
                    i, actor.id, actor.facing
                ));
            }
            actor
                .meta
                .validate(&format!("actors[{}] '{}'", i, actor.id), &mut errs);
            let mut prev_end: Option<f32> = None;
            for (j, act) in actor.actions.iter().enumerate() {
                if !act.t_start.is_finite()
                    || !act.t_end.is_finite()
                    || act.t_start < 0.0
                    || act.t_end <= act.t_start
                {
                    errs.push(format!(
                        "actor '{}' action[{}]: invalid time range {}..{}",
                        actor.id, j, act.t_start, act.t_end
                    ));
                } else {
                    if act.t_end > self.duration + 1e-4 {
                        errs.push(format!(
                            "actor '{}' action[{}]: t_end {} exceeds scene duration {}",
                            actor.id, j, act.t_end, self.duration
                        ));
                    }
                    if let Some(pe) = prev_end {
                        if act.t_start < pe - 1e-4 {
                            errs.push(format!(
                                "actor '{}' action[{}]: unsorted or overlapping action (t_start {} < previous t_end {})",
                                actor.id, j, act.t_start, pe
                            ));
                        }
                    }
                    prev_end = Some(act.t_end);
                }
                if let Some(f) = act.facing {
                    if !f.is_finite() || f == 0.0 {
                        errs.push(format!(
                            "actor '{}' action[{}]: facing override must be finite and non-zero (got {})",
                            actor.id, j, f
                        ));
                    }
                }
                if let Some(sfps) = act.stepped_fps {
                    if !sfps.is_finite() || sfps <= 0.0 || sfps > 120.0 {
                        errs.push(format!(
                            "actor '{}' action[{}]: stepped_fps must be finite and in (0.0, 120.0] (got {})",
                            actor.id, j, sfps
                        ));
                    }
                }
                if let ActionKind::Slash {
                    smear_echoes,
                    trail_dt,
                    impact_spot_color,
                    ..
                } = &act.kind
                {
                    if *smear_echoes > 6 {
                        errs.push(format!(
                            "actor '{}' action[{}]: smear_echoes must be <= 6 (got {})",
                            actor.id, j, smear_echoes
                        ));
                    }
                    if let Some(tdt) = trail_dt {
                        if !tdt.is_finite() || !(0.0..=0.5).contains(tdt) {
                            errs.push(format!(
                                "actor '{}' action[{}]: trail_dt must be finite and in 0.0..=0.5 (got {})",
                                actor.id, j, tdt
                            ));
                        }
                    }
                    if let Some(sc) = impact_spot_color {
                        if let Err(e) = crate::vector::resolve_paint_color(sc) {
                            errs.push(format!(
                                "actor '{}' action[{}]: invalid impact_spot_color '{}' ({})",
                                actor.id, j, sc, e
                            ));
                        }
                    }
                }
            }
        }

        if !self.scenes.is_empty() {
            let mut shot_ids = HashSet::new();
            let mut prev_end: Option<f32> = None;
            let mut prev_dur: Option<f32> = None;
            for (i, shot) in self.scenes.iter().enumerate() {
                let lbl = format!("scenes[{}] '{}'", i, shot.id);
                if shot.id.trim().is_empty() {
                    errs.push(format!("{}: shot id must not be empty", lbl));
                } else if !shot_ids.insert(shot.id.clone()) {
                    errs.push(format!("Duplicate shot id '{}'", shot.id));
                }
                if !shot.t_start.is_finite() || shot.t_start < 0.0 {
                    errs.push(format!(
                        "{}: t_start must be finite and >= 0.0 (got {})",
                        lbl, shot.t_start
                    ));
                }
                if !shot.t_end.is_finite() || shot.t_end <= shot.t_start {
                    errs.push(format!(
                        "{}: t_end ({}) must be finite and > t_start ({})",
                        lbl, shot.t_end, shot.t_start
                    ));
                }
                if let Some(pe) = prev_end {
                    if shot.t_start < pe - 1e-3 {
                        errs.push(format!(
                            "{}: unsorted or overlapping shot (t_start {} < previous t_end {})",
                            lbl, shot.t_start, pe
                        ));
                    }
                }
                shot.transition_in.validate(&lbl, &mut errs);
                let cur_dur = shot.duration();
                if i > 0 {
                    let td = shot.transition_in.duration();
                    if let Some(pd) = prev_dur {
                        let max_td = pd.min(cur_dur);
                        if td.is_finite() && td > max_td + 1e-4 {
                            errs.push(format!(
                                "{}: transition_in.duration ({}) exceeds shorter adjacent shot duration ({})",
                                lbl, td, max_td
                            ));
                        }
                    }
                }
                if cur_dur > 0.0 {
                    if let Err(sub_errs) = shot.as_local_scene(self).validate() {
                        for se in sub_errs {
                            errs.push(format!("{}: {}", lbl, se));
                        }
                    }
                }
                prev_end = Some(shot.t_end);
                prev_dur = Some(cur_dur);
            }
        }

        if errs.is_empty() {
            Ok(())
        } else {
            Err(errs)
        }
    }

    pub fn demo_anime() -> Self {
        Scene {
            title: "Sakuga Ink & Blueprint Stress Test".to_string(),
            width: 1920,
            height: 1080,
            fps: 30,
            duration: 4.0,
            theme: Theme::Engraving,
            ground_y: 840.0,
            parallax: true,
            depth_preset: DepthPreset::Auto,
            camera: vec![
                CameraBeat {
                    t_start: 0.0,
                    t_end: 0.9,
                    target: [620.0, 620.0],
                    zoom: 1.05,
                    shake: 0.0,
                    easing: Easing::EaseInOut,
                    curve: None,
                    transition: None,
                    follow_actor: None,
                    fov_deg: 0.0,
                    cam_z: 0.0,
                    tilt_deg: 0.0,
                    focus_z: 0.0,
                    aperture: 0.0,
                    path: None,
                    dolly_zoom: false,
                },
                CameraBeat {
                    t_start: 0.9,
                    t_end: 1.75,
                    target: [980.0, 500.0],
                    zoom: 1.20,
                    shake: 4.0,
                    easing: Easing::EaseOut,
                    curve: None,
                    transition: None,
                    follow_actor: None,
                    fov_deg: 0.0,
                    cam_z: 0.0,
                    tilt_deg: 0.0,
                    focus_z: 0.0,
                    aperture: 0.0,
                    path: None,
                    dolly_zoom: false,
                },
                CameraBeat {
                    t_start: 1.75,
                    t_end: 2.35,
                    target: [1220.0, 490.0],
                    zoom: 1.48,
                    shake: 22.0,
                    easing: Easing::Overshoot,
                    curve: None,
                    transition: None,
                    follow_actor: None,
                    fov_deg: 0.0,
                    cam_z: 0.0,
                    tilt_deg: 0.0,
                    focus_z: 0.0,
                    aperture: 0.0,
                    path: None,
                    dolly_zoom: false,
                },
                CameraBeat {
                    t_start: 2.35,
                    t_end: 4.0,
                    target: [1180.0, 630.0],
                    zoom: 1.12,
                    shake: 14.0,
                    easing: Easing::EaseOut,
                    curve: None,
                    transition: None,
                    follow_actor: None,
                    fov_deg: 0.0,
                    cam_z: 0.0,
                    tilt_deg: 0.0,
                    focus_z: 0.0,
                    aperture: 0.0,
                    path: None,
                    dolly_zoom: false,
                },
            ],
            camera_tracks: CameraTracks::default(),
            schematics: vec![
                SchematicNode::Pipe {
                    id: "main_conduit".to_string(),
                    points: vec![
                        [140.0, 290.0],
                        [520.0, 290.0],
                        [690.0, 430.0],
                        [1360.0, 430.0],
                        [1580.0, 270.0],
                        [1820.0, 270.0],
                    ],
                    radius: 28.0,
                    flow_speed: 260.0,
                    active_color: AccentColor::Cyan,
                    hatch: true,
                    meta: LayerMeta::default(),
                },
                SchematicNode::Chamber {
                    id: "pressure_core".to_string(),
                    center: [980.0, 430.0],
                    width: 240.0,
                    height: 150.0,
                    pulse_hz: 1.8,
                    gears: 2,
                    active_color: AccentColor::Amber,
                    break_event: None,
                    meta: LayerMeta::default(),
                },
                SchematicNode::Arrow {
                    id: "surge_dir".to_string(),
                    from: [260.0, 225.0],
                    to: [490.0, 225.0],
                    pulse: true,
                    active_color: AccentColor::Amber,
                    meta: LayerMeta::default(),
                },
                SchematicNode::CalloutBox {
                    id: "telemetry_panel".to_string(),
                    rect: [1430.0, 120.0, 350.0, 110.0],
                    title: Some("CORE TELEMETRY".to_string()),
                    lines: vec![
                        "PRESSURE: 118 kPa".to_string(),
                        "STATUS: NOMINAL".to_string(),
                    ],
                    leader_to: Some([1100.0, 390.0]),
                    active_color: AccentColor::Cyan,
                    t_start: None,
                    t_end: None,
                    target_id: None,
                    meta: LayerMeta::default(),
                },
            ],
            actors: vec![ActorSpec {
                id: "ronin_ink".to_string(),
                base_pos: [460.0, 840.0],
                height: 290.0,
                facing: 1.0,
                scarf_len: 210.0,
                has_blade: true,
                accent: AccentColor::Crimson,
                style: None,
                headgear: None,
                meta: LayerMeta::default(),
                actions: vec![
                    ActionEvent {
                        t_start: 0.0,
                        t_end: 0.25,
                        facing: None,
                        stepped_fps: None,
                        kind: ActionKind::Idle,
                    },
                    ActionEvent {
                        t_start: 0.25,
                        t_end: 0.85,
                        facing: None,
                        stepped_fps: None,
                        kind: ActionKind::Crouch { depth: 0.44 },
                    },
                    ActionEvent {
                        t_start: 0.85,
                        t_end: 1.65,
                        facing: None,
                        stepped_fps: None,
                        kind: ActionKind::JumpArc {
                            to: [1060.0, 520.0],
                            apex_height: 260.0,
                            squash: 0.36,
                        },
                    },
                    ActionEvent {
                        t_start: 1.65,
                        t_end: 2.15,
                        facing: None,
                        stepped_fps: None,
                        kind: ActionKind::Slash {
                            angle_deg: -32.0,
                            radius: 255.0,
                            hitstop_frames: 4,
                            impact_flash_frames: 2,
                            element: ElementKind::None,
                            smear_echoes: 0,
                            trail_dt: None,
                            impact_frame_style: None,
                            impact_spot_color: None,
                        },
                    },
                    ActionEvent {
                        t_start: 2.15,
                        t_end: 2.60,
                        facing: None,
                        stepped_fps: None,
                        kind: ActionKind::Dash {
                            to: [1340.0, 840.0],
                            lean: 0.55,
                            gait: GaitMode::Auto,
                        },
                    },
                    ActionEvent {
                        t_start: 2.60,
                        t_end: 3.35,
                        facing: None,
                        stepped_fps: None,
                        kind: ActionKind::LandSlam {
                            squash: 0.42,
                            dust_count: 24,
                        },
                    },
                    ActionEvent {
                        t_start: 3.35,
                        t_end: 4.0,
                        facing: None,
                        stepped_fps: None,
                        kind: ActionKind::Idle,
                    },
                ],
            }],
            bio_agents: vec![],
            postfx: PostFxSpec::default(),
            lighting: LightingSpec::default(),
            impact_frames: vec![],
            audio_bindings: vec![],
            scenes: vec![],
            base_dir: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn all_existing_json_scenes_deserialize_and_validate() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let root_buf = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let root = root_buf.as_path();
        let scenes = [
            "demos/demo_anime.json",
            "benchmarks/scene_01_minimal.json",
            "benchmarks/scene_02_blueprint_baseline.json",
            "benchmarks/scene_03_single_actor_engraving.json",
            "benchmarks/scene_04_heavy_schematics_blueprint.json",
            "benchmarks/scene_05_multi_actor_duel_engraving.json",
            "benchmarks/scene_06_extreme_stress_blueprint.json",
            "showcase/part_1_demo/scene_part1_bugfix_qa.json",
            "showcase/part_2_demo/scene_part2_props_qa.json",
            "showcase/part_3_demo/scene_part3_vfx_qa.json",
            "showcase/part_4_demo/scene_part4_styles_lineup.json",
            "showcase/part_4_demo/scene_part4_characters_qa.json",
            "showcase/part_5_demo/scene_part5_fracture_qa.json",
            "showcase/part_6_demo/scene_part6_bio_lineup.json",
            "showcase/part_6_demo/scene_part6_bio_cast_qa.json",
        ];
        for rel in scenes {
            let full = root.join(rel);
            let raw = std::fs::read_to_string(&full)
                .unwrap_or_else(|e| panic!("failed reading '{}': {}", full.display(), e));
            let scene: Scene = serde_json::from_str(&raw)
                .unwrap_or_else(|e| panic!("failed parsing '{}': {}", full.display(), e));
            scene
                .validate()
                .unwrap_or_else(|errs| panic!("validation failed for '{}': {:?}", rel, errs));
        }

        let yaml_scenes = [
            "showcase/part_7_demo/dsl_anime_clash.yaml",
            "showcase/part_7_demo/dsl_bio_explainer.yaml",
            "showcase/v1_release/golden_anime.yaml",
            "showcase/v1_release/golden_bio.yaml",
            "showcase/v1_release/v1_anime_clash.yaml",
            "showcase/v1_release/v1_bio_explainer.yaml",
            "showcase/v1_1_part1_demo/scene_v1_1_part1_qa.yaml",
            "showcase/v1_1_part2_demo/scene_v1_1_part2_qa.yaml",
        ];
        for rel in yaml_scenes {
            let full = root.join(rel);
            let scene = crate::dsl::load_scene_or_beatsheet(&full)
                .unwrap_or_else(|e| panic!("YAML load/compile/validate failed for '{}': {}", rel, e));
            scene
                .validate()
                .unwrap_or_else(|errs| panic!("YAML validation failed for '{}': {:?}", rel, errs));
        }
    }

    #[test]
    fn validate_rejects_invalid_break_events() {
        let make_scene_with = |be: BreakEvent| {
            let mut s = Scene::demo_anime();
            s.schematics.push(SchematicNode::MembraneOrb {
                id: "orb".to_string(),
                center: [960.0, 500.0],
                radius: 80.0,
                active_color: AccentColor::Cyan,
                wobble_hz: 1.4,
                break_event: Some(be),
                meta: LayerMeta::default(),
            });
            s
        };

        // negative crack_at
        let e1 = make_scene_with(BreakEvent {
            mode: BreakMode::Rupture,
            crack_at: -0.2,
            break_at: 1.0,
            impact_point: None,
            shard_count: None,
            force: None,
            seed: None,
        })
        .validate()
        .unwrap_err();
        assert!(e1.iter().any(|e| e.contains("crack_at")));

        // break_at < crack_at
        let e2 = make_scene_with(BreakEvent {
            mode: BreakMode::Shatter,
            crack_at: 2.0,
            break_at: 1.0,
            impact_point: None,
            shard_count: None,
            force: None,
            seed: None,
        })
        .validate()
        .unwrap_err();
        assert!(e2.iter().any(|e| e.contains("break_at")));

        // force <= 0.0
        let e3 = make_scene_with(BreakEvent {
            mode: BreakMode::Rupture,
            crack_at: 1.0,
            break_at: 1.5,
            impact_point: None,
            shard_count: None,
            force: Some(0.0),
            seed: None,
        })
        .validate()
        .unwrap_err();
        assert!(e3.iter().any(|e| e.contains("force")));

        // NaN timestamp
        let e4 = make_scene_with(BreakEvent {
            mode: BreakMode::Rupture,
            crack_at: f32::NAN,
            break_at: 1.5,
            impact_point: None,
            shard_count: None,
            force: None,
            seed: None,
        })
        .validate()
        .unwrap_err();
        assert!(e4.iter().any(|e| e.contains("crack_at")));
    }

    #[test]
    fn validate_rejects_bug07_cases() {
        // 1. facing == 0.0
        let mut s = Scene::demo_anime();
        s.actors[0].facing = 0.0;
        let errs = s.validate().unwrap_err();
        assert!(errs.iter().any(|e| e.contains("facing")));

        // 2. non-finite facing
        let mut s = Scene::demo_anime();
        s.actors[0].facing = f32::NAN;
        let errs = s.validate().unwrap_err();
        assert!(errs.iter().any(|e| e.contains("facing")));

        // 3. overlapping / unsorted actions
        let mut s = Scene::demo_anime();
        s.actors[0].actions[1].t_start = 0.15;
        let errs = s.validate().unwrap_err();
        assert!(errs.iter().any(|e| e.contains("overlapping") || e.contains("unsorted")));

        // 4. t_end > duration
        let mut s = Scene::demo_anime();
        let last = s.actors[0].actions.last_mut().unwrap();
        last.t_end = s.duration + 0.5;
        let errs = s.validate().unwrap_err();
        assert!(errs.iter().any(|e| e.contains("exceeds scene duration")));

        // 5. invalid per-action facing override
        let mut s = Scene::demo_anime();
        s.actors[0].actions[0].facing = Some(0.0);
        let errs = s.validate().unwrap_err();
        assert!(errs.iter().any(|e| e.contains("facing override")));
    }

    #[test]
    fn validate_bio_agents_and_tissue_schematics() {
        let json = r#"{
            "title": "Bio Schema Test",
            "duration": 5.0,
            "theme": "kurzgesagt_vector",
            "schematics": [
                { "kind": "vessel", "id": "v1", "points": [[100,200],[800,200]], "radius": 60, "active_color": "crimson", "flow_speed": 120 },
                { "kind": "tissue_layer", "id": "t1", "rect": [100,700,1700,200], "rows": 3, "active_color": "coral", "breach_x": 900, "breach_width": 200 },
                { "kind": "cutaway_lens", "id": "l1", "center": [960,520], "radius": 380, "label": "400x", "active_color": "cyan" }
            ],
            "bio_agents": [
                { "id": "n1", "kind": "neutrophil", "pos": [400,500], "radius": 46, "expressive": true, "actions": [
                    { "action": "crawl_to", "t_start": 0.0, "t_end": 1.5, "to": [600,500], "wobble": 0.8 },
                    { "action": "degranulate", "t_start": 1.5, "t_end": 2.5, "target": [800,500], "count": 12 }
                ]},
                { "id": "m1", "kind": "macrophage", "pos": [900,500], "radius": 58, "expressive": true, "actions": [
                    { "action": "engulf", "t_start": 0.0, "t_end": 2.0, "target": [1020,500], "reach": 42 }
                ]},
                { "id": "r1", "kind": "rbc", "pos": [200,200], "radius": 28, "actions": [
                    { "action": "flow_along", "t_start": 0.0, "t_end": 4.0, "points": [[200,200],[800,200]], "spin_deg_s": 35 }
                ]},
                { "id": "p1", "kind": "platelet", "pos": [300,220], "radius": 18, "actions": [
                    { "action": "idle", "t_start": 0.0, "t_end": 1.0 }
                ]},
                { "id": "ly1", "kind": "lymphocyte", "pos": [1200,450], "radius": 38, "actions": [
                    { "action": "divide", "t_start": 0.5, "t_end": 2.5, "split_offset": [65, 0] }
                ]},
                { "id": "ab1", "kind": "antibody", "pos": [700,400], "radius": 26, "actions": [
                    { "action": "bind", "t_start": 0.0, "t_end": 1.5, "target": [780,420] }
                ]},
                { "id": "b1", "kind": "bacterium", "pos": [820,500], "radius": 30, "break_event": { "mode": "rupture", "crack_at": 2.0, "break_at": 2.5 } },
                { "id": "vi1", "kind": "virus", "pos": [1020,500], "radius": 30 }
            ]
        }"#;
        let scene: Scene = serde_json::from_str(json).expect("bio schema should parse");
        scene.validate().expect("valid bio schema should pass");

        // Reject negative radius
        let mut bad = scene.clone();
        bad.bio_agents[0].radius = -5.0;
        assert!(bad.validate().unwrap_err().iter().any(|e| e.contains("radius")));

        // Reject bad time window (t_end < t_start)
        let mut bad = scene.clone();
        bad.bio_agents[0].actions[0] = BioAction::Idle {
            t_start: 2.0,
            t_end: 1.0,
        };
        assert!(bad
            .validate()
            .unwrap_err()
            .iter()
            .any(|e| e.contains("time window")));

        // Reject invalid break_event on BioAgent
        let mut bad = scene;
        bad.bio_agents[6].break_event = Some(BreakEvent {
            mode: BreakMode::Rupture,
            crack_at: 3.0,
            break_at: 2.0,
            impact_point: None,
            shard_count: None,
            force: None,
            seed: None,
        });
        assert!(bad
            .validate()
            .unwrap_err()
            .iter()
            .any(|e| e.contains("break_event")));
    }

    #[test]
    fn validate_rejects_invalid_neuro_pharma_dna_nodes() {
        let mut s = Scene::demo_anime();
        s.schematics.push(SchematicNode::Neuron {
            id: "bad_n".into(),
            soma: [100.0, 100.0],
            axon_end: [105.0, 100.0],
            radius: 4.0,
            myelin_segments: 0,
            active_color: "cyan".into(),
            impulse_times: vec![-0.5],
            impulse_duration: 0.0,
            meta: LayerMeta::default(),
        });
        s.schematics.push(SchematicNode::SynapseReceptor {
            id: "bad_r".into(),
            center: [f32::NAN, 200.0],
            width: 10.0,
            active_color: "cyan".into(),
            ligand_color: None,
            mode: ReceptorMode::Agonist,
            dock_at: Some(-1.0),
            open_duration: 0.0,
            meta: LayerMeta::default(),
        });
        s.schematics.push(SchematicNode::DnaHelix {
            id: "bad_d".into(),
            from: [200.0, 200.0],
            to: [205.0, 200.0],
            width: 5.0,
            turns: 0.1,
            active_color: "cyan".into(),
            spin_hz: f32::INFINITY,
            unzip_at: Some(-0.2),
            unzip_duration: 0.0,
            meta: LayerMeta::default(),
        });
        let errs = s.validate().unwrap_err();
        assert!(errs.iter().any(|e| e.contains("axon span")));
        assert!(errs.iter().any(|e| e.contains("myelin_segments")));
        assert!(errs.iter().any(|e| e.contains("impulse_times")));
        assert!(errs.iter().any(|e| e.contains("synapse_receptor")));
        assert!(errs.iter().any(|e| e.contains("dna_helix")));
        assert!(errs.iter().any(|e| e.contains("spin_hz")));
    }

    #[test]
    fn layer_meta_effective_alpha_boundaries_and_fades() {
        let meta = LayerMeta {
            t_in: Some(1.0),
            t_out: Some(3.0),
            fade_in: 0.5,
            fade_out: 0.5,
            z_index: 2,
            z: 0.0,
            opacity: 0.8,
            blend_mode: BlendMode2D::Screen,
            emissive: 0.4,
            stepped_fps: None,
            keyframes: TransformTrack::default(),
        };
        assert_eq!(meta.effective_alpha(0.5), 0.0);
        assert_eq!(meta.effective_alpha(1.0), 0.0);
        let mid_in = meta.effective_alpha(1.25);
        assert!((mid_in - 0.4).abs() < 1e-4, "expected mid fade-in ~0.4, got {}", mid_in);
        assert!((meta.effective_alpha(2.0) - 0.8).abs() < 1e-4);
        let mid_out = meta.effective_alpha(2.75);
        assert!((mid_out - 0.4).abs() < 1e-4, "expected mid fade-out ~0.4, got {}", mid_out);
        assert_eq!(meta.effective_alpha(3.0), 0.0);
        assert_eq!(meta.effective_alpha(4.0), 0.0);
    }

    #[test]
    fn blend_mode_2d_serde_round_trip() {
        for mode in [
            BlendMode2D::Normal,
            BlendMode2D::Add,
            BlendMode2D::Screen,
            BlendMode2D::Multiply,
            BlendMode2D::Overlay,
            BlendMode2D::SoftLight,
            BlendMode2D::Darken,
            BlendMode2D::Lighten,
        ] {
            let json = serde_json::to_string(&mode).unwrap();
            let back: BlendMode2D = serde_json::from_str(&json).unwrap();
            assert_eq!(back, mode);
        }
    }

    #[test]
    fn theme_manga_bw_serde_and_screentone_validation() {
        let json = serde_json::to_string(&Theme::MangaBw).unwrap();
        assert_eq!(json, "\"manga_bw\"");
        let back: Theme = serde_json::from_str(&json).unwrap();
        assert_eq!(back, Theme::MangaBw);

        let yaml = r##"
title: "bad tone"
width: 640
height: 360
fps: 30
theme: manga_bw
environment:
  - kind: vector_path
    id: bad
    at: [100, 100]
    d: "M 0 0 L 50 0 L 50 50 Z"
    screentone:
      kind: halftone_dot
      lpi: -5.0
      density: 1.5
      color: "not_a_color"
beats:
  - { label: "HOLD", duration: 1.0, verbs: [] }
"##;
        let sheet: crate::dsl::BeatSheet = serde_yaml::from_str(yaml).unwrap();
        let err = crate::dsl::compile_beatsheet(&sheet).unwrap_err();
        assert!(err.contains("screentone.lpi"), "unexpected err: {err}");
        assert!(err.contains("screentone.density"), "unexpected err: {err}");
        assert!(err.contains("screentone.color"), "unexpected err: {err}");
    }

    #[test]
    fn beatsheet_v2_schema_is_valid_json_with_core_sections() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("schemas").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let raw = std::fs::read_to_string(root.join("schemas").join("beatsheet_v2.schema.json"))
            .expect("beatsheet_v2.schema.json exists");
        let val: serde_json::Value = serde_json::from_str(&raw).expect("valid JSON schema");
        assert!(val.pointer("/properties/beats").is_some(), "missing properties.beats");
        assert!(val.pointer("/properties/scenes").is_some(), "missing properties.scenes");
        assert!(val.pointer("/definitions/env_prop").is_some(), "missing definitions.env_prop");
        assert!(val.pointer("/definitions/verb").is_some(), "missing definitions.verb");
    }
}
