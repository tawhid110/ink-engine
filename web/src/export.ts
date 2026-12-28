/** Download a canvas snapshot as PNG or export real-time WebM (with optional Foley audio). */

export function downloadCanvasPng(canvas: HTMLCanvasElement, filename: string): void {
  canvas.toBlob((blob) => {
    if (!blob) return;
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = filename;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }, 'image/png');
}

export async function exportWebM(options: {
  canvas: HTMLCanvasElement;
  duration: number;
  fps: number;
  renderAt: (t: number) => void;
  sfxWavBytes?: Uint8Array | null;
  onProgress: (pct: number, label: string) => void;
  filename: string;
}): Promise<void> {
  const { canvas, duration, fps, renderAt, sfxWavBytes, onProgress, filename } = options;
  if (typeof MediaRecorder === 'undefined') {
    throw new Error('MediaRecorder API is not supported in this browser.');
  }

  const stream = canvas.captureStream(fps);
  let audioCtx: AudioContext | null = null;
  let audioSource: AudioBufferSourceNode | null = null;

  if (sfxWavBytes && sfxWavBytes.byteLength > 44) {
    try {
      audioCtx = new AudioContext();
      const copy = sfxWavBytes.slice().buffer;
      const decoded = await audioCtx.decodeAudioData(copy);
      const dest = audioCtx.createMediaStreamDestination();
      audioSource = audioCtx.createBufferSource();
      audioSource.buffer = decoded;
      audioSource.connect(dest);
      for (const track of dest.stream.getAudioTracks()) {
        stream.addTrack(track);
      }
    } catch {
      // Fallback to silent video track if Web Audio decode fails.
    }
  }

  const mimeCandidates = [
    'video/webm;codecs=vp9,opus',
    'video/webm;codecs=vp8,opus',
    'video/webm;codecs=vp9',
    'video/webm;codecs=vp8',
    'video/webm',
  ];
  const mimeType = mimeCandidates.find((m) => MediaRecorder.isTypeSupported(m)) ?? '';
  const recorder = new MediaRecorder(
    stream,
    mimeType ? { mimeType, videoBitsPerSecond: 4_500_000 } : undefined,
  );
  const chunks: BlobPart[] = [];
  recorder.ondataavailable = (ev) => {
    if (ev.data && ev.data.size > 0) chunks.push(ev.data);
  };

  const done = new Promise<Blob>((resolve) => {
    recorder.onstop = () => resolve(new Blob(chunks, { type: mimeType || 'video/webm' }));
  });

  renderAt(0);
  recorder.start(100);
  if (audioSource && audioCtx) {
    await audioCtx.resume();
    audioSource.start(0);
  }

  const totalFrames = Math.max(1, Math.round(duration * fps));
  const frameMs = 1000 / fps;
  for (let f = 0; f < totalFrames; f++) {
    const t = f / fps;
    const t0 = performance.now();
    renderAt(t);
    const pct = Math.min(100, ((f + 1) / totalFrames) * 100);
    onProgress(pct, `Exporting WebM… frame ${f + 1}/${totalFrames}`);
    const elapsed = performance.now() - t0;
    const wait = Math.max(0, frameMs - elapsed);
    if (wait > 1) {
      await new Promise((r) => setTimeout(r, wait));
    } else {
      await new Promise((r) => setTimeout(r, 0));
    }
  }

  recorder.stop();
  try {
    audioSource?.stop();
  } catch {
    // ignore already stopped
  }
  const blob = await done;
  if (audioCtx) {
    await audioCtx.close().catch(() => {});
  }

  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 2000);
}
