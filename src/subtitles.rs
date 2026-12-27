use crate::ink::ThemeConfig;
use crate::schema::Theme;
use crate::text::{contains_bangla, FontStyle, TextRenderer};
use std::fs;
use std::path::Path;
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

#[derive(Debug, Clone, PartialEq)]
pub struct SubtitleCue {
    pub index: u32,
    pub start_s: f32,
    pub end_s: f32,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SubtitleTrack {
    pub cues: Vec<SubtitleCue>,
}

fn parse_timestamp_s(raw: &str) -> Result<f32, String> {
    let trimmed = raw.trim().split_whitespace().next().unwrap_or("");
    let normalized = trimmed.replace(',', ".");
    let mut parts = normalized.split(':');
    let h: f32 = parts
        .next()
        .ok_or_else(|| format!("Invalid SRT timestamp '{}'", raw))?
        .parse()
        .map_err(|_| format!("Invalid SRT hours in '{}'", raw))?;
    let m: f32 = parts
        .next()
        .ok_or_else(|| format!("Invalid SRT timestamp '{}'", raw))?
        .parse()
        .map_err(|_| format!("Invalid SRT minutes in '{}'", raw))?;
    let s: f32 = parts
        .next()
        .ok_or_else(|| format!("Invalid SRT timestamp '{}'", raw))?
        .parse()
        .map_err(|_| format!("Invalid SRT seconds in '{}'", raw))?;
    if h < 0.0 || m < 0.0 || s < 0.0 {
        return Err(format!("Negative SRT timestamp '{}'", raw));
    }
    Ok(h * 3600.0 + m * 60.0 + s)
}

fn strip_simple_tags(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_tag = false;
    for ch in line.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.trim().to_string()
}

impl SubtitleTrack {
    pub fn from_file(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read SRT '{}': {}", path.display(), e))?;
        Self::parse_srt(&raw)
    }

    pub fn parse_srt(raw: &str) -> Result<Self, String> {
        let cleaned = raw.trim_start_matches('\u{FEFF}').replace("\r\n", "\n").replace('\r', "\n");
        let mut cues = Vec::new();
        let mut auto_idx = 1u32;

        for block in cleaned.split("\n\n") {
            let lines: Vec<&str> = block.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
            if lines.is_empty() {
                continue;
            }
            let (index, time_line_idx) = if lines[0].contains("-->") {
                (auto_idx, 0)
            } else if lines.len() >= 2 && lines[1].contains("-->") {
                let idx = lines[0].parse::<u32>().unwrap_or(auto_idx);
                (idx, 1)
            } else {
                continue;
            };

            let mut span = lines[time_line_idx].split("-->");
            let start_raw = span
                .next()
                .ok_or_else(|| format!("Malformed SRT timing line: '{}'", lines[time_line_idx]))?;
            let end_raw = span
                .next()
                .ok_or_else(|| format!("Malformed SRT timing line: '{}'", lines[time_line_idx]))?;
            let start_s = parse_timestamp_s(start_raw)?;
            let end_s = parse_timestamp_s(end_raw)?;
            if end_s < start_s {
                return Err(format!(
                    "SRT cue {} has end ({:.3}s) < start ({:.3}s)",
                    index, end_s, start_s
                ));
            }

            let text_lines: Vec<String> = lines[time_line_idx + 1..]
                .iter()
                .map(|l| strip_simple_tags(l))
                .filter(|l| !l.is_empty())
                .collect();
            if text_lines.is_empty() {
                continue;
            }

            cues.push(SubtitleCue {
                index,
                start_s,
                end_s,
                lines: text_lines,
            });
            auto_idx = index.saturating_add(1);
        }

        cues.sort_by(|a, b| a.start_s.total_cmp(&b.start_s).then(a.index.cmp(&b.index)));
        Ok(Self { cues })
    }

