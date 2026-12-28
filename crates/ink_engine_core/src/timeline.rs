use crate::schema::Easing;
use serde::{Deserialize, Deserializer, Serialize};

/// Interpolation curve used on the outgoing segment starting at a `Keyframe`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CurveKind {
    Linear,
    EaseIn,
    EaseOut,
    #[default]
    EaseInOut,
    Overshoot,
    Hold,
    CubicBezier {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    },
    Spring {
        stiffness: f32,
        damping: f32,
    },
}

impl From<Easing> for CurveKind {
    fn from(e: Easing) -> Self {
        match e {
            Easing::Linear => CurveKind::Linear,
            Easing::EaseIn => CurveKind::EaseIn,
            Easing::EaseOut => CurveKind::EaseOut,
            Easing::EaseInOut => CurveKind::EaseInOut,
            Easing::Overshoot => CurveKind::Overshoot,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Keyframe<T> {
    pub t: f32,
    pub value: T,
    #[serde(default)]
    pub curve: CurveKind,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Track<T> {
    #[serde(default)]
    pub keys: Vec<Keyframe<T>>,
}

impl<T> Default for Track<T> {
    fn default() -> Self {
        Self { keys: Vec::new() }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum TrackRepr<T> {
    List(Vec<Keyframe<T>>),
    Map { keys: Vec<Keyframe<T>> },
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Track<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = TrackRepr::<T>::deserialize(deserializer)?;
        let keys = match repr {
            TrackRepr::List(v) => v,
            TrackRepr::Map { keys } => keys,
        };
        Ok(Self { keys })
    }
}

/// Trait for linear/perceptual interpolation between keyframe values.
pub trait Interpolate: Clone {
    fn interpolate(&self, other: &Self, t: f32) -> Self;
}

impl Interpolate for f32 {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        self + (other - self) * t
    }
}

impl Interpolate for [f32; 2] {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        [
            self[0] + (other[0] - self[0]) * t,
            self[1] + (other[1] - self[1]) * t,
        ]
    }
}

impl Interpolate for [f32; 3] {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        [
            self[0] + (other[0] - self[0]) * t,
            self[1] + (other[1] - self[1]) * t,
            self[2] + (other[2] - self[2]) * t,
        ]
    }
}

#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

impl Interpolate for [f32; 4] {
    /// Interpolates RGBA in linear-sRGB for vivid rainbow gradients without muddy mid-tones.
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        let r = linear_to_srgb(srgb_to_linear(self[0]) + (srgb_to_linear(other[0]) - srgb_to_linear(self[0])) * t);
        let g = linear_to_srgb(srgb_to_linear(self[1]) + (srgb_to_linear(other[1]) - srgb_to_linear(self[1])) * t);
        let b = linear_to_srgb(srgb_to_linear(self[2]) + (srgb_to_linear(other[2]) - srgb_to_linear(self[2])) * t);
        let a = (self[3] + (other[3] - self[3]) * t).clamp(0.0, 1.0);
        [r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0), a]
    }
}

#[inline]
fn cubic_bezier_sample(s: f32, p1: f32, p2: f32) -> f32 {
    let inv = 1.0 - s;
    3.0 * inv * inv * s * p1 + 3.0 * inv * s * s * p2 + s * s * s
}

#[inline]
fn cubic_bezier_deriv(s: f32, p1: f32, p2: f32) -> f32 {
    let inv = 1.0 - s;
    3.0 * inv * inv * p1 + 6.0 * inv * s * (p2 - p1) + 3.0 * s * s * (1.0 - p2)
}

fn solve_cubic_bezier(u: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let x1 = x1.clamp(0.0, 1.0);
    let x2 = x2.clamp(0.0, 1.0);
    let mut lo = 0.0f32;
    let mut hi = 1.0f32;
    let mut s = u;
    for _ in 0..8 {
        let bx = cubic_bezier_sample(s, x1, x2) - u;
        if bx.abs() < 1e-6 {
            break;
        }
        if bx < 0.0 {
            lo = s;
        } else {
            hi = s;
        }
        let d = cubic_bezier_deriv(s, x1, x2);
        let next = if d.abs() >= 1e-6 {
            s - bx / d
        } else {
            0.5 * (lo + hi)
        };
        if next <= lo || next >= hi {
            s = 0.5 * (lo + hi);
        } else {
            s = next;
        }
    }
    cubic_bezier_sample(s, y1, y2)
}

