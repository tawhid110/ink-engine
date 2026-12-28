//! Pure zero-dependency deterministic procedural noise helpers.
//! Every function is stateless and a pure function of `(coords, seed)`.

const F2: f32 = 0.366_025_4; // 0.5 * (sqrt(3.0) - 1.0)
const G2: f32 = 0.211_324_87; // (3.0 - sqrt(3.0)) / 6.0

const GRAD2: [[f32; 2]; 12] = [
    [1.0, 1.0],
    [-1.0, 1.0],
    [1.0, -1.0],
    [-1.0, -1.0],
    [1.0, 0.0],
    [-1.0, 0.0],
    [1.0, 0.0],
    [-1.0, 0.0],
    [0.0, 1.0],
    [0.0, -1.0],
    [0.0, 1.0],
    [0.0, -1.0],
];

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[inline]
pub fn hash_1d(ix: i32, seed: u64) -> u64 {
    splitmix64((ix as i64 as u64) ^ seed.wrapping_mul(0xD6E8_FEB8_6659_FD93))
}

#[inline]
pub fn hash_2d(ix: i32, iy: i32, seed: u64) -> u64 {
    let hx = (ix as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let hy = (iy as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    splitmix64(hx ^ hy ^ seed.wrapping_mul(0x94D0_49BB_1331_11EB))
}

#[inline]
fn grad1(ix: i32, seed: u64) -> f32 {
    let h = hash_1d(ix, seed);
    let unit = ((h >> 40) as u32) as f32 / ((1u32 << 24) - 1) as f32;
    unit * 2.0 - 1.0
}

/// 1D radial-falloff gradient noise in `[-1.0, 1.0]`.
pub fn simplex_1d(x: f32, seed: u64) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let i0 = x.floor() as i32;
    let x0 = x - i0 as f32;
    let x1 = x0 - 1.0;

    let mut t0 = (1.0 - x0 * x0).max(0.0);
    t0 *= t0;
    let n0 = t0 * t0 * grad1(i0, seed) * x0;

    let mut t1 = (1.0 - x1 * x1).max(0.0);
    t1 *= t1;
    let n1 = t1 * t1 * grad1(i0.wrapping_add(1), seed) * x1;

    ((n0 + n1) * 2.5).clamp(-1.0, 1.0)
}

/// Classic Gustavson 2D Simplex Noise in `[-1.0, 1.0]`.
pub fn simplex_2d(x: f32, y: f32, seed: u64) -> f32 {
    if !x.is_finite() || !y.is_finite() {
        return 0.0;
    }
    let s = (x + y) * F2;
    let i = (x + s).floor();
    let j = (y + s).floor();
    let t = (i + j) * G2;
    let x0 = x - (i - t);
    let y0 = y - (j - t);

    let (i1, j1) = if x0 > y0 { (1i32, 0i32) } else { (0i32, 1i32) };

    let x1 = x0 - i1 as f32 + G2;
    let y1 = y0 - j1 as f32 + G2;
    let x2 = x0 - 1.0 + 2.0 * G2;
    let y2 = y0 - 1.0 + 2.0 * G2;

    let ii = i as i32;
    let jj = j as i32;

    let mut n = 0.0f32;

    let mut t0 = 0.5 - x0 * x0 - y0 * y0;
    if t0 >= 0.0 {
        t0 *= t0;
        let g = GRAD2[(hash_2d(ii, jj, seed) % 12) as usize];
        n += t0 * t0 * (g[0] * x0 + g[1] * y0);
    }

    let mut t1 = 0.5 - x1 * x1 - y1 * y1;
    if t1 >= 0.0 {
        t1 *= t1;
        let g = GRAD2[(hash_2d(ii.wrapping_add(i1), jj.wrapping_add(j1), seed) % 12) as usize];
        n += t1 * t1 * (g[0] * x1 + g[1] * y1);
    }

    let mut t2 = 0.5 - x2 * x2 - y2 * y2;
    if t2 >= 0.0 {
        t2 *= t2;
        let g = GRAD2[(hash_2d(ii.wrapping_add(1), jj.wrapping_add(1), seed) % 12) as usize];
        n += t2 * t2 * (g[0] * x2 + g[1] * y2);
    }

    (70.0 * n).clamp(-1.0, 1.0)
}

/// Multi-octave 1D Fractal Brownian Motion normalized to `[-1.0, 1.0]`.
pub fn fbm_1d(x: f32, octaves: u32, seed: u64) -> f32 {
    if octaves == 0 || !x.is_finite() {
        return 0.0;
    }
    let octs = octaves.clamp(1, 8);
    let mut sum = 0.0f32;
    let mut norm = 0.0f32;
    let mut freq = 1.0f32;
    let mut amp = 1.0f32;
    for o in 0..octs {
        let o_seed = seed.wrapping_add((o as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        sum += simplex_1d(x * freq, o_seed) * amp;
        norm += amp;
        freq *= 2.0;
        amp *= 0.5;
    }
    if norm > 0.0 {
        (sum / norm).clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Multi-octave 2D Fractal Brownian Motion normalized to `[-1.0, 1.0]`.
pub fn fbm_2d(x: f32, y: f32, octaves: u32, seed: u64) -> f32 {
    if octaves == 0 || !x.is_finite() || !y.is_finite() {
        return 0.0;
    }
    let octs = octaves.clamp(1, 8);
    let mut sum = 0.0f32;
    let mut norm = 0.0f32;
    let mut freq = 1.0f32;
    let mut amp = 1.0f32;
    for o in 0..octs {
        let o_seed = seed.wrapping_add((o as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        sum += simplex_2d(x * freq, y * freq, o_seed) * amp;
        norm += amp;
        freq *= 2.0;
        amp *= 0.5;
    }
    if norm > 0.0 {
        (sum / norm).clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Smooth divergence-free 2D curl-noise velocity vector via finite-difference partial derivatives of `fbm_2d`.
pub fn curl_2d(x: f32, y: f32, seed: u64) -> [f32; 2] {
    if !x.is_finite() || !y.is_finite() {
        return [0.0, 0.0];
    }
    let eps = 0.01f32;
    let dpsi_dy = (fbm_2d(x, y + eps, 3, seed) - fbm_2d(x, y - eps, 3, seed)) / (2.0 * eps);
    let dpsi_dx = (fbm_2d(x + eps, y, 3, seed) - fbm_2d(x - eps, y, 3, seed)) / (2.0 * eps);
    if !dpsi_dx.is_finite() || !dpsi_dy.is_finite() {
        [0.0, 0.0]
    } else {
        [dpsi_dy, -dpsi_dx]
    }
}

/// Deterministic 12 FPS ("on twos") hand-drawn ink boil offset clamped to `[-amp_px, amp_px]`.
pub fn boil_offset(vertex_idx: u32, t: f32, amp_px: f32, seed: u64) -> [f32; 2] {
    let amp = amp_px.abs();
    if amp <= 1e-6 || !t.is_finite() || !amp.is_finite() {
        return [0.0, 0.0];
    }
    let step = (t.max(0.0) * 12.0).floor();
    let dx = simplex_2d(vertex_idx as f32 * 0.73 + 1.3, step * 1.17, seed) * amp;
    let dy = simplex_2d(
        vertex_idx as f32 * 0.73 + 17.9,
        step * 1.17 + 31.1,
        seed ^ 0xA5A5_5A5A_1234_5678,
    ) * amp;
    [dx.clamp(-amp, amp), dy.clamp(-amp, amp)]
}

/// Deterministic 64-bit FNV-1a hash helper for deriving stable seeds from strings.
pub fn seed_from_str(s: &str) -> u64 {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for &b in s.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01B3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    #[test]
    fn simplex_and_fbm_are_deterministic_finite_and_bounded() {
        let seeds = [0u64, 42, 0xDEAD_BEEF_CAFE_BABEu64];
        let xs = [-100.25f32, -3.7, -0.01, 0.0, 0.37, 1.5, 19.9, 1024.3];
        for &seed in &seeds {
            for &x in &xs {
                let s1 = simplex_1d(x, seed);
                let s1_rep = simplex_1d(x, seed);
                assert_eq!(s1, s1_rep);
                assert!(s1.is_finite() && (-1.0..=1.0).contains(&s1));

                let f1 = fbm_1d(x, 4, seed);
                assert_eq!(f1, fbm_1d(x, 4, seed));
                assert!(f1.is_finite() && (-1.0..=1.0).contains(&f1));

                for &y in &xs {
                    let s2 = simplex_2d(x, y, seed);
                    assert_eq!(s2, simplex_2d(x, y, seed));
                    assert!(s2.is_finite() && (-1.0..=1.0).contains(&s2));

                    let f2 = fbm_2d(x, y, 4, seed);
                    assert_eq!(f2, fbm_2d(x, y, 4, seed));
                    assert!(f2.is_finite() && (-1.0..=1.0).contains(&f2));
                }
            }
        }
        assert_eq!(simplex_1d(f32::NAN, 7), 0.0);
        assert_eq!(simplex_1d(f32::INFINITY, 7), 0.0);
        assert_eq!(simplex_2d(f32::NAN, 1.0, 7), 0.0);
        assert_eq!(simplex_2d(1.0, f32::NEG_INFINITY, 7), 0.0);
        assert_eq!(fbm_1d(1.0, 0, 7), 0.0);
        assert_eq!(fbm_2d(1.0, 2.0, 0, 7), 0.0);
    }

    #[test]
    fn fbm_circle_is_seam_free() {
        let seed = 123456789u64;
        let r = 1.8f32;
        let v0 = fbm_2d(0.0_f32.cos() * r, 0.0_f32.sin() * r, 3, seed);
        let v2pi = fbm_2d((2.0 * PI).cos() * r, (2.0 * PI).sin() * r, 3, seed);
        assert!(
            (v0 - v2pi).abs() < 1e-5,
            "periodic seam mismatch: v0={} vs v2pi={}",
            v0,
            v2pi
        );
        // True C0 continuity right across the 0 / 2pi seam (tiny arc step)
        let eps = 0.001f32;
        let v_before = fbm_2d((2.0 * PI - eps).cos() * r, (2.0 * PI - eps).sin() * r, 3, seed);
        let v_after = fbm_2d(eps.cos() * r, eps.sin() * r, 3, seed);
        assert!(
            (v_before - v_after).abs() < 0.02,
            "expected smooth wrap around 0/2pi: before={}, after={}",
            v_before,
            v_after
        );
    }

    #[test]
    fn curl_2d_is_deterministic_finite_and_nontrivial() {
        let a = curl_2d(1.23, 4.56, 99);
        let b = curl_2d(1.23, 4.56, 99);
        assert_eq!(a, b);
        assert!(a[0].is_finite() && a[1].is_finite());
        let mag = (a[0] * a[0] + a[1] * a[1]).sqrt();
        assert!(mag > 1e-3, "expected non-trivial curl vector, got {:?}", a);
        assert_eq!(curl_2d(f32::NAN, 0.0, 99), [0.0, 0.0]);
    }

    #[test]
    fn boil_offset_steps_at_12fps_and_respects_amp_bound() {
        let amp = 0.55f32;
        let a = boil_offset(7, 0.01, amp, 555);
        let b = boil_offset(7, 0.07, amp, 555);
        let c = boil_offset(7, 0.09, amp, 555);
        assert_eq!(a, b, "same 1/12s bucket must match");
        assert_ne!(a, c, "different 1/12s bucket must change");
        for i in 0..64u32 {
            let [dx, dy] = boil_offset(i, i as f32 * 0.05, amp, 555);
            assert!(dx.is_finite() && dy.is_finite());
            assert!(dx.abs() <= amp + 1e-6 && dy.abs() <= amp + 1e-6);
        }
        assert_eq!(boil_offset(0, f32::NAN, amp, 555), [0.0, 0.0]);
    }
}
