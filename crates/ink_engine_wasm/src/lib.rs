//! WebAssembly bindings for `ink_engine_core` (Step 10.2).
//!
//! Pure-CPU, zero-backend browser execution: compile YAML Beat-Sheets, register
//! in-memory fonts/PNG/SVG/WAV assets, render real-time RGBA frames for `<canvas>`,
//! and synthesize stereo 44.1 kHz procedural Foley WAV bytes for Web Audio API playback.

use ink_engine_core::assets::AssetCache;
use ink_engine_core::audio::{
    read_wav_bytes_stereo_44100, synthesize_scene_audio, write_wav_stereo_16_bytes, AudioEnvelope,
    AudioEnvelopes, SAMPLE_RATE,
};
use ink_engine_core::dsl::compile_beatsheet_yaml_in_memory;
use ink_engine_core::physics::TimelineClock;
use ink_engine_core::render::{render_frame_into_with_subtitles, RenderContext};
use ink_engine_core::schema::{Scene, Theme};
use ink_engine_core::subtitles::{
    parse_subtitle_color, SubtitleStyle, SubtitleStyleConfig, SubtitleTrack,
};
use ink_engine_core::text::register_font_bytes;
use serde::Serialize;
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use wasm_bindgen::prelude::*;

#[derive(Serialize)]
struct CompileErrorPayload {
    message: String,
    line: Option<usize>,
    column: Option<usize>,
}