fn eval_spring(u: f32, seg_dur: f32, stiffness: f32, damping: f32) -> f32 {
    let tau = u * seg_dur.max(1e-4);
    let omega0 = stiffness.max(1.0).sqrt();
    let zeta = damping.max(0.0) / (2.0 * omega0);
    if zeta < 0.9999 {
        let wd = omega0 * (1.0 - zeta * zeta).sqrt();
        1.0 - (-zeta * omega0 * tau).exp()
            * ((wd * tau).cos() + (zeta * omega0 / wd) * (wd * tau).sin())
    } else if (zeta - 1.0).abs() <= 1e-4 {
        1.0 - (-omega0 * tau).exp() * (1.0 + omega0 * tau)
    } else {
        let root = (zeta * zeta - 1.0).sqrt();
        let r1 = -omega0 * (zeta - root);
        let r2 = -omega0 * (zeta + root);
        1.0 - (r2 * (r1 * tau).exp() - r1 * (r2 * tau).exp()) / (r2 - r1)
    }
}

/// Evaluates an interpolation curve at normalized segment progress `u` in `[0.0, 1.0]`.
pub fn eval_curve(curve: CurveKind, u: f32, seg_dur: f32) -> f32 {
    if u <= 0.0 {
        return 0.0;
    }
    if u >= 1.0 {
        return 1.0;
    }
    match curve {
        CurveKind::Linear => u,
        CurveKind::EaseIn => u * u * u,
        CurveKind::EaseOut => {
            let v = 1.0 - u;
            1.0 - v * v * v
        }
        CurveKind::EaseInOut => {
            if u < 0.5 {
                4.0 * u * u * u
            } else {
                1.0 - (-2.0 * u + 2.0).powi(3) * 0.5
            }
        }
        CurveKind::Overshoot => {
            let c1 = 1.70158;
            let c3 = c1 + 1.0;
            1.0 + c3 * (u - 1.0).powi(3) + c1 * (u - 1.0).powi(2)
        }
        CurveKind::Hold => 0.0,
        CurveKind::CubicBezier { x1, y1, x2, y2 } => solve_cubic_bezier(u, x1, y1, x2, y2),
        CurveKind::Spring { stiffness, damping } => eval_spring(u, seg_dur, stiffness, damping),
    }
}

impl<T: Interpolate> Track<T> {
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Evaluates the track at timestamp `t` in `O(log n)` time using binary search.
    pub fn eval(&self, t: f32, default: T) -> T {
        if self.keys.is_empty() {
            return default;
        }
        if t <= self.keys[0].t {
            return self.keys[0].value.clone();
        }
        let last = self.keys.len() - 1;
        if t >= self.keys[last].t {
            return self.keys[last].value.clone();
        }
        let right = self.keys.partition_point(|k| k.t <= t);
        let k0 = &self.keys[right - 1];
        let k1 = &self.keys[right];
        let seg_dur = (k1.t - k0.t).max(1e-6);
        let u = ((t - k0.t) / seg_dur).clamp(0.0, 1.0);
        let w = eval_curve(k0.curve, u, seg_dur);
        k0.value.interpolate(&k1.value, w)
    }

    /// Inserts `key` in sorted timestamp order, or replaces an existing key within `1e-4s`.
    pub fn upsert_key(&mut self, key: Keyframe<T>) {
        if let Some(pos) = self.keys.iter().position(|k| (k.t - key.t).abs() <= 1e-4) {
            self.keys[pos] = key;
        } else {
            let idx = self.keys.partition_point(|k| k.t < key.t);
            self.keys.insert(idx, key);
        }
    }

