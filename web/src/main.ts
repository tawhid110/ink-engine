import { EditorState } from '@codemirror/state';
import { EditorView, basicSetup } from 'codemirror';
import { yaml as yamlLang } from '@codemirror/lang-yaml';
import { oneDark } from '@codemirror/theme-one-dark';
import { setDiagnostics, type Diagnostic } from '@codemirror/lint';
import initWasm, {
  compile_yaml,
  engine_version,
  init_font,
  register_asset,
  register_audio,
  remove_asset,
  render_frame_rgba,
  synthesize_sfx_wav,
} from './wasm/ink_engine_wasm.js';
import { PRESETS } from './presets';
import { decodeShareHash, encodeShareHash } from './share';
import { downloadCanvasPng, exportWebM } from './export';
import './styles.css';

interface ParsedSceneMeta {
  width: number;
  height: number;
  fps: number;
  duration: number;
  theme: string;
  title: string;
}

interface CompileErrorJson {
  message: string;
  line: number | null;
  column: number | null;
}

interface UploadedAsset {
  name: string;
  kind: 'png' | 'svg' | 'vo' | 'bgm';
  info: string;
}

const THEME_ORDER = [
  'auto',
  'kurzgesagt_vector',
  'tinted_engraving',
  'engraving',
  'blueprint',
  'manga_bw',
];

const state = {
  wasmReady: false,
  sceneJson: '',
  meta: { width: 1920, height: 1080, fps: 30, duration: 4, theme: 'kurzgesagt_vector', title: '' } as ParsedSceneMeta,
  themeOverride: 'auto',
  aspectOverride: 'auto',
  scale: 0.5,
  playing: false,
  speed: 1.0,
  currentTime: 0,
  lastTickMs: 0,
  audioEnabled: false,
  sfxWav: null as Uint8Array | null,
  sfxDirty: true,
  assets: [] as UploadedAsset[],
  rafId: 0,
  compileTimer: 0,
};

let audioCtx: AudioContext | null = null;
let sfxNode: AudioBufferSourceNode | null = null;

function el<T extends HTMLElement>(id: string): T {
  return document.getElementById(id) as T;
}

const presetSelect = el<HTMLSelectElement>('preset-select');
const compileBadge = el<HTMLSpanElement>('compile-badge');
const errorBanner = el<HTMLDivElement>('error-banner');
const sceneStats = el<HTMLDivElement>('scene-stats');
const canvas = el<HTMLCanvasElement>('preview-canvas');
const ctx2d = canvas.getContext('2d')!;
const perfPill = el<HTMLSpanElement>('perf-pill');
const timecode = el<HTMLSpanElement>('timecode');
const scrubber = el<HTMLInputElement>('scrubber');
const btnPlay = el<HTMLButtonElement>('btn-play');
const btnAudio = el<HTMLButtonElement>('btn-audio');
const speedSelect = el<HTMLSelectElement>('speed-select');
const scaleSelect = el<HTMLSelectElement>('scale-select');
const aspectOverride = el<HTMLSelectElement>('aspect-override');
const srtInput = el<HTMLTextAreaElement>('srt-input');
const srtStyle = el<HTMLSelectElement>('srt-style');
const srtScale = el<HTMLInputElement>('srt-scale');
const assetList = el<HTMLDivElement>('asset-list');
const dropZone = el<HTMLDivElement>('drop-zone');
const fileInput = el<HTMLInputElement>('file-input');
const exportOverlay = el<HTMLDivElement>('export-overlay');
const exportLabel = el<HTMLDivElement>('export-label');
const exportFill = el<HTMLDivElement>('export-fill');

// Populate presets
for (const p of PRESETS) {
  const opt = document.createElement('option');
  opt.value = p.id;
  opt.textContent = p.label;
  presetSelect.appendChild(opt);
}

let editorView: EditorView;

