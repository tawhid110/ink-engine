use ink_engine_core::dsl;
use ink_engine_core::physics::TimelineClock;
use ink_engine_core::render::{render_frame_into_with_subtitles, RenderContext};
use ink_engine_core::schema::{Scene, Theme};
use ink_engine_core::subtitles::{SubtitleStyleConfig, SubtitleTrack};
use ink_engine_core::text::{FontStyle, TextRenderer};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

pub const SPEED_STEPS: &[f32] = &[0.25, 0.5, 1.0, 1.5, 2.0];
const DEFAULT_SPEED_IDX: usize = 2; // 1.0x
const SCRUB_BAR_HEIGHT: i32 = 28;
const SCRUB_HIT_HEIGHT: i32 = 36;
const RELOAD_FLASH_DURATION: Duration = Duration::from_millis(1500);
const HOT_RELOAD_POLL_INTERVAL: Duration = Duration::from_millis(300);

#[derive(Debug, Clone)]
pub struct PreviewOptions {
    pub scene_path: PathBuf,
    pub srt_path: Option<PathBuf>,
    pub srt_words_path: Option<PathBuf>,
    pub srt_style: SubtitleStyleConfig,
    pub theme_override: Option<Theme>,
    pub scale: f32,
    pub start_time: Option<f32>,
    pub auto_close_ms: Option<u64>,
}

pub struct PreviewSession {
    pub scene_path: PathBuf,
    pub srt_path: Option<PathBuf>,
    pub srt_words_path: Option<PathBuf>,
    pub srt_style: SubtitleStyleConfig,
    pub scene: Scene,
    pub clock: TimelineClock,
    pub subtitles: Option<SubtitleTrack>,
    pub ctx: RenderContext,
    pub out_w: u32,
    pub out_h: u32,
    pub bgra: Vec<u8>,
    pub active_theme: Theme,
    pub scale: f32,
    pub frame: u32,
    pub total_frames: u32,
    pub playing: bool,
    pub speed_idx: usize,
    pub accum_s: f64,
    pub show_hud: bool,
    pub scene_mtime: Option<SystemTime>,
    pub srt_mtime: Option<SystemTime>,
    pub srt_words_mtime: Option<SystemTime>,
    pub last_error: Option<String>,
    pub reload_flash_until: Option<Instant>,
    pub dirty: bool,
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

fn scaled_dims(scene: &Scene, scale: f32) -> (u32, u32) {
    let s = if scale.is_finite() {
        scale.clamp(0.25, 1.0)
    } else {
        0.5
    };
    let w = (scene.width as f32 * s).round().clamp(320.0, 1920.0) as u32;
    let h = (scene.height as f32 * s).round().clamp(180.0, 1080.0) as u32;
    (w, h)
}

fn theme_label(theme: Theme) -> &'static str {
    match theme {
        Theme::Engraving => "engraving",
        Theme::Blueprint => "blueprint",
        Theme::TintedEngraving => "tinted_engraving",
        Theme::KurzgesagtVector => "kurzgesagt_vector",
        Theme::MangaBw => "manga_bw",
    }
}

fn next_theme(theme: Theme) -> Theme {
    match theme {
        Theme::Engraving => Theme::Blueprint,
        Theme::Blueprint => Theme::TintedEngraving,
        Theme::TintedEngraving => Theme::KurzgesagtVector,
        Theme::KurzgesagtVector => Theme::MangaBw,
        Theme::MangaBw => Theme::Engraving,
    }
}

/// Converts premultiplied RGBA pixels (`tiny-skia::Pixmap`) into opaque BGRA for Win32 `BI_RGB`.
pub fn rgba_to_bgra(src_rgba: &[u8], dst_bgra: &mut [u8]) {
    for (src, dst) in src_rgba
        .chunks_exact(4)
        .zip(dst_bgra.chunks_exact_mut(4))
    {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = 255;
    }
}

/// Computes a centered `(x, y, w, h)` rectangle fitting `img_w x img_h` inside `win_w x win_h`
/// while preserving aspect ratio.
pub fn aspect_fit_rect(win_w: i32, win_h: i32, img_w: i32, img_h: i32) -> (i32, i32, i32, i32) {
    if win_w <= 0 || win_h <= 0 || img_w <= 0 || img_h <= 0 {
        return (0, 0, win_w.max(0), win_h.max(0));
    }
    let scale_x = win_w as f64 / img_w as f64;
    let scale_y = win_h as f64 / img_h as f64;
    let scale = scale_x.min(scale_y);
    let fit_w = ((img_w as f64 * scale).round() as i32).clamp(1, win_w);
    let fit_h = ((img_h as f64 * scale).round() as i32).clamp(1, win_h);
    let x = (win_w - fit_w) / 2;
    let y = (win_h - fit_h) / 2;
    (x, y, fit_w, fit_h)
}

impl PreviewSession {
    pub fn total_frames_for(scene: &Scene) -> u32 {
        (scene.duration * scene.fps as f32).ceil().max(1.0) as u32
    }

