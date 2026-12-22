export type View = { start: number; span: number };

export function viewport(duration: number, requested: number, anchor: number, fraction = 0.5): View {
  const span = Math.min(duration, Math.max(0.1, requested));
  const start = Math.max(0, Math.min(duration - span, anchor - span * fraction));
  return { start, span };
}

export function fitSelection(duration: number, from: number, to: number): View {
  return viewport(duration, (to - from) * 1.2, (from + to) / 2);
}

// Keep labels on absolute time boundaries while panning.
export function ruler({ start, span }: View, width: number) {
  if (!span || !width) return [];
  const target = span * 100 / width;
  const unit = 10 ** Math.floor(Math.log10(target));
  const step = target >= 10 && target <= 3600
    ? [10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600].find(s => s >= target)!
    : unit * [1, 2, 5, 10].find(s => s * unit >= target)!;
  const ticks = [];
  for (let i = Math.ceil(start * 5 / step); i * step / 5 <= start + span; i++) {
    const time = i * step / 5;
    ticks.push({ time, major: i % 5 === 0 });
  }
  return ticks;
}

export function timecode(seconds: number) {
  const ms = Math.round(seconds * 1000);
  const minutes = Math.floor(ms / 60000);
  const hours = Math.floor(minutes / 60);
  const prefix = hours ? hours + ":" : "";
  return prefix + String(minutes % 60).padStart(2, "0") + ":" +
    String(Math.floor(ms / 1000) % 60).padStart(2, "0") + "." +
    String(ms % 1000).padStart(3, "0");
}

export function parseTimecode(value: string): number | null {
  const parts = value.trim().split(":");
  if (parts.length > 3 || !/^\d+(?:\.\d{1,3})?$/.test(parts.at(-1)!)) return null;
  if (parts.slice(0, -1).some(part => !/^\d+$/.test(part))) return null;
  if (parts.slice(1).some(part => Number(part) >= 60)) return null;
  const seconds = parts.reduce((total, part) => total * 60 + Number(part), 0);
  return Number.isFinite(seconds) ? seconds : null;
}

export type Clip = { start: number; end: number; name?: string };

export function moveClip(clip: Clip, delta: number, duration: number): Clip {
  const offset = Math.max(-clip.start, Math.min(delta, duration - clip.end));
  return { start: clip.start + offset, end: clip.end + offset };
}

export type Peaks = { values: number[]; interval: number };

export function visiblePeaks(peaks: Peaks, view: View, width: number) {
  const result = new Uint8Array(width);
  const from = view.start / peaks.interval;
  const step = view.span / peaks.interval / width;
  for (let x = 0; x < width; x++) {
    const end = Math.min(peaks.values.length, Math.ceil(from + (x + 1) * step));
    for (let i = Math.floor(from + x * step); i < end; i++) {
      result[x] = Math.max(result[x], peaks.values[i]);
    }
  }
  return result;
}

// Prefer editorial boundaries to the frame grid. Only use the grid when
// individual frames are distinguishable at this zoom.
export function snapOffset(edges: number[], targets: number[], secondsPerPixel: number, fps: number) {
  let nearest = Infinity;
  for (const edge of edges) {
    for (const target of targets) {
      const offset = target - edge;
      if (Math.abs(offset) < Math.abs(nearest)) nearest = offset;
    }
  }
  if (Math.abs(nearest) <= 6 * secondsPerPixel) return nearest;
  if (fps > 0 && secondsPerPixel * fps <= 0.25) {
    const offset = Math.round(edges[0] * fps) / fps - edges[0];
    if (Math.abs(offset) <= 6 * secondsPerPixel) return offset;
  }
  return 0;
}
