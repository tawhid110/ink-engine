use crate::ink::ThemeConfig;
use crate::schema::Theme;
use crate::text::{contains_bangla, FontStyle, TextRenderer};
use serde_json::Value;
use std::fs;
use std::path::Path;
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SubtitleStyle {
    #[default]
    Pill,
    BoldOutline,
    Karaoke,
    Minimal,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubtitleStyleConfig {
    pub style: SubtitleStyle,
    pub scale: f32,
    pub anchor_y: Option<f32>,
    pub highlight_color: Option<Color>,
}

impl Default for SubtitleStyleConfig {
    fn default() -> Self {
        Self {
            style: SubtitleStyle::Pill,
            scale: 1.0,
            anchor_y: None,
            highlight_color: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WordTiming {
    pub word: String,
    pub start_s: f32,
    pub end_s: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SubtitleCue {
    pub index: u32,
    pub start_s: f32,
    pub end_s: f32,
    pub lines: Vec<String>,
    pub words: Vec<WordTiming>,
}

#[derive(Debug, Clone, Default)]
pub struct SubtitleTrack {
    pub cues: Vec<SubtitleCue>,
    pub style: SubtitleStyleConfig,
}

/// Parses a `#RRGGBB`, `RRGGBB`, `#RRGGBBAA`, or named highlight color for subtitles.
pub fn parse_subtitle_color(raw: &str) -> Result<Color, String> {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    let named = match lower.as_str() {
        "gold" => Some((255, 209, 102, 255)),
        "yellow" => Some((255, 230, 80, 255)),
        "cyan" => Some((56, 232, 255, 255)),
        "amber" => Some((255, 180, 64, 255)),
        "crimson" => Some((230, 57, 70, 255)),
        "white" => Some((255, 255, 255, 255)),
        "lime" => Some((163, 245, 76, 255)),
        "emerald" => Some((52, 211, 153, 255)),
        "rose" => Some((255, 107, 138, 255)),
        _ => None,
    };
    if let Some((r, g, b, a)) = named {
        return Ok(Color::from_rgba8(r, g, b, a));
    }

    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("Invalid subtitle color '{}'", raw));
    }
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16)
                .map_err(|_| format!("Invalid hex red in '{}'", raw))?;
            let g = u8::from_str_radix(&hex[2..4], 16)
                .map_err(|_| format!("Invalid hex green in '{}'", raw))?;
            let b = u8::from_str_radix(&hex[4..6], 16)
                .map_err(|_| format!("Invalid hex blue in '{}'", raw))?;
            Ok(Color::from_rgba8(r, g, b, 255))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16)
                .map_err(|_| format!("Invalid hex red in '{}'", raw))?;
            let g = u8::from_str_radix(&hex[2..4], 16)
                .map_err(|_| format!("Invalid hex green in '{}'", raw))?;
            let b = u8::from_str_radix(&hex[4..6], 16)
                .map_err(|_| format!("Invalid hex blue in '{}'", raw))?;
            let a = u8::from_str_radix(&hex[6..8], 16)
                .map_err(|_| format!("Invalid hex alpha in '{}'", raw))?;
            Ok(Color::from_rgba8(r, g, b, a))
        }
        _ => Err(format!(
            "Invalid subtitle color '{}' (expected #RRGGBB, #RRGGBBAA, or named color)",
            raw
        )),
    }
}

fn word_pause_weight(word: &str) -> f32 {
    match word.trim().chars().last() {
        Some(',' | ';' | ':' | '—' | '–') => 0.18,
        Some('.' | '!' | '?' | '\u{0964}' | '\u{0965}') => 0.30,
        _ => 0.0,
    }
}

/// Distributes `[start_s, end_s]` across whitespace words weighted by Unicode character count
/// plus a punctuation pause bonus (`,`/`;`/`:` = `+0.18s` equiv, `.`/`!`/`?`/`।` = `+0.30s`).
/// Adjacent words touch strictly with zero gaps and total duration sums to `end_s - start_s`.
pub fn compute_auto_word_timings(lines: &[String], start_s: f32, end_s: f32) -> Vec<WordTiming> {
    let cue_dur = end_s - start_s;
    if !cue_dur.is_finite() || cue_dur <= 0.0 {
        return Vec::new();
    }
    let words: Vec<&str> = lines
        .iter()
        .flat_map(|l| l.split_whitespace())
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return Vec::new();
    }

    let char_counts: Vec<f32> = words.iter().map(|w| w.chars().count().max(1) as f32).collect();
    let total_chars: f32 = char_counts.iter().sum::<f32>().max(1.0);
    let raw_pauses: Vec<f32> = words.iter().map(|w| word_pause_weight(w)).collect();
    let raw_pause_total: f32 = raw_pauses.iter().sum();
    let max_pause_total = cue_dur * 0.45;
    let pause_scale = if raw_pause_total > max_pause_total && raw_pause_total > 0.0 {
        max_pause_total / raw_pause_total
    } else {
        1.0
    };
    let scaled_pause_total = raw_pause_total * pause_scale;
    let speech_dur = (cue_dur - scaled_pause_total).max(0.0);

    let mut out = Vec::with_capacity(words.len());
    let mut cursor = start_s;
    let last_idx = words.len() - 1;
    for (i, w) in words.iter().enumerate() {
        let end = if i == last_idx {
            end_s
        } else {
            let dur = speech_dur * (char_counts[i] / total_chars) + raw_pauses[i] * pause_scale;
            (cursor + dur).min(end_s)
        };
        out.push(WordTiming {
            word: (*w).to_string(),
            start_s: cursor,
            end_s: end.max(cursor),
        });
        cursor = end.max(cursor);
    }
    out
}