    pub fn new(opts: &PreviewOptions) -> Result<Self, String> {
        let scene = dsl::load_scene_or_beatsheet(&opts.scene_path)?;
        let subtitles = match &opts.srt_path {
            Some(p) => {
                let mut track = SubtitleTrack::from_file(p)?.with_style(opts.srt_style);
                if let Some(wp) = &opts.srt_words_path {
                    track.apply_whisper_words_file(wp)?;
                }
                Some(track)
            }
            None => None,
        };
        let active_theme = opts.theme_override.unwrap_or(scene.theme);
        let scale = if opts.scale.is_finite() {
            opts.scale.clamp(0.25, 1.0)
        } else {
            0.5
        };
        let (out_w, out_h) = scaled_dims(&scene, scale);
        let clock = TimelineClock::build(&scene);
        let ctx = RenderContext::new(&scene, out_w, out_h, Some(active_theme));
        let total_frames = Self::total_frames_for(&scene);
        let frame = match opts.start_time {
            Some(t) if t.is_finite() => {
                let f = (t.clamp(0.0, scene.duration) * scene.fps as f32).round() as u32;
                f.min(total_frames.saturating_sub(1))
            }
            _ => 0,
        };
        let scene_mtime = file_mtime(&opts.scene_path);
        let srt_mtime = opts.srt_path.as_deref().and_then(file_mtime);
        let srt_words_mtime = opts.srt_words_path.as_deref().and_then(file_mtime);

        Ok(Self {
            scene_path: opts.scene_path.clone(),
            srt_path: opts.srt_path.clone(),
            srt_words_path: opts.srt_words_path.clone(),
            srt_style: opts.srt_style,
            scene,
            clock,
            subtitles,
            ctx,
            out_w,
            out_h,
            bgra: vec![0u8; (out_w as usize) * (out_h as usize) * 4],
            active_theme,
            scale,
            frame,
            total_frames,
            playing: true,
            speed_idx: DEFAULT_SPEED_IDX,
            accum_s: 0.0,
            show_hud: true,
            scene_mtime,
            srt_mtime,
            srt_words_mtime,
            last_error: None,
            reload_flash_until: None,
            dirty: true,
        })
    }

    pub fn speed(&self) -> f32 {
        SPEED_STEPS
            .get(self.speed_idx)
            .copied()
            .unwrap_or(1.0)
    }

    pub fn current_time_s(&self) -> f32 {
        self.frame as f32 / self.scene.fps.max(1) as f32
    }

