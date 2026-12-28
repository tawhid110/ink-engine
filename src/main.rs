mod assets;
mod audio;
mod backdrop;
mod bio;
mod brush;
mod character;
mod dsl;
mod fracture;
mod ink;
mod lighting;
mod manhwa;
mod noise;
mod particles;
mod physics;
mod postfx;
#[cfg(feature = "preview")]
mod preview;
mod render;
mod rig;
mod sakuga;
mod schema;
mod screentone;
mod subtitles;
mod svg_import;
mod text;
mod timeline;
mod transition;
mod vector;
mod vfx;
mod weather;

use clap::{Args, Parser, Subcommand, ValueEnum};
use physics::TimelineClock;
use render::{
    render_contact_sheet_with_audio, render_frames_with_audio, render_single_frame_with_audio,
    render_theme_sheet_with_subtitles,
};
use schema::{Scene, Theme};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use subtitles::{parse_subtitle_color, SubtitleStyle, SubtitleStyleConfig, SubtitleTrack};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliTheme {
    Engraving,
    Blueprint,
    #[value(alias = "tinted_engraving")]
    TintedEngraving,
    #[value(alias = "kurzgesagt_vector")]
    KurzgesagtVector,
    #[value(name = "manga-bw", alias = "manga_bw")]
    MangaBw,
}

impl From<CliTheme> for Theme {
    fn from(t: CliTheme) -> Self {
        match t {
            CliTheme::Engraving => Theme::Engraving,
            CliTheme::Blueprint => Theme::Blueprint,
            CliTheme::TintedEngraving => Theme::TintedEngraving,
            CliTheme::KurzgesagtVector => Theme::KurzgesagtVector,
            CliTheme::MangaBw => Theme::MangaBw,
        }
    }
}

#[derive(Parser)]
#[command(
    name = "ink_engine",
    version,
    about = "Headless pure-CPU 2D anime-physics, bio-explainer & 4-theme video engine with Beat-Sheet DSL, Bangla/English SRT & rayon parallelism"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
enum CliSrtStyle {
    #[default]
    Pill,
    #[value(name = "bold_outline", alias = "bold-outline")]
    BoldOutline,
    Karaoke,
    Minimal,
}

impl From<CliSrtStyle> for SubtitleStyle {
    fn from(s: CliSrtStyle) -> Self {
        match s {
            CliSrtStyle::Pill => SubtitleStyle::Pill,
            CliSrtStyle::BoldOutline => SubtitleStyle::BoldOutline,
            CliSrtStyle::Karaoke => SubtitleStyle::Karaoke,
            CliSrtStyle::Minimal => SubtitleStyle::Minimal,
        }
    }
}

#[derive(Args, Debug, Clone)]
struct SrtArgs {
    #[arg(long)]
    srt: Option<PathBuf>,
    #[arg(long)]
    font_bn: Option<PathBuf>,
    #[arg(long)]
    font_cjk: Option<PathBuf>,
    #[arg(long, default_value_t = 1.0)]
    srt_scale: f32,
    #[arg(long, value_enum, default_value_t = CliSrtStyle::Pill)]
    srt_style: CliSrtStyle,
    #[arg(long)]
    srt_y: Option<f32>,
    #[arg(long)]
    srt_words: Option<PathBuf>,
    #[arg(long)]
    srt_highlight: Option<String>,
}

fn build_subtitle_style_config(srt_args: &SrtArgs) -> Result<SubtitleStyleConfig, String> {
    if !srt_args.srt_scale.is_finite() || srt_args.srt_scale <= 0.0 {
        return Err(format!(
            "Invalid --srt-scale {} (must be finite and > 0.0)",
            srt_args.srt_scale
        ));
    }
    if let Some(y) = srt_args.srt_y {
        if !y.is_finite() || !(0.0..=1.0).contains(&y) {
            return Err(format!(
                "Invalid --srt-y {} (must be finite and within 0.0..=1.0)",
                y
            ));
        }
    }
    let highlight_color = match srt_args.srt_highlight.as_deref() {
        Some(raw) => Some(parse_subtitle_color(raw)?),
        None => None,
    };
    Ok(SubtitleStyleConfig {
        style: srt_args.srt_style.into(),
        scale: srt_args.srt_scale,
        anchor_y: srt_args.srt_y,
        highlight_color,
    })
}