function setError(err: CompileErrorJson | null): void {
  if (!err) {
    errorBanner.classList.add('hidden');
    errorBanner.textContent = '';
    compileBadge.textContent = 'OK';
    compileBadge.className = 'compile-badge ok';
    editorView.dispatch(setDiagnostics(editorView.state, []));
    return;
  }
  compileBadge.textContent = 'Error';
  compileBadge.className = 'compile-badge err';
  const loc = err.line != null ? `Line ${err.line}${err.column != null ? `:${err.column}` : ''}: ` : '';
  errorBanner.textContent = `${loc}${err.message}`;
  errorBanner.classList.remove('hidden');

  const doc = editorView.state.doc;
  const lineNo = Math.max(1, Math.min(doc.lines, err.line ?? 1));
  const lineInfo = doc.line(lineNo);
  const colOffset = Math.max(0, (err.column ?? 1) - 1);
  const from = Math.min(lineInfo.to, lineInfo.from + colOffset);
  const to = Math.max(from, Math.min(doc.length, lineInfo.to));
  if (to > from) {
    const diag: Diagnostic = {
      from,
      to,
      severity: 'error',
      message: err.message,
    };
    editorView.dispatch(setDiagnostics(editorView.state, [diag]));
  } else {
    editorView.dispatch(setDiagnostics(editorView.state, []));
  }
}

function resolvePreviewDims(scaleOverride?: number): [number, number] {
  const s = scaleOverride ?? state.scale;
  let baseW = state.meta.width;
  let baseH = state.meta.height;
  if (state.aspectOverride === '16:9') {
    baseW = 1920;
    baseH = 1080;
  } else if (state.aspectOverride === '9:16') {
    baseW = 1080;
    baseH = 1920;
  } else if (state.aspectOverride === '1:1') {
    baseW = 1080;
    baseH = 1080;
  }
  return [
    Math.max(128, Math.round(baseW * s)),
    Math.max(128, Math.round(baseH * s)),
  ];
}

function compileCurrent(): void {
  if (!state.wasmReady) return;
  const yaml = editorView.state.doc.toString();
  try {
    const json = compile_yaml(yaml);
    const parsed = JSON.parse(json) as Partial<ParsedSceneMeta>;
    state.sceneJson = json;
    state.meta = {
      width: parsed.width ?? 1920,
      height: parsed.height ?? 1080,
      fps: parsed.fps ?? 30,
      duration: Math.max(0.1, parsed.duration ?? 4.0),
      theme: parsed.theme ?? 'kurzgesagt_vector',
      title: parsed.title ?? 'Untitled',
    };
    state.sfxDirty = true;
    scrubber.max = String(state.meta.duration);
    scrubber.step = String(1 / state.meta.fps);
    if (state.currentTime > state.meta.duration) {
      state.currentTime = 0;
    }
    setError(null);
    sceneStats.textContent = `${state.meta.title}  ·  ${state.meta.width}×${state.meta.height} @ ${state.meta.fps}fps  ·  ${state.meta.duration.toFixed(2)}s  ·  theme: ${state.meta.theme}`;
    renderFrame(state.currentTime);
  } catch (raw) {
    const txt = String(raw);
    try {
      const obj = JSON.parse(txt) as CompileErrorJson;
      setError(obj);
    } catch {
      setError({ message: txt, line: null, column: null });
    }
  }
}

function renderFrame(t: number, targetCanvas: HTMLCanvasElement = canvas, scaleOverride?: number): void {
  if (!state.wasmReady || !state.sceneJson) return;
  const [w, h] = resolvePreviewDims(scaleOverride);
  if (targetCanvas.width !== w || targetCanvas.height !== h) {
    targetCanvas.width = w;
    targetCanvas.height = h;
  }
  const t0 = performance.now();
  try {
    const rgba = render_frame_rgba(
      state.sceneJson,
      srtInput.value,
      t,
      w,
      h,
      state.themeOverride === 'auto' ? undefined : state.themeOverride,
      srtStyle.value,
      parseFloat(srtScale.value) || 1.0,
    );
    const imgData = new ImageData(new Uint8ClampedArray(rgba), w, h);
    const targetCtx = targetCanvas === canvas ? ctx2d : targetCanvas.getContext('2d')!;
    targetCtx.putImageData(imgData, 0, 0);
  } catch (err) {
    console.error('render_frame_rgba failed:', err);
  }
  const dt = performance.now() - t0;
  if (targetCanvas === canvas) {
    perfPill.textContent = `${dt.toFixed(0)} ms`;
    timecode.textContent = `${t.toFixed(2)}s / ${state.meta.duration.toFixed(2)}s`;
    scrubber.value = String(t);
  }
}