    pub fn step_playback(&mut self, dt_s: f64) -> bool {
        if !self.playing || self.total_frames <= 1 {
            return false;
        }
        let fps = self.scene.fps.max(1) as f64;
        self.accum_s += dt_s.max(0.0) * self.speed() as f64;
        let step_f = (self.accum_s * fps).floor();
        if step_f >= 1.0 {
            self.accum_s -= step_f / fps;
            let steps = (step_f as u64) % (self.total_frames as u64);
            if steps > 0 {
                self.frame = ((self.frame as u64 + steps) % self.total_frames as u64) as u32;
                self.dirty = true;
                return true;
            }
        }
        false
    }

    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
        self.accum_s = 0.0;
        self.dirty = true;
    }

    pub fn step_frames(&mut self, delta: i32) {
        self.playing = false;
        self.accum_s = 0.0;
        let total = self.total_frames as i64;
        if total > 0 {
            let next = (self.frame as i64 + delta as i64).rem_euclid(total);
            self.frame = next as u32;
        }
        self.dirty = true;
    }

    pub fn seek_fraction(&mut self, frac: f32) {
        let f = frac.clamp(0.0, 1.0);
        let max_idx = self.total_frames.saturating_sub(1);
        self.frame = (f * max_idx as f32).round() as u32;
        self.accum_s = 0.0;
        self.dirty = true;
    }

    pub fn jump_to_frame(&mut self, target: u32) {
        self.frame = target.min(self.total_frames.saturating_sub(1));
        self.accum_s = 0.0;
        self.dirty = true;
    }

    pub fn change_speed(&mut self, delta: i32) {
        let max_idx = SPEED_STEPS.len().saturating_sub(1) as i32;
        let next = (self.speed_idx as i32 + delta).clamp(0, max_idx) as usize;
        if next != self.speed_idx {
            self.speed_idx = next;
            self.dirty = true;
        }
    }

    pub fn cycle_theme(&mut self) {
        self.active_theme = next_theme(self.active_theme);
        self.ctx = RenderContext::new(&self.scene, self.out_w, self.out_h, Some(self.active_theme));
        self.dirty = true;
    }

    pub fn toggle_hud(&mut self) {
        self.show_hud = !self.show_hud;
        self.dirty = true;
    }

    pub fn check_hot_reload(&mut self) -> bool {
        let cur_scene_mtime = file_mtime(&self.scene_path);
        let cur_srt_mtime = self.srt_path.as_deref().and_then(file_mtime);
        let cur_words_mtime = self.srt_words_path.as_deref().and_then(file_mtime);
        let changed = cur_scene_mtime != self.scene_mtime
            || cur_srt_mtime != self.srt_mtime
            || cur_words_mtime != self.srt_words_mtime;
        if changed {
            self.scene_mtime = cur_scene_mtime;
            self.srt_mtime = cur_srt_mtime;
            self.srt_words_mtime = cur_words_mtime;
            self.reload_now();
            return true;
        }
        false
    }

    pub fn reload_now(&mut self) {
        let prev_scene_mtime = file_mtime(&self.scene_path);
        let prev_srt_mtime = self.srt_path.as_deref().and_then(file_mtime);
        let prev_words_mtime = self.srt_words_path.as_deref().and_then(file_mtime);
        self.scene_mtime = prev_scene_mtime;
        self.srt_mtime = prev_srt_mtime;
        self.srt_words_mtime = prev_words_mtime;

        let new_scene = match dsl::load_scene_or_beatsheet(&self.scene_path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[preview] Hot-reload failed: {}", e);
                self.last_error = Some(e);
                self.reload_flash_until = None;
                self.dirty = true;
                return;
            }
        };

        let new_subs = match &self.srt_path {
            Some(p) => match SubtitleTrack::from_file(p) {
                Ok(mut track) => {
                    track.style = self.srt_style;
                    if let Some(wp) = &self.srt_words_path {
                        if let Err(e) = track.apply_whisper_words_file(wp) {
                            eprintln!("[preview] Whisper words reload failed: {}", e);
                            self.last_error = Some(e);
                            self.reload_flash_until = None;
                            self.dirty = true;
                            return;
                        }
                    }
                    Some(track)
                }
                Err(e) => {
                    eprintln!("[preview] SRT reload failed: {}", e);
                    self.last_error = Some(e);
                    self.reload_flash_until = None;
                    self.dirty = true;
                    return;
                }
            },
            None => None,
        };

        let (new_w, new_h) = scaled_dims(&new_scene, self.scale);
        let dims_changed = new_w != self.out_w || new_h != self.out_h;
        self.clock = TimelineClock::build(&new_scene);
        self.total_frames = Self::total_frames_for(&new_scene);
        self.frame = self.frame.min(self.total_frames.saturating_sub(1));
        self.scene = new_scene;
        self.subtitles = new_subs;
        if dims_changed {
            self.out_w = new_w;
            self.out_h = new_h;
            self.ctx =
                RenderContext::new(&self.scene, self.out_w, self.out_h, Some(self.active_theme));
            self.bgra = vec![0u8; (self.out_w as usize) * (self.out_h as usize) * 4];
        }
        self.last_error = None;
        self.reload_flash_until = Some(Instant::now() + RELOAD_FLASH_DURATION);
        self.dirty = true;
        println!("[preview] Reloaded '{}'", self.scene.title);
    }

    /// Saves the current frame without the preview HUD scrubber overlay next to the scene file.
    pub fn save_current_frame_png(&self) -> Result<PathBuf, String> {
        let mut clean_ctx =
            RenderContext::new(&self.scene, self.out_w, self.out_h, Some(self.active_theme));
        render_frame_into_with_subtitles(
            &mut clean_ctx,
            &self.scene,
            &self.clock,
            self.frame,
            self.subtitles.as_ref(),
        );
        let stem = self
            .scene_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("scene");
        let parent = self
            .scene_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let out = parent.join(format!("{}_preview_f{:04}.png", stem, self.frame));
        clean_ctx
            .pixmap
            .save_png(&out)
            .map_err(|e| format!("Failed saving preview PNG '{}': {}", out.display(), e))?;
        Ok(out)
    }

    pub fn render_current_frame(&mut self) {
        render_frame_into_with_subtitles(
            &mut self.ctx,
            &self.scene,
            &self.clock,
            self.frame,
            self.subtitles.as_ref(),
        );

        let show_reloaded = self
            .reload_flash_until
            .map(|until| Instant::now() < until)
            .unwrap_or(false);
        if !show_reloaded {
            self.reload_flash_until = None;
        }

        if self.show_hud || show_reloaded || self.last_error.is_some() {
            let cur_s = self.current_time_s();
            let speed = self.speed();
            draw_preview_hud(
                &mut self.ctx.pixmap,
                &mut self.ctx.scratch.text,
                self.frame,
                self.total_frames,
                cur_s,
                self.scene.duration,
                self.playing,
                speed,
                self.active_theme,
                self.show_hud,
                show_reloaded,
                self.last_error.as_deref(),
            );
        }

        rgba_to_bgra(self.ctx.pixmap.data(), &mut self.bgra);
        self.dirty = false;
    }

    pub fn window_title(&self) -> String {
        let state = if self.playing { "PLAY" } else { "PAUSE" };
        format!(
            "ink_engine preview | {} | {} {:.2}x | {:.2}s/{:.2}s f{}/{} | {} | Space:Play Left/Right:Step T:Theme R:Reload H:HUD S:Save Esc:Quit",
            self.scene.title,
            state,
            self.speed(),
            self.current_time_s(),
            self.scene.duration,
            self.frame,
            self.total_frames,
            theme_label(self.active_theme),
        )
    }
}

