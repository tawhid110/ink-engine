#[cfg(not(target_arch = "wasm32"))]
use crate::schema::ParticleDrawShape;
use crate::schema::{KenBurns, LayerMeta, Scene, SchematicNode};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tiny_skia::{Color, Pixmap, Transform};

const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// Immutable, `Arc`-shared decoded PNG sprite & SVG cache for lock-free `rayon` rendering.
#[derive(Default, Clone)]
pub struct AssetCache {
    pixmaps: HashMap<String, Arc<Pixmap>>,
    svgs: HashMap<String, Arc<String>>,
}

impl AssetCache {
    pub fn new() -> Self {
        Self {
            pixmaps: HashMap::new(),
            svgs: HashMap::new(),
        }
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.pixmaps.len() + self.svgs.len()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.pixmaps.is_empty() && self.svgs.is_empty()
    }

    pub fn get(&self, key: &str) -> Option<&Arc<Pixmap>> {
        self.pixmaps.get(key)
    }

    pub fn get_svg(&self, key: &str) -> Option<&str> {
        self.svgs.get(key).map(|s| s.as_str())
    }

    pub fn svgs_map(&self) -> &HashMap<String, Arc<String>> {
        &self.svgs
    }

    pub fn register_svg_str(&mut self, key: impl Into<String>, svg: impl Into<String>) -> Arc<String> {
        let key_s = key.into();
        let arc = Arc::new(svg.into());
        self.svgs.insert(key_s.clone(), Arc::clone(&arc));
        if !key_s.starts_with("mem://") {
            self.svgs.insert(format!("mem://{}", key_s), Arc::clone(&arc));
        }
        arc
    }