fn hash_str(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

fn parse_theme(raw: Option<&str>) -> Option<Theme> {
    let t = raw?.trim().to_ascii_lowercase();
    match t.as_str() {
        "" | "default" | "auto" => None,
        "engraving" => Some(Theme::Engraving),
        "blueprint" => Some(Theme::Blueprint),
        "tinted_engraving" | "tinted-engraving" => Some(Theme::TintedEngraving),
        "kurzgesagt_vector" | "kurzgesagt-vector" => Some(Theme::KurzgesagtVector),
        "manga_bw" | "manga-bw" => Some(Theme::MangaBw),
        _ => None,
    }
}

fn parse_srt_style(raw: Option<&str>) -> SubtitleStyle {
    let s = raw.unwrap_or("pill").trim().to_ascii_lowercase();
    match s.as_str() {
        "bold_outline" | "bold-outline" => SubtitleStyle::BoldOutline,
        "karaoke" => SubtitleStyle::Karaoke,
        "minimal" => SubtitleStyle::Minimal,
        _ => SubtitleStyle::Pill,
    }
}

struct CachedSession {
    scene_hash: u64,
    width: u32,
    height: u32,
    theme_override: Option<Theme>,
    assets_version: u64,
    audio_version: u64,
    scene: Scene,
    clock: TimelineClock,
    ctx: RenderContext,
}

struct WasmState {
    assets: AssetCache,
    assets_version: u64,
    vo_pcm: Option<Vec<f32>>,
    bgm_pcm: Option<Vec<f32>>,
    audio_version: u64,
    cached_session: Option<CachedSession>,
    cached_srt_hash: u64,
    cached_srt_style: Option<SubtitleStyle>,
    cached_srt_scale: f32,
    cached_srt_track: Option<SubtitleTrack>,
}

impl WasmState {
    fn new() -> Self {
        Self {
            assets: AssetCache::new(),
            assets_version: 0,
            vo_pcm: None,
            bgm_pcm: None,
            audio_version: 0,
            cached_session: None,
            cached_srt_hash: 0,
            cached_srt_style: None,
            cached_srt_scale: 1.0,
            cached_srt_track: None,
        }
    }
}

thread_local! {
    static STATE: RefCell<WasmState> = RefCell::new(WasmState::new());
}

/// Returns the `ink_engine` semantic version string (`"3.0.0"`).
#[wasm_bindgen]
pub fn engine_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Registers an in-memory TTF/OTF/TTC font buffer.
/// Supported slot names: `"bold"`, `"regular"`, `"mono"`, `"bangla"`, `"cjk"`.
#[wasm_bindgen]
pub fn init_font(name: &str, bytes: &[u8]) -> Result<(), JsValue> {
    register_font_bytes(name, bytes).map_err(|e| JsValue::from_str(&e))
}

/// Registers an uploaded PNG or SVG asset in browser memory under `key` (and `mem://<key>`).
/// Returns `"png"` or `"svg"`.
#[wasm_bindgen]
pub fn register_asset(key: &str, bytes: &[u8]) -> Result<String, JsValue> {
    STATE.with(|cell| {
        let mut st = cell.borrow_mut();
        let kind = st
            .assets
            .register_asset_bytes(key, bytes)
            .map_err(|e| JsValue::from_str(&e))?;
        st.assets_version = st.assets_version.wrapping_add(1);
        st.cached_session = None;
        Ok(kind.to_string())
    })
}

/// Removes a previously registered in-memory PNG/SVG asset.
#[wasm_bindgen]
pub fn remove_asset(key: &str) {
    STATE.with(|cell| {
        let mut st = cell.borrow_mut();
        st.assets.remove(key);
        st.assets_version = st.assets_version.wrapping_add(1);
        st.cached_session = None;
    });
}

/// Clears all registered in-memory PNG/SVG assets.
#[wasm_bindgen]
pub fn clear_assets() {
    STATE.with(|cell| {
        let mut st = cell.borrow_mut();
        st.assets.clear();
        st.assets_version = st.assets_version.wrapping_add(1);
        st.cached_session = None;
    });
}

/// Registers or clears (`wav_bytes` empty) a WAV track (`"vo"` or `"bgm"`) for audio-reactive
/// animation bindings and automatic lip-sync. Returns track duration in seconds.
#[wasm_bindgen]
pub fn register_audio(track: &str, wav_bytes: &[u8]) -> Result<f32, JsValue> {
    let key = track.trim().to_ascii_lowercase();
    let pcm = if wav_bytes.is_empty() {
        None
    } else {
        Some(read_wav_bytes_stereo_44100(wav_bytes).map_err(|e| JsValue::from_str(&e))?)
    };
    let dur = pcm
        .as_ref()
        .map(|s| s.len() as f32 / (2.0 * SAMPLE_RATE as f32))
        .unwrap_or(0.0);

    STATE.with(|cell| {
        let mut st = cell.borrow_mut();
        match key.as_str() {
            "vo" | "audio" | "voice" => st.vo_pcm = pcm,
            "bgm" | "music" => st.bgm_pcm = pcm,
            _ => return Err(JsValue::from_str("Expected track 'vo' or 'bgm'")),
        }
        st.audio_version = st.audio_version.wrapping_add(1);
        st.cached_session = None;
        Ok(dur)
    })
}

/// Compiles a Beat-Sheet YAML string in memory and returns validated pretty Scene JSON.
/// On error, rejects with a JSON string `{"message": "...", "line": N|null, "column": N|null}`.
#[wasm_bindgen]
pub fn compile_yaml(yaml: &str) -> Result<String, JsValue> {
    let res = STATE.with(|cell| {
        let st = cell.borrow();
        compile_beatsheet_yaml_in_memory(yaml, st.assets.svgs_map())
    });
    match res {
        Ok(scene) => serde_json::to_string(&scene).map_err(|e| {
            let payload = CompileErrorPayload {
                message: format!("JSON serialize error: {}", e),
                line: None,
                column: None,
            };
            JsValue::from_str(&serde_json::to_string(&payload).unwrap_or(payload.message))
        }),
        Err((message, line, column)) => {
            let payload = CompileErrorPayload {
                message,
                line,
                column,
            };
            Err(JsValue::from_str(
                &serde_json::to_string(&payload).unwrap_or(payload.message),
            ))
        }
    }
}

/// Renders a single frame at time `t` seconds into an unpremultiplied RGBA byte buffer
/// (`width * height * 4`), suitable directly for `new ImageData(new Uint8ClampedArray(buf), w, h)`.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn render_frame_rgba(
    scene_json: &str,
    srt: &str,
    t: f32,
    width: u32,
    height: u32,
    theme_override: Option<String>,
    srt_style: Option<String>,
    srt_scale: Option<f32>,
) -> Result<Vec<u8>, JsValue> {
    let w = width.clamp(64, 3840);
    let h = height.clamp(64, 3840);
    let theme_ov = parse_theme(theme_override.as_deref());
    let scene_hash = hash_str(scene_json);
    let style = parse_srt_style(srt_style.as_deref());
    let scale = srt_scale.unwrap_or(1.0).clamp(0.4, 3.0);

    STATE.with(|cell| {
        let mut st = cell.borrow_mut();

        let cache_hit = st.cached_session.as_ref().is_some_and(|s| {
            s.scene_hash == scene_hash
                && s.width == w
                && s.height == h
                && s.theme_override == theme_ov
                && s.assets_version == st.assets_version
                && s.audio_version == st.audio_version
        });

        if !cache_hit {
            let scene: Scene = serde_json::from_str(scene_json)
                .map_err(|e| JsValue::from_str(&format!("Scene JSON parse error: {}", e)))?;
            let clock = TimelineClock::build(&scene);
            let assets = Arc::new(st.assets.clone());
            let mut ctx = RenderContext::new_with_assets(&scene, w, h, theme_ov, assets);
            let fps = scene.fps.max(1) as f32;
            ctx.scratch.audio_envelopes = Arc::new(AudioEnvelopes {
                vo: st
                    .vo_pcm
                    .as_deref()
                    .map(|p| AudioEnvelope::from_stereo_pcm(p, SAMPLE_RATE, fps)),
                bgm: st
                    .bgm_pcm
                    .as_deref()
                    .map(|p| AudioEnvelope::from_stereo_pcm(p, SAMPLE_RATE, fps)),
            });
            st.cached_session = Some(CachedSession {
                scene_hash,
                width: w,
                height: h,
                theme_override: theme_ov,
                assets_version: st.assets_version,
                audio_version: st.audio_version,
                scene,
                clock,
                ctx,
            });
        }

        // Update cached SRT track only when text/style/scale changes.
        let srt_trimmed = srt.trim();
        let srt_hash = hash_str(srt_trimmed);
        if srt_trimmed.is_empty() {
            st.cached_srt_track = None;
            st.cached_srt_hash = 0;
        } else if st.cached_srt_hash != srt_hash
            || st.cached_srt_style != Some(style)
            || (st.cached_srt_scale - scale).abs() > 1e-4
        {
            if let Ok(mut track) = SubtitleTrack::parse_srt(srt_trimmed) {
                track.style = SubtitleStyleConfig {
                    style,
                    scale,
                    anchor_y: None,
                    highlight_color: parse_subtitle_color("#FFD166").ok(),
                };
                st.cached_srt_track = Some(track);
                st.cached_srt_hash = srt_hash;
                st.cached_srt_style = Some(style);
                st.cached_srt_scale = scale;
            }
        }

        let srt_ref = st.cached_srt_track.clone();
        let sess = st.cached_session.as_mut().unwrap();
        let time_clamped = t.clamp(0.0, sess.scene.duration.max(0.0));
        let frame = (time_clamped * sess.scene.fps.max(1) as f32).round() as u32;
        render_frame_into_with_subtitles(
            &mut sess.ctx,
            &sess.scene,
            &sess.clock,
            frame,
            srt_ref.as_ref(),
        );

        // Convert tiny-skia premultiplied RGBA to straight RGBA for HTML5 Canvas ImageData.
        let mut rgba = sess.ctx.pixmap.data().to_vec();
        for px in rgba.chunks_exact_mut(4) {
            let a = px[3];
            if a == 0 {
                px[0] = 0;
                px[1] = 0;
                px[2] = 0;
            } else if a < 255 {
                let af = 255.0 / a as f32;
                px[0] = (px[0] as f32 * af).round().clamp(0.0, 255.0) as u8;
                px[1] = (px[1] as f32 * af).round().clamp(0.0, 255.0) as u8;
                px[2] = (px[2] as f32 * af).round().clamp(0.0, 255.0) as u8;
            }
        }
        Ok(rgba)
    })
}

/// Synthesizes deterministic 44.1 kHz 16-bit stereo procedural Foley WAV bytes from a Scene JSON.
#[wasm_bindgen]
pub fn synthesize_sfx_wav(scene_json: &str, gain_db: Option<f32>) -> Result<Vec<u8>, JsValue> {
    let scene: Scene = serde_json::from_str(scene_json)
        .map_err(|e| JsValue::from_str(&format!("Scene JSON parse error: {}", e)))?;
    let gain = gain_db.unwrap_or(-4.0).clamp(-48.0, 6.0);
    let (pcm_i16, stats) = synthesize_scene_audio(&scene, gain);
    Ok(write_wav_stereo_16_bytes(&pcm_i16, stats.sample_rate))
}
