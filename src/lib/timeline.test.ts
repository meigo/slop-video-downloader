import { expect, test } from "vitest";
import { snapOffset, moveClip, visiblePeaks, parseTimecode, viewport, fitSelection, ruler, timecode } from "./timeline";

test("zoom keeps the pointer anchored and clamps both ends", () => {
  expect(viewport(100, 20, 40, 0.25)).toEqual({ start: 35, span: 20 });
  expect(viewport(100, 200, 80)).toEqual({ start: 0, span: 100 });
  expect(viewport(100, 20, 99).start).toBe(80);
});

test("selection gets padding even on long videos", () => {
  expect(fitSelection(7200, 300, 310)).toEqual({ start: 299, span: 12 });
  expect(fitSelection(100, 90, 100)).toEqual({ start: 88, span: 12 });
  expect(fitSelection(1, 0, 0.01).span).toBe(0.1);
});

test("ruler scales to subsecond ranges and rolls over cleanly", () => {
  const ticks = ruler({ start: 3599.95, span: 0.1 }, 800);
  expect(ticks.filter(t => t.major).length).toBeGreaterThan(3);
  expect(timecode(3599.9999)).toBe("1:00:00.000");
  expect(ruler({ start: 0, span: 0 }, 800)).toEqual([]);
});

test("timecode editor accepts seconds or clock time and rejects invalid fields", () => {
  expect(parseTimecode("90.25")).toBe(90.25);
  expect(parseTimecode("01:30.250")).toBe(90.25);
  expect(parseTimecode(timecode(3661.123))).toBeCloseTo(3661.123);
  for (const bad of ["", "-1", "1:60", "2::3", "1.5:15", "1:2:3:4"])
    expect(parseTimecode(bad)).toBeNull();
});

test("moving a clip preserves its length at both boundaries", () => {
  const clip = { start: 5, end: 8 };
  expect(moveClip(clip, -10, 12)).toEqual({ start: 0, end: 3 });
  expect(moveClip(clip, 20, 12)).toEqual({ start: 9, end: 12 });
  expect(moveClip(clip, 0.125, 12)).toEqual({ start: 5.125, end: 8.125 });
});

test("waveform aggregates peaks at overview scale and follows the zoomed view", () => {
  const peaks = { values: [5, 95, 4, 12], interval: 0.25 };
  expect([...visiblePeaks(peaks, { start: 0, span: 1 }, 2)]).toEqual([95, 12]);
  expect([...visiblePeaks(peaks, { start: 0.5, span: 0.5 }, 4)]).toEqual([4, 4, 12, 12]);
});

test("snaps the nearest edge and uses frames only at fine zoom", () => {
  expect(snapOffset([3, 5], [3.04, 4.99], 0.01, 24)).toBeCloseTo(-0.01);
  expect(snapOffset([3.01], [], 0.005, 24)).toBeCloseTo(-0.01);
  expect(snapOffset([3.01], [], 0.05, 24)).toBe(0);
  expect(snapOffset([3.01], [3.03], 0.005, 24)).toBeCloseTo(0.02);
});