fn fill_rect(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, color: Color) {
    if let Some(r) = Rect::from_xywh(x, y, w.max(0.5), h.max(0.5)) {
        let p = PathBuilder::from_rect(r);
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        pixmap.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_preview_hud(
    pixmap: &mut Pixmap,
    text: &mut TextRenderer,
    frame: u32,
    total_frames: u32,
    cur_s: f32,
    dur_s: f32,
    playing: bool,
    speed: f32,
    theme: Theme,
    show_bar: bool,
    show_reloaded: bool,
    last_error: Option<&str>,
) {
    let w = pixmap.width() as f32;
    let h = pixmap.height() as f32;

    if show_bar {
        let bar_h = SCRUB_BAR_HEIGHT as f32;
        let bar_y = (h - bar_h).max(0.0);
        fill_rect(pixmap, 0.0, bar_y, w, bar_h, Color::from_rgba8(10, 14, 22, 208));
        fill_rect(pixmap, 0.0, bar_y, w, 1.0, Color::from_rgba8(90, 165, 220, 150));

        // Scrubber progress track
        let track_x = 12.0;
        let track_w = (w - 24.0).max(40.0);
        let track_h = 5.0;
        let track_y = bar_y + 4.0;
        let frac = if total_frames > 1 {
            frame as f32 / (total_frames - 1) as f32
        } else {
            0.0
        };
        fill_rect(
            pixmap,
            track_x,
            track_y,
            track_w,
            track_h,
            Color::from_rgba8(55, 68, 92, 220),
        );
        fill_rect(
            pixmap,
            track_x,
            track_y,
            track_w * frac,
            track_h,
            Color::from_rgba8(72, 218, 255, 245),
        );
        let knob_x = (track_x + track_w * frac - 4.0).clamp(track_x, track_x + track_w - 8.0);
        fill_rect(
            pixmap,
            knob_x,
            track_y - 2.0,
            8.0,
            9.0,
            Color::from_rgba8(248, 250, 255, 255),
        );

        let state = if playing { "PLAY" } else { "PAUSE" };
        let status = format!(
            "{} {:.2}x | {:.2}s / {:.2}s | f{}/{} | {}",
            state,
            speed,
            cur_s,
            dur_s,
            frame,
            total_frames,
            theme_label(theme),
        );
        text.draw_text(
            pixmap,
            FontStyle::Mono,
            &status,
            12.0,
            bar_y + 22.0,
            12.0,
            Color::from_rgba8(232, 242, 255, 255),
            Some(w - 12.0),
        );
    }

    if show_reloaded {
        let badge_w = 92.0;
        let badge_h = 24.0;
        let bx = (w - badge_w - 12.0).max(8.0);
        let by = 12.0;
        fill_rect(
            pixmap,
            bx,
            by,
            badge_w,
            badge_h,
            Color::from_rgba8(24, 152, 92, 232),
        );
        text.draw_text_centered(
            pixmap,
            FontStyle::Bold,
            "RELOADED",
            bx + badge_w * 0.5,
            by + badge_h * 0.5,
            12.0,
            Color::from_rgba8(248, 255, 250, 255),
        );
    }

    if let Some(err) = last_error {
        let first_line = err.lines().next().unwrap_or("Reload error");
        let banner_h = 30.0;
        fill_rect(
            pixmap,
            0.0,
            0.0,
            w,
            banner_h,
            Color::from_rgba8(148, 26, 32, 235),
        );
        let msg = format!("RELOAD ERROR: {}", first_line);
        text.draw_text(
            pixmap,
            FontStyle::Mono,
            &msg,
            10.0,
            20.0,
            12.0,
            Color::from_rgba8(255, 242, 242, 255),
            Some(w - 10.0),
        );
    }
}

#[cfg(target_os = "windows")]
mod win32 {
    use super::*;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    type Hwnd = *mut c_void;
    type Hdc = *mut c_void;
    type Hinstance = *mut c_void;
    type Hicon = *mut c_void;
    type Hcursor = *mut c_void;
    type Hbrush = *mut c_void;
    type Hmenu = *mut c_void;
    type Atom = u16;
    type Bool = i32;
    type Uint = u32;
    type Dword = u32;
    type Wparam = usize;
    type Lparam = isize;
    type Lresult = isize;

    type WndProc = Option<unsafe extern "system" fn(Hwnd, Uint, Wparam, Lparam) -> Lresult>;

    #[repr(C)]
    struct WndClassExW {
        cb_size: Uint,
        style: Uint,
        lpfn_wnd_proc: WndProc,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: Hinstance,
        h_icon: Hicon,
        h_cursor: Hcursor,
        hbr_background: Hbrush,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: Hicon,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct RectW {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct Msg {
        hwnd: Hwnd,
        message: Uint,
        w_param: Wparam,
        l_param: Lparam,
        time: Dword,
        pt: Point,
        l_private: Dword,
    }

    #[repr(C)]
    struct PaintStruct {
        hdc: Hdc,
        f_erase: Bool,
        rc_paint: RectW,
        f_restore: Bool,
        f_inc_update: Bool,
        rgb_reserved: [u8; 32],
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: Dword,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: Dword,
        bi_size_image: Dword,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: Dword,
        bi_clr_important: Dword,
    }

    #[repr(C)]
    struct BitmapInfo {
        bmi_header: BitmapInfoHeader,
        bmi_colors: [u32; 1],
    }

    const WS_OVERLAPPEDWINDOW: Dword = 0x00CF_0000;
    const WS_VISIBLE: Dword = 0x1000_0000;
    const CW_USEDEFAULT: i32 = -2_147_483_648;
    const PM_REMOVE: Uint = 0x0001;
    const GWLP_USERDATA: i32 = -21;
    const IDC_ARROW: usize = 32512;
    const BLACK_BRUSH: i32 = 4;
    const BI_RGB: Dword = 0;
    const DIB_RGB_COLORS: Uint = 0;
    const SRCCOPY: Dword = 0x00CC_0020;
    const COLORONCOLOR: i32 = 3;

    const WM_DESTROY: Uint = 0x0002;
    const WM_PAINT: Uint = 0x000F;
    const WM_CLOSE: Uint = 0x0010;
    const WM_ERASEBKGND: Uint = 0x0014;
    const WM_KEYDOWN: Uint = 0x0100;
    const WM_MOUSEMOVE: Uint = 0x0200;
    const WM_LBUTTONDOWN: Uint = 0x0201;
    const WM_LBUTTONUP: Uint = 0x0202;

    const VK_SHIFT: i32 = 0x10;
    const VK_ESCAPE: usize = 0x1B;
    const VK_SPACE: usize = 0x20;
    const VK_END: usize = 0x23;
    const VK_HOME: usize = 0x24;
    const VK_LEFT: usize = 0x25;
    const VK_RIGHT: usize = 0x27;
    const VK_0: usize = 0x30;
    const VK_H: usize = 0x48;
    const VK_Q: usize = 0x51;
    const VK_R: usize = 0x52;
    const VK_S: usize = 0x53;
    const VK_T: usize = 0x54;
    const VK_OEM_4: usize = 0xDB; // '['
    const VK_OEM_6: usize = 0xDD; // ']'

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> Hinstance;
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(lpwcx: *const WndClassExW) -> Atom;
        fn CreateWindowExW(
            dw_ex_style: Dword,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: Dword,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            h_wnd_parent: Hwnd,
            h_menu: Hmenu,
            h_instance: Hinstance,
            lp_param: *mut c_void,
        ) -> Hwnd;
        fn DefWindowProcW(hwnd: Hwnd, msg: Uint, w_param: Wparam, l_param: Lparam) -> Lresult;
        fn PeekMessageW(
            lp_msg: *mut Msg,
            hwnd: Hwnd,
            w_msg_filter_min: Uint,
            w_msg_filter_max: Uint,
            w_remove_msg: Uint,
        ) -> Bool;
        fn TranslateMessage(lp_msg: *const Msg) -> Bool;
        fn DispatchMessageW(lp_msg: *const Msg) -> Lresult;
        fn PostQuitMessage(n_exit_code: i32);
        fn GetClientRect(hwnd: Hwnd, lp_rect: *mut RectW) -> Bool;
        fn AdjustWindowRectEx(
            lp_rect: *mut RectW,
            dw_style: Dword,
            b_menu: Bool,
            dw_ex_style: Dword,
        ) -> Bool;
        fn GetDC(hwnd: Hwnd) -> Hdc;
        fn ReleaseDC(hwnd: Hwnd, hdc: Hdc) -> i32;
        fn BeginPaint(hwnd: Hwnd, lp_paint: *mut PaintStruct) -> Hdc;
        fn EndPaint(hwnd: Hwnd, lp_paint: *const PaintStruct) -> Bool;
        fn InvalidateRect(hwnd: Hwnd, lp_rect: *const RectW, b_erase: Bool) -> Bool;
        fn SetWindowTextW(hwnd: Hwnd, lp_string: *const u16) -> Bool;
        fn SetWindowLongPtrW(hwnd: Hwnd, n_index: i32, dw_new_long: isize) -> isize;
        fn GetWindowLongPtrW(hwnd: Hwnd, n_index: i32) -> isize;
        fn LoadCursorW(h_instance: Hinstance, lp_cursor_name: *const u16) -> Hcursor;
        fn FillRect(hdc: Hdc, lprc: *const RectW, hbr: Hbrush) -> i32;
        fn GetKeyState(n_virt_key: i32) -> i16;
        fn DestroyWindow(hwnd: Hwnd) -> Bool;
        fn SetCapture(hwnd: Hwnd) -> Hwnd;
        fn ReleaseCapture() -> Bool;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn StretchDIBits(
            hdc: Hdc,
            x_dest: i32,
            y_dest: i32,
            dest_width: i32,
            dest_height: i32,
            x_src: i32,
            y_src: i32,
            src_width: i32,
            src_height: i32,
            lp_bits: *const c_void,
            lpbmi: *const BitmapInfo,
            i_usage: Uint,
            rop: Dword,
        ) -> i32;
        fn SetStretchBltMode(hdc: Hdc, mode: i32) -> i32;
        fn GetStockObject(i: i32) -> *mut c_void;
    }

    struct WindowState {
        session: PreviewSession,
        should_quit: bool,
        dragging: bool,
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn decode_mouse_xy(l_param: Lparam) -> (i32, i32) {
        let x = (l_param & 0xFFFF) as i16 as i32;
        let y = ((l_param >> 16) & 0xFFFF) as i16 as i32;
        (x, y)
    }

    unsafe fn state_ptr<'a>(hwnd: Hwnd) -> Option<&'a mut WindowState> {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowState;
        if ptr.is_null() {
            None
        } else {
            Some(&mut *ptr)
        }
    }

    unsafe fn scrub_at(hwnd: Hwnd, state: &mut WindowState, mx: i32, my: i32, require_hit: bool) {
        let mut rc = RectW::default();
        GetClientRect(hwnd, &mut rc);
        let win_w = rc.right - rc.left;
        let win_h = rc.bottom - rc.top;
        let (dx, dy, dw, dh) = aspect_fit_rect(
            win_w,
            win_h,
            state.session.out_w as i32,
            state.session.out_h as i32,
        );
        if dw <= 0 || dh <= 0 {
            return;
        }
        let in_bar = my >= (dy + dh - SCRUB_HIT_HEIGHT) && my <= (dy + dh + 6) && mx >= dx && mx <= dx + dw;
        if !require_hit || in_bar {
            let frac = (mx - dx) as f32 / dw as f32;
            state.session.playing = false;
            state.session.seek_fraction(frac);
            state.dragging = true;
            SetCapture(hwnd);
        }
    }

    unsafe fn blit_frame(hdc: Hdc, client: RectW, session: &PreviewSession) {
        let win_w = client.right - client.left;
        let win_h = client.bottom - client.top;
        let (dx, dy, dw, dh) =
            aspect_fit_rect(win_w, win_h, session.out_w as i32, session.out_h as i32);

        let black = GetStockObject(BLACK_BRUSH) as Hbrush;
        if dy > 0 {
            let top = RectW {
                left: 0,
                top: 0,
                right: win_w,
                bottom: dy,
            };
            let bot = RectW {
                left: 0,
                top: dy + dh,
                right: win_w,
                bottom: win_h,
            };
            FillRect(hdc, &top, black);
            FillRect(hdc, &bot, black);
        }
        if dx > 0 {
            let left = RectW {
                left: 0,
                top: dy,
                right: dx,
                bottom: dy + dh,
            };
            let right = RectW {
                left: dx + dw,
                top: dy,
                right: win_w,
                bottom: dy + dh,
            };
            FillRect(hdc, &left, black);
            FillRect(hdc, &right, black);
        }

        let bmi = BitmapInfo {
            bmi_header: BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as Dword,
                bi_width: session.out_w as i32,
                bi_height: -(session.out_h as i32), // Negative height = top-down DIB
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };

        SetStretchBltMode(hdc, COLORONCOLOR);
        StretchDIBits(
            hdc,
            dx,
            dy,
            dw,
            dh,
            0,
            0,
            session.out_w as i32,
            session.out_h as i32,
            session.bgra.as_ptr() as *const c_void,
            &bmi,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: Hwnd,
        msg: Uint,
        w_param: Wparam,
        l_param: Lparam,
    ) -> Lresult {
        match msg {
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps = std::mem::zeroed::<PaintStruct>();
                let hdc = BeginPaint(hwnd, &mut ps);
                if let Some(state) = state_ptr(hwnd) {
                    let mut rc = RectW::default();
                    GetClientRect(hwnd, &mut rc);
                    blit_frame(hdc, rc, &state.session);
                }
                EndPaint(hwnd, &ps);
                0
            }
            WM_CLOSE => {
                if let Some(state) = state_ptr(hwnd) {
                    state.should_quit = true;
                }
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                if let Some(state) = state_ptr(hwnd) {
                    state.should_quit = true;
                }
                PostQuitMessage(0);
                0
            }
            WM_KEYDOWN => {
                if let Some(state) = state_ptr(hwnd) {
                    let shift = GetKeyState(VK_SHIFT) < 0;
                    let step = if shift { 10 } else { 1 };
                    match w_param {
                        VK_SPACE => state.session.toggle_play(),
                        VK_LEFT => state.session.step_frames(-step),
                        VK_RIGHT => state.session.step_frames(step),
                        VK_HOME | VK_0 => state.session.jump_to_frame(0),
                        VK_END => state
                            .session
                            .jump_to_frame(state.session.total_frames.saturating_sub(1)),
                        VK_OEM_4 => state.session.change_speed(-1),
                        VK_OEM_6 => state.session.change_speed(1),
                        VK_T => state.session.cycle_theme(),
                        VK_H => state.session.toggle_hud(),
                        VK_R => state.session.reload_now(),
                        VK_S => match state.session.save_current_frame_png() {
                            Ok(path) => println!("[preview] Saved frame -> '{}'", path.display()),
                            Err(e) => eprintln!("[preview] {}", e),
                        },
                        VK_ESCAPE | VK_Q => {
                            state.should_quit = true;
                            DestroyWindow(hwnd);
                        }
                        _ => {}
                    }
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            WM_LBUTTONDOWN => {
                if let Some(state) = state_ptr(hwnd) {
                    let (mx, my) = decode_mouse_xy(l_param);
                    scrub_at(hwnd, state, mx, my, true);
                }
                0
            }
            WM_MOUSEMOVE => {
                if let Some(state) = state_ptr(hwnd) {
                    if state.dragging {
                        let (mx, my) = decode_mouse_xy(l_param);
                        scrub_at(hwnd, state, mx, my, false);
                    }
                }
                0
            }
            WM_LBUTTONUP => {
                if let Some(state) = state_ptr(hwnd) {
                    if state.dragging {
                        state.dragging = false;
                        ReleaseCapture();
                    }
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, w_param, l_param),
        }
    }

    pub fn run(opts: PreviewOptions) -> Result<(), String> {
        let mut session = PreviewSession::new(&opts)?;
        session.render_current_frame();

        let class_name = to_wide_null("InkEnginePreviewWindowClass");
        let title_w = to_wide_null(&session.window_title());

        let mut state = Box::new(WindowState {
            session,
            should_quit: false,
            dragging: false,
        });

        unsafe {
            let h_instance = GetModuleHandleW(null());
            let wc = WndClassExW {
                cb_size: std::mem::size_of::<WndClassExW>() as Uint,
                style: 0,
                lpfn_wnd_proc: Some(wnd_proc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance,
                h_icon: null_mut(),
                h_cursor: LoadCursorW(null_mut(), IDC_ARROW as *const u16),
                hbr_background: GetStockObject(BLACK_BRUSH) as Hbrush,
                lpsz_menu_name: null(),
                lpsz_class_name: class_name.as_ptr(),
                h_icon_sm: null_mut(),
            };
            let _atom = RegisterClassExW(&wc);

            let mut win_rect = RectW {
                left: 0,
                top: 0,
                right: state.session.out_w as i32,
                bottom: state.session.out_h as i32,
            };
            AdjustWindowRectEx(&mut win_rect, WS_OVERLAPPEDWINDOW, 0, 0);

            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                title_w.as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                win_rect.right - win_rect.left,
                win_rect.bottom - win_rect.top,
                null_mut(),
                null_mut(),
                h_instance,
                null_mut(),
            );
            if hwnd.is_null() {
                return Err("Failed to create Win32 preview window".to_string());
            }

            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&mut *state as *mut WindowState) as isize);
            let hdc = GetDC(hwnd);
            if !hdc.is_null() {
                let mut rc = RectW::default();
                GetClientRect(hwnd, &mut rc);
                blit_frame(hdc, rc, &state.session);
                ReleaseDC(hwnd, hdc);
            }

            let started = Instant::now();
            let mut last_tick = Instant::now();
            let mut last_poll = Instant::now();
            let mut last_title_update = Instant::now();
            let mut prev_flash_active = false;
            let mut msg = Msg::default();

            while !state.should_quit {
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if state.should_quit {
                    break;
                }

                if let Some(limit_ms) = opts.auto_close_ms {
                    if started.elapsed() >= Duration::from_millis(limit_ms) {
                        state.should_quit = true;
                        DestroyWindow(hwnd);
                        break;
                    }
                }

                let now = Instant::now();
                let dt = now.duration_since(last_tick).as_secs_f64().min(0.25);
                last_tick = now;

                if now.duration_since(last_poll) >= HOT_RELOAD_POLL_INTERVAL {
                    last_poll = now;
                    state.session.check_hot_reload();
                }

                state.session.step_playback(dt);

                let flash_active = state
                    .session
                    .reload_flash_until
                    .map(|until| now < until)
                    .unwrap_or(false);
                if prev_flash_active && !flash_active {
                    state.session.dirty = true;
                }
                prev_flash_active = flash_active;

                if state.session.dirty {
                    state.session.render_current_frame();
                    let hdc = GetDC(hwnd);
                    if !hdc.is_null() {
                        let mut rc = RectW::default();
                        GetClientRect(hwnd, &mut rc);
                        blit_frame(hdc, rc, &state.session);
                        ReleaseDC(hwnd, hdc);
                    }
                    if now.duration_since(last_title_update) >= Duration::from_millis(100) {
                        last_title_update = now;
                        let title = to_wide_null(&state.session.window_title());
                        SetWindowTextW(hwnd, title.as_ptr());
                    }
                }

                let sleep_ms = if state.session.playing { 4 } else { 16 };
                std::thread::sleep(Duration::from_millis(sleep_ms));
            }

            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        }

        Ok(())
    }
}

pub fn run_preview(opts: PreviewOptions) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win32::run(opts)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = opts;
        Err("Native live preview window is currently only supported on Windows.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba_to_bgra_swizzles_correctly() {
        let src = [10u8, 20, 30, 128, 255, 0, 64, 255];
        let mut dst = [0u8; 8];
        rgba_to_bgra(&src, &mut dst);
        assert_eq!(dst, [30, 20, 10, 255, 64, 0, 255, 255]);
    }

    #[test]
    fn aspect_fit_rect_preserves_ratio() {
        assert_eq!(aspect_fit_rect(960, 540, 960, 540), (0, 0, 960, 540));
        // Wide window -> pillarbox left/right
        let (x, y, w, h) = aspect_fit_rect(1280, 540, 960, 540);
        assert_eq!((x, y, w, h), (160, 0, 960, 540));
        // Tall window -> letterbox top/bottom
        let (x2, y2, w2, h2) = aspect_fit_rect(960, 720, 960, 540);
        assert_eq!((x2, y2, w2, h2), (0, 90, 960, 540));
    }

    #[test]
    fn preview_session_steps_scrubs_loops_and_cycles_theme() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if manifest.join("showcase").exists() {
            manifest.to_path_buf()
        } else {
            manifest.parent().unwrap().parent().unwrap().to_path_buf()
        };
        let scene_path = root
            .join("showcase")
            .join("v1_release")
            .join("v1_bio_explainer.yaml");
        let opts = PreviewOptions {
            scene_path,
            srt_path: None,
            srt_words_path: None,
            srt_style: SubtitleStyleConfig::default(),
            theme_override: None,
            scale: 0.5,
            start_time: Some(0.0),
            auto_close_ms: None,
        };
        let mut session = PreviewSession::new(&opts).expect("preview session loads v1 bio yaml");
        assert_eq!(session.out_w, 960);
        assert_eq!(session.out_h, 540);
        session.render_current_frame();
        assert!(session.bgra.iter().any(|&v| v != 0));

        // Step forward and wrap backward
        session.step_frames(5);
        assert_eq!(session.frame, 5);
        assert!(!session.playing);
        session.step_frames(-10);
        assert_eq!(session.frame, session.total_frames - 5);

        // Seek fraction
        session.seek_fraction(0.5);
        assert!(session.frame > 0 && session.frame < session.total_frames);

        // Loop via playback
        session.playing = true;
        session.jump_to_frame(session.total_frames - 1);
        session.step_playback(1.0 / session.scene.fps as f64 + 0.001);
        assert_eq!(session.frame, 0);

        // Cycle all 5 themes back to start
        let start_theme = session.active_theme;
        for _ in 0..5 {
            session.cycle_theme();
        }
        assert_eq!(session.active_theme, start_theme);
    }

    #[test]
    fn preview_session_hot_reload_recovers_from_bad_yaml() {
        let tmp_path = std::env::temp_dir().join("ink_engine_preview_hot_reload_test.yaml");
        let good_v1 = r#"
title: "Reload V1"
theme: kurzgesagt_vector
beats:
  - label: "B1"
    duration: 1.0
    verbs: []
"#;
        let bad_yaml = "title: [\nbroken yaml";
        let good_v2 = r#"
title: "Reload V2"
theme: blueprint
beats:
  - label: "B1"
    duration: 2.0
    verbs: []
"#;
        fs::write(&tmp_path, good_v1).unwrap();
        let mut session = PreviewSession::new(&PreviewOptions {
            scene_path: tmp_path.clone(),
            srt_path: None,
            srt_words_path: None,
            srt_style: SubtitleStyleConfig::default(),
            theme_override: None,
            scale: 0.25,
            start_time: None,
            auto_close_ms: None,
        })
        .expect("loads good v1");
        assert_eq!(session.scene.title, "Reload V1");

        // Break YAML -> keeps last good scene and records error
        fs::write(&tmp_path, bad_yaml).unwrap();
        session.reload_now();
        assert!(session.last_error.is_some());
        assert_eq!(session.scene.title, "Reload V1");

        // Fix YAML -> clears error and swaps in new scene
        fs::write(&tmp_path, good_v2).unwrap();
        session.reload_now();
        assert!(session.last_error.is_none());
        assert_eq!(session.scene.title, "Reload V2");

        let _ = fs::remove_file(&tmp_path);
    }
}
