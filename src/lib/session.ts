import type { Clip, View } from "./timeline";
import { isSupportedUrl } from "./source";
import type { ExportKind } from "./types";

export type Session = {
  url: string;
  id: string;
  duration: number;
  selection: Clip;
  clips: Clip[];
  view: View;
  maxHeight: number | null;
  includeAudio: boolean;
  exportKind: ExportKind;
  savePath: string;
};

const key = "slop-downloader.edit.v1";

function recent(): Session[] {
  let value;
  try {
    value = JSON.parse(localStorage.getItem(key) ?? "[]");
  } catch {
    return [];
  }
  // The first version stored only the most recent session.
  return Array.isArray(value) ? value : [value];
}

export function readSession(source?: string): Session | null {
  try {
    const data = recent().find(item => item && (!source || item.url === source));
    if (!data || typeof data.url !== "string" || (!data.url.startsWith("local:") && !isSupportedUrl(data.url))) return null;
    const valid = (c: Clip) => (c.name === undefined || typeof c.name === "string") && Number.isFinite(c.start) && Number.isFinite(c.end)
      && c.start >= 0 && c.start < c.end && c.end <= data.duration;
    if (!Number.isFinite(data.duration) || !valid(data.selection)
      || !Array.isArray(data.clips) || !data.clips.every(valid)
      || !Number.isFinite(data.view.start) || !Number.isFinite(data.view.span)
      || ![null, 480, 720, 1080].includes(data.maxHeight)
      || typeof data.savePath !== "string" || typeof data.includeAudio !== "boolean"
      || !["video", "audio"].includes(data.exportKind)) return null;
    return data;
  } catch {
    return null;
  }
}

export function saveSession(data: Session) {
  try {
    const others = recent().filter(item => item && item.url !== data.url);
    localStorage.setItem(key, JSON.stringify([data, ...others.slice(0, 9)]));
  } catch {
    // Editing still works when local storage is unavailable.
  }
}