function ensureSfxBytes(): Uint8Array | null {
  if (!state.sceneJson) return null;
  if (state.sfxDirty || !state.sfxWav) {
    try {
      state.sfxWav = synthesize_sfx_wav(state.sceneJson, -4.0);
      state.sfxDirty = false;
    } catch (e) {
      console.warn('Foley synthesis failed:', e);
      return null;
    }
  }
  return state.sfxWav;
}

function stopFoley(): void {
  try {
    sfxNode?.stop();
  } catch {
    // ignore
  }
  sfxNode = null;
}

async function startFoley(offsetSec: number): Promise<void> {
  stopFoley();
  if (!state.audioEnabled) return;
  const wav = ensureSfxBytes();
  if (!wav) return;
  try {
    if (!audioCtx) audioCtx = new AudioContext();
    await audioCtx.resume();
    const buf = await audioCtx.decodeAudioData(wav.slice().buffer);
    const src = audioCtx.createBufferSource();
    src.buffer = buf;
    src.playbackRate.value = state.speed;
    src.connect(audioCtx.destination);
    src.start(0, Math.max(0, Math.min(buf.duration - 0.01, offsetSec)));
    sfxNode = src;
  } catch (e) {
    console.warn('Audio playback error:', e);
  }
}

function setPlaying(next: boolean): void {
  state.playing = next;
  btnPlay.textContent = next ? '⏸ Pause' : '▶ Play';
  if (next) {
    state.lastTickMs = performance.now();
    void startFoley(state.currentTime);
    state.rafId = requestAnimationFrame(tick);
  } else {
    cancelAnimationFrame(state.rafId);
    stopFoley();
  }
}

function tick(now: number): void {
  if (!state.playing) return;
  const dt = Math.min(0.1, (now - state.lastTickMs) / 1000);
  state.lastTickMs = now;
  state.currentTime += dt * state.speed;
  if (state.currentTime >= state.meta.duration) {
    state.currentTime = 0;
    if (state.audioEnabled) {
      void startFoley(0);
    }
  }
  renderFrame(state.currentTime);
  state.rafId = requestAnimationFrame(tick);
}

function setEditorText(yaml: string): void {
  editorView.dispatch({
    changes: { from: 0, to: editorView.state.doc.length, insert: yaml },
  });
}

function loadPreset(id: string): void {
  const p = PRESETS.find((x) => x.id === id) ?? PRESETS[0];
  presetSelect.value = p.id;
  srtInput.value = p.srt ?? '';
  state.currentTime = 0;
  setEditorText(p.yaml);
  compileCurrent();
}

function renderAssetList(): void {
  assetList.innerHTML = '';
  for (const a of state.assets) {
    const row = document.createElement('div');
    row.className = 'asset-item';
    const badge = document.createElement('span');
    badge.className = 'asset-kind';
    badge.textContent = a.kind;
    const name = document.createElement('span');
    name.className = 'asset-name';
    name.textContent = `${a.name} (${a.info})`;
    const copyBtn = document.createElement('button');
    copyBtn.className = 'btn btn-ghost';
    copyBtn.textContent = 'Copy key';
    copyBtn.onclick = () => navigator.clipboard?.writeText(`mem://${a.name}`);
    const rmBtn = document.createElement('button');
    rmBtn.className = 'btn btn-ghost';
    rmBtn.textContent = '✕';
    rmBtn.onclick = () => {
      if (a.kind === 'vo' || a.kind === 'bgm') {
        register_audio(a.kind, new Uint8Array());
      } else {
        remove_asset(a.name);
      }
      state.assets = state.assets.filter((x) => x !== a);
      renderAssetList();
      compileCurrent();
    };
    row.append(badge, name, copyBtn, rmBtn);
    assetList.appendChild(row);
  }
}

async function handleFiles(files: FileList | null): Promise<void> {
  if (!files || !state.wasmReady) return;
  for (const file of Array.from(files)) {
    const lower = file.name.toLowerCase();
    if (lower.endsWith('.srt')) {
      srtInput.value = await file.text();
      renderFrame(state.currentTime);
      continue;
    }
    const bytes = new Uint8Array(await file.arrayBuffer());
    try {
      if (lower.endsWith('.wav')) {
        const track: 'vo' | 'bgm' = lower.includes('bgm') || lower.includes('music') ? 'bgm' : 'vo';
        const dur = register_audio(track, bytes);
        state.assets = state.assets.filter((a) => a.kind !== track);
        state.assets.push({ name: file.name, kind: track, info: `${dur.toFixed(1)}s` });
      } else {
        const kind = register_asset(file.name, bytes) as 'png' | 'svg';
        state.assets = state.assets.filter((a) => a.name !== file.name);
        state.assets.push({ name: file.name, kind, info: `${(bytes.length / 1024).toFixed(1)} KB` });
      }
    } catch (e) {
      setError({ message: `Asset '${file.name}': ${String(e)}`, line: null, column: null });
    }
  }
  renderAssetList();
  compileCurrent();
}