    pub fn active_cue(&self, t: f32) -> Option<&SubtitleCue> {
        self.cues.iter().find(|c| t >= c.start_s && t < c.end_s)
    }
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let rad = r.clamp(0.0, (w.min(h)) * 0.49);
    let k = 0.5522848 * rad;
    let x1 = x + w;
    let y1 = y + h;
    let mut pb = PathBuilder::new();
    pb.move_to(x + rad, y);
    pb.line_to(x1 - rad, y);
    pb.cubic_to(x1 - rad + k, y, x1, y + rad - k, x1, y + rad);
    pb.line_to(x1, y1 - rad);
    pb.cubic_to(x1, y1 - rad + k, x1 - rad + k, y1, x1 - rad, y1);
    pb.line_to(x + rad, y1);
    pb.cubic_to(x + rad - k, y1, x, y1 - rad + k, x, y1 - rad);
    pb.line_to(x, y + rad);
    pb.cubic_to(x, y + rad - k, x + rad - k, y, x + rad, y);
    pb.close();
    pb.finish()
}

fn subtitle_palette(cfg: &ThemeConfig) -> (Color, Color, Color, Color, Color) {
    // (pill_fill, pill_border, top_accent, text_color, shadow_color)
    match cfg.theme {
        Theme::KurzgesagtVector => (
            Color::from_rgba8(14, 18, 36, 228),
            Color::from_rgba8(90, 198, 255, 195),
            Color::from_rgba8(255, 206, 84, 240),
            Color::from_rgba8(248, 250, 255, 255),
            Color::from_rgba8(5, 7, 16, 150),
        ),
        Theme::Blueprint => (
            Color::from_rgba8(8, 24, 52, 232),
            Color::from_rgba8(98, 220, 255, 220),
            Color::from_rgba8(255, 198, 92, 235),
            Color::from_rgba8(236, 250, 255, 255),
            Color::from_rgba8(3, 10, 24, 165),
        ),
        Theme::TintedEngraving => (
            Color::from_rgba8(24, 30, 34, 226),
            Color::from_rgba8(216, 164, 78, 210),
            Color::from_rgba8(204, 78, 62, 235),
            Color::from_rgba8(248, 242, 226, 255),
            Color::from_rgba8(12, 14, 16, 140),
        ),
        Theme::Engraving => (
            Color::from_rgba8(246, 239, 222, 238),
            Color::from_rgba8(36, 30, 24, 235),
            Color::from_rgba8(162, 36, 32, 235),
            Color::from_rgba8(22, 18, 15, 255),
            Color::from_rgba8(34, 28, 22, 95),
        ),
    }
}

fn wrap_single_line(
    tr: &mut TextRenderer,
    line: &str,
    font_px: f32,
    max_w: f32,
) -> Vec<String> {
    if tr.measure_text(FontStyle::Bold, line, font_px).0 <= max_w {
        return vec![line.to_string()];
    }
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.len() <= 1 {
        return vec![line.to_string()];
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    for w in words {
        let cand = if cur.is_empty() {
            w.to_string()
        } else {
            format!("{} {}", cur, w)
        };
        if !cur.is_empty() && tr.measure_text(FontStyle::Bold, &cand, font_px).0 > max_w {
            out.push(cur);
            cur = w.to_string();
        } else {
            cur = cand;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn wrap_lines_to_width(
    tr: &mut TextRenderer,
    lines: &[String],
    font_px: f32,
    max_w: f32,
) -> Vec<String> {
    let mut wrapped = Vec::new();
    for l in lines {
        wrapped.extend(wrap_single_line(tr, l, font_px, max_w));
    }
    // Keep pill compact (cap at 4 lines; font_px shrinks afterward if still over max_w).
    if wrapped.len() > 4 {
        let tail = wrapped.split_off(3).join(" ");
        wrapped.push(tail);
    }
    wrapped
}

/// Renders the active bilingual `.srt` cue inside a high-contrast theme-aware pill
/// safe-margined at bottom-center (`y ~ 960–1020` on 1080p, `y ~ 0.77–0.82 * H` on portrait `9:16`).
pub fn draw_subtitles(
    pixmap: &mut Pixmap,
    text: &mut TextRenderer,
    track: &SubtitleTrack,
    t: f32,
    cfg: &ThemeConfig,
) {
    let Some(cue) = track.active_cue(t) else {
        return;
    };
    if cue.lines.is_empty() {
        return;
    }

    let out_w = pixmap.width() as f32;
    let out_h = pixmap.height() as f32;
    let s = out_w.min(out_h) / 1080.0;
    let pad_x = 48.0 * s;
    let max_pill_w = (out_w - 110.0 * s).max(out_w * 0.72);
    let max_text_w = (max_pill_w - pad_x * 2.0).max(160.0 * s);

    let base_px = if cue.lines.len() >= 2 {
        30.0 * s
    } else {
        34.0 * s
    };
    let has_bn = cue.lines.iter().any(|l| contains_bangla(l));
    let mut font_px = if has_bn { base_px * 1.04 } else { base_px };

    let wrapped_lines = wrap_lines_to_width(text, &cue.lines, font_px, max_text_w);
    let measure_max = |tr: &mut TextRenderer, px: f32| -> f32 {
        wrapped_lines
            .iter()
            .map(|l| tr.measure_text(FontStyle::Bold, l, px).0)
            .fold(0.0f32, f32::max)
    };

    let mut widest = measure_max(text, font_px);
    if widest > max_text_w && widest > 1.0 {
        font_px = (font_px * (max_text_w / widest)).max(12.0 * s);
        widest = measure_max(text, font_px);
    }

    let pad_y = 14.0 * s;
    let line_gap = if wrapped_lines.len() >= 2 {
        font_px * 1.32
    } else {
        font_px * 1.18
    };
    let content_h = line_gap * wrapped_lines.len() as f32;
    let pill_w = (widest + pad_x * 2.0).clamp(240.0 * s.min(1.0), max_pill_w);
    let pill_h = (content_h + pad_y * 2.0).max(52.0 * s);
    let pill_x = (out_w - pill_w) * 0.5;
    let bottom_y = if out_h > out_w {
        // Portrait 9:16 Shorts / Reels safe zone (safely above ~345 px mobile UI overlay).
        out_h * 0.82
    } else {
        out_h * (1022.0 / 1080.0)
    };
    let pill_y = bottom_y - pill_h;
    let radius = (14.0 * s).min(pill_h * 0.38);

    let (pill_fill, pill_border, top_accent, text_col, shadow_col) = subtitle_palette(cfg);

    // Subtle drop shadow
    if let Some(sh_path) = rounded_rect_path(pill_x + 3.0 * s, pill_y + 5.0 * s, pill_w, pill_h, radius)
    {
        let mut p = Paint::default();
        p.anti_alias = true;
        p.set_color(shadow_col);
        pixmap.fill_path(&sh_path, &p, FillRule::Winding, Transform::identity(), None);
    }

    // Pill background
    if let Some(bg_path) = rounded_rect_path(pill_x, pill_y, pill_w, pill_h, radius) {
        let mut p = Paint::default();
        p.anti_alias = true;
        p.set_color(pill_fill);
        pixmap.fill_path(&bg_path, &p, FillRule::Winding, Transform::identity(), None);

        let mut stroke_p = Paint::default();
        stroke_p.anti_alias = true;
        stroke_p.set_color(pill_border);
        let stroke = Stroke {
            width: (2.2 * s).max(1.0),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&bg_path, &stroke_p, &stroke, Transform::identity(), None);
    }

    // Crisp top accent bar for instant legibility
    let bar_w = (pill_w * 0.24).clamp(48.0 * s, 160.0 * s);
    let bar_x = (out_w - bar_w) * 0.5;
    let mut pb = PathBuilder::new();
    pb.move_to(bar_x, pill_y + 1.5 * s);
    pb.line_to(bar_x + bar_w, pill_y + 1.5 * s);
    if let Some(bar_path) = pb.finish() {
        let mut bp = Paint::default();
        bp.anti_alias = true;
        bp.set_color(top_accent);
        let bs = Stroke {
            width: (3.2 * s).max(1.5),
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&bar_path, &bp, &bs, Transform::identity(), None);
    }

    // Centered multi-line text (English + Bangla shaped via rustybuzz)
    let cx = out_w * 0.5;
    let first_cy = pill_y + pad_y + line_gap * 0.5;
    for (idx, line) in wrapped_lines.iter().enumerate() {
        let cy = first_cy + idx as f32 * line_gap;
        let line_px = if idx == 0 { font_px } else { font_px * 0.94 };
        let line_col = if idx == 0 {
            text_col
        } else {
            Color::from_rgba(text_col.red(), text_col.green(), text_col.blue(), 0.90)
                .unwrap_or(text_col)
        };
        text.draw_text_centered(pixmap, FontStyle::Bold, line, cx, cy, line_px, line_col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bilingual_srt_with_bom_and_crlf() {
        let raw = "\u{FEFF}1\r\n00:00:00,200 --> 00:00:02,100\r\n<i>রোগ প্রতিরোধ ব্যবস্থা</i> — ইমিউন রেসপন্স\r\nImmune Defense Activated\r\n\r\n2\r\n00:00:02.100 --> 00:00:04.500 align:center\r\nনিউট্রোফিল ব্যাকটেরিয়া ধ্বংস করছে\r\n";
        let track = SubtitleTrack::parse_srt(raw).expect("valid bilingual SRT");
        assert_eq!(track.cues.len(), 2);
        assert_eq!(track.cues[0].lines[0], "রোগ প্রতিরোধ ব্যবস্থা — ইমিউন রেসপন্স");
        assert_eq!(track.cues[0].lines[1], "Immune Defense Activated");
        assert!(track.active_cue(0.1).is_none());
        assert_eq!(track.active_cue(0.2).unwrap().index, 1);
        assert_eq!(track.active_cue(2.09).unwrap().index, 1);
        assert_eq!(track.active_cue(2.10).unwrap().index, 2);
        assert!(track.active_cue(4.50).is_none());
    }

    #[test]
    fn draw_subtitles_renders_bangla_and_english_pill() {
        let raw = "1\n00:00:00,000 --> 00:00:02,000\nনিউট্রোফিল ব্যাকটেরিয়া ধ্বংস করছে — Neutrophil Attack\nAntibody Binding & Antimicrobial Degranulation\n";
        let track = SubtitleTrack::parse_srt(raw).unwrap();
        let cfg = ThemeConfig::for_theme(Theme::KurzgesagtVector);
        let mut tr = TextRenderer::new();
        let mut pm = Pixmap::new(960, 540).unwrap();
        pm.fill(cfg.bg);
        let before = pm.data().to_vec();

        let (w1, _) = tr.measure_text(FontStyle::Bold, &track.cues[0].lines[0], 15.6);
        let mut text_pm = Pixmap::new(960, 80).unwrap();
        text_pm.fill(Color::from_rgba8(0, 0, 0, 255));
        tr.draw_text_centered(
            &mut text_pm,
            FontStyle::Bold,
            &track.cues[0].lines[0],
            480.0,
            40.0,
            15.6,
            Color::from_rgba8(255, 255, 255, 255),
        );
        let mut min_x = 960usize;
        let mut max_x = 0usize;
        for y in 0..80usize {
            for x in 0..960usize {
                let off = (y * 960 + x) * 4;
                if text_pm.data()[off] > 10 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                }
            }
        }
        assert!(
            max_x.saturating_sub(min_x) <= w1.ceil() as usize + 4,
            "visual span {} exceeded measured width {:.2}",
            max_x.saturating_sub(min_x),
            w1
        );

        draw_subtitles(&mut pm, &mut tr, &track, 0.5, &cfg);

        let diff = pm
            .data()
            .chunks_exact(4)
            .zip(before.chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count();
        assert!(diff > 5000, "expected subtitle pill + text pixels, got {}", diff);
    }

    #[test]
    fn shorts_portrait_subtitles_fit_safe_zone_and_wrap() {
        let raw = "1\n00:00:00,000 --> 00:00:03,000\nAction potential jumps across myelin sheaths triggering receptor ion flow\nনিউরনের সিগন্যাল ও রিসেপ্টর চ্যানেল খুলে যাচ্ছে\n";
        let track = SubtitleTrack::parse_srt(raw).unwrap();
        let cfg = ThemeConfig::for_theme(Theme::KurzgesagtVector);
        let mut tr = TextRenderer::new();
        let mut pm = Pixmap::new(540, 960).unwrap();
        pm.fill(Color::from_rgba8(10, 12, 24, 255));
        let before = pm.data().to_vec();

        let wrapped = wrap_lines_to_width(&mut tr, &track.cues[0].lines, 15.6, 540.0 - 100.0);
        assert!(wrapped.len() >= 3, "expected wrapped lines, got {:?}", wrapped);

        draw_subtitles(&mut pm, &mut tr, &track, 1.0, &cfg);

        // Verify all changed pixels stay inside horizontal safe margins and inside bottom safe zone.
        let mut min_x = 540usize;
        let mut max_x = 0usize;
        let mut max_y = 0usize;
        for y in 0..960usize {
            for x in 0..540usize {
                let off = (y * 540 + x) * 4;
                if pm.data()[off..off + 4] != before[off..off + 4] {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }
        assert!(min_x >= 18, "subtitle clipped left margin: {}", min_x);
        assert!(max_x <= 522, "subtitle clipped right margin: {}", max_x);
        assert!(max_y <= 800, "subtitle entered bottom mobile UI area: {}", max_y);
        assert!(max_y >= 690, "subtitle placed too high for Shorts safe zone: {}", max_y);
    }
}