#[derive(Subcommand)]
enum Cmd {
    /// Validate a Scene JSON or Beat-Sheet YAML/JSON file strictly before rendering
    Validate {
        scene: PathBuf,
    },
    /// Compile a declarative Beat-Sheet (.yaml/.yml/.json) into a validated Scene JSON
    Compile {
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Render a 2x2 PNG contact sheet for fast visual QA
    ContactSheet {
        scene: PathBuf,
        #[arg(long, value_delimiter = ',', default_value = "0.4,1.3,1.85,2.7")]
        times: Vec<f32>,
        #[arg(long, default_value = "check.png")]
        out: PathBuf,
        #[arg(long, value_enum)]
        theme: Option<CliTheme>,
        #[arg(long)]
        audio: Option<PathBuf>,
        #[arg(long)]
        bgm: Option<PathBuf>,
        #[command(flatten)]
        srt_args: SrtArgs,
    },
    /// Render scene directly to MP4 via FFmpeg h264_qsv stdin pipe (optional --audio, --bgm & --srt)
    Render {
        scene: PathBuf,
        #[arg(long, default_value = "final.mp4")]
        out: PathBuf,
        #[arg(long, value_enum)]
        theme: Option<CliTheme>,
        #[arg(long)]
        start: Option<f32>,
        #[arg(long)]
        end: Option<f32>,
        #[arg(long)]
        audio: Option<PathBuf>,
        #[arg(long)]
        bgm: Option<PathBuf>,
        #[arg(long, allow_hyphen_values = true)]
        bgm_gain: Option<f32>,
        #[arg(long, allow_hyphen_values = true, default_value_t = -10.0)]
        bgm_duck_db: f32,
        #[arg(long, default_value_t = 1.5)]
        bgm_fade_out: f32,
        #[arg(long)]
        auto_sfx: bool,
        #[arg(long, allow_hyphen_values = true)]
        sfx_gain: Option<f32>,
        #[arg(long)]
        sfx_out: Option<PathBuf>,
        #[command(flatten)]
        srt_args: SrtArgs,
        #[arg(long)]
        threads: Option<usize>,
        #[arg(long)]
        progress_json: Option<PathBuf>,
    },
    /// Render a 2x2 contact sheet comparing an identical timestamp across all 4 themes
    ThemeSheet {
        scene: PathBuf,
        #[arg(long, default_value_t = 2.0)]
        time: f32,
        #[arg(long, default_value = "part1_themes_sheet.png")]
        out: PathBuf,
        #[command(flatten)]
        srt_args: SrtArgs,
    },
    /// Render a single full-resolution PNG frame at a specific timestamp
    Frame {
        scene: PathBuf,
        #[arg(long, default_value_t = 0.0)]
        time: f32,
        #[arg(long, default_value = "frame.png")]
        out: PathBuf,
        #[arg(long, value_enum)]
        theme: Option<CliTheme>,
        #[arg(long)]
        audio: Option<PathBuf>,
        #[arg(long)]
        bgm: Option<PathBuf>,
        #[command(flatten)]
        srt_args: SrtArgs,
    },
    /// Write the built-in 4-second anime stress-test demo JSON
    Demo {
        #[arg(long, default_value = "demos")]
        out_dir: PathBuf,
    },
    /// Open a live pure-CPU preview window with scrubbing, theme cycling, and hot-reload
    #[cfg(feature = "preview")]
    Preview {
        scene: PathBuf,
        #[arg(long, value_enum)]
        theme: Option<CliTheme>,
        #[command(flatten)]
        srt_args: SrtArgs,
        #[arg(long, default_value_t = 0.5)]
        scale: f32,
        #[arg(long)]
        start: Option<f32>,
        #[arg(long, hide = true)]
        auto_close_ms: Option<u64>,
    },
}

fn load_and_validate(path: &Path) -> Result<Scene, String> {
    dsl::load_scene_or_beatsheet(path)
}

fn load_audio_file_stereo_44100(path: &Path) -> Result<Vec<f32>, String> {
    if let Ok(pcm) = audio::read_wav_stereo_44100(path) {
        return Ok(pcm);
    }
    let tmp_wav = std::env::temp_dir().join(format!(
        "ink_engine_dec_{}_{}.wav",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-v",
            "error",
            "-i",
            &path.to_string_lossy(),
            "-ar",
            "44100",
            "-ac",
            "2",
            "-f",
            "wav",
            &tmp_wav.to_string_lossy(),
        ])
        .status()
        .map_err(|e| format!("Failed invoking ffmpeg to decode '{}': {}", path.display(), e))?;
    if !status.success() {
        let _ = fs::remove_file(&tmp_wav);
        return Err(format!("ffmpeg failed decoding audio '{}'", path.display()));
    }
    let res = audio::read_wav_stereo_44100(&tmp_wav);
    let _ = fs::remove_file(&tmp_wav);
    res
}

fn load_optional_subtitles(srt_args: &SrtArgs) -> Result<Option<SubtitleTrack>, String> {
    if let Some(bn) = &srt_args.font_bn {
        text::set_bangla_font_override(bn.clone());
    }
    if let Some(cjk) = &srt_args.font_cjk {
        text::set_cjk_font_override(cjk.clone());
    }
    let style_cfg = build_subtitle_style_config(srt_args)?;
    match &srt_args.srt {
        Some(p) => {
            let mut track = SubtitleTrack::from_file(p)?.with_style(style_cfg);
            if let Some(wp) = &srt_args.srt_words {
                track.apply_whisper_words_file(wp)?;
            }
            Ok(Some(track))
        }
        None => Ok(None),
    }
}

fn ensure_parent_dir(out: &Path) {
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).ok();
        }
    }
}