    /// Validates timestamps, finiteness, ordering, and curve parameters.
    pub fn validate_finite(
        &self,
        label: &str,
        check_val: impl Fn(&T) -> bool,
        errs: &mut Vec<String>,
    ) {
        let mut prev_t: Option<f32> = None;
        for (i, k) in self.keys.iter().enumerate() {
            if !k.t.is_finite() || k.t < 0.0 {
                errs.push(format!(
                    "{}[{}]: keyframe timestamp must be finite and >= 0.0 (got {})",
                    label, i, k.t
                ));
            } else if let Some(pt) = prev_t {
                if k.t <= pt + 1e-6 {
                    errs.push(format!(
                        "{}[{}]: keyframe timestamp {} must be strictly greater than previous {}",
                        label, i, k.t, pt
                    ));
                }
            }
            if k.t.is_finite() {
                prev_t = Some(k.t);
            }
            if !check_val(&k.value) {
                errs.push(format!("{}[{}]: keyframe value contains non-finite number", label, i));
            }
            match k.curve {
                CurveKind::CubicBezier { x1, y1, x2, y2 } => {
                    if ![x1, y1, x2, y2].iter().all(|v| v.is_finite())
                        || !(0.0..=1.0).contains(&x1)
                        || !(0.0..=1.0).contains(&x2)
                    {
                        errs.push(format!(
                            "{}[{}]: invalid cubic_bezier ({}, {}, {}, {}) — all must be finite and x1,x2 in 0.0..=1.0",
                            label, i, x1, y1, x2, y2
                        ));
                    }
                }
                CurveKind::Spring { stiffness, damping } => {
                    if !stiffness.is_finite()
                        || !damping.is_finite()
                        || stiffness <= 0.0
                        || damping < 0.0
                    {
                        errs.push(format!(
                            "{}[{}]: invalid spring (stiffness={}, damping={}) — need stiffness > 0 and damping >= 0",
                            label, i, stiffness, damping
                        ));
                    }
                }
                _ => {}
            }
        }
    }
}

impl Track<[f32; 3]> {
    /// Evaluates a 3D `[x, y, z]` track using smooth Catmull-Rom cubic spline interpolation.
    pub fn eval_catmull_rom(&self, t: f32, default: [f32; 3]) -> [f32; 3] {
        let n = self.keys.len();
        if n == 0 {
            return default;
        }
        if n == 1 || t <= self.keys[0].t {
            return self.keys[0].value;
        }
        if t >= self.keys[n - 1].t {
            return self.keys[n - 1].value;
        }
        if n == 2 {
            return self.eval(t, default);
        }
        let right = self.keys.partition_point(|k| k.t <= t);
        let i1 = right - 1;
        let i2 = right;
        let i0 = i1.saturating_sub(1);
        let i3 = (i2 + 1).min(n - 1);

        let k1 = &self.keys[i1];
        let k2 = &self.keys[i2];
        let seg_dur = (k2.t - k1.t).max(1e-6);
        let u = ((t - k1.t) / seg_dur).clamp(0.0, 1.0);
        let u2 = u * u;
        let u3 = u2 * u;

        let p0 = self.keys[i0].value;
        let p1 = k1.value;
        let p2 = k2.value;
        let p3 = self.keys[i3].value;

        let mut out = [0.0f32; 3];
        for c in 0..3 {
            out[c] = 0.5
                * ((2.0 * p1[c])
                    + (-p0[c] + p2[c]) * u
                    + (2.0 * p0[c] - 5.0 * p1[c] + 4.0 * p2[c] - p3[c]) * u2
                    + (-p0[c] + 3.0 * p1[c] - 3.0 * p2[c] + p3[c]) * u3);
        }
        out
    }
}

/// Optional per-layer keyframe tracks driving spatial transforms and compositing properties.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TransformTrack {
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub pos: Track<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub scale: Track<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub rot_deg: Track<f32>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub opacity: Track<f32>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub emissive: Track<f32>,
    #[serde(default, skip_serializing_if = "Track::is_empty")]
    pub tint_amount: Track<f32>,
}

impl TransformTrack {
    pub fn is_empty(&self) -> bool {
        self.pos.is_empty()
            && self.scale.is_empty()
            && self.rot_deg.is_empty()
            && self.opacity.is_empty()
            && self.emissive.is_empty()
            && self.tint_amount.is_empty()
    }

    pub fn has_spatial_transform(&self) -> bool {
        !self.pos.is_empty() || !self.scale.is_empty() || !self.rot_deg.is_empty()
    }