fn parse_word_object(obj: &serde_json::Map<String, Value>) -> Result<Option<WordTiming>, String> {
    let word = obj
        .get("word")
        .or_else(|| obj.get("text"))
        .and_then(Value::as_str)
        .ok_or_else(|| "Whisper word entry missing string 'word'/'text' field".to_string())?
        .trim()
        .to_string();
    if word.is_empty() {
        return Ok(None);
    }
    let start_s = obj
        .get("start")
        .or_else(|| obj.get("start_s"))
        .and_then(Value::as_f64)
        .ok_or_else(|| format!("Whisper word '{}' missing numeric 'start' field", word))?
        as f32;
    let end_s = obj
        .get("end")
        .or_else(|| obj.get("end_s"))
        .and_then(Value::as_f64)
        .ok_or_else(|| format!("Whisper word '{}' missing numeric 'end' field", word))?
        as f32;
    if !start_s.is_finite() || !end_s.is_finite() {
        return Err(format!("Whisper word '{}' has non-finite timestamps", word));
    }
    if end_s < start_s {
        return Err(format!(
            "Whisper word '{}' has end ({:.3}s) < start ({:.3}s)",
            word, end_s, start_s
        ));
    }
    Ok(Some(WordTiming {
        word,
        start_s,
        end_s,
    }))
}

/// Parses Whisper / faster-whisper word-level JSON in either nested
/// `{ "segments": [{ "words": [{ "word", "start", "end" }] }] }` or flat
/// `[{ "word", "start", "end" }]` format.
pub fn parse_whisper_words_json(raw: &str) -> Result<Vec<WordTiming>, String> {
    let cleaned = raw.trim_start_matches('\u{FEFF}');
    let val: Value = serde_json::from_str(cleaned)
        .map_err(|e| format!("Failed to parse Whisper words JSON: {}", e))?;

    let mut words = Vec::new();
    match val {
        Value::Array(items) => {
            for item in items {
                let obj = item
                    .as_object()
                    .ok_or_else(|| "Expected object entries in flat Whisper words array".to_string())?;
                if let Some(wt) = parse_word_object(obj)? {
                    words.push(wt);
                }
            }
        }
        Value::Object(map) => {
            if let Some(segments) = map.get("segments").and_then(Value::as_array) {
                for seg in segments {
                    if let Some(seg_words) = seg.get("words").and_then(Value::as_array) {
                        for item in seg_words {
                            let obj = item.as_object().ok_or_else(|| {
                                "Expected object entries in Whisper segment 'words' array"
                                    .to_string()
                            })?;
                            if let Some(wt) = parse_word_object(obj)? {
                                words.push(wt);
                            }
                        }
                    }
                }
            } else if let Some(top_words) = map.get("words").and_then(Value::as_array) {
                for item in top_words {
                    let obj = item.as_object().ok_or_else(|| {
                        "Expected object entries in Whisper 'words' array".to_string()
                    })?;
                    if let Some(wt) = parse_word_object(obj)? {
                        words.push(wt);
                    }
                }
            } else {
                return Err(
                    "Unsupported Whisper JSON format (expected 'segments[].words[]', 'words[]', or flat array)"
                        .to_string(),
                );
            }
        }
        _ => {
            return Err("Unsupported Whisper JSON root value (expected array or object)".to_string());
        }
    }

    words.sort_by(|a, b| {
        a.start_s
            .total_cmp(&b.start_s)
            .then(a.end_s.total_cmp(&b.end_s))
    });
    Ok(words)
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

    pub fn with_style(mut self, style: SubtitleStyleConfig) -> Self {
        self.style = style;
        self
    }

    pub fn apply_whisper_words_file(&mut self, path: &Path) -> Result<(), String> {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read Whisper words JSON '{}': {}", path.display(), e))?;
        let words = parse_whisper_words_json(&raw)?;
        self.apply_whisper_words(&words);
        Ok(())
    }

    pub fn apply_whisper_words(&mut self, whisper_words: &[WordTiming]) {
        for cue in &mut self.cues {
            let mut matched: Vec<WordTiming> = whisper_words
                .iter()
                .filter(|w| {
                    let mid = 0.5 * (w.start_s + w.end_s);
                    mid >= cue.start_s - 0.05 && mid <= cue.end_s + 0.05
                })
                .map(|w| {
                    let st = w.start_s.clamp(cue.start_s, cue.end_s);
                    let en = w.end_s.clamp(st, cue.end_s);
                    WordTiming {
                        word: w.word.clone(),
                        start_s: st,
                        end_s: en,
                    }
                })
                .collect();

            if matched.is_empty() {
                continue;
            }
            matched.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
            // Bridge tiny inter-word silence gaps so karaoke never flickers off mid-phrase.
            for i in 0..matched.len().saturating_sub(1) {
                let next_start = matched[i + 1].start_s;
                if next_start > matched[i].end_s && next_start - matched[i].end_s <= 0.25 {
                    matched[i].end_s = next_start;
                }
            }
            cue.words = matched;
        }
    }

    pub fn parse_srt(raw: &str) -> Result<Self, String> {
        let cleaned = raw
            .trim_start_matches('\u{FEFF}')
            .replace("\r\n", "\n")
            .replace('\r', "\n");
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

            let words = compute_auto_word_timings(&text_lines, start_s, end_s);
            cues.push(SubtitleCue {
                index,
                start_s,
                end_s,
                lines: text_lines,
                words,
            });
            auto_idx = index.saturating_add(1);
        }

        cues.sort_by(|a, b| a.start_s.total_cmp(&b.start_s).then(a.index.cmp(&b.index)));
        Ok(Self {
            cues,
            style: SubtitleStyleConfig::default(),
        })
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
        Theme::MangaBw => (
            Color::from_rgba8(247, 244, 236, 248),
            Color::from_rgba8(10, 10, 13, 255),
            Color::from_rgba8(230, 57, 70, 255),
            Color::from_rgba8(10, 10, 13, 255),
            Color::from_rgba8(10, 10, 13, 180),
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
    if out.len() == 2 {
        let all_words: Vec<&str> = line.split_whitespace().collect();
        let mut best_k: Option<usize> = None;
        let mut best_diff = f32::MAX;
        for k in 1..all_words.len() {
            let left = all_words[..k].join(" ");
            let right = all_words[k..].join(" ");
            let lw = tr.measure_text(FontStyle::Bold, &left, font_px).0;
            let rw = tr.measure_text(FontStyle::Bold, &right, font_px).0;
            if lw <= max_w && rw <= max_w {
                let diff = (lw - rw).abs();
                if diff < best_diff {
                    best_diff = diff;
                    best_k = Some(k);
                }
            }
        }
        if let Some(k) = best_k {
            return vec![all_words[..k].join(" "), all_words[k..].join(" ")];
        }
    }
    out
}

#[cfg(test)]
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
    // Keep compact (cap at 4 lines; font_px shrinks afterward if still over max_w).
    if wrapped.len() > 4 {
        let tail = wrapped.split_off(3).join(" ");
        wrapped.push(tail);
    }
    wrapped
}

