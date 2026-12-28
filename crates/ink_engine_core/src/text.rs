use fontdue::{Font, FontSettings, Metrics};
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use tiny_skia::{Color, Pixmap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontStyle {
    Bold,
    Regular,
    Mono,
}

impl FontStyle {
    fn slot(self) -> u8 {
        match self {
            FontStyle::Bold => 0,
            FontStyle::Regular => 1,
            FontStyle::Mono => 2,
        }
    }
}

const BANGLA_SLOT: u8 = 3;
const CJK_SLOT: u8 = 4;

struct LatinFontSet {
    fonts: [Option<Font>; 3],
}

struct BanglaFont {
    bytes: Vec<u8>,
    font: Font,
    units_per_em: f32,
}

static LATIN_FONTS: OnceLock<LatinFontSet> = OnceLock::new();
static BANGLA_FONT_OVERRIDE: OnceLock<PathBuf> = OnceLock::new();
static BANGLA_FONT: OnceLock<Option<BanglaFont>> = OnceLock::new();
static CJK_FONT_OVERRIDE: OnceLock<PathBuf> = OnceLock::new();
#[cfg(not(target_arch = "wasm32"))]
static CJK_FONT: OnceLock<Option<Font>> = OnceLock::new();

static MEM_LATIN_FONTS: OnceLock<RwLock<[Option<Arc<Font>>; 3]>> = OnceLock::new();
static MEM_BANGLA_FONT: OnceLock<RwLock<Option<Arc<BanglaFont>>>> = OnceLock::new();
static MEM_CJK_FONT: OnceLock<RwLock<Option<Arc<Font>>>> = OnceLock::new();
static FONT_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Returns a monotonically increasing generation counter bumped whenever an in-memory font is registered.
pub fn font_generation() -> u64 {
    FONT_GENERATION.load(Ordering::Relaxed)
}

/// Registers an in-memory TTF/OTF/TTC font buffer for WASM, tests, or embedded apps.
/// Supported names (case-insensitive): `"bold"`/`"latin"`/`"latin_bold"`, `"regular"`/`"latin_regular"`,
/// `"mono"`/`"latin_mono"`, `"bangla"`/`"bn"`, `"cjk"`/`"jp"`/`"kr"`.
pub fn register_font_bytes(name: &str, bytes: &[u8]) -> Result<(), String> {
    let key = name.trim().to_ascii_lowercase();
    match key.as_str() {
        "bold" | "latin" | "latin_bold" | "regular" | "latin_regular" | "mono" | "latin_mono" => {
            let slot = match key.as_str() {
                "regular" | "latin_regular" => 1usize,
                "mono" | "latin_mono" => 2usize,
                _ => 0usize,
            };
            let font = Arc::new(
                Font::from_bytes(
                    bytes.to_vec(),
                    FontSettings {
                        collection_index: 0,
                        ..FontSettings::default()
                    },
                )
                .map_err(|e| format!("Failed parsing font '{}': {}", name, e))?,
            );
            let lock = MEM_LATIN_FONTS.get_or_init(|| RwLock::new([None, None, None]));
            let mut guard = lock.write().map_err(|_| "Font lock poisoned".to_string())?;
            guard[slot] = Some(Arc::clone(&font));
            for s in guard.iter_mut() {
                if s.is_none() {
                    *s = Some(Arc::clone(&font));
                }
            }
            FONT_GENERATION.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
        "bangla" | "bn" | "bengali" => {
            let owned = bytes.to_vec();
            let face = rustybuzz::Face::from_slice(&owned, 0)
                .ok_or_else(|| format!("Failed parsing Bangla font '{}' with rustybuzz", name))?;
            let units_per_em = face.units_per_em().max(1) as f32;
            let font = Font::from_bytes(
                owned.clone(),
                FontSettings {
                    collection_index: 0,
                    ..FontSettings::default()
                },
            )
            .map_err(|e| format!("Failed parsing Bangla font '{}': {}", name, e))?;
            let bf = Arc::new(BanglaFont {
                bytes: owned,
                font,
                units_per_em,
            });
            let lock = MEM_BANGLA_FONT.get_or_init(|| RwLock::new(None));
            let mut guard = lock.write().map_err(|_| "Font lock poisoned".to_string())?;
            *guard = Some(bf);
            FONT_GENERATION.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
        "cjk" | "jp" | "kr" | "zh" => {
            let font = Arc::new(
                Font::from_bytes(
                    bytes.to_vec(),
                    FontSettings {
                        collection_index: 0,
                        ..FontSettings::default()
                    },
                )
                .map_err(|e| format!("Failed parsing CJK font '{}': {}", name, e))?,
            );
            let lock = MEM_CJK_FONT.get_or_init(|| RwLock::new(None));
            let mut guard = lock.write().map_err(|_| "Font lock poisoned".to_string())?;
            *guard = Some(font);
            FONT_GENERATION.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
        _ => Err(format!(
            "Unknown font slot '{}'. Expected bold, regular, mono, bangla, or cjk",
            name
        )),
    }
}

/// Sets an optional custom TTF/TTC font path for Bangla Unicode shaping.
/// Must be called before the first Bangla text measurement/draw.
pub fn set_bangla_font_override(path: PathBuf) {
    let _ = BANGLA_FONT_OVERRIDE.set(path);
}

/// Sets an optional custom TTF/TTC font path for Japanese/Korean/Chinese SFX glyphs.
pub fn set_cjk_font_override(path: PathBuf) {
    let _ = CJK_FONT_OVERRIDE.set(path);
}

fn mem_latin_font(slot: usize) -> Option<Arc<Font>> {
    MEM_LATIN_FONTS
        .get()
        .and_then(|l| l.read().ok())
        .and_then(|g| g.get(slot).cloned().flatten())
}

fn mem_bangla_font() -> Option<Arc<BanglaFont>> {
    MEM_BANGLA_FONT
        .get()
        .and_then(|l| l.read().ok())
        .and_then(|g| g.clone())
}

fn mem_cjk_font() -> Option<Arc<Font>> {
    MEM_CJK_FONT
        .get()
        .and_then(|l| l.read().ok())
        .and_then(|g| g.clone())
}

fn with_latin_font<R>(slot: usize, f: impl FnOnce(&Font) -> R) -> Option<R> {
    if let Some(mf) = mem_latin_font(slot) {
        return Some(f(&mf));
    }
    latin_fonts().fonts.get(slot).and_then(|o| o.as_ref()).map(f)
}

fn with_bangla_font<R>(f: impl FnOnce(&BanglaFont) -> R) -> Option<R> {
    if let Some(mf) = mem_bangla_font() {
        return Some(f(&mf));
    }
    bangla_font().map(f)
}

fn with_cjk_font<R>(f: impl FnOnce(&Font) -> R) -> Option<R> {
    if let Some(mf) = mem_cjk_font() {
        return Some(f(&mf));
    }
    cjk_font().map(f)
}

#[cfg(not(target_arch = "wasm32"))]
fn cjk_font() -> Option<&'static Font> {
    CJK_FONT
        .get_or_init(|| {
            if let Some(path) = CJK_FONT_OVERRIDE.get() {
                if let Ok(bytes) = fs::read(path) {
                    if let Ok(f) = Font::from_bytes(bytes, FontSettings { collection_index: 0, ..FontSettings::default() }) {
                        return Some(f);
                    }
                }
            }
            for path in &[
                r"C:\Windows\Fonts\YuGothB.ttc",
                r"C:\Windows\Fonts\malgunbd.ttf",
                r"C:\Windows\Fonts\msyhbd.ttc",
                r"C:\Windows\Fonts\msgothic.ttc",
                r"C:\Windows\Fonts\meiryob.ttc",
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc",
                "/usr/share/fonts/truetype/noto/NotoSansCJK-Bold.ttc",
                "/System/Library/Fonts/Hiragino Sans GB.ttc",
            ] {
                if let Ok(bytes) = fs::read(path) {
                    if let Ok(f) = Font::from_bytes(bytes, FontSettings { collection_index: 0, ..FontSettings::default() }) {
                        return Some(f);
                    }
                }
            }
            None
        })
        .as_ref()
}

#[cfg(target_arch = "wasm32")]
fn cjk_font() -> Option<&'static Font> {
    None
}

#[inline]
pub fn is_cjk_char(ch: char) -> bool {
    matches!(ch,
        '\u{3000}'..='\u{303F}' | // CJK punctuation
        '\u{3040}'..='\u{30FF}' | // Hiragana + Katakana
        '\u{3400}'..='\u{4DBF}' | // CJK Ext A
        '\u{4E00}'..='\u{9FFF}' | // CJK Unified
        '\u{AC00}'..='\u{D7AF}' | // Hangul Syllables
        '\u{FF00}'..='\u{FFEF}'   // Fullwidth forms
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn load_first_font(candidates: &[&str]) -> Option<Font> {
    for path in candidates {
        if let Ok(bytes) = fs::read(path) {
            if let Ok(font) = Font::from_bytes(bytes, FontSettings::default()) {
                return Some(font);
            }
        }
    }
    None
}

fn latin_fonts() -> &'static LatinFontSet {
    #[cfg(target_arch = "wasm32")]
    {
        return LATIN_FONTS.get_or_init(|| LatinFontSet {
            fonts: [None, None, None],
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    LATIN_FONTS.get_or_init(|| {
        let bold = load_first_font(&[
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\arialbd.ttf",
            r"C:\Windows\Fonts\consolab.ttf",
            r"C:\Windows\Fonts\bahnschrift.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        ]);
        let regular = load_first_font(&[
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
            r"C:\Windows\Fonts\consola.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/System/Library/Fonts/Supplemental/Arial.ttf",
        ]);
        let mono = load_first_font(&[
            r"C:\Windows\Fonts\consolab.ttf",
            r"C:\Windows\Fonts\consola.ttf",
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\segoeui.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationMono-Bold.ttf",
            "/System/Library/Fonts/Supplemental/Courier New Bold.ttf",
        ]);

        let mut fonts = [bold, regular, mono];
        if let Some(fallback_idx) = fonts.iter().position(|f| f.is_some()) {
            let fallback_font = fonts[fallback_idx].clone();
            for slot in &mut fonts {
                if slot.is_none() {
                    *slot = fallback_font.clone();
                }
            }
        }
        LatinFontSet { fonts }
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn load_bangla_font_from_path(path: &Path) -> Option<BanglaFont> {
    let bytes = fs::read(path).ok()?;
    let face = rustybuzz::Face::from_slice(&bytes, 0)?;
    let units_per_em = face.units_per_em().max(1) as f32;
    let settings = FontSettings {
        collection_index: 0,
        ..FontSettings::default()
    };
    let font = Font::from_bytes(bytes.clone(), settings).ok()?;
    Some(BanglaFont {
        bytes,
        font,
        units_per_em,
    })
}

fn bangla_font() -> Option<&'static BanglaFont> {
    #[cfg(target_arch = "wasm32")]
    {
        return None;
    }
    #[cfg(not(target_arch = "wasm32"))]
    BANGLA_FONT
        .get_or_init(|| {
            if let Some(custom) = BANGLA_FONT_OVERRIDE.get() {
                if let Some(bf) = load_bangla_font_from_path(custom) {
                    return Some(bf);
                }
                eprintln!(
                    "Warning: custom Bangla font '{}' failed to load; falling back to system fonts",
                    custom.display()
                );
            }
            let candidates = [
                r"C:\Windows\Fonts\kalpurush.ttf",
                r"C:\Windows\Fonts\Shonarb.ttf",
                r"C:\Windows\Fonts\Shonar.ttf",
                r"C:\Windows\Fonts\vrindab.ttf",
                r"C:\Windows\Fonts\vrinda.ttf",
                r"C:\Windows\Fonts\NirmalaB.ttf",
                r"C:\Windows\Fonts\Nirmala.ttf",
                r"C:\Windows\Fonts\Nirmala.ttc",
                "/usr/share/fonts/truetype/noto/NotoSansBengali-Bold.ttf",
                "/usr/share/fonts/truetype/noto/NotoSansBengali-Regular.ttf",
            ];
            for path in candidates {
                if let Some(bf) = load_bangla_font_from_path(Path::new(path)) {
                    return Some(bf);
                }
            }
            None
        })
        .as_ref()
}

/// Returns `(latin_loaded, bangla_loaded)` for diagnostics / lazy-load verification.
#[allow(dead_code)]
pub fn fonts_loaded_status() -> (bool, bool) {
    (LATIN_FONTS.get().is_some(), BANGLA_FONT.get().is_some())
}

/// Returns `true` if `text` contains any Bengali/Bangla Unicode character (`U+0980..=U+09FF`).
pub fn contains_bangla(text: &str) -> bool {
    text.chars().any(|ch| ('\u{0980}'..='\u{09FF}').contains(&ch))
}

#[inline]
fn is_bangla_char(ch: char) -> bool {
    ('\u{0980}'..='\u{09FF}').contains(&ch)
        || matches!(ch, '\u{200C}' | '\u{200D}' | '\u{0964}' | '\u{0965}')
}

/// Splits mixed text into contiguous `(is_bangla, slice)` runs while keeping spaces
/// between Bangla words inside the Bangla run so shaping preserves natural spacing.
fn split_script_runs(text: &str) -> Vec<(bool, &str)> {
    if !contains_bangla(text) {
        return if text.is_empty() {
            Vec::new()
        } else {
            vec![(false, text)]
        };
    }

    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut runs = Vec::new();
    let mut i = 0;

    let classify = |idx: usize, current_bangla: Option<bool>| -> bool {
        let ch = chars[idx].1;
        if is_bangla_char(ch) {
            return true;
        }
        if ch.is_whitespace() && current_bangla == Some(true) {
            // Keep whitespace in the Bangla run only if another Bangla char follows.
            for &(_, next_ch) in &chars[idx + 1..] {
                if next_ch.is_whitespace() {
                    continue;
                }
                return is_bangla_char(next_ch);
            }
        }
        false
    };

    let mut run_start = 0usize;
    let mut run_bangla = classify(0, None);
    i += 1;
    while i < chars.len() {
        let is_bn = classify(i, Some(run_bangla));
        if is_bn != run_bangla {
            let byte_end = chars[i].0;
            runs.push((run_bangla, &text[run_start..byte_end]));
            run_start = byte_end;
            run_bangla = is_bn;
        }
        i += 1;
    }
    runs.push((run_bangla, &text[run_start..]));
    runs
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    font_slot: u8,
    glyph_id: u16,
    px_int: u16,
}

struct CachedGlyph {
    metrics: Metrics,
    bitmap: Vec<u8>,
}

struct PositionedGlyph {
    font_slot: u8,
    glyph_id: u16,
    x_offset: f32,
    y_offset: f32,
    x_advance: f32,
}

/// Pure-Rust lazy, cached font rasterizer powered by `fontdue` + `rustybuzz`.
/// - Zero disk I/O and zero font allocations in `TextRenderer::new()`.
/// - Immutable fonts are shared across `rayon` worker threads via `OnceLock`.
/// - Each thread keeps only a compact glyph-ID bitmap cache keyed by `(font_slot, glyph_id, px_int)`.
/// - Automatically shapes Bangla (`U+0980..=U+09FF`) conjuncts & vowel signs via `rustybuzz`.
pub struct TextRenderer {
    cache: HashMap<GlyphKey, CachedGlyph>,
    font_gen: u64,
}

impl TextRenderer {
    pub fn new() -> Self {
        Self {
            cache: HashMap::new(),
            font_gen: font_generation(),
        }
    }

    fn sync_font_generation(&mut self) {
        let g = font_generation();
        if g != self.font_gen {
            self.cache.clear();
            self.font_gen = g;
        }
    }

    fn quantize_px(px: f32) -> u16 {
        px.round().clamp(8.0, 260.0) as u16
    }

    fn get_or_rasterize_indexed(
        &mut self,
        font_slot: u8,
        glyph_id: u16,
        px_int: u16,
    ) -> Option<&CachedGlyph> {
        self.sync_font_generation();
        let key = GlyphKey {
            font_slot,
            glyph_id,
            px_int,
        };
        if !self.cache.contains_key(&key) {
            let raster = if font_slot == BANGLA_SLOT {
                with_bangla_font(|bf| bf.font.rasterize_indexed(glyph_id, px_int as f32))?
            } else if font_slot == CJK_SLOT {
                with_cjk_font(|cf| cf.rasterize_indexed(glyph_id, px_int as f32))?
            } else {
                with_latin_font(font_slot as usize, |f| {
                    f.rasterize_indexed(glyph_id, px_int as f32)
                })?
            };
            let (metrics, bitmap) = raster;
            self.cache.insert(key, CachedGlyph { metrics, bitmap });
        }
        self.cache.get(&key)
    }

    fn shape_text_runs(
        &mut self,
        style: FontStyle,
        text: &str,
        px_int: u16,
    ) -> Vec<PositionedGlyph> {
        self.sync_font_generation();
        let mut out = Vec::with_capacity(text.len());
        let runs = split_script_runs(text);
        let latin_slot = style.slot();

        for (is_bn, slice) in runs {
            if is_bn {
                let shaped_bn = with_bangla_font(|bf| {
                    let face = rustybuzz::Face::from_slice(&bf.bytes, 0)?;
                    let mut buf = rustybuzz::UnicodeBuffer::new();
                    buf.push_str(slice);
                    buf.set_script(rustybuzz::script::BENGALI);
                    buf.set_direction(rustybuzz::Direction::LeftToRight);
                    let shaped = rustybuzz::shape(&face, &[], buf);
                    let scale = px_int as f32 / bf.units_per_em;
                    let glyphs: Vec<PositionedGlyph> = shaped
                        .glyph_infos()
                        .iter()
                        .zip(shaped.glyph_positions().iter())
                        .map(|(info, pos)| PositionedGlyph {
                            font_slot: BANGLA_SLOT,
                            glyph_id: info.glyph_id as u16,
                            x_offset: pos.x_offset as f32 * scale,
                            y_offset: pos.y_offset as f32 * scale,
                            x_advance: pos.x_advance as f32 * scale,
                        })
                        .collect();
                    Some(glyphs)
                })
                .flatten();
                if let Some(glyphs) = shaped_bn {
                    out.extend(glyphs);
                    continue;
                }
            }

            // Latin / CJK run (routes CJK codepoints to system/override CJK font when available).
            let px_f = px_int as f32;
            let mut prev_latin: Option<char> = None;
            for ch in slice.chars() {
                if is_cjk_char(ch) {
                    let cjk_glyph = with_cjk_font(|cf| {
                        let gid = cf.lookup_glyph_index(ch);
                        if gid != 0 {
                            let metrics = cf.metrics_indexed(gid, px_f);
                            Some(PositionedGlyph {
                                font_slot: CJK_SLOT,
                                glyph_id: gid,
                                x_offset: 0.0,
                                y_offset: 0.0,
                                x_advance: metrics.advance_width,
                            })
                        } else {
                            None
                        }
                    })
                    .flatten();
                    if let Some(g) = cjk_glyph {
                        out.push(g);
                        prev_latin = None;
                        continue;
                    }
                }
                let latin_glyph = with_latin_font(latin_slot as usize, |font| {
                    let gid = font.lookup_glyph_index(ch);
                    let kern = prev_latin
                        .and_then(|p| font.horizontal_kern(p, ch, px_f))
                        .unwrap_or(0.0);
                    let metrics = font.metrics_indexed(gid, px_f);
                    (gid, kern, metrics.advance_width)
                });
                if let Some((gid, kern, advance_width)) = latin_glyph {
                    if kern != 0.0 {
                        if let Some(last) = out.last_mut() {
                            last.x_advance += kern;
                        }
                    }
                    out.push(PositionedGlyph {
                        font_slot: latin_slot,
                        glyph_id: gid,
                        x_offset: 0.0,
                        y_offset: 0.0,
                        x_advance: advance_width,
                    });
                    prev_latin = Some(ch);
                }
            }
        }

        out
    }

    /// Returns `(advance_width, px)` supporting mixed Latin & shaped Bangla runs.
    pub fn measure_text(&mut self, style: FontStyle, text: &str, px: f32) -> (f32, f32) {
        let px_int = Self::quantize_px(px);
        if text.is_empty() {
            return (0.0, px_int as f32);
        }
        let glyphs = self.shape_text_runs(style, text, px_int);
        let width: f32 = glyphs.iter().map(|g| g.x_advance).sum();
        (width, px_int as f32)
    }

    #[allow(clippy::too_many_arguments)]
    fn blit_positioned_glyphs(
        &mut self,
        pixmap: &mut Pixmap,
        glyphs: &[PositionedGlyph],
        x: f32,
        baseline_y: f32,
        px_int: u16,
        color: Color,
        max_x: Option<f32>,
    ) {
        let src_r = (color.red().clamp(0.0, 1.0) * 255.0).round() as u32;
        let src_g = (color.green().clamp(0.0, 1.0) * 255.0).round() as u32;
        let src_b = (color.blue().clamp(0.0, 1.0) * 255.0).round() as u32;
        let src_a = (color.alpha().clamp(0.0, 1.0) * 255.0).round() as u32;
        if src_a == 0 {
            return;
        }

        let pw = pixmap.width() as i32;
        let ph = pixmap.height() as i32;
        let data = pixmap.data_mut();
        let mut pen_x = x;

        for pg in glyphs {
            if let Some(limit) = max_x {
                if pen_x >= limit {
                    break;
                }
            }
            if let Some(limit) = max_x {
                if pg.x_advance > 0.0 && pen_x + pg.x_advance * 0.85 > limit {
                    break;
                }
            }

            if let Some(glyph) = self.get_or_rasterize_indexed(pg.font_slot, pg.glyph_id, px_int) {
                let gw = glyph.metrics.width as i32;
                let gh = glyph.metrics.height as i32;
                if gw > 0 && gh > 0 {
                    // fontdue & rustybuzz use Y-up relative to baseline; convert to Y-down pixels.
                    let gx0 = (pen_x + pg.x_offset + glyph.metrics.xmin as f32).round() as i32;
                    let gy0 = (baseline_y
                        - pg.y_offset
                        - glyph.metrics.ymin as f32
                        - glyph.metrics.height as f32)
                        .round() as i32;

                    for row in 0..gh {
                        let dy = gy0 + row;
                        if dy < 0 || dy >= ph {
                            continue;
                        }
                        let row_dst = (dy * pw * 4) as usize;
                        let row_src = (row * gw) as usize;
                        for col in 0..gw {
                            let dx = gx0 + col;
                            if dx < 0 || dx >= pw {
                                continue;
                            }
                            if let Some(limit) = max_x {
                                if dx as f32 >= limit {
                                    continue;
                                }
                            }
                            let cov = glyph.bitmap[row_src + col as usize] as u32;
                            if cov == 0 {
                                continue;
                            }
                            let a = (cov * src_a + 127) / 255;
                            let inv_a = 255 - a;
                            let idx = row_dst + (dx as usize) * 4;
                            data[idx] = ((src_r * a + data[idx] as u32 * inv_a + 127) / 255) as u8;
                            data[idx + 1] =
                                ((src_g * a + data[idx + 1] as u32 * inv_a + 127) / 255) as u8;
                            data[idx + 2] =
                                ((src_b * a + data[idx + 2] as u32 * inv_a + 127) / 255) as u8;
                            data[idx + 3] =
                                (a + (data[idx + 3] as u32 * inv_a + 127) / 255).min(255) as u8;
                        }
                    }
                }
            }

            pen_x += pg.x_advance;
        }
    }

    /// Draws `text` starting at `(x, baseline_y)` directly into an opaque premultiplied RGBA `Pixmap`.
    /// When `max_x` is provided, stops drawing cleanly before overflowing the panel edge.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        pixmap: &mut Pixmap,
        style: FontStyle,
        text: &str,
        x: f32,
        baseline_y: f32,
        px: f32,
        color: Color,
        max_x: Option<f32>,
    ) {
        if text.is_empty() || color.alpha() <= 0.0 {
            return;
        }
        let px_int = Self::quantize_px(px);
        let glyphs = self.shape_text_runs(style, text, px_int);
        self.blit_positioned_glyphs(pixmap, &glyphs, x, baseline_y, px_int, color, max_x);
    }

    /// Draws `text` with a crisp multi-pass circular outline and optional drop shadow.
    /// Shapes mixed Latin (`fontdue`) and Bangla (`rustybuzz`) runs once and reuses the glyph layout.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_stroked(
        &mut self,
        pixmap: &mut Pixmap,
        style: FontStyle,
        text: &str,
        x: f32,
        baseline_y: f32,
        px: f32,
        fill_color: Color,
        stroke_color: Color,
        stroke_w: f32,
        shadow_color: Option<Color>,
        shadow_offset: (f32, f32),
        max_x: Option<f32>,
    ) {
        if text.is_empty() {
            return;
        }
        let px_int = Self::quantize_px(px);
        let glyphs = self.shape_text_runs(style, text, px_int);
        let tau = std::f32::consts::TAU;

        if let Some(sc) = shadow_color {
            if sc.alpha() > 0.0 {
                let sx = x + shadow_offset.0;
                let sy = baseline_y + shadow_offset.1;
                if stroke_w >= 2.0 {
                    let sr = stroke_w * 0.45;
                    for k in 0..4 {
                        let ang = k as f32 * (tau / 4.0) + std::f32::consts::FRAC_PI_4;
                        self.blit_positioned_glyphs(
                            pixmap,
                            &glyphs,
                            sx + ang.cos() * sr,
                            sy + ang.sin() * sr,
                            px_int,
                            sc,
                            max_x,
                        );
                    }
                }
                self.blit_positioned_glyphs(pixmap, &glyphs, sx, sy, px_int, sc, max_x);
            }
        }

        if stroke_w > 0.25 && stroke_color.alpha() > 0.0 {
            if stroke_w >= 4.0 {
                let inner_r = stroke_w * 0.52;
                for k in 0..8 {
                    let ang = k as f32 * (tau / 8.0);
                    self.blit_positioned_glyphs(
                        pixmap,
                        &glyphs,
                        x + ang.cos() * inner_r,
                        baseline_y + ang.sin() * inner_r,
                        px_int,
                        stroke_color,
                        max_x,
                    );
                }
            }
            for k in 0..12 {
                let ang = k as f32 * (tau / 12.0);
                self.blit_positioned_glyphs(
                    pixmap,
                    &glyphs,
                    x + ang.cos() * stroke_w,
                    baseline_y + ang.sin() * stroke_w,
                    px_int,
                    stroke_color,
                    max_x,
                );
            }
        }

        self.blit_positioned_glyphs(pixmap, &glyphs, x, baseline_y, px_int, fill_color, max_x);
    }

    /// Draws stroked `text` horizontally and optically vertically centered at `(cx, cy)`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_stroked_centered(
        &mut self,
        pixmap: &mut Pixmap,
        style: FontStyle,
        text: &str,
        cx: f32,
        cy: f32,
        px: f32,
        fill_color: Color,
        stroke_color: Color,
        stroke_w: f32,
        shadow_color: Option<Color>,
        shadow_offset: (f32, f32),
    ) {
        let (w, px_h) = self.measure_text(style, text, px);
        let x = cx - w * 0.5;
        let baseline_y = cy + px_h * 0.34;
        self.draw_text_stroked(
            pixmap,
            style,
            text,
            x,
            baseline_y,
            px,
            fill_color,
            stroke_color,
            stroke_w,
            shadow_color,
            shadow_offset,
            None,
        );
    }

    /// Rasterizes a single glyph or shaped Bangla word cluster into a tight premultiplied `Pixmap`
    /// with 3-layer comic ink stacking: outer stroke (`0.16 * px`), optional inner rim (`0.08 * px`),
    /// and solid or vertical-gradient fill. Returns `(pixmap, center_x, center_y)`.
    #[allow(clippy::too_many_arguments)]
    pub fn rasterize_sfx_cluster(
        &mut self,
        cluster: &str,
        px: f32,
        fill_top: Color,
        fill_bottom: Option<Color>,
        outline_col: Color,
        inner_col: Option<Color>,
    ) -> Option<(Pixmap, f32, f32)> {
        let px_int = Self::quantize_px(px);
        let px_f = px_int as f32;
        let glyphs = self.shape_text_runs(FontStyle::Bold, cluster, px_int);
        if glyphs.is_empty() {
            return None;
        }
        let adv_w: f32 = glyphs.iter().map(|g| g.x_advance).sum();
        let outer_w = (px_f * 0.16).max(2.0);
        let inner_w = (px_f * 0.08).max(1.0);
        let pad = (outer_w + px_f * 0.25).ceil() as u32;
        let w = (adv_w.ceil() as u32 + pad * 2).max(16);
        let h = ((px_f * 1.38).ceil() as u32 + pad * 2).max(16);
        let mut pm = Pixmap::new(w, h)?;

        let origin_x = pad as f32;
        let baseline_y = pad as f32 + px_f * 0.94;
        let tau = std::f32::consts::TAU;

        // 1. Outer bold comic ink stroke (16 radial stamps)
        for k in 0..16 {
            let ang = k as f32 * (tau / 16.0);
            self.blit_positioned_glyphs(
                &mut pm,
                &glyphs,
                origin_x + ang.cos() * outer_w,
                baseline_y + ang.sin() * outer_w,
                px_int,
                outline_col,
                None,
            );
        }
        // Fill stroke core so sharp corners never pinhole
        for k in 0..8 {
            let ang = k as f32 * (tau / 8.0);
            self.blit_positioned_glyphs(
                &mut pm,
                &glyphs,
                origin_x + ang.cos() * outer_w * 0.55,
                baseline_y + ang.sin() * outer_w * 0.55,
                px_int,
                outline_col,
                None,
            );
        }

        // 2. Optional inner highlight rim
        if let Some(ic) = inner_col {
            for k in 0..12 {
                let ang = k as f32 * (tau / 12.0);
                self.blit_positioned_glyphs(
                    &mut pm,
                    &glyphs,
                    origin_x + ang.cos() * inner_w,
                    baseline_y + ang.sin() * inner_w,
                    px_int,
                    ic,
                    None,
                );
            }
        }

        // 3. Foreground fill (solid or vertical linear gradient)
        if let Some(fb) = fill_bottom {
            let mut mask_pm = Pixmap::new(w, h)?;
            self.blit_positioned_glyphs(
                &mut mask_pm,
                &glyphs,
                origin_x,
                baseline_y,
                px_int,
                Color::WHITE,
                None,
            );
            let y_top = (baseline_y - px_f * 0.85).max(0.0);
            let y_bot = (baseline_y + px_f * 0.15).min(h as f32);
            let span = (y_bot - y_top).max(1.0);
            let dst = pm.data_mut();
            let src = mask_pm.data();
            for y in 0..h {
                let u = ((y as f32 - y_top) / span).clamp(0.0, 1.0);
                let cr = fill_top.red() + (fb.red() - fill_top.red()) * u;
                let cg = fill_top.green() + (fb.green() - fill_top.green()) * u;
                let cb = fill_top.blue() + (fb.blue() - fill_top.blue()) * u;
                let ca = fill_top.alpha() + (fb.alpha() - fill_top.alpha()) * u;
                let row = (y * w * 4) as usize;
                for x in 0..w {
                    let idx = row + (x * 4) as usize;
                    let sa = (src[idx + 3] as f32 / 255.0) * ca;
                    if sa <= 1e-4 {
                        continue;
                    }
                    let inv = 1.0 - sa;
                    let da = dst[idx + 3] as f32 / 255.0;
                    dst[idx] = ((cr * sa + (dst[idx] as f32 / 255.0) * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
                    dst[idx + 1] = ((cg * sa + (dst[idx + 1] as f32 / 255.0) * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
                    dst[idx + 2] = ((cb * sa + (dst[idx + 2] as f32 / 255.0) * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
                    dst[idx + 3] = ((sa + da * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
        } else {
            self.blit_positioned_glyphs(
                &mut pm,
                &glyphs,
                origin_x,
                baseline_y,
                px_int,
                fill_top,
                None,
            );
        }

        let cx = origin_x + adv_w * 0.5;
        let cy = baseline_y - px_f * 0.34;
        Some((pm, cx, cy))
    }

    /// Returns the optical baseline offset downward from vertical center `(cy)` matching `draw_text_centered`.
    pub fn measure_baseline_offset(px: f32) -> f32 {
        Self::quantize_px(px) as f32 * 0.34
    }

    /// Draws `text` horizontally and optically vertically centered at `(cx, cy)`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_centered(
        &mut self,
        pixmap: &mut Pixmap,
        style: FontStyle,
        text: &str,
        cx: f32,
        cy: f32,
        px: f32,
        color: Color,
    ) {
        let (w, px_h) = self.measure_text(style, text, px);
        let x = cx - w * 0.5;
        let baseline_y = cy + px_h * 0.34;
        self.draw_text(pixmap, style, text, x, baseline_y, px, color, None);
    }

    #[cfg(test)]
    pub fn cache_len(&self) -> usize {
        self.cache.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_renderer_new_does_not_populate_glyph_cache() {
        let tr = TextRenderer::new();
        assert_eq!(tr.cache_len(), 0);
    }

    #[test]
    fn glyph_cache_rasterizes_and_reuses_entries() {
        let mut tr = TextRenderer::new();
        let mut pm = Pixmap::new(320, 80).unwrap();
        pm.fill(Color::from_rgba8(20, 24, 32, 255));
        let before = pm.data().to_vec();

        tr.draw_text(
            &mut pm,
            FontStyle::Bold,
            "CORE 120 kPa",
            20.0,
            50.0,
            22.0,
            Color::from_rgba8(245, 248, 255, 255),
            None,
        );
        let first_cache = tr.cache_len();
        assert!(
            first_cache > 0,
            "expected system Windows font to load and populate glyph cache"
        );
        assert_ne!(
            pm.data(),
            before.as_slice(),
            "expected draw_text to modify pixels on canvas"
        );

        // Second identical draw must reuse every cached glyph without growing the cache
        tr.draw_text_centered(
            &mut pm,
            FontStyle::Bold,
            "CORE 120 kPa",
            160.0,
            40.0,
            22.0,
            Color::from_rgba8(255, 210, 80, 255),
        );
        assert_eq!(tr.cache_len(), first_cache);
    }

    #[test]
    fn bangla_shaping_renders_non_zero_ink_pixels() {
        let sample = "রোগ প্রতিরোধ ব্যবস্থা — ইমিউন রেসপন্স";
        assert!(contains_bangla(sample));

        register_font_bytes(
            "bangla",
            include_bytes!("../../../web/public/fonts/NotoSansBengali-Bold.ttf"),
        )
        .expect("bundled Bangla font should load");
        let bf = mem_bangla_font().expect("bundled Bangla font should be registered");
        let face = rustybuzz::Face::from_slice(&bf.bytes, 0).expect("valid Bangla font face");

        // Confirm pre-base vowel sign ি (i-kar) in "প্রতিরোধ" shapes with valid non-zero glyph IDs.
        let mut buf = rustybuzz::UnicodeBuffer::new();
        buf.push_str("প্রতিরোধ");
        buf.set_script(rustybuzz::script::BENGALI);
        buf.set_direction(rustybuzz::Direction::LeftToRight);
        let shaped = rustybuzz::shape(&face, &[], buf);
        assert!(shaped.glyph_infos().len() >= 4);
        assert!(
            shaped.glyph_infos().iter().all(|g| g.glyph_id != 0),
            "expected all Bangla glyphs in 'প্রতিরোধ' to map to real glyph IDs"
        );

        let mut tr = TextRenderer::new();
        let (w, h) = tr.measure_text(FontStyle::Bold, sample, 30.0);
        assert!(w > 120.0 && h >= 28.0, "unexpected measure ({}, {})", w, h);

        let mut pm = Pixmap::new(900, 100).unwrap();
        pm.fill(Color::from_rgba8(14, 18, 28, 255));
        let before = pm.data().to_vec();

        tr.draw_text_centered(
            &mut pm,
            FontStyle::Bold,
            sample,
            450.0,
            50.0,
            30.0,
            Color::from_rgba8(245, 248, 255, 255),
        );

        let diff_pixels = pm
            .data()
            .chunks_exact(4)
            .zip(before.chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count();
        assert!(
            diff_pixels > 500,
            "expected rich Bangla ink pixels drawn, got {}",
            diff_pixels
        );
    }

    #[test]
    fn draw_text_stroked_renders_latin_and_bangla_outline_and_fill() {
        let mut tr = TextRenderer::new();
        for sample in ["ACTION", "প্রতিরোধ"] {
            let mut fill_only = Pixmap::new(420, 120).unwrap();
            let mut stroked = Pixmap::new(420, 120).unwrap();
            let bg = Color::from_rgba8(24, 30, 48, 255);
            fill_only.fill(bg);
            stroked.fill(bg);

            let fg = Color::from_rgba8(255, 255, 255, 255);
            let outline = Color::from_rgba8(8, 10, 18, 255);
            let shadow = Color::from_rgba8(0, 0, 0, 180);

            tr.draw_text_centered(&mut fill_only, FontStyle::Bold, sample, 210.0, 60.0, 48.0, fg);
            tr.draw_text_stroked_centered(
                &mut stroked,
                FontStyle::Bold,
                sample,
                210.0,
                60.0,
                48.0,
                fg,
                outline,
                6.5,
                Some(shadow),
                (2.5, 3.5),
            );

            let count_diff = |pm: &Pixmap| {
                pm.data()
                    .chunks_exact(4)
                    .filter(|p| p[0] != 24 || p[1] != 30 || p[2] != 48)
                    .count()
            };
            let count_bright = |pm: &Pixmap| {
                pm.data()
                    .chunks_exact(4)
                    .filter(|p| p[0] > 235 && p[1] > 235 && p[2] > 235)
                    .count()
            };

            let fill_px = count_diff(&fill_only);
            let stroke_px = count_diff(&stroked);
            assert!(
                stroke_px > fill_px + 1000,
                "expected stroked '{}' ({}) to exceed fill-only ({}) by outline area",
                sample,
                stroke_px,
                fill_px
            );
            assert!(
                count_bright(&stroked) >= count_bright(&fill_only).saturating_sub(20),
                "expected foreground fill pixels to remain bright for '{}'",
                sample
            );
        }
    }
}