fn write_progress_json(
    path: &Path,
    stage: &str,
    completed: u32,
    total: u32,
    elapsed_s: f32,
) {
    ensure_parent_dir(path);
    let pct = if total > 0 {
        ((completed as f32 / total as f32) * 100.0).round().clamp(0.0, 100.0)
    } else {
        100.0
    };
    let fps = if elapsed_s > 1e-4 {
        completed as f32 / elapsed_s
    } else {
        0.0
    };
    let remaining = total.saturating_sub(completed) as f32;
    let eta = if fps > 1e-4 {
        (remaining / fps).round() as u32
    } else {
        0
    };
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let json = serde_json::json!({
        "stage": stage,
        "completed_frames": completed,
        "total_frames": total,
        "percent": pct,
        "fps": (fps * 100.0).round() / 100.0,
        "eta_seconds": eta,
        "updated_at": ts.to_string(),
    });
    let _ = fs::write(path, json.to_string());
}

/// Hardware-safe FFmpeg pipeline (`h264_qsv` ONLY — `libx264` fallback is intentionally forbidden).
#[allow(clippy::too_many_arguments)]
fn pipe_to_ffmpeg_qsv(
    scene: &Scene,
    start_f: u32,
    end_f: u32,
    theme_override: Option<Theme>,
    out_path: &Path,
    audio_path: Option<&Path>,
    sfx_path: Option<&Path>,
    sfx_mix_gain_db: f32,
    start_s: f32,
    subtitles: Option<&SubtitleTrack>,
    num_threads: usize,
    progress_json: Option<&Path>,
    audio_envelopes: std::sync::Arc<audio::AudioEnvelopes>,
) -> Result<(), String> {
    if let Some(ap) = audio_path {
        if !ap.exists() {
            return Err(format!("Audio file '{}' not found", ap.display()));
        }
    }
    if let Some(sp) = sfx_path {
        if !sp.exists() {
            return Err(format!("SFX WAV '{}' not found", sp.display()));
        }
    }

    let clock = TimelineClock::build(scene);
    let size_arg = format!("{}x{}", scene.width, scene.height);
    let fps_arg = scene.fps.to_string();
    let out_str = out_path.to_string_lossy().to_string();

    let mut args = vec![
        "-y".to_string(),
        "-f".to_string(),
        "rawvideo".to_string(),
        "-pix_fmt".to_string(),
        "rgba".to_string(),
        "-s".to_string(),
        size_arg,
        "-r".to_string(),
        fps_arg,
        "-i".to_string(),
        "-".to_string(),
    ];

    match (audio_path, sfx_path) {
        (Some(ap), Some(sp)) => {
            args.extend(["-i".to_string(), ap.to_string_lossy().to_string()]);
            if start_s > 0.001 {
                args.extend(["-ss".to_string(), format!("{:.4}", start_s)]);
            }
            let fc = format!(
                "[1:a]aresample=44100[vo];[2:a]volume={:.2}dB[sfx];[vo][sfx]amix=inputs=2:duration=first:dropout_transition=0:normalize=0,alimiter=limit=0.95[aout]",
                sfx_mix_gain_db
            );
            args.extend([
                "-i".to_string(),
                sp.to_string_lossy().to_string(),
                "-filter_complex".to_string(),
                fc,
                "-map".to_string(),
                "0:v:0".to_string(),
                "-map".to_string(),
                "[aout]".to_string(),
                "-c:v".to_string(),
                "h264_qsv".to_string(),
                "-global_quality".to_string(),
                "22".to_string(),
                "-pix_fmt".to_string(),
                "nv12".to_string(),
                "-c:a".to_string(),
                "aac".to_string(),
                "-b:a".to_string(),
                "192k".to_string(),
                "-shortest".to_string(),
                out_str,
            ]);
        }
        (Some(ap), None) => {
            args.extend([
                "-i".to_string(),
                ap.to_string_lossy().to_string(),
                "-map".to_string(),
                "0:v:0".to_string(),
                "-map".to_string(),
                "1:a:0".to_string(),
                "-c:v".to_string(),
                "h264_qsv".to_string(),
                "-global_quality".to_string(),
                "22".to_string(),
                "-pix_fmt".to_string(),
                "nv12".to_string(),
                "-c:a".to_string(),
                "aac".to_string(),
                "-b:a".to_string(),
                "192k".to_string(),
                "-shortest".to_string(),
                out_str,
            ]);
        }
        (None, Some(sp)) => {
            if start_s > 0.001 {
                args.extend(["-ss".to_string(), format!("{:.4}", start_s)]);
            }
            args.extend([
                "-i".to_string(),
                sp.to_string_lossy().to_string(),
                "-map".to_string(),
                "0:v:0".to_string(),
                "-map".to_string(),
                "1:a:0".to_string(),
                "-c:v".to_string(),
                "h264_qsv".to_string(),
                "-global_quality".to_string(),
                "22".to_string(),
                "-pix_fmt".to_string(),
                "nv12".to_string(),
                "-c:a".to_string(),
                "aac".to_string(),
                "-b:a".to_string(),
                "192k".to_string(),
                "-shortest".to_string(),
                out_str,
            ]);
        }
        (None, None) => {
            args.extend([
                "-c:v".to_string(),
                "h264_qsv".to_string(),
                "-global_quality".to_string(),
                "22".to_string(),
                "-pix_fmt".to_string(),
                "nv12".to_string(),
                out_str,
            ]);
        }
    }

    let mut child = Command::new("ffmpeg")
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn ffmpeg: {}", e))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "Failed to open ffmpeg stdin".to_string())?;

    let total_frames = end_f - start_f;
    let t_start = Instant::now();
    let stage_label = format!("Rendering {}", scene.title);
    if let Some(pj) = progress_json {
        write_progress_json(pj, &stage_label, 0, total_frames, 0.0);
    }

    let mut done_frames = 0u32;
    let write_err = render_frames_with_audio(
        scene,
        &clock,
        theme_override,
        start_f,
        end_f,
        num_threads,
        subtitles,
        audio_envelopes,
        |f, pix| {
            stdin
                .write_all(pix.data())
                .map_err(|e| format!("FFmpeg pipe closed at frame {}: {}", f, e))?;
            done_frames += 1;
            if let Some(pj) = progress_json {
                if done_frames % 10 == 0 || done_frames == total_frames {
                    write_progress_json(
                        pj,
                        &stage_label,
                        done_frames,
                        total_frames,
                        t_start.elapsed().as_secs_f32(),
                    );
                }
            }
            Ok(())
        },
    )
    .err();
    drop(stdin);

    if write_err.is_none() {
        if let Some(pj) = progress_json {
            write_progress_json(
                pj,
                &format!("Done {}", scene.title),
                total_frames,
                total_frames,
                t_start.elapsed().as_secs_f32(),
            );
        }
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("Failed waiting for ffmpeg: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail = stderr
            .lines()
            .rev()
            .take(8)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n");
        return Err(format!(
            "FFmpeg h264_qsv failed ({}, libx264 fallback disabled):\n{}",
            write_err.unwrap_or_else(|| output.status.to_string()),
            tail
        ));
    }
    Ok(())
}

fn main() {
    let cli = Cli::parse();
    let res: Result<(), String> = match cli.cmd {
        Cmd::Validate { scene } => load_and_validate(&scene).map(|s| {
            println!(
                "OK: '{}' ({}x{} @ {}fps, {:.2}s, {} actors, {} bio_agents, {} schematics)",
                s.title,
                s.width,
                s.height,
                s.fps,
                s.duration,
                s.actors.len(),
                s.bio_agents.len(),
                s.schematics.len()
            );
        }),
        Cmd::Compile { input, out } => dsl::load_beatsheet(&input).and_then(|s| {
            ensure_parent_dir(&out);
            let json = serde_json::to_string_pretty(&s)
                .map_err(|e| format!("JSON serialize error: {}", e))?;
            fs::write(&out, json)
                .map_err(|e| format!("Failed writing '{}': {}", out.display(), e))?;
            println!(
                "Compiled '{}' -> '{}' ({}x{} @ {}fps, {:.2}s, {} actors, {} bio_agents, {} schematics)",
                input.display(),
                out.display(),
                s.width,
                s.height,
                s.fps,
                s.duration,
                s.actors.len(),
                s.bio_agents.len(),
                s.schematics.len()
            );
            Ok(())
        }),
        Cmd::ContactSheet {
            scene,
            times,
            out,
            theme,
            audio,
            bgm,
            srt_args,
        } => load_and_validate(&scene).and_then(|s| {
            let subs = load_optional_subtitles(&srt_args)?;
            let vo_env = match audio {
                Some(ref p) => Some(audio::AudioEnvelope::from_stereo_pcm(
                    &load_audio_file_stereo_44100(p)?,
                    audio::SAMPLE_RATE,
                    s.fps as f32,
                )),
                None => None,
            };
            let bgm_env = match bgm {
                Some(ref p) => Some(audio::AudioEnvelope::from_stereo_pcm(
                    &load_audio_file_stereo_44100(p)?,
                    audio::SAMPLE_RATE,
                    s.fps as f32,
                )),
                None => None,
            };
            let envs = std::sync::Arc::new(audio::AudioEnvelopes {
                vo: vo_env,
                bgm: bgm_env,
            });
            let t0 = Instant::now();
            ensure_parent_dir(&out);
            let sheet = render_contact_sheet_with_audio(
                &s,
                &times,
                theme.map(Into::into),
                subs.as_ref(),
                envs,
            );
            sheet
                .save_png(&out)
                .map_err(|e| format!("Failed saving '{}': {}", out.display(), e))?;
            println!(
                "Saved 2x2 contact sheet '{}' in {:.2}s",
                out.display(),
                t0.elapsed().as_secs_f32()
            );
            Ok(())
        }),
        Cmd::Render {
            scene,
            out,
            theme,
            start,
            end,
            audio,
            bgm,
            bgm_gain,
            bgm_duck_db,
            bgm_fade_out,
            auto_sfx,
            sfx_gain,
            sfx_out,
            srt_args,
            threads,
            progress_json,
        } => load_and_validate(&scene).and_then(|s| {
            let subs = load_optional_subtitles(&srt_args)?;
            let t0 = Instant::now();
            ensure_parent_dir(&out);
            let start_s = start.unwrap_or(0.0).clamp(0.0, s.duration);
            let end_s = end.unwrap_or(s.duration).clamp(start_s, s.duration);
            let start_f = (start_s * s.fps as f32).round() as u32;
            let end_f = (end_s * s.fps as f32).ceil().max((start_f + 1) as f32) as u32;
            let theme_ovr = theme.map(Into::into);
            let num_threads = threads
                .unwrap_or_else(|| {
                    std::thread::available_parallelism()
                        .map(|n| n.get())
                        .unwrap_or(4)
                })
                .max(1);

            let effective_gain_db = sfx_gain.unwrap_or(if audio.is_some() { -14.0 } else { -4.0 });
            let eff_bgm_gain_db = bgm_gain.unwrap_or(if audio.is_some() { -16.0 } else { -10.0 });

            // Precompute immutable multi-band audio envelopes for reactive bindings & lip-sync (Step 9.2 + 8.4)
            let vo_pcm_pre = match audio {
                Some(ref ap) => Some(load_audio_file_stereo_44100(ap)?),
                None => None,
            };
            let bgm_pcm_pre = match bgm {
                Some(ref bp) => Some(load_audio_file_stereo_44100(bp)?),
                None => None,
            };
            let audio_envelopes = std::sync::Arc::new(audio::AudioEnvelopes {
                vo: vo_pcm_pre.as_deref().map(|p| {
                    audio::AudioEnvelope::from_stereo_pcm(p, audio::SAMPLE_RATE, s.fps as f32)
                }),
                bgm: bgm_pcm_pre.as_deref().map(|p| {
                    audio::AudioEnvelope::from_stereo_pcm(p, audio::SAMPLE_RATE, s.fps as f32)
                }),
            });

            // Unified 3-track pre-mix path when --bgm is provided (deterministic sidechain ducking!)
            let (audio_for_mux, sfx_path_buf, temp_sfx_to_clean, temp_mix_to_clean) = if bgm.is_some() {
                let bgm_pcm = bgm_pcm_pre.as_deref().unwrap();
                let sfx_pcm_f = if auto_sfx {
                    let tsfx = Instant::now();
                    let (pcm_i16, stats) = audio::synthesize_scene_audio(&s, 0.0);
                    if let Some(ref p) = sfx_out {
                        audio::write_wav_stereo_16(p, &pcm_i16, stats.sample_rate)?;
                    }
                    println!(
                        "Auto-SFX: {} events synthesized in {:.1} ms (peak {:.2} dBFS, RMS {:.2} dBFS, gain {:.1} dB)",
                        stats.event_count,
                        tsfx.elapsed().as_secs_f32() * 1000.0,
                        stats.peak_dbfs,
                        stats.rms_dbfs,
                        effective_gain_db
                    );
                    Some(pcm_i16.into_iter().map(|v| v as f32 / 32768.0).collect::<Vec<f32>>())
                } else {
                    None
                };
                let (mixed_i16, mix_stats) = audio::mix_three_tracks_with_ducking(
                    vo_pcm_pre.as_deref(),
                    Some(bgm_pcm),
                    sfx_pcm_f.as_deref(),
                    s.duration,
                    eff_bgm_gain_db,
                    bgm_duck_db,
                    bgm_fade_out,
                    effective_gain_db,
                );
                let mix_wav = out.with_extension("mix_tmp.wav");
                audio::write_wav_stereo_16(&mix_wav, &mixed_i16, mix_stats.sample_rate)?;
                println!(
                    "3-Track Mix: peak {:.2} dBFS, RMS {:.2} dBFS (bgm {:.1} dB, duck -{:.1} dB, fade {:.1}s) -> '{}'",
                    mix_stats.peak_dbfs,
                    mix_stats.rms_dbfs,
                    eff_bgm_gain_db,
                    bgm_duck_db.abs(),
                    bgm_fade_out,
                    mix_wav.display()
                );
                (Some(mix_wav.clone()), None, None, Some(mix_wav))
            } else {
                let (sfx_p, tmp_s) = if auto_sfx {
                    let tsfx = Instant::now();
                    // Solo --auto-sfx bakes gain into WAV; dual-track synthesizes at 0 dB and attenuates in FFmpeg.
                    let synth_gain = if audio.is_some() { 0.0 } else { effective_gain_db };
                    let (pcm, stats) = audio::synthesize_scene_audio(&s, synth_gain);
                    let (target_wav, is_temp) = match sfx_out {
                        Some(p) => (p, false),
                        None => (
                            out.with_extension("autosfx_tmp.wav"),
                            true,
                        ),
                    };
                    audio::write_wav_stereo_16(&target_wav, &pcm, stats.sample_rate)?;
                    println!(
                        "Auto-SFX: {} events synthesized in {:.1} ms (peak {:.2} dBFS, RMS {:.2} dBFS, gain {:.1} dB) -> '{}'",
                        stats.event_count,
                        tsfx.elapsed().as_secs_f32() * 1000.0,
                        stats.peak_dbfs,
                        stats.rms_dbfs,
                        effective_gain_db,
                        target_wav.display()
                    );
                    let clean = if is_temp {
                        Some(target_wav.clone())
                    } else {
                        None
                    };
                    (Some(target_wav), clean)
                } else {
                    (None, None)
                };
                (audio, sfx_p, tmp_s, None)
            };

            let codec_label = match (audio_for_mux.is_some(), sfx_path_buf.is_some(), bgm.is_some()) {
                (_, _, true) => "h264_qsv + aac (3-track mix + ducking)",
                (true, true, false) => "h264_qsv + aac (vo + auto-sfx)",
                (true, false, false) | (false, true, false) => "h264_qsv + aac",
                (false, false, false) => "h264_qsv",
            };
            println!(
                "Rendering {} frames ({:.2}s..{:.2}s, {} thread{}) -> '{}'...",
                end_f - start_f,
                start_s,
                end_s,
                num_threads,
                if num_threads == 1 { "" } else { "s" },
                out.display()
            );

            let res = pipe_to_ffmpeg_qsv(
                &s,
                start_f,
                end_f,
                theme_ovr,
                &out,
                audio_for_mux.as_deref(),
                sfx_path_buf.as_deref(),
                effective_gain_db,
                start_s,
                subs.as_ref(),
                num_threads,
                progress_json.as_deref(),
                audio_envelopes,
            );
            if let Some(tmp_p) = temp_sfx_to_clean {
                let _ = fs::remove_file(&tmp_p);
            }
            if let Some(tmp_m) = temp_mix_to_clean {
                let _ = fs::remove_file(&tmp_m);
            }
            res?;
            println!(
                "Done ({}) in {:.2}s -> '{}'",
                codec_label,
                t0.elapsed().as_secs_f32(),
                out.display()
            );
            Ok(())
        }),
        Cmd::ThemeSheet {
            scene,
            time,
            out,
            srt_args,
        } => load_and_validate(&scene).and_then(|s| {
            let subs = load_optional_subtitles(&srt_args)?;
            let t0 = Instant::now();
            ensure_parent_dir(&out);
            let sheet = render_theme_sheet_with_subtitles(&s, time, subs.as_ref());
            sheet
                .save_png(&out)
                .map_err(|e| format!("Failed saving '{}': {}", out.display(), e))?;
            println!(
                "Saved 4-theme contact sheet '{}' in {:.2}s",
                out.display(),
                t0.elapsed().as_secs_f32()
            );
            Ok(())
        }),
        Cmd::Frame {
            scene,
            time,
            out,
            theme,
            audio,
            bgm,
            srt_args,
        } => load_and_validate(&scene).and_then(|s| {
            let subs = load_optional_subtitles(&srt_args)?;
            let vo_env = match audio {
                Some(ref p) => Some(audio::AudioEnvelope::from_stereo_pcm(
                    &load_audio_file_stereo_44100(p)?,
                    audio::SAMPLE_RATE,
                    s.fps as f32,
                )),
                None => None,
            };
            let bgm_env = match bgm {
                Some(ref p) => Some(audio::AudioEnvelope::from_stereo_pcm(
                    &load_audio_file_stereo_44100(p)?,
                    audio::SAMPLE_RATE,
                    s.fps as f32,
                )),
                None => None,
            };
            let envs = std::sync::Arc::new(audio::AudioEnvelopes {
                vo: vo_env,
                bgm: bgm_env,
            });
            let t0 = Instant::now();
            ensure_parent_dir(&out);
            let frame =
                render_single_frame_with_audio(&s, time, theme.map(Into::into), subs.as_ref(), envs);
            frame
                .save_png(&out)
                .map_err(|e| format!("Failed saving '{}': {}", out.display(), e))?;
            println!(
                "Saved single frame '{}' (t={:.2}s) in {:.2}s",
                out.display(),
                time,
                t0.elapsed().as_secs_f32()
            );
            Ok(())
        }),
        Cmd::Demo { out_dir } => (|| {
            fs::create_dir_all(&out_dir)
                .map_err(|e| format!("Failed creating '{}': {}", out_dir.display(), e))?;
            let path = out_dir.join("demo_anime.json");
            let demo = Scene::demo_anime();
            let json = serde_json::to_string_pretty(&demo)
                .map_err(|e| format!("JSON serialize error: {}", e))?;
            fs::write(&path, json)
                .map_err(|e| format!("Failed writing '{}': {}", path.display(), e))?;
            println!("Wrote demo scene to '{}'", path.display());
            Ok(())
        })(),
        #[cfg(feature = "preview")]
        Cmd::Preview {
            scene,
            theme,
            srt_args,
            scale,
            start,
            auto_close_ms,
        } => {
            if let Some(bn) = &srt_args.font_bn {
                text::set_bangla_font_override(bn.clone());
            }
            if let Some(cjk) = &srt_args.font_cjk {
                text::set_cjk_font_override(cjk.clone());
            }
            build_subtitle_style_config(&srt_args).and_then(|srt_style| {
                preview::run_preview(preview::PreviewOptions {
                    scene_path: scene,
                    srt_path: srt_args.srt,
                    srt_words_path: srt_args.srt_words,
                    srt_style,
                    theme_override: theme.map(Into::into),
                    scale,
                    start_time: start,
                    auto_close_ms,
                })
            })
        }
    };

    if let Err(err) = res {
        eprintln!("Error: {}", err);
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_all_four_srt_styles_and_flags() {
        for (raw_style, expected) in [
            ("pill", SubtitleStyle::Pill),
            ("bold_outline", SubtitleStyle::BoldOutline),
            ("bold-outline", SubtitleStyle::BoldOutline),
            ("karaoke", SubtitleStyle::Karaoke),
            ("minimal", SubtitleStyle::Minimal),
        ] {
            let cli = Cli::try_parse_from([
                "ink_engine",
                "render",
                "scene.yaml",
                "--out",
                "out.mp4",
                "--srt",
                "subs.srt",
                "--srt-style",
                raw_style,
                "--srt-scale",
                "1.25",
                "--srt-y",
                "0.78",
                "--srt-words",
                "words.json",
                "--srt-highlight",
                "#FFD166",
            ])
            .unwrap_or_else(|e| panic!("failed parsing --srt-style {}: {}", raw_style, e));

            let Cmd::Render { srt_args, .. } = cli.cmd else {
                panic!("expected Render command");
            };
            let cfg = build_subtitle_style_config(&srt_args).expect("valid subtitle config");
            assert_eq!(cfg.style, expected);
            assert!((cfg.scale - 1.25).abs() < 1e-5);
            assert!((cfg.anchor_y.unwrap() - 0.78).abs() < 1e-5);
            assert_eq!(
                cfg.highlight_color,
                Some(tiny_skia::Color::from_rgba8(255, 209, 102, 255))
            );
            assert_eq!(srt_args.srt_words.as_deref(), Some(Path::new("words.json")));
        }
    }
}