fn map_words_to_line_tokens(line_words: &[&str], timings: &[WordTiming]) -> Vec<WordTiming> {
    if line_words.is_empty() || timings.is_empty() {
        return Vec::new();
    }
    if line_words.len() == timings.len() {
        return line_words
            .iter()
            .zip(timings.iter())
            .map(|(w, tm)| WordTiming {
                word: (*w).to_string(),
                start_s: tm.start_s,
                end_s: tm.end_s,
            })
            .collect();
    }
    let span_start = timings.first().unwrap().start_s;
    let span_end = timings.last().unwrap().end_s;
    let lines = vec![line_words.join(" ")];
    compute_auto_word_timings(&lines, span_start, span_end)
}

fn build_karaoke_line_tokens(cue: &SubtitleCue) -> Vec<Vec<WordTiming>> {
    let is_bilingual_pair = cue.lines.len() == 2
        && (contains_bangla(&cue.lines[0]) != contains_bangla(&cue.lines[1]));

    if is_bilingual_pair {
        let auto_all = compute_auto_word_timings(&cue.lines, cue.start_s, cue.end_s);
        let is_auto = cue.words.len() == auto_all.len()
            && cue
                .words
                .iter()
                .zip(auto_all.iter())
                .all(|(a, b)| (a.start_s - b.start_s).abs() < 1e-3 && (a.end_s - b.end_s).abs() < 1e-3);
        if is_auto || cue.words.is_empty() {
            return cue
                .lines
                .iter()
                .map(|l| compute_auto_word_timings(std::slice::from_ref(l), cue.start_s, cue.end_s))
                .collect();
        }
        let words_have_bn = cue.words.iter().any(|w| contains_bangla(&w.word));
        let line0_is_bn = contains_bangla(&cue.lines[0]);
        return cue
            .lines
            .iter()
            .map(|l| {
                let l_words: Vec<&str> = l.split_whitespace().collect();
                let matches_script = contains_bangla(l) == words_have_bn
                    || (!words_have_bn && !line0_is_bn && l == &cue.lines[0]);
                if matches_script {
                    map_words_to_line_tokens(&l_words, &cue.words)
                } else {
                    compute_auto_word_timings(std::slice::from_ref(l), cue.start_s, cue.end_s)
                }
            })
            .collect();
    }

    let line_word_lists: Vec<Vec<&str>> = cue
        .lines
        .iter()
        .map(|l| l.split_whitespace().collect())
        .collect();
    let total_line_words: usize = line_word_lists.iter().map(Vec::len).sum();
    if total_line_words == 0 {
        return Vec::new();
    }
    if cue.words.is_empty() {
        let auto = compute_auto_word_timings(&cue.lines, cue.start_s, cue.end_s);
        let mut cursor = 0usize;
        return line_word_lists
            .iter()
            .map(|lw| {
                let slice = auto[cursor..cursor + lw.len()].to_vec();
                cursor += lw.len();
                slice
            })
            .collect();
    }

    if cue.words.len() == total_line_words {
        let mut cursor = 0usize;
        return line_word_lists
            .iter()
            .map(|lw| {
                let mut out = Vec::with_capacity(lw.len());
                for w in lw {
                    let tm = &cue.words[cursor];
                    out.push(WordTiming {
                        word: (*w).to_string(),
                        start_s: tm.start_s,
                        end_s: tm.end_s,
                    });
                    cursor += 1;
                }
                out
            })
            .collect();
    }

    // Proportional mapping preserves Whisper cadence even if punctuation tokenization differs.
    let mut cursor = 0usize;
    let total_timings = cue.words.len();
    let span_start = cue.words.first().unwrap().start_s;
    let span_end = cue.words.last().unwrap().end_s;
    line_word_lists
        .iter()
        .map(|lw| {
            if lw.is_empty() {
                return Vec::new();
            }
            let start_idx = (cursor * total_timings) / total_line_words;
            cursor += lw.len();
            let end_idx = ((cursor * total_timings) / total_line_words)
                .max(start_idx + 1)
                .min(total_timings);
            let sub = &cue.words[start_idx.min(total_timings - 1)..end_idx];
            if sub.is_empty() {
                compute_auto_word_timings(&[lw.join(" ")], span_start, span_end)
            } else {
                map_words_to_line_tokens(lw, sub)
            }
        })
        .collect()
}