function wireUi(): void {
  // Editor
  editorView = new EditorView({
    state: EditorState.create({
      doc: PRESETS[0].yaml,
      extensions: [
        basicSetup,
        yamlLang(),
        oneDark,
        EditorView.updateListener.of((u) => {
          if (u.docChanged) {
            clearTimeout(state.compileTimer);
            state.compileTimer = window.setTimeout(compileCurrent, 200);
          }
        }),
      ],
    }),
    parent: el('yaml-editor'),
  });

  // Tabs
  document.querySelectorAll<HTMLButtonElement>('.tab').forEach((btn) => {
    btn.addEventListener('click', () => {
      document.querySelectorAll('.tab').forEach((b) => b.classList.remove('active'));
      document.querySelectorAll('.tab-panel').forEach((p) => p.classList.remove('active'));
      btn.classList.add('active');
      el(`panel-${btn.dataset.tab}`).classList.add('active');
    });
  });

  presetSelect.addEventListener('change', () => loadPreset(presetSelect.value));

  el('btn-share').addEventListener('click', async () => {
    const hash = await encodeShareHash(editorView.state.doc.toString());
    history.replaceState(null, '', hash);
    await navigator.clipboard?.writeText(location.href).catch(() => {});
    const btn = el<HTMLButtonElement>('btn-share');
    btn.textContent = '✓ Copied URL';
    setTimeout(() => (btn.textContent = 'Share Link'), 1400);
  });

  // Theme pills
  document.querySelectorAll<HTMLButtonElement>('#theme-pills .pill').forEach((pill) => {
    pill.addEventListener('click', () => {
      document.querySelectorAll('#theme-pills .pill').forEach((p) => p.classList.remove('active'));
      pill.classList.add('active');
      state.themeOverride = pill.dataset.theme ?? 'auto';
      renderFrame(state.currentTime);
    });
  });

  aspectOverride.addEventListener('change', () => {
    state.aspectOverride = aspectOverride.value;
    renderFrame(state.currentTime);
  });

  scaleSelect.addEventListener('change', () => {
    state.scale = parseFloat(scaleSelect.value) || 0.5;
    renderFrame(state.currentTime);
  });

  srtInput.addEventListener('input', () => renderFrame(state.currentTime));
  srtStyle.addEventListener('change', () => renderFrame(state.currentTime));
  srtScale.addEventListener('change', () => renderFrame(state.currentTime));

  // Transport
  btnPlay.addEventListener('click', () => setPlaying(!state.playing));
  el('btn-prev').addEventListener('click', () => {
    setPlaying(false);
    state.currentTime = Math.max(0, state.currentTime - 1 / state.meta.fps);
    renderFrame(state.currentTime);
  });
  el('btn-next').addEventListener('click', () => {
    setPlaying(false);
    state.currentTime = Math.min(state.meta.duration, state.currentTime + 1 / state.meta.fps);
    renderFrame(state.currentTime);
  });
  scrubber.addEventListener('input', () => {
    state.currentTime = parseFloat(scrubber.value) || 0;
    renderFrame(state.currentTime);
    if (state.playing && state.audioEnabled) {
      void startFoley(state.currentTime);
    }
  });
  speedSelect.addEventListener('change', () => {
    state.speed = parseFloat(speedSelect.value) || 1.0;
    if (state.playing && state.audioEnabled) void startFoley(state.currentTime);
  });
  btnAudio.addEventListener('click', () => {
    state.audioEnabled = !state.audioEnabled;
    btnAudio.classList.toggle('active', state.audioEnabled);
    if (state.playing) {
      if (state.audioEnabled) void startFoley(state.currentTime);
      else stopFoley();
    }
  });

  // Assets drag/drop
  el('btn-pick-files').addEventListener('click', () => fileInput.click());
  fileInput.addEventListener('change', () => void handleFiles(fileInput.files));
  dropZone.addEventListener('dragover', (e) => {
    e.preventDefault();
    dropZone.classList.add('dragover');
  });
  dropZone.addEventListener('dragleave', () => dropZone.classList.remove('dragover'));
  dropZone.addEventListener('drop', (e) => {
    e.preventDefault();
    dropZone.classList.remove('dragover');
    void handleFiles(e.dataTransfer?.files ?? null);
  });

  // Exports
  el('btn-export-png').addEventListener('click', () => {
    const tmp = document.createElement('canvas');
    renderFrame(state.currentTime, tmp, 1.0);
    downloadCanvasPng(tmp, `${state.meta.title.replace(/[^a-z0-9]+/gi, '_') || 'ink_frame'}.png`);
  });

  el('btn-export-webm').addEventListener('click', async () => {
    setPlaying(false);
    exportOverlay.classList.remove('hidden');
    exportFill.style.width = '0%';
    exportLabel.textContent = 'Preparing WebM export…';
    const tmp = document.createElement('canvas');
    try {
      await exportWebM({
        canvas: tmp,
        duration: state.meta.duration,
        fps: Math.min(30, state.meta.fps),
        renderAt: (t) => renderFrame(t, tmp, Math.min(0.75, state.scale)),
        sfxWavBytes: ensureSfxBytes(),
        onProgress: (pct, label) => {
          exportFill.style.width = `${pct.toFixed(1)}%`;
          exportLabel.textContent = label;
        },
        filename: `${state.meta.title.replace(/[^a-z0-9]+/gi, '_') || 'ink_video'}.webm`,
      });
    } catch (e) {
      setError({ message: `WebM export failed: ${String(e)}`, line: null, column: null });
    } finally {
      exportOverlay.classList.add('hidden');
    }
  });

  // Keyboard shortcuts
  window.addEventListener('keydown', (e) => {
    const tag = (e.target as HTMLElement)?.tagName;
    if (tag === 'TEXTAREA' || tag === 'INPUT' || (e.target as HTMLElement)?.closest('.cm-editor')) {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
        e.preventDefault();
        el<HTMLButtonElement>('btn-export-png').click();
      }
      return;
    }
    if (e.code === 'Space') {
      e.preventDefault();
      setPlaying(!state.playing);
    } else if (e.key === 'ArrowLeft') {
      e.preventDefault();
      el<HTMLButtonElement>('btn-prev').click();
    } else if (e.key === 'ArrowRight') {
      e.preventDefault();
      el<HTMLButtonElement>('btn-next').click();
    } else if (e.key.toLowerCase() === 't') {
      const idx = (THEME_ORDER.indexOf(state.themeOverride) + 1) % THEME_ORDER.length;
      state.themeOverride = THEME_ORDER[idx];
      document.querySelectorAll<HTMLButtonElement>('#theme-pills .pill').forEach((p) => {
        p.classList.toggle('active', p.dataset.theme === state.themeOverride);
      });
      renderFrame(state.currentTime);
    }
  });
}