    /// Detects PNG bytes vs UTF-8 SVG text and stores under both `key` and `mem://<key>`.
    /// Returns `"png"` or `"svg"`.
    pub fn register_asset_bytes(&mut self, key: impl Into<String>, bytes: &[u8]) -> Result<&'static str, String> {
        let key_s = key.into();
        if bytes.len() >= 8 && &bytes[0..8] == PNG_MAGIC {
            let arc = self.register_png_bytes(key_s.clone(), bytes)?;
            if !key_s.starts_with("mem://") {
                self.pixmaps.insert(format!("mem://{}", key_s), arc);
            }
            return Ok("png");
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|_| format!("Asset '{}' is neither a valid PNG nor UTF-8 SVG", key_s))?;
        let trimmed = text.trim_start_matches('\u{feff}').trim_start();
        if trimmed.contains("<svg") || key_s.to_ascii_lowercase().ends_with(".svg") {
            self.register_svg_str(key_s, text.to_string());
            return Ok("svg");
        }
        Err(format!("Asset '{}' is not a recognized PNG or SVG file", key_s))
    }

    pub fn remove(&mut self, key: &str) {
        let mem = if key.starts_with("mem://") {
            key.to_string()
        } else {
            format!("mem://{}", key)
        };
        let bare = key.strip_prefix("mem://").unwrap_or(key).to_string();
        self.pixmaps.remove(&bare);
        self.pixmaps.remove(&mem);
        self.svgs.remove(&bare);
        self.svgs.remove(&mem);
    }

    pub fn clear(&mut self) {
        self.pixmaps.clear();
        self.svgs.clear();
    }

    #[allow(dead_code)]
    pub fn register_pixmap(&mut self, key: impl Into<String>, pixmap: Pixmap) -> Arc<Pixmap> {
        let arc = Arc::new(pixmap);
        self.pixmaps.insert(key.into(), Arc::clone(&arc));
        arc
    }

    /// Decodes raw PNG bytes into a premultiplied `Pixmap` and stores it under `key`.
    /// Designed for both unit tests and future WASM in-memory asset uploads.
    #[allow(dead_code)]
    pub fn register_png_bytes(
        &mut self,
        key: impl Into<String>,
        bytes: &[u8],
    ) -> Result<Arc<Pixmap>, String> {
        let key_s = key.into();
        if bytes.len() < 8 || &bytes[0..8] != PNG_MAGIC {
            return Err(format!("Asset '{}' is not a valid PNG (bad magic header)", key_s));
        }
        let pm = Pixmap::decode_png(bytes)
            .map_err(|e| format!("Failed to decode PNG asset '{}': {}", key_s, e))?;
        let arc = Arc::new(pm);
        self.pixmaps.insert(key_s, Arc::clone(&arc));
        Ok(arc)
    }

    /// Loads and caches a PNG file from disk under `key` (returns cached `Arc` if already loaded).
    pub fn load_png_file(&mut self, key: &str, path: &Path) -> Result<Arc<Pixmap>, String> {
        if let Some(existing) = self.pixmaps.get(key) {
            return Ok(Arc::clone(existing));
        }
        let bytes = fs::read(path)
            .map_err(|e| format!("Failed to read PNG sprite '{}': {}", path.display(), e))?;
        if bytes.len() < 8 || &bytes[0..8] != PNG_MAGIC {
            return Err(format!(
                "Sprite '{}' is not a valid PNG file (missing PNG header)",
                path.display()
            ));
        }
        let pm = Pixmap::decode_png(&bytes)
            .map_err(|e| format!("Failed to decode PNG sprite '{}': {}", path.display(), e))?;
        let arc = Arc::new(pm);
        self.pixmaps.insert(key.to_string(), Arc::clone(&arc));
        Ok(arc)
    }

    /// Pre-loads every file-backed `SchematicNode::Sprite` and custom particle sprite once before rendering.
    pub fn preload_for_scene(scene: &Scene) -> Result<Self, String> {
        let mut cache = Self::new();
        Self::preload_nodes(&mut cache, &scene.schematics, scene.base_dir.as_deref())?;
        for shot in &scene.scenes {
            Self::preload_nodes(&mut cache, &shot.schematics, scene.base_dir.as_deref())?;
        }
        Ok(cache)
    }

    /// Pre-loads missing disk-backed sprites while preserving any caller-supplied in-memory assets.
    pub fn preload_for_scene_with_base(scene: &Scene, base: &Self) -> Result<Self, String> {
        let mut cache = base.clone();
        Self::preload_nodes(&mut cache, &scene.schematics, scene.base_dir.as_deref())?;
        for shot in &scene.scenes {
            Self::preload_nodes(&mut cache, &shot.schematics, scene.base_dir.as_deref())?;
        }
        Ok(cache)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn preload_nodes(
        cache: &mut Self,
        nodes: &[SchematicNode],
        base_dir: Option<&Path>,
    ) -> Result<(), String> {
        for node in nodes {
            match node {
                SchematicNode::Sprite { src, .. } => {
                    if src.starts_with("mem://") || cache.pixmaps.contains_key(src) {
                        continue;
                    }
                    let resolved = resolve_asset_path(src, base_dir);
                    cache.load_png_file(src, &resolved)?;
                }
                SchematicNode::ParticleEmitter {
                    draw_shape: ParticleDrawShape::CustomSprite(src),
                    ..
                } => {
                    if src.starts_with("mem://") || cache.pixmaps.contains_key(src) {
                        continue;
                    }
                    let resolved = resolve_asset_path(src, base_dir);
                    cache.load_png_file(src, &resolved)?;
                }
                SchematicNode::BoneRig { attachments, .. } => {
                    for att in attachments {
                        if let Some(ref src) = att.sprite {
                            if src.starts_with("mem://") || cache.pixmaps.contains_key(src) {
                                continue;
                            }
                            let resolved = resolve_asset_path(src, base_dir);
                            cache.load_png_file(src, &resolved)?;
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    fn preload_nodes(
        _cache: &mut Self,
        _nodes: &[SchematicNode],
        _base_dir: Option<&Path>,
    ) -> Result<(), String> {
        Ok(())
    }
}

/// Resolves a sprite `src` path relative to `base_dir` (usually the Beat-Sheet YAML directory).
pub fn resolve_asset_path(src: &str, base_dir: Option<&Path>) -> PathBuf {
    let p = Path::new(src);
    if p.is_absolute() {
        p.to_path_buf()
    } else if let Some(base) = base_dir {
        base.join(p)
    } else {
        p.to_path_buf()
    }
}

/// Strictly validates that a sprite source is either a non-empty `mem://` key or a real decodable PNG.
pub fn validate_png_source(src: &str, base_dir: Option<&Path>) -> Result<(), String> {
    if src.trim().is_empty() {
        return Err("sprite src must not be empty".to_string());
    }
    if let Some(rest) = src.strip_prefix("mem://") {
        if rest.trim().is_empty() {
            return Err("mem:// sprite src must include a non-empty asset key".to_string());
        }
        return Ok(());
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = base_dir;
        return Ok(());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let resolved = resolve_asset_path(src, base_dir);
        if !resolved.exists() {
            return Err(format!("sprite PNG '{}' not found", resolved.display()));
        }
        let bytes = fs::read(&resolved)
            .map_err(|e| format!("failed reading sprite PNG '{}': {}", resolved.display(), e))?;
        if bytes.len() < 8 || &bytes[0..8] != PNG_MAGIC {
            return Err(format!(
                "sprite '{}' is not a valid PNG (bad magic header)",
                resolved.display()
            ));
        }
        Pixmap::decode_png(&bytes)
            .map_err(|e| format!("sprite '{}' failed PNG decode: {}", resolved.display(), e))?;
        Ok(())
    }
}

/// Resolves displayed `[width, height]` while preserving native aspect ratio if one axis is `<= 0`.
pub fn resolve_sprite_size(src_w: f32, src_h: f32, req: Option<[f32; 2]>) -> [f32; 2] {
    let sw = src_w.max(1.0);
    let sh = src_h.max(1.0);
    match req {
        None => [sw, sh],
        Some([w, h]) if w > 0.0 && h > 0.0 => [w, h],
        Some([w, _]) if w > 0.0 => [w, w * (sh / sw)],
        Some([_, h]) if h > 0.0 => [h * (sw / sh), h],
        Some(_) => [sw, sh],
    }
}

/// Computes the local-to-world `Transform` mapping source PNG pixel coordinates to world space.
#[allow(clippy::too_many_arguments)]
pub fn compute_sprite_transform(
    src_w: f32,
    src_h: f32,
    center: [f32; 2],
    size: Option<[f32; 2]>,
    pivot: [f32; 2],
    flip_x: bool,
    flip_y: bool,
    rot_deg: f32,
    ken_burns: Option<&KenBurns>,
    meta: &LayerMeta,
    t: f32,
    scene_duration: f32,
) -> Transform {
    let dst = resolve_sprite_size(src_w, src_h, size);
    let sx = (dst[0] / src_w.max(1.0)) * if flip_x { -1.0 } else { 1.0 };
    let sy = (dst[1] / src_h.max(1.0)) * if flip_y { -1.0 } else { 1.0 };
    let px = pivot[0] * src_w;
    let py = pivot[1] * src_h;

    let (kb_scale, kb_dx, kb_dy) = if let Some(kb) = ken_burns {
        let kb_start = kb.t_start.or(meta.t_in).unwrap_or(0.0);
        let kb_end = kb.t_end.or(meta.t_out).unwrap_or(scene_duration.max(kb_start + 1e-4));
        let u = ((t - kb_start) / (kb_end - kb_start).max(1e-4)).clamp(0.0, 1.0);
        (
            kb.start_scale + (kb.end_scale - kb.start_scale) * u,
            kb.start_offset[0] + (kb.end_offset[0] - kb.start_offset[0]) * u,
            kb.start_offset[1] + (kb.end_offset[1] - kb.start_offset[1]) * u,
        )
    } else {
        (1.0, 0.0, 0.0)
    };

    Transform::from_translate(center[0] + kb_dx, center[1] + kb_dy)
        .pre_rotate(rot_deg)
        .pre_scale(sx * kb_scale, sy * kb_scale)
        .pre_translate(-px, -py)
}

/// Applies a premultiplied-safe color tint onto `src` without edge fringing or division.
pub fn apply_tint_premul(src: &Pixmap, tint: Color, amount: f32, dst: &mut Pixmap) {
    let amt = amount.clamp(0.0, 1.0);
    let inv = 1.0 - amt;
    let tr_n = tint.red().clamp(0.0, 1.0);
    let tg_n = tint.green().clamp(0.0, 1.0);
    let tb_n = tint.blue().clamp(0.0, 1.0);

    let s_bytes = src.data();
    let d_bytes = dst.data_mut();
    for (sp, dp) in s_bytes.chunks_exact(4).zip(d_bytes.chunks_exact_mut(4)) {
        let sa = sp[3];
        if sa == 0 {
            dp[0] = 0;
            dp[1] = 0;
            dp[2] = 0;
            dp[3] = 0;
            continue;
        }
        let saf = sa as f32;
        let r = (sp[0] as f32 * inv + (tr_n * saf) * amt).round().clamp(0.0, saf) as u8;
        let g = (sp[1] as f32 * inv + (tg_n * saf) * amt).round().clamp(0.0, saf) as u8;
        let b = (sp[2] as f32 * inv + (tb_n * saf) * amt).round().clamp(0.0, saf) as u8;
        dp[0] = r;
        dp[1] = g;
        dp[2] = b;
        dp[3] = sa;
    }
}

/// Builds a padded, pre-blurred premultiplied drop-shadow `Pixmap` once for caching
/// (replaces 17 per-frame `draw_pixmap` blur taps). Returns `(shadow_pixmap, pad_px)`.
pub fn build_blurred_shadow_pixmap(src: &Pixmap, shadow_col: Color, blur_px: f32) -> (Pixmap, u32) {
    let sw = src.width() as usize;
    let sh = src.height() as usize;
    let pad = (blur_px.ceil().max(0.0) as u32).min(48);
    let p = pad as usize;
    let dw = sw + 2 * p;
    let dh = sh + 2 * p;
    let mut out = Pixmap::new(dw as u32, dh as u32).expect("valid blurred shadow pixmap dims");

    let sr = shadow_col.red().clamp(0.0, 1.0);
    let sg = shadow_col.green().clamp(0.0, 1.0);
    let sb = shadow_col.blue().clamp(0.0, 1.0);
    let sa_mul = shadow_col.alpha().clamp(0.0, 1.0);

    {
        let s_bytes = src.data();
        let d_bytes = out.data_mut();
        for y in 0..sh {
            let s_row = y * sw * 4;
            let d_row = ((y + p) * dw + p) * 4;
            for x in 0..sw {
                let si = s_row + x * 4;
                let sa = s_bytes[si + 3];
                if sa == 0 {
                    continue;
                }
                let eff_a = (sa as f32 * sa_mul).round().clamp(0.0, 255.0);
                let di = d_row + x * 4;
                d_bytes[di] = (sr * eff_a).round().clamp(0.0, eff_a) as u8;
                d_bytes[di + 1] = (sg * eff_a).round().clamp(0.0, eff_a) as u8;
                d_bytes[di + 2] = (sb * eff_a).round().clamp(0.0, eff_a) as u8;
                d_bytes[di + 3] = eff_a as u8;
            }
        }
    }

    if blur_px > 0.5 && dw > 1 && dh > 1 {
        let radius = (blur_px * 0.65).round().clamp(1.0, 32.0) as usize;
        let inv_k = 1.0 / ((radius * 2 + 1) as f32);
        let r_i = radius as isize;
        let w_max = (dw - 1) as isize;
        let h_max = (dh - 1) as isize;
        let mut buf: Vec<[f32; 4]> = out
            .data()
            .chunks_exact(4)
            .map(|c| [c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32])
            .collect();
        let mut tmp = vec![[0.0f32; 4]; dw * dh];

        for _ in 0..2 {
            // Horizontal pass (buf -> tmp)
            for y in 0..dh {
                let row = y * dw;
                let mut s0 = 0.0f32;
                let mut s1 = 0.0f32;
                let mut s2 = 0.0f32;
                let mut s3 = 0.0f32;
                for k in -r_i..=r_i {
                    let px = buf[row + k.clamp(0, w_max) as usize];
                    s0 += px[0];
                    s1 += px[1];
                    s2 += px[2];
                    s3 += px[3];
                }
                for x in 0..dw {
                    tmp[row + x] = [s0 * inv_k, s1 * inv_k, s2 * inv_k, s3 * inv_k];
                    let add_x = (x as isize + r_i + 1).clamp(0, w_max) as usize;
                    let sub_x = (x as isize - r_i).clamp(0, w_max) as usize;
                    let pa = buf[row + add_x];
                    let ps = buf[row + sub_x];
                    s0 += pa[0] - ps[0];
                    s1 += pa[1] - ps[1];
                    s2 += pa[2] - ps[2];
                    s3 += pa[3] - ps[3];
                }
            }
            // Vertical pass (tmp -> buf)
            for x in 0..dw {
                let mut s0 = 0.0f32;
                let mut s1 = 0.0f32;
                let mut s2 = 0.0f32;
                let mut s3 = 0.0f32;
                for k in -r_i..=r_i {
                    let px = tmp[k.clamp(0, h_max) as usize * dw + x];
                    s0 += px[0];
                    s1 += px[1];
                    s2 += px[2];
                    s3 += px[3];
                }
                for y in 0..dh {
                    buf[y * dw + x] = [s0 * inv_k, s1 * inv_k, s2 * inv_k, s3 * inv_k];
                    let add_y = (y as isize + r_i + 1).clamp(0, h_max) as usize;
                    let sub_y = (y as isize - r_i).clamp(0, h_max) as usize;
                    let pa = tmp[add_y * dw + x];
                    let ps = tmp[sub_y * dw + x];
                    s0 += pa[0] - ps[0];
                    s1 += pa[1] - ps[1];
                    s2 += pa[2] - ps[2];
                    s3 += pa[3] - ps[3];
                }
            }
        }

        let d_bytes = out.data_mut();
        for (dp, px) in d_bytes.chunks_exact_mut(4).zip(buf.iter()) {
            let a = px[3].round().clamp(0.0, 255.0);
            dp[0] = px[0].round().clamp(0.0, a) as u8;
            dp[1] = px[1].round().clamp(0.0, a) as u8;
            dp[2] = px[2].round().clamp(0.0, a) as u8;
            dp[3] = a as u8;
        }
    }

    (out, pad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{Scene, SchematicNode, SpriteFilterQuality};
    use tiny_skia::{FillRule, Paint, PathBuilder, Rect};

    fn make_synthetic_rgba_pixmap(w: u32, h: u32) -> Pixmap {
        let mut pm = Pixmap::new(w, h).unwrap();
        let rect = Rect::from_xywh(w as f32 * 0.25, h as f32 * 0.25, w as f32 * 0.5, h as f32 * 0.5).unwrap();
        let path = PathBuilder::from_rect(rect);
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(40, 200, 255, 255));
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        pm
    }

    #[test]
    fn decode_synthetic_rgba_png_preserves_alpha_and_premul_tint() {
        let orig = make_synthetic_rgba_pixmap(64, 64);
        let png_bytes = orig.encode_png().expect("encode synthetic PNG");

        let mut cache = AssetCache::new();
        let decoded = cache
            .register_png_bytes("mem://synth", &png_bytes)
            .expect("decode synthetic PNG");
        assert_eq!((decoded.width(), decoded.height()), (64, 64));
        // Transparent corner stays strictly alpha == 0.
        assert_eq!(decoded.pixel(0, 0).unwrap().alpha(), 0);
        // Opaque center preserves color.
        let center = decoded.pixel(32, 32).unwrap();
        assert_eq!(center.alpha(), 255);
        assert!(center.blue() > 240 && center.red() < 60);

        let mut tinted = Pixmap::new(64, 64).unwrap();
        apply_tint_premul(&decoded, Color::from_rgba8(255, 255, 255, 255), 1.0, &mut tinted);
        assert_eq!(tinted.pixel(0, 0).unwrap().alpha(), 0);
        assert_eq!(tinted.pixel(0, 0).unwrap().red(), 0);
        let tc = tinted.pixel(32, 32).unwrap();
        assert_eq!((tc.red(), tc.green(), tc.blue(), tc.alpha()), (255, 255, 255, 255));
    }

    #[test]
    fn flip_x_and_pivot_affine_transform_math() {
        assert_eq!(resolve_sprite_size(100.0, 50.0, Some([200.0, 0.0])), [200.0, 100.0]);
        assert_eq!(resolve_sprite_size(100.0, 50.0, Some([0.0, 100.0])), [200.0, 100.0]);

        let meta = LayerMeta::default();
        let xf = compute_sprite_transform(
            100.0,
            50.0,
            [500.0, 300.0],
            Some([200.0, 100.0]),
            [0.5, 0.5],
            true,
            false,
            0.0,
            None,
            &meta,
            0.0,
            4.0,
        );
        // Source pivot (50, 25) maps directly to center (500, 300).
        let px = xf.sx * 50.0 + xf.tx;
        let py = xf.sy * 25.0 + xf.ty;
        assert!((px - 500.0).abs() < 1e-3 && (py - 300.0).abs() < 1e-3);
        // Flip X reverses horizontal scale and maps source x=0 to right edge (600, 300).
        assert!((xf.sx - -2.0).abs() < 1e-3);
        assert!(((xf.sx * 0.0 + xf.tx) - 600.0).abs() < 1e-3);

        // Top-left pivot maps (0, 0) to center.
        let xf_tl = compute_sprite_transform(
            100.0,
            50.0,
            [500.0, 300.0],
            None,
            [0.0, 0.0],
            false,
            false,
            0.0,
            None,
            &meta,
            0.0,
            4.0,
        );
        assert!((xf_tl.tx - 500.0).abs() < 1e-3 && (xf_tl.ty - 300.0).abs() < 1e-3);

        // KenBurns midpoint scales & translates smoothly.
        let kb = KenBurns {
            start_scale: 1.0,
            end_scale: 1.4,
            start_offset: [0.0, 0.0],
            end_offset: [-40.0, 20.0],
            t_start: Some(0.0),
            t_end: Some(2.0),
        };
        let xf_kb = compute_sprite_transform(
            100.0,
            100.0,
            [500.0, 300.0],
            None,
            [0.5, 0.5],
            false,
            false,
            0.0,
            Some(&kb),
            &meta,
            1.0,
            4.0,
        );
        assert!((xf_kb.sx - 1.2).abs() < 1e-3);
        let cx = xf_kb.sx * 50.0 + xf_kb.tx;
        let cy = xf_kb.sy * 50.0 + xf_kb.ty;
        assert!((cx - 480.0).abs() < 1e-3 && (cy - 310.0).abs() < 1e-3);
    }

    #[test]
    fn validate_rejects_missing_and_corrupt_png_files() {
        let mut s = Scene::demo_anime();
        s.schematics.push(SchematicNode::Sprite {
            id: "missing".into(),
            src: "does_not_exist_99999.png".into(),
            center: [500.0, 500.0],
            size: None,
            pivot: [0.5, 0.5],
            flip_x: false,
            flip_y: false,
            rot_deg: 0.0,
            tint: None,
            tint_amount: 0.0,
            shadow: None,
            ken_burns: None,
            filter_quality: SpriteFilterQuality::Bilinear,
            meta: LayerMeta::default(),
        });
        let errs = s.validate().unwrap_err();
        assert!(errs.iter().any(|e| e.contains("not found")));

        let corrupt_path = std::env::temp_dir().join("ink_engine_corrupt_sprite_test.png");
        fs::write(&corrupt_path, b"not a real png file").unwrap();
        let mut s2 = Scene::demo_anime();
        s2.schematics.push(SchematicNode::Sprite {
            id: "corrupt".into(),
            src: corrupt_path.to_string_lossy().to_string(),
            center: [500.0, 500.0],
            size: None,
            pivot: [0.5, 0.5],
            flip_x: false,
            flip_y: false,
            rot_deg: 0.0,
            tint: None,
            tint_amount: 0.0,
            shadow: None,
            ken_burns: None,
            filter_quality: SpriteFilterQuality::Bilinear,
            meta: LayerMeta::default(),
        });
        let errs2 = s2.validate().unwrap_err();
        let _ = fs::remove_file(&corrupt_path);
        assert!(errs2.iter().any(|e| e.contains("not a valid PNG")));
    }
}