    pub fn validate(&self, label: &str, errs: &mut Vec<String>) {
        self.pos.validate_finite(
            &format!("{}.keyframes.pos", label),
            |v| v[0].is_finite() && v[1].is_finite(),
            errs,
        );
        self.scale.validate_finite(
            &format!("{}.keyframes.scale", label),
            |v| v[0].is_finite() && v[1].is_finite(),
            errs,
        );
        self.rot_deg
            .validate_finite(&format!("{}.keyframes.rot_deg", label), |v| v.is_finite(), errs);
        self.opacity
            .validate_finite(&format!("{}.keyframes.opacity", label), |v| v.is_finite(), errs);
        self.emissive
            .validate_finite(&format!("{}.keyframes.emissive", label), |v| v.is_finite(), errs);
        self.tint_amount.validate_finite(
            &format!("{}.keyframes.tint_amount", label),
            |v| v.is_finite() && (0.0..=1.0).contains(v),
            errs,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubic_bezier_endpoints_and_monotonic_midpoint() {
        let curve = CurveKind::CubicBezier {
            x1: 0.25,
            y1: 0.10,
            x2: 0.25,
            y2: 1.00,
        };
        assert_eq!(eval_curve(curve, 0.0, 1.0), 0.0);
        assert_eq!(eval_curve(curve, 1.0, 1.0), 1.0);
        let mut prev = 0.0f32;
        for step in 1..10 {
            let u = step as f32 / 10.0;
            let y = eval_curve(curve, u, 1.0);
            assert!(
                y >= prev && y <= 1.01,
                "expected monotonic bezier at u={}: prev={}, y={}",
                u,
                prev,
                y
            );
            prev = y;
        }
        let mid = eval_curve(curve, 0.5, 1.0);
        assert!(mid > 0.72 && mid < 0.88, "expected ease-out-ish midpoint, got {}", mid);
    }

    #[test]
    fn spring_converges_and_overshoots_underdamped() {
        let spring = CurveKind::Spring {
            stiffness: 220.0,
            damping: 12.0,
        };
        let mut max_val = 0.0f32;
        for i in 0..=40 {
            let u = i as f32 / 40.0;
            let v = eval_curve(spring, u, 1.5);
            max_val = max_val.max(v);
        }
        assert!(
            max_val > 1.08,
            "expected underdamped spring overshoot > 1.08, got {}",
            max_val
        );
        let near_end = eval_curve(spring, 0.98, 2.5);
        assert!(
            (near_end - 1.0).abs() < 0.02,
            "expected spring convergence near 1.0, got {}",
            near_end
        );
    }

    #[test]
    fn hold_curve_steps_at_keyframe_boundary() {
        let track = Track {
            keys: vec![
                Keyframe {
                    t: 0.0,
                    value: 10.0f32,
                    curve: CurveKind::Hold,
                },
                Keyframe {
                    t: 1.0,
                    value: 90.0f32,
                    curve: CurveKind::Linear,
                },
            ],
        };
        assert_eq!(track.eval(0.0, 0.0), 10.0);
        assert_eq!(track.eval(0.5, 0.0), 10.0);
        assert_eq!(track.eval(0.999, 0.0), 10.0);
        assert_eq!(track.eval(1.0, 0.0), 90.0);
    }

    #[test]
    fn track_validation_rejects_unsorted_and_duplicate_timestamps() {
        let unsorted = Track {
            keys: vec![
                Keyframe {
                    t: 1.0,
                    value: 0.0f32,
                    curve: CurveKind::Linear,
                },
                Keyframe {
                    t: 0.5,
                    value: 1.0f32,
                    curve: CurveKind::Linear,
                },
            ],
        };
        let mut errs = Vec::new();
        unsorted.validate_finite("t", |v| v.is_finite(), &mut errs);
        assert!(!errs.is_empty(), "expected unsorted keyframe error");

        let dup = Track {
            keys: vec![
                Keyframe {
                    t: 1.0,
                    value: 0.0f32,
                    curve: CurveKind::Linear,
                },
                Keyframe {
                    t: 1.0,
                    value: 1.0f32,
                    curve: CurveKind::Linear,
                },
            ],
        };
        let mut errs2 = Vec::new();
        dup.validate_finite("t", |v| v.is_finite(), &mut errs2);
        assert!(!errs2.is_empty(), "expected duplicate keyframe error");
    }

    #[test]
    fn track_empty_returns_default_and_color_lerp_is_vivid() {
        let empty = Track::<f32>::default();
        assert_eq!(empty.eval(2.5, 0.42), 0.42);

        let red = [1.0f32, 0.0, 0.0, 1.0];
        let green = [0.0f32, 1.0, 0.0, 1.0];
        let mid = red.interpolate(&green, 0.5);
        // Linear-sRGB mid yellow stays bright (~0.735) instead of muddy 0.5.
        assert!(
            mid[0] > 0.70 && mid[1] > 0.70 && mid[2].abs() < 1e-4,
            "expected vivid linear-sRGB midpoint, got {:?}",
            mid
        );

        let list_yaml = r#"[{ t: 0.0, value: 0.0, curve: linear }, { t: 1.0, value: 10.0 }]"#;
        let parsed: Track<f32> = serde_yaml::from_str(list_yaml).expect("shorthand list track");
        assert_eq!(parsed.keys.len(), 2);
        assert!((parsed.eval(0.5, 0.0) - 5.0).abs() < 1e-5);
    }
}