fn karaoke_space_w(tr: &mut TextRenderer, font_px: f32) -> f32 {
    let base = tr.measure_text(FontStyle::Bold, " ", font_px).0;
    let stroke_w = (font_px * 0.14).clamp(2.2, 14.0);
    (base + stroke_w * 1.15).max(base * 1.55)
}

fn wrap_karaoke_tokens(
    tr: &mut TextRenderer,
    line_tokens: &[Vec<WordTiming>],
    font_px: f32,
    max_w: f32,
) -> Vec<Vec<WordTiming>> {
    let mut rows: Vec<Vec<WordTiming>> = Vec::new();
    for (line_idx, tokens) in line_tokens.iter().enumerate() {
        if tokens.is_empty() {
            continue;
        }
        let line_px = if line_idx == 0 {
            font_px
        } else {
            font_px * 0.94
        };
        let space_w = karaoke_space_w(tr, line_px);
        let widths: Vec<f32> = tokens
            .iter()
            .map(|tok| tr.measure_text(FontStyle::Bold, &tok.word, line_px).0)
            .collect();
        let mut line_rows: Vec<Vec<WordTiming>> = Vec::new();
        let mut cur: Vec<WordTiming> = Vec::new();
        let mut cur_w = 0.0f32;
        for (tok, &tw) in tokens.iter().zip(widths.iter()) {
            let cand_w = if cur.is_empty() {
                tw
            } else {
                cur_w + space_w + tw
            };
            if !cur.is_empty() && cand_w > max_w {
                line_rows.push(cur);
                cur = vec![tok.clone()];
                cur_w = tw;
            } else {
                cur.push(tok.clone());
                cur_w = cand_w;
            }
        }
        if !cur.is_empty() {
            line_rows.push(cur);
        }
        if line_rows.len() == 2 && tokens.len() >= 2 {
            let mut prefix = vec![0.0f32; tokens.len() + 1];
            for (i, &w) in widths.iter().enumerate() {
                prefix[i + 1] = prefix[i] + w;
            }
            let total_w = prefix[tokens.len()];
            let mut best_k: Option<usize> = None;
            let mut best_diff = f32::MAX;
            for k in 1..tokens.len() {
                let lw = prefix[k] + space_w * (k - 1) as f32;
                let rw = (total_w - prefix[k]) + space_w * (tokens.len() - k - 1) as f32;
                if lw <= max_w && rw <= max_w {
                    let diff = (lw - rw).abs();
                    if diff < best_diff {
                        best_diff = diff;
                        best_k = Some(k);
                    }
                }
            }
            if let Some(k) = best_k {
                rows.push(tokens[..k].to_vec());
                rows.push(tokens[k..].to_vec());
                continue;
            }
        }
        rows.extend(line_rows);
    }
    if rows.len() > 4 {
        let mut tail = Vec::new();
        for extra in rows.split_off(3) {
            tail.extend(extra);
        }
        rows.push(tail);
    }
    rows
}

fn measure_karaoke_row_width(tr: &mut TextRenderer, row: &[WordTiming], font_px: f32) -> f32 {
    if row.is_empty() {
        return 0.0;
    }
    let space_w = karaoke_space_w(tr, font_px);
    let words_w: f32 = row
        .iter()
        .map(|tok| tr.measure_text(FontStyle::Bold, &tok.word, font_px).0)
        .sum();
    words_w + space_w * row.len().saturating_sub(1) as f32
}

