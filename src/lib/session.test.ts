import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { readSession, saveSession, type Session } from "./session";

const session: Session = {
  url: "local:/Movies/demo.mp4", id: "sample", duration: 10,
  selection: { start: 2, end: 4 }, clips: [{ start: 2, end: 4, name: "First" }],
  view: { start: 1, span: 5 }, maxHeight: null, includeAudio: true,
  exportKind: "video", savePath: "/Movies",
};

beforeEach(() => {
  const values = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => values.set(key, value),
  });
});
afterEach(() => { vi.unstubAllGlobals(); });

test("switching between a file and URL preserves both edits", () => {
  saveSession(session);
  const remote = { ...session, url: "https://vimeo.com/123456", clips: [] };
  saveSession(remote);
  expect(readSession()).toEqual(remote);
  expect(readSession(session.url)).toEqual(session);
});

test("recent edits have a ten-source limit and updates move to the front", () => {
  for (let i = 0; i < 10; i++) saveSession({ ...session, url: "local:" + i });
  saveSession({ ...session, url: "local:0", exportKind: "audio" });
  saveSession(session);
  expect(readSession("local:0")?.exportKind).toBe("audio");
  expect(readSession("local:1")).toBeNull();
});

test("reads older single-session data and ignores invalid selections", () => {
  localStorage.setItem("slop-downloader.edit.v1", JSON.stringify(session));
  expect(readSession()).toEqual(session);
  saveSession({ ...session, selection: { start: 5, end: 3 } });
  expect(readSession()).toBeNull();
});

test("the next edit can recover a malformed session store", () => {
  localStorage.setItem("slop-downloader.edit.v1", "{");
  expect(readSession()).toBeNull();
  saveSession(session);
  expect(readSession()).toEqual(session);
});