async function loadOptionalFonts(): Promise<void> {
  const fonts: Array<[string, string]> = [
    ['bold', './fonts/Inter-Bold.ttf'],
    ['regular', './fonts/Inter-Regular.ttf'],
    ['mono', './fonts/JetBrainsMono-Regular.ttf'],
    ['bangla', './fonts/NotoSansBengali-Bold.ttf'],
  ];
  await Promise.all(
    fonts.map(async ([slot, url]) => {
      try {
        const res = await fetch(url);
        if (res.ok) {
          const buf = new Uint8Array(await res.arrayBuffer());
          init_font(slot, buf);
        }
      } catch {
        // Optional font not bundled
      }
    }),
  );
}

async function boot(): Promise<void> {
  wireUi();
  try {
    await initWasm();
    state.wasmReady = true;
    el('engine-version').textContent = `v${engine_version()}`;
    await loadOptionalFonts();
    const shared = await decodeShareHash(location.hash);
    if (shared) {
      setEditorText(shared);
      compileCurrent();
    } else {
      loadPreset('lorenz');
    }
  } catch (e) {
    setError({ message: `Failed to initialize WebAssembly engine: ${String(e)}`, line: null, column: null });
    sceneStats.textContent = 'WASM initialization failed.';
  }
}

void boot();