/// Renders the active `.srt` cue using the configured subtitle style (`pill`, `bold_outline`,
/// `karaoke`, or `minimal`), responsive portrait `9:16` Shorts sizing, safe margins, and
/// Bangla + English shaping via `rustybuzz`.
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
    let srt_scale = track.style.scale.clamp(0.4, 3.0);
    let style = track.style.style;

    let mut base_px = if out_h > out_w {
        if cue.lines.len() >= 2 {
            46.0 * s
        } else {
            52.0 * s
        }
    } else if cue.lines.len() >= 2 {
        36.0 * s
    } else {
        40.0 * s
    } * srt_scale;

    if style == SubtitleStyle::Minimal {
        base_px *= 0.88;
    }
    let has_bn = cue.lines.iter().any(|l| contains_bangla(l));
    let mut font_px = if has_bn { base_px * 1.04 } else { base_px };

    let safe_margin_x = 55.0 * s;
    let max_pill_w = (out_w - safe_margin_x * 2.0).max(out_w * 0.72);
    let pad_x = if style == SubtitleStyle::Pill {
        28.0 * s
    } else {
        22.0 * s
    };
    let est_stroke = (font_px * 0.14).clamp(2.5 * s.max(0.5), 14.0 * s.max(0.5));
    let max_text_w = match style {
        SubtitleStyle::Pill => (max_pill_w - pad_x * 2.0).max(160.0 * s),
        SubtitleStyle::BoldOutline => (max_pill_w - est_stroke * 2.4).max(160.0 * s),
        SubtitleStyle::Karaoke => ((max_pill_w - est_stroke * 2.6) * 0.94).max(160.0 * s),
        SubtitleStyle::Minimal => (max_pill_w - pad_x * 2.0).max(160.0 * s),
    };

    let bottom_y = if let Some(y_norm) = track.style.anchor_y {
        out_h * y_norm.clamp(0.10, 0.98)
    } else if out_h > out_w {
        // Portrait 9:16 Shorts / Reels safe zone (safely above ~345 px mobile UI overlay).
        out_h * 0.82
    } else {
        out_h * (1022.0 / 1080.0)
    };
    let cx = out_w * 0.5;
    let (pill_fill, pill_border, top_accent, text_col, shadow_col) = subtitle_palette(cfg);

    if style == SubtitleStyle::Karaoke {
        let line_tokens = build_karaoke_line_tokens(cue);
        let rows = wrap_karaoke_tokens(text, &line_tokens, font_px, max_text_w);
        if rows.is_empty() {
            return;
        }
        let widest = rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let lpx = if i == 0 { font_px } else { font_px * 0.94 };
                measure_karaoke_row_width(text, r, lpx)
            })
            .fold(0.0f32, f32::max);
        if widest > max_text_w && widest > 1.0 {
            font_px = (font_px * (max_text_w / widest)).max(12.0 * s);
        }

        let line_gap = if rows.len() >= 2 {
            font_px * 1.38
        } else {
            font_px * 1.24
        };
        let content_h = line_gap * rows.len() as f32;
        let top_y = (bottom_y - content_h - 8.0 * s).max(8.0 * s);
        let first_cy = top_y + line_gap * 0.5;

        let highlight_col = track
            .style
            .highlight_color
            .unwrap_or_else(|| Color::from_rgba8(255, 209, 102, 255));
        let inactive_fill = if cfg.theme == Theme::Engraving {
            Color::from_rgba8(255, 253, 245, 242)
        } else {
            Color::from_rgba8(245, 248, 255, 238)
        };
        let outline_col = if cfg.theme == Theme::Engraving {
            Color::from_rgba8(20, 16, 14, 255)
        } else {
            Color::from_rgba8(10, 13, 24, 255)
        };
        let k_shadow = Color::from_rgba8(0, 0, 0, 175);

        for (row_idx, row) in rows.iter().enumerate() {
            let cy = first_cy + row_idx as f32 * line_gap;
            let line_px = if row_idx == 0 {
                font_px
            } else {
                font_px * 0.94
            };
            let stroke_w = (line_px * 0.14).clamp(2.2 * s.max(0.5), 14.0 * s.max(0.5));
            let space_w = karaoke_space_w(text, line_px);
            let widths: Vec<f32> = row
                .iter()
                .map(|tok| text.measure_text(FontStyle::Bold, &tok.word, line_px).0)
                .collect();
            let row_w =
                widths.iter().sum::<f32>() + space_w * row.len().saturating_sub(1) as f32;
            let mut x_cursor = cx - row_w * 0.5;
            let baseline_y = cy + TextRenderer::measure_baseline_offset(line_px);
            let mut layout = Vec::with_capacity(row.len());
            for (tok, &tw) in row.iter().zip(widths.iter()) {
                let is_active = t >= tok.start_s && t < tok.end_s;
                layout.push((x_cursor, tw, tok, is_active));
                x_cursor += tw + space_w;
            }

            // Pass 1: inactive words first so popped active word always sits crisply on top.
            for &(tx, _tw, tok, is_active) in &layout {
                if !is_active {
                    text.draw_text_stroked(
                        pixmap,
                        FontStyle::Bold,
                        &tok.word,
                        tx,
                        baseline_y,
                        line_px,
                        inactive_fill,
                        outline_col,
                        stroke_w,
                        Some(k_shadow),
                        (stroke_w * 0.35, stroke_w * 0.50),
                        None,
                    );
                }
            }

            // Pass 2: active word(s) with smooth 1.0 -> 1.12 pop over first 0.09s.
            for &(tx, tw, tok, is_active) in &layout {
                if is_active {
                    let p = ((t - tok.start_s) / 0.09).clamp(0.0, 1.0);
                    let pop = 1.0 + 0.12 * (1.0 - (1.0 - p).powi(3));
                    let active_px = line_px * pop;
                    let active_stroke =
                        (active_px * 0.14).clamp(2.4 * s.max(0.5), 15.0 * s.max(0.5));
                    text.draw_text_stroked_centered(
                        pixmap,
                        FontStyle::Bold,
                        &tok.word,
                        tx + tw * 0.5,
                        cy,
                        active_px,
                        highlight_col,
                        outline_col,
                        active_stroke,
                        Some(k_shadow),
                        (active_stroke * 0.38, active_stroke * 0.52),
                    );
                }
            }
        }
        return;
    }

    let mut wrapped_lines = Vec::new();
    for (i, l) in cue.lines.iter().enumerate() {
        let lpx = if i == 0 { font_px } else { font_px * 0.94 };
        wrapped_lines.extend(wrap_single_line(text, l, lpx, max_text_w));
    }
    if wrapped_lines.len() > 4 {
        let tail = wrapped_lines.split_off(3).join(" ");
        wrapped_lines.push(tail);
    }
    let measure_max = |tr: &mut TextRenderer, px: f32| -> f32 {
        wrapped_lines
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let lpx = if i == 0 { px } else { px * 0.94 };
                tr.measure_text(FontStyle::Bold, l, lpx).0
            })
            .fold(0.0f32, f32::max)
    };

    let mut widest = measure_max(text, font_px);
    if widest > max_text_w && widest > 1.0 {
        font_px = (font_px * (max_text_w / widest)).max(12.0 * s);
        widest = measure_max(text, font_px);
    }

    let pad_y = match style {
        SubtitleStyle::Pill => 14.0 * s,
        SubtitleStyle::Minimal => 10.0 * s,
        SubtitleStyle::BoldOutline | SubtitleStyle::Karaoke => 6.0 * s,
    };
    let line_gap = if wrapped_lines.len() >= 2 {
        font_px * 1.32
    } else {
        font_px * 1.18
    };
    let content_h = line_gap * wrapped_lines.len() as f32;

    match style {
        SubtitleStyle::BoldOutline => {
            let stroke_w = (font_px * 0.14).clamp(2.5 * s.max(0.5), 14.0 * s.max(0.5));
            let top_y = (bottom_y - content_h - pad_y * 2.0).max(8.0 * s);
            let first_cy = top_y + pad_y + line_gap * 0.5;
            let fill_col = if cfg.theme == Theme::Engraving {
                Color::from_rgba8(255, 253, 245, 255)
            } else {
                Color::from_rgba8(255, 255, 255, 255)
            };
            let stroke_col = if cfg.theme == Theme::Engraving {
                Color::from_rgba8(20, 16, 14, 255)
            } else {
                Color::from_rgba8(10, 13, 24, 255)
            };
            let drop_shadow = Color::from_rgba8(0, 0, 0, 175);

            for (idx, line) in wrapped_lines.iter().enumerate() {
                let cy = first_cy + idx as f32 * line_gap;
                let line_px = if idx == 0 {
                    font_px
                } else {
                    font_px * 0.94
                };
                let line_stroke = (line_px * 0.14).clamp(2.5 * s.max(0.5), stroke_w);
                text.draw_text_stroked_centered(
                    pixmap,
                    FontStyle::Bold,
                    line,
                    cx,
                    cy,
                    line_px,
                    fill_col,
                    stroke_col,
                    line_stroke,
                    Some(drop_shadow),
                    (line_stroke * 0.40, line_stroke * 0.55),
                );
            }
        }
        SubtitleStyle::Minimal => {
            let scrim_w = (widest + pad_x * 2.0).clamp(180.0 * s.min(1.0), max_pill_w);
            let scrim_h = (content_h + pad_y * 2.0).max(40.0 * s);
            let scrim_x = (out_w - scrim_w) * 0.5;
            let scrim_y = (bottom_y - scrim_h).max(8.0 * s);
            let radius = (10.0 * s).min(scrim_h * 0.35);
            let scrim_col = if cfg.theme == Theme::Engraving {
                Color::from_rgba8(248, 243, 232, 130)
            } else {
                Color::from_rgba8(8, 10, 18, 92)
            };
            if let Some(bg_path) = rounded_rect_path(scrim_x, scrim_y, scrim_w, scrim_h, radius) {
                let mut p = Paint::default();
                p.anti_alias = true;
                p.set_color(scrim_col);
                pixmap.fill_path(&bg_path, &p, FillRule::Winding, Transform::identity(), None);
            }

            let min_shadow = if cfg.theme == Theme::Engraving {
                Color::from_rgba8(255, 255, 255, 110)
            } else {
                Color::from_rgba8(0, 0, 0, 170)
            };
            let first_cy = scrim_y + pad_y + line_gap * 0.5;
            for (idx, line) in wrapped_lines.iter().enumerate() {
                let cy = first_cy + idx as f32 * line_gap;
                let line_px = if idx == 0 {
                    font_px
                } else {
                    font_px * 0.94
                };
                let line_col = if idx == 0 {
                    text_col
                } else {
                    Color::from_rgba(text_col.red(), text_col.green(), text_col.blue(), 0.90)
                        .unwrap_or(text_col)
                };
                text.draw_text_stroked_centered(
                    pixmap,
                    FontStyle::Bold,
                    line,
                    cx,
                    cy,
                    line_px,
                    line_col,
                    Color::TRANSPARENT,
                    0.0,
                    Some(min_shadow),
                    (0.0, 2.0 * s.max(0.5)),
                );
            }
        }
        SubtitleStyle::Pill => {
            let pill_w = (widest + pad_x * 2.0).clamp(240.0 * s.min(1.0), max_pill_w);
            let pill_h = (content_h + pad_y * 2.0).max(52.0 * s);
            let pill_x = (out_w - pill_w) * 0.5;
            let pill_y = (bottom_y - pill_h).max(8.0 * s);
            let radius = (14.0 * s).min(pill_h * 0.38);

            // Subtle drop shadow
            if let Some(sh_path) =
                rounded_rect_path(pill_x + 3.0 * s, pill_y + 5.0 * s, pill_w, pill_h, radius)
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
            let first_cy = pill_y + pad_y + line_gap * 0.5;
            for (idx, line) in wrapped_lines.iter().enumerate() {
                let cy = first_cy + idx as f32 * line_gap;
                let line_px = if idx == 0 {
                    font_px
                } else {
                    font_px * 0.94
                };
                let line_col = if idx == 0 {
                    text_col
                } else {
                    Color::from_rgba(text_col.red(), text_col.green(), text_col.blue(), 0.90)
                        .unwrap_or(text_col)
                };
                text.draw_text_centered(pixmap, FontStyle::Bold, line, cx, cy, line_px, line_col);
            }
        }
        SubtitleStyle::Karaoke => unreachable!("handled above"),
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
        assert_eq!(
            track.cues[0].lines[0],
            "রোগ প্রতিরোধ ব্যবস্থা — ইমিউন রেসপন্স"
        );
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
        assert!(
            max_y >= 690,
            "subtitle placed too high for Shorts safe zone: {}",
            max_y
        );
    }

    #[test]
    fn subtitle_color_parser_hex_and_named() {
        assert_eq!(
            parse_subtitle_color("#FFD166").unwrap(),
            Color::from_rgba8(255, 209, 102, 255)
        );
        assert_eq!(
            parse_subtitle_color("38E8FF").unwrap(),
            Color::from_rgba8(56, 232, 255, 255)
        );
        assert_eq!(
            parse_subtitle_color("#11223380").unwrap(),
            Color::from_rgba8(0x11, 0x22, 0x33, 0x80)
        );
        assert_eq!(
            parse_subtitle_color("gold").unwrap(),
            Color::from_rgba8(255, 209, 102, 255)
        );
        assert_eq!(
            parse_subtitle_color("CYAN").unwrap(),
            Color::from_rgba8(56, 232, 255, 255)
        );
        assert!(parse_subtitle_color("#ZZZZZZ").is_err());
        assert!(parse_subtitle_color("#1234").is_err());
    }

    #[test]
    fn auto_word_timing_punctuation_weights_sum_strictly() {
        let lines = vec!["Hello, world. Test alpha।".to_string()];
        let start_s = 1.25f32;
        let end_s = 4.25f32;
        let words = compute_auto_word_timings(&lines, start_s, end_s);
        assert_eq!(words.len(), 4);
        assert!((words[0].start_s - start_s).abs() < 1e-5);
        assert!((words.last().unwrap().end_s - end_s).abs() < 1e-5);

        let total: f32 = words.iter().map(|w| w.end_s - w.start_s).sum();
        assert!((total - (end_s - start_s)).abs() < 1e-4);

        for pair in words.windows(2) {
            assert_eq!(
                pair[0].end_s, pair[1].start_s,
                "expected zero gap between '{}' and '{}'",
                pair[0].word, pair[1].word
            );
        }

        // Equal 6-char words: "world." (period bonus) > "Hello," (comma bonus) > plain 4-char "Test".
        let dur_comma = words[0].end_s - words[0].start_s;
        let dur_period = words[1].end_s - words[1].start_s;
        let dur_plain = words[2].end_s - words[2].start_s;
        assert!(
            dur_period > dur_comma,
            "period {} should exceed comma {}",
            dur_period,
            dur_comma
        );
        assert!(
            dur_comma > dur_plain,
            "comma {} should exceed plain {}",
            dur_comma,
            dur_plain
        );
    }

    #[test]
    fn parse_whisper_words_json_nested_and_flat() {
        let nested = r#"{
            "segments": [
                { "words": [ { "word": " Hello ", "start": 0.1, "end": 0.45 }, { "word": "world!", "start": 0.5, "end": 0.9 } ] },
                { "words": [ { "word": "Bangla", "start": 1.0, "end": 1.4 } ] }
            ]
        }"#;
        let nw = parse_whisper_words_json(nested).expect("nested whisper format");
        assert_eq!(nw.len(), 3);
        assert_eq!(nw[0].word, "Hello");
        assert!((nw[2].end_s - 1.4).abs() < 1e-5);

        let flat = r#"[
            { "word": "One", "start": 0.0, "end": 0.3 },
            { "word": "Two", "start": 0.32, "end": 0.7 }
        ]"#;
        let fw = parse_whisper_words_json(flat).expect("flat whisper format");
        assert_eq!(fw.len(), 2);
        assert_eq!(fw[1].word, "Two");

        assert!(parse_whisper_words_json("{}").is_err());
        assert!(parse_whisper_words_json("not json").is_err());
        assert!(parse_whisper_words_json(r#"[{"word":"bad","start":1.0,"end":0.5}]"#).is_err());
    }

    #[test]
    fn shorts_wrapping_bounds_at_scale_1_4() {
        let raw = "1\n00:00:00,000 --> 00:00:03,000\nAction potential leaps across myelinated axon nodes\nনিউরনের অ্যাক্সন জুড়ে বৈদ্যুতিক সিগন্যাল লাফিয়ে চলে\n";
        let cfg = ThemeConfig::for_theme(Theme::KurzgesagtVector);
        let mut tr = TextRenderer::new();

        for style in [
            SubtitleStyle::Pill,
            SubtitleStyle::BoldOutline,
            SubtitleStyle::Karaoke,
            SubtitleStyle::Minimal,
        ] {
            let track = SubtitleTrack::parse_srt(raw).unwrap().with_style(SubtitleStyleConfig {
                style,
                scale: 1.4,
                anchor_y: None,
                highlight_color: None,
            });
            let mut pm = Pixmap::new(1080, 1920).unwrap();
            let bg = Color::from_rgba8(12, 16, 30, 255);
            pm.fill(bg);
            let before = pm.data().to_vec();

            draw_subtitles(&mut pm, &mut tr, &track, 0.8, &cfg);

            let mut min_x = 1080usize;
            let mut max_x = 0usize;
            let mut max_y = 0usize;
            let mut changed = 0usize;
            for y in 0..1920usize {
                for x in 0..1080usize {
                    let off = (y * 1080 + x) * 4;
                    if pm.data()[off..off + 4] != before[off..off + 4] {
                        min_x = min_x.min(x);
                        max_x = max_x.max(x);
                        max_y = max_y.max(y);
                        changed += 1;
                    }
                }
            }
            assert!(changed > 4000, "style {:?} drew too few pixels: {}", style, changed);
            assert!(
                min_x >= 30,
                "style {:?} clipped left margin at scale 1.4: {}",
                style,
                min_x
            );
            assert!(
                max_x <= 1050,
                "style {:?} clipped right margin at scale 1.4: {}",
                style,
                max_x
            );
            assert!(
                max_y <= 1605,
                "style {:?} entered bottom Shorts UI zone at scale 1.4: {}",
                style,
                max_y
            );
        }
    }

    #[test]
    fn bilingual_mixed_line_width_measurement_and_styles() {
        let raw = "1\n00:00:00,000 --> 00:00:02,000\nNeural সিগন্যাল চালু — Ion Channel Open\n";
        let mut tr = TextRenderer::new();
        let (w, h) = tr.measure_text(
            FontStyle::Bold,
            "Neural সিগন্যাল চালু — Ion Channel Open",
            44.0,
        );
        assert!(w > 250.0 && h >= 44.0, "unexpected bilingual measure: ({}, {})", w, h);

        for theme in [
            Theme::KurzgesagtVector,
            Theme::Blueprint,
            Theme::TintedEngraving,
            Theme::Engraving,
        ] {
            let cfg = ThemeConfig::for_theme(theme);
            for style in [
                SubtitleStyle::Pill,
                SubtitleStyle::BoldOutline,
                SubtitleStyle::Karaoke,
                SubtitleStyle::Minimal,
            ] {
                let track = SubtitleTrack::parse_srt(raw).unwrap().with_style(SubtitleStyleConfig {
                    style,
                    scale: 1.0,
                    anchor_y: None,
                    highlight_color: None,
                });
                let mut pm = Pixmap::new(960, 540).unwrap();
                pm.fill(cfg.bg);
                let before = pm.data().to_vec();
                draw_subtitles(&mut pm, &mut tr, &track, 0.5, &cfg);
                let changed = pm
                    .data()
                    .chunks_exact(4)
                    .zip(before.chunks_exact(4))
                    .filter(|(a, b)| a != b)
                    .count();
                assert!(
                    changed > 1500,
                    "theme {:?} style {:?} rendered too few pixels: {}",
                    theme,
                    style,
                    changed
                );
            }
        }
    }

    #[test]
    fn karaoke_progresses_word_by_word_without_flicker() {
        let raw = "1\n00:00:00,000 --> 00:00:02,000\nOne Two Three Four\n";
        let track = SubtitleTrack::parse_srt(raw).unwrap().with_style(SubtitleStyleConfig {
            style: SubtitleStyle::Karaoke,
            scale: 1.0,
            anchor_y: None,
            highlight_color: Some(Color::from_rgba8(255, 209, 102, 255)),
        });
        let cue = &track.cues[0];
        let mut prev_active: Option<usize> = None;
        for step in 0..10 {
            let t = 0.05 + step as f32 * 0.20;
            let active = cue
                .words
                .iter()
                .position(|w| t >= w.start_s && t < w.end_s)
                .expect("karaoke must have an active word with zero dropout");
            if let Some(prev) = prev_active {
                assert!(
                    active >= prev,
                    "karaoke active index regressed from {} to {} at t={}",
                    prev,
                    active,
                    t
                );
            }
            prev_active = Some(active);
        }

        // Verify rendered frames differ across active word transitions (highlight moves).
        let cfg = ThemeConfig::for_theme(Theme::KurzgesagtVector);
        let mut tr = TextRenderer::new();
        let mut f0 = Pixmap::new(960, 540).unwrap();
        let mut f1 = Pixmap::new(960, 540).unwrap();
        f0.fill(cfg.bg);
        f1.fill(cfg.bg);
        draw_subtitles(&mut f0, &mut tr, &track, 0.15, &cfg);
        draw_subtitles(&mut f1, &mut tr, &track, 1.65, &cfg);
        assert_ne!(
            f0.data(),
            f1.data(),
            "expected karaoke highlight to move between words"
        );
    }

    #[test]
    fn balanced_two_line_wrap_avoids_single_word_orphan() {
        let mut tr = TextRenderer::new();
        let line = "যেকোনো PNG আর্ট ও কণা — জীববিজ্ঞান ছাড়াই!";
        let font_px = 46.0;
        let full_w = tr.measure_text(FontStyle::Bold, line, font_px).0;
        let max_w = full_w * 0.88;
        let wrapped = wrap_single_line(&mut tr, line, font_px, max_w);
        assert_eq!(wrapped.len(), 2, "expected 2 lines, got {:?}", wrapped);
        let l1_words = wrapped[0].split_whitespace().count();
        let l2_words = wrapped[1].split_whitespace().count();
        assert!(
            l1_words >= 2 && l2_words >= 2,
            "expected balanced wrap without 1-word orphan, got {:?}",
            wrapped
        );
    }
}
