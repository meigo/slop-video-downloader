import { expect, test } from "vitest";
import { record, type History } from "./history";

test("history snapshots names and discards redo when an edit branches", () => {
  const edit = { start: 0, end: 4, clips: [{ start: 0, end: 1, name: "One" }] };
  const initial = record({ entries: [], index: -1 }, edit);
  expect(record(initial, edit)).toBe(initial);
  edit.clips[0].name = "Two";
  const renamed = record(initial, edit);
  expect(renamed.entries[0].clips[0].name).toBe("One");
  const branch = record({ ...renamed, index: 0 }, { ...edit, end: 5 });
  expect(branch.entries.map(e => e.end)).toEqual([4, 5]);
});

test("history retains the latest hundred edits", () => {
  let history: History = { entries: [], index: -1 };
  for (let i = 0; i < 120; i++) history = record(history, { start: i, end: 200, clips: [] });
  expect(history.index).toBe(99);
  expect(history.entries[0].start).toBe(20);
});
