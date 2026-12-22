import type { Clip } from "./timeline";

export type Edit = { start: number; end: number; clips: Clip[] };
export type History = { entries: Edit[]; index: number };

export function sameSelections(a: Clip[], b: Clip[]) {
  return a.length === b.length && a.every((clip, i) =>
    clip.start === b[i].start && clip.end === b[i].end && clip.name === b[i].name
  );
}

export function record(history: History, edit: Edit): History {
  const last = history.entries[history.index];
  if (last && last.start === edit.start && last.end === edit.end &&
      sameSelections(last.clips, edit.clips)) return history;
  const entries = history.entries.slice(0, history.index + 1).slice(-99);
  entries.push({ ...edit, clips: edit.clips.map(c => ({ ...c })) });
  return { entries, index: entries.length - 1 };
}
