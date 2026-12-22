<script lang="ts">
  import Undo from "@lucide/svelte/icons/undo-2";
  import Redo from "@lucide/svelte/icons/redo-2";
  import Bookmark from "@lucide/svelte/icons/bookmark";
  import BookmarkCheck from "@lucide/svelte/icons/bookmark-check";
  import Plus from "@lucide/svelte/icons/plus";
  import Minus from "@lucide/svelte/icons/minus";
  import Magnet from "@lucide/svelte/icons/magnet";
  import LocateFixed from "@lucide/svelte/icons/locate-fixed";
  import ScanSearch from "@lucide/svelte/icons/scan-search";
  import Maximize from "@lucide/svelte/icons/maximize-2";
  import HoverFrame from "./HoverFrame.svelte";
  import Waveform from "./Waveform.svelte";
  import { snapOffset, moveClip, type Peaks, type View, type Clip } from "$lib/timeline";
  import Filmstrip from "./Filmstrip.svelte";
  import type { PreviewResult } from "$lib/types";
  import ArrowLeftToLine from "@lucide/svelte/icons/arrow-left-to-line";
  import ArrowRightToLine from "@lucide/svelte/icons/arrow-right-to-line";
  import Repeat from "@lucide/svelte/icons/repeat";
  import SkipBack from "@lucide/svelte/icons/skip-back";
  import SkipForward from "@lucide/svelte/icons/skip-forward";
  import { viewport, fitSelection, ruler, timecode } from "$lib/timeline";

  type DragMode = "playhead" | "in" | "out";

  interface Props {
    clips: Clip[];
    canUndo: boolean;
    canRedo: boolean;
    exporting: boolean;
    travel: (direction: number) => void;
    addClip: () => void;
    fps: number;
    editing: boolean;
    view: View;
    peaks: Peaks | null;
    preview: PreviewResult | null;
    playing: boolean;
    duration: number;
    currentTime: number;
    inPoint: number;
    outPoint: number;
    /** True while selection-loop playback is active. */
    selectionPlaying?: boolean;
    onSeek?: (t: number) => void;
    onSetIn?: () => void;
    onSetOut?: () => void;
    onJumpToIn?: () => void;
    onJumpToOut?: () => void;
    onPlaySelection?: () => void;
    onInOutChange?: (inPoint: number, outPoint: number) => void;
  }

  let {
    peaks,
    canUndo, canRedo, exporting, travel, addClip,
    clips, fps, editing = $bindable(),
    view = $bindable(),
    preview,
    playing,
    duration,
    currentTime = $bindable(),
    inPoint = $bindable(),
    outPoint = $bindable(),
    selectionPlaying = false,
    onSeek,
    onSetIn,
    onSetOut,
    onJumpToIn,
    onJumpToOut,
    onPlaySelection,
    onInOutChange,
  }: Props = $props();

  let trackEl = $state<HTMLDivElement | null>(null);
  let dragMode = $state<DragMode | null>(null);
  let hoverMode = $state<DragMode | null>(null);

  const ICON = 16;
  /**
   * Grab half-width in CSS pixels. Thin markers stay readable on long videos;
   * hit testing uses this larger radius (standard scrubber pattern).
   */
  const HIT_HALF_PX = 8;

  let width = $state(0);
  let moving = $state<{ x: number; clip: Clip } | null>(null);
  const scale = $derived(view.span ? duration / view.span : 1);
  const maxZoom = $derived(Math.max(1, duration / 0.1));
  const ticks = $derived(ruler(view, width));

  function pct(t: number) {
    if (!view.span) return 0;
    if (t === view.start + view.span) return 100;
    return (t - view.start) / view.span * 100;
  }

  function zoom(factor: number, fraction?: number) {
    const play = pct(currentTime) / 100;
    const pivot = fraction ?? (play >= 0 && play <= 1 ? play : 0.5);
    view = viewport(duration, view.span / factor, view.start + pivot * view.span, pivot);
  }

  function pan(start: number) {
    const next = viewport(duration, view.span, start, 0);
    if (next.start !== view.start) view = next;
  }

  let panning = $state<{ x: number; start: number } | null>(null);
  let follow = $state(true);

  $effect(() => {
    if (playing && follow && !dragMode && !panning && !moving && scale > 1 && (playPct < 0 || playPct > 100)) {
      pan(currentTime - view.span * 0.1);
    }
  });

  export function shortcut(key: string) {
    if (!duration) return false;
    switch (key) {
      case "+": case "=": zoom(2); break;
      case "-": zoom(0.5); break;
      case "0": view = viewport(duration, duration, 0); break;
      case "b": if (canSave) addClip(); break;
      case "f": if (outPoint > inPoint) view = fitSelection(duration, inPoint, outPoint); break;
      default: return false;
    }
    return true;
  }

  function wheel(event: WheelEvent) {
    if (!trackEl || !duration || dragMode || panning || moving) return;
    if (event.ctrlKey || event.metaKey) {
      const rect = trackEl.getBoundingClientRect();
      zoom(Math.exp(-event.deltaY * 0.01), (event.clientX - rect.left) / rect.width);
    } else if (scale > 1 && (event.deltaX || event.shiftKey)) {
      pan(view.start + (event.deltaX || event.deltaY) * view.span / width);
    } else return;
    event.preventDefault();
  }

  function timeFromClientX(clientX: number): number {
    if (!trackEl || !(duration > 0)) return 0;
    const rect = trackEl.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    return view.start + ratio * view.span;
  }

  /** Full-timeline seek — not limited to in/out (selection is for export only). */
  function applySeek(t: number) {
    const max = Math.max(0, duration);
    const clamped = Math.min(Math.max(0, t), max);
    currentTime = clamped;
    onSeek?.(clamped);
  }

  // Keep the opposite edge fixed when the pointer crosses it.
  function dragEdge(t: number) {
    if (dragMode === "in") inPoint = Math.max(0, Math.min(t, outPoint - 0.001));
    else outPoint = Math.min(duration, Math.max(t, inPoint + 0.001));
    onInOutChange?.(inPoint, outPoint);
  }

  /**
   * Pick what to drag when markers overlap.
   * Dual-band priority (common in NLEs):
   * - Upper band favors playhead
   * - Lower band favors in/out
   * Within a band, nearest marker in X wins if inside HIT_HALF_PX.
   * Empty track click → scrub playhead.
   */
  function markerAt(clientX: number, clientY: number): DragMode | null {
    if (!trackEl || !(duration > 0)) return null;

    const rect = trackEl.getBoundingClientRect();
    const x = clientX - rect.left;
    const y = clientY - rect.top;
    const w = Math.max(1, rect.width);
    const xOf = (t: number) => (pct(t) / 100) * w;
    const distX = (t: number) => pct(t) < 0 || pct(t) > 100 ? Infinity : Math.abs(x - xOf(t));

    const preferPlayhead = y < 26;

    type Cand = { mode: DragMode; dist: number; bias: number };
    const cands: Cand[] = [
      { mode: "in", dist: distX(inPoint), bias: preferPlayhead ? 4 : 0 },
      { mode: "out", dist: distX(outPoint), bias: preferPlayhead ? 4 : 0 },
      { mode: "playhead", dist: distX(currentTime), bias: preferPlayhead ? 0 : 4 },
    ];

    let best: Cand | null = null;
    let bestScore = Infinity;
    for (const c of cands) {
      if (c.dist > HIT_HALF_PX) continue;
      const score = c.dist + c.bias;
      if (score < bestScore) {
        bestScore = score;
        best = c;
      }
    }
    return best?.mode ?? null;
  }

  let snap = $state(true);
  let hoverX = $state<number | null>(null);
  const boundaries = $derived(clips.flatMap(c => [c.start, c.end]));

  function adjustment(edges: number[], shift: boolean) {
    if (!snap || shift || !width) return 0;
    const targets = dragMode === "playhead"
      ? [...boundaries, inPoint, outPoint]
      : [...boundaries, currentTime];
    return snapOffset(edges, targets, view.span / width, fps);
  }

  function onPointerDown(event: PointerEvent) {
    if (!duration || !trackEl || !event.isPrimary) return;
    hoverX = null;
    const marker = markerAt(event.clientX, event.clientY);
    const t = timeFromClientX(event.clientX);
    const onRange = t > inPoint && t < outPoint && outPoint - inPoint < duration &&
      event.clientY >= trackEl.getBoundingClientRect().bottom - 24;
    if (scale > 1 && (event.button === 1 || (event.button === 0 && event.shiftKey && !onRange && !marker))) {
      panning = { x: event.clientX, start: view.start };
      trackEl.setPointerCapture(event.pointerId);
      event.preventDefault();
      return;
    }
    if (event.button !== 0) return;
    if (marker !== "in" && marker !== "out" && onRange) {
      editing = true;
      moving = { x: event.clientX, clip: { start: inPoint, end: outPoint } };
      trackEl.setPointerCapture(event.pointerId);
      event.preventDefault();
      return;
    }
    dragMode = marker ?? "playhead";
    editing = dragMode !== "playhead";
    hoverMode = dragMode;
    trackEl.setPointerCapture(event.pointerId);
    if (dragMode === "playhead") handleDrag(event.clientX, event.shiftKey);
    event.preventDefault();
  }

  function onPointerMove(event: PointerEvent) {
    if (!event.isPrimary) return;
    if (moving) {
      const delta = (event.clientX - moving.x) * view.span / width;
      const offset = adjustment([moving.clip.start + delta, moving.clip.end + delta], event.shiftKey);
      const clip = moveClip(moving.clip, delta + offset, duration);
      inPoint = clip.start;
      outPoint = clip.end;
      onInOutChange?.(inPoint, outPoint);
      return;
    }
    if (panning) {
      pan(panning.start + (panning.x - event.clientX) * view.span / width);
      return;
    }
    if (dragMode) {
      handleDrag(event.clientX, event.shiftKey);
      return;
    }
    if (event.pointerType === "mouse" && trackEl) hoverX = event.clientX - trackEl.getBoundingClientRect().left;
    hoverMode = markerAt(event.clientX, event.clientY);
  }

  function onPointerLeave() {
    hoverX = null;
    if (!dragMode) hoverMode = null;
  }

  function onPointerUp(event: PointerEvent) {
    if ((!dragMode && !panning && !moving) || !trackEl || !event.isPrimary) return;
    if (moving && event.type === "pointerup" && Math.abs(event.clientX - moving.x) < 2) {
      inPoint = moving.clip.start;
      outPoint = moving.clip.end;
      applySeek(timeFromClientX(event.clientX));
    }
    editing = false;
    moving = null;
    panning = null;
    trackEl.releasePointerCapture(event.pointerId);
    dragMode = null;
  }

  function handleDrag(clientX: number, shift: boolean) {
    const raw = timeFromClientX(clientX);
    const t = Math.max(0, Math.min(duration, raw + adjustment([raw], shift)));
    if (dragMode === "playhead") {
      applySeek(t);
    } else if (dragMode) {
      dragEdge(t);
    }
  }

  function jumpToIn() {
    if (!(duration > 0)) return;
    if (onJumpToIn) onJumpToIn();
    else applySeek(inPoint);
  }

  function jumpToOut() {
    if (!(duration > 0)) return;
    if (onJumpToOut) onJumpToOut();
    else applySeek(outPoint);
  }

  const inPct = $derived(pct(inPoint));
  const outPct = $derived(pct(outPoint));
  const playPct = $derived(pct(currentTime));
  const rangeLeft = $derived(Math.max(0, inPct));
  const rangeWidth = $derived(Math.max(0, Math.min(100, outPct) - rangeLeft));
  const saved = $derived(clips.some(c => c.start === inPoint && c.end === outPoint));
  const canSave = $derived(!!preview && !editing && !exporting && outPoint > inPoint && !saved);
  const activeMode = $derived(dragMode ?? hoverMode);
</script>

<footer class="timeline" class:selection-live={selectionPlaying} aria-label="Timeline">
  <div class="tools" role="toolbar" aria-label="Timeline tools">
    <div role="group" aria-label="Selection playback">
      <button title="Jump to In" aria-label="Jump to In" disabled={!duration} onclick={jumpToIn}>
        <SkipBack size={ICON} />
      </button>
      <button title="Jump to Out" aria-label="Jump to Out" disabled={!duration} onclick={jumpToOut}>
        <SkipForward size={ICON} />
      </button>
      <button class="loop" title={selectionPlaying ? "Stop selection loop" : "Play selection on loop"}
        aria-label="Play selection" aria-pressed={selectionPlaying}
        disabled={outPoint <= inPoint && !selectionPlaying} onclick={() => onPlaySelection?.()}>
        <Repeat size={ICON} />
      </button>
    </div>
    <div role="group" aria-label="Trim">
      <button title="Set In (I)" aria-label="Set In" disabled={!duration} onclick={() => onSetIn?.()}>
        <ArrowLeftToLine size={ICON} />
      </button>
      <button title="Set Out (O)" aria-label="Set Out" disabled={!duration} onclick={() => onSetOut?.()}>
        <ArrowRightToLine size={ICON} />
      </button>
    </div>
    <button class="readout" title="Center timeline on playhead"
      disabled={scale <= 1} onclick={() => pan(currentTime - view.span / 2)}>
      <span class="clock" class:before={playPct < 0} class:after={playPct > 100}
        style:min-width="{timecode(duration).length}ch">{timecode(currentTime)}</span>
      <span class="total">/ {timecode(duration)}</span>
    </button>
    <div role="group" aria-label="Edit">
      <button title="Undo (⌘/Ctrl Z)" aria-label="Undo" disabled={!canUndo || exporting} onclick={() => travel(-1)}>
        <Undo size={ICON} />
      </button>
      <button title="Redo (⌘/Ctrl Shift Z)" aria-label="Redo" disabled={!canRedo || exporting} onclick={() => travel(1)}>
        <Redo size={ICON} />
      </button>
      <button class:saved title={saved ? "Selection already saved" : "Save selection (B)"}
        aria-label={saved ? "Selection saved" : "Save selection"} aria-keyshortcuts="B"
        disabled={!canSave} onclick={addClip}>
        {#if saved}
          <BookmarkCheck size={ICON} />
        {:else}
          <Bookmark size={ICON} />
        {/if}
      </button>
    </div>
    <div class="options" role="group" aria-label="Timeline options">
      <button title="Snap to playhead, saved edges and frames (hold Shift to bypass)"
        aria-label="Snap" aria-pressed={snap} onclick={() => snap = !snap}>
        <Magnet size={ICON} />
      </button>
      <button title="Follow playhead during playback" aria-label="Follow" aria-pressed={follow}
        onclick={() => follow = !follow}>
        <LocateFixed size={ICON} />
      </button>
    </div>
    <div class="zoom" role="group" aria-label="Zoom and fit">
      <button disabled={scale <= 1} title="Zoom out (−)" aria-label="Zoom out" onclick={() => zoom(0.5)}>
        <Minus size={15} />
      </button>
      <input type="range" min="0" max={Math.log2(maxZoom)} step="any"
        aria-label="Timeline zoom" disabled={maxZoom === 1} value={Math.log2(scale)}
        style:--fill="{maxZoom > 1 ? 100 * Math.log2(scale) / Math.log2(maxZoom) : 0}%"
        oninput={e => zoom(2 ** e.currentTarget.valueAsNumber / scale)} />
      <button disabled={scale >= maxZoom} title="Zoom in (+)" aria-label="Zoom in" onclick={() => zoom(2)}>
        <Plus size={15} />
      </button>
      <span class="factor">{Number(scale.toFixed(1))}×</span>
      <button title="Fit selection (F)" aria-label="Fit selection" disabled={outPoint <= inPoint}
        onclick={() => view = fitSelection(duration, inPoint, outPoint)}>
        <ScanSearch size={ICON} />
      </button>
      <button title="Fit all (0)" aria-label="Fit all" disabled={scale <= 1}
        onclick={() => view = viewport(duration, duration, 0)}>
        <Maximize size={ICON} />
      </button>
    </div>
  </div>

  <div class="track-wrap">
  {#if preview && hoverX !== null && width > 0}
    <HoverFrame {preview} x={Math.max(80, Math.min(width - 80, hoverX))} time={view.start + hoverX / width * view.span} />
  {/if}
  <div
    class="track"
    class:wave={!!peaks}
    class:moving={!!moving}
    class:grabbing={!!dragMode || !!panning}
    class:selection-live={selectionPlaying}
    bind:this={trackEl}
    bind:clientWidth={width}
    onwheel={wheel}
    onlostpointercapture={onPointerUp}
    role="slider"
    tabindex="0"
    aria-valuemin={0}
    aria-valuemax={duration}
    aria-valuenow={currentTime}
    aria-label="Seek and selection. Top of track: playhead. Bottom: in and out."
    onpointerdown={onPointerDown}
    onpointermove={onPointerMove}
    onpointerup={onPointerUp}
    onpointercancel={onPointerUp}
    onpointerleave={onPointerLeave}
  >
    {#each ticks as tick}
      <div class="tick" class:major={tick.major} style:left="{pct(tick.time)}%">
        {#if tick.major && pct(tick.time) * width / 100 < width - 85}
          {view.span * 100 < width ? timecode(tick.time) : timecode(tick.time).split(".")[0]}
        {/if}
      </div>
    {/each}
    <div class="rail">
      {#if preview}<Filmstrip {preview} {view} {width} />{/if}
    </div>
    {#if peaks}<Waveform {peaks} {width} {view} />{/if}
    <div class="shade" style="width: {Math.min(100, rangeLeft)}%;"></div>
    <div class="shade" style="right: 0; width: {Math.min(100, Math.max(0, 100 - outPct))}%;"></div>
    <div class="range" style="left: {rangeLeft}%; width: {rangeWidth}%;">
      {#if outPoint - inPoint < duration}
        <div class="move-zone" title="Drag to move selection · Click to seek"></div>
      {/if}
    </div>

    <!-- Visual markers only; all hit-testing is geometric on the track. -->
    <div
      class="marker in"
      hidden={inPct < 0 || inPct > 100}
      class:active={activeMode === "in"}
      style="left: {inPct}%;"
      title="In point"
      aria-hidden="true"
    >
      <span class="stem"></span>
      <span class="flag"></span>
    </div>
    <div
      class="marker out"
      hidden={outPct < 0 || outPct > 100}
      class:active={activeMode === "out"}
      style="left: {outPct}%;"
      title="Out point"
      aria-hidden="true"
    >
      <span class="stem"></span>
      <span class="flag"></span>
    </div>
    <div
      class="marker playhead"
      hidden={playPct < 0 || playPct > 100}
      class:active={activeMode === "playhead"}
      style="left: {playPct}%;"
      title="Playhead"
      aria-hidden="true"
    >
      <span class="stem"></span>
      <span class="cap"></span>
    </div>
  </div>

  </div>

  {#if scale > 1}
    <input class="pan" style:--fill="{100 * view.start / (duration - view.span)}%" type="range" min="0" max={duration - view.span} step="any"
      aria-label="Pan timeline" aria-valuetext={timecode(view.start)} value={view.start}
      oninput={e => pan(e.currentTarget.valueAsNumber)} />
  {/if}

</footer>

<style>
  .timeline {
    display: flex;
    flex-direction: column;
    min-width: 0;
    padding: 0 10px 8px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 8px;
    container-type: inline-size;
  }
  .tools, .tools [role="group"], .tools button {
    display: flex;
    align-items: center;
    flex: none;
    white-space: nowrap;
  }
  .tools {
    gap: 7px;
    padding: 5px 0;
    margin-bottom: 4px;
    border-bottom: 1px solid var(--border);
    overflow-x: auto;
    font-size: 12px;
  }
  .tools [role="group"] { gap: 2px; }
  .tools [role="group"] + [role="group"]::before {
    content: "";
    height: 20px;
    width: 1px;
    margin-right: 5px;
    background: var(--disabled);
    opacity: 0.6;
  }
  .tools button {
    justify-content: center;
    background: transparent;
    border: 0;
    color: var(--text);
    padding: 0;
    height: 28px;
    min-width: 28px;
  }
  .tools button:disabled { opacity: 0.38; }
  .tools button:hover:enabled { background: var(--border); }
  .tools button:focus-visible { outline-offset: -2px; }
  .tools button[aria-pressed="true"] { background: #29395b; color: #a9c5ff; }
  .tools .loop[aria-pressed="true"] { background: var(--selection); color: var(--bg); }
  .tools button.saved:disabled { opacity: 1; color: var(--selection); cursor: default; }
  .tools .readout {
    font: 12px ui-monospace, monospace;
    font-variant-numeric: tabular-nums;
    gap: 5px;
    padding: 0 6px;
    color: var(--danger);
  }
  .tools .readout:disabled { opacity: 1; cursor: default; }
  .clock { position: relative; text-align: right; }
  .clock.before::before, .clock.after::after {
    content: "";
    position: absolute;
    top: calc(50% - 3px);
    border-block: 3px solid transparent;
  }
  .clock.before::before { left: -6px; border-right: 4px solid currentColor; }
  .clock.after::after { right: -6px; border-left: 4px solid currentColor; }
  .total { margin-left: 4px; }
  .total, .factor { color: var(--muted); }
  .options { margin-left: auto; }
  .factor { min-width: 6ch; text-align: center; font-variant-numeric: tabular-nums; }
  input[type="range"] {
    appearance: none;
    border: 0;
    height: 16px;
    margin: 0;
    cursor: pointer;
    background: linear-gradient(to right, var(--accent) var(--fill), var(--disabled) var(--fill)) center / 100% 4px no-repeat;
  }
  input::-webkit-slider-thumb {
    appearance: none;
    width: 12px;
    height: 12px;
    background: var(--text);
    border-radius: 50%;
  }
  .zoom input { width: clamp(60px, 10cqw, 112px); }
  .timeline .pan { width: 100%; margin-top: 4px; }
  @container (max-width: 890px) {
    .tools { gap: 4px; }
    .tools button { min-width: 25px; height: 26px; }
    .tools .readout { font-size: 11px; padding: 0 3px; }
    .tools [role="group"] { gap: 1px; }
    .tools [role="group"] + [role="group"]::before { margin-right: 3px; }
  }
  @container (max-width: 790px) {
    .total { display: none; }
    .zoom input { width: 58px; }
  }

  .track-wrap { position: relative; }
  .track {
    position: relative;
    height: 70px;
    cursor: pointer;
    touch-action: none;
    user-select: none;
    overflow: hidden;
  }

  .track.wave { height: 94px; }
  .track.wave .rail { bottom: 24px; }
  .track.wave .tick { bottom: 68px; }
  .track.wave .shade, .track.wave .range { height: 68px; }
  .move-zone { position: absolute; bottom: 0; width: 100%; height: 24px; cursor: grab; }
  .move-zone:hover { background: rgb(213 183 93 / 20%); }
  .track.moving, .moving .move-zone { cursor: grabbing; }
  .track:focus-visible { outline: 1px solid var(--accent); }
  .track.grabbing { cursor: ew-resize; }
  .tick {
    position: absolute;
    bottom: 44px;
    height: 5px;
    border-left: 1px solid var(--border);
    font: 11px ui-monospace, monospace;
    padding-left: 4px;
    color: var(--muted);
    white-space: nowrap;
  }
  .major { height: 19px; border-color: var(--disabled); }
  .shade { background: rgb(0 0 0 / 55%); }
  .rail, .range, .shade { position: absolute; bottom: 0; height: 44px; }
  .rail { width: 100%; background: var(--bg); }
  .range {
    background: color-mix(in srgb, var(--selection) 16%, transparent);
    border-block: 1px solid color-mix(in srgb, var(--selection) 40%, transparent);
  }
  .selection-live .range { background: color-mix(in srgb, var(--selection) 32%, transparent); }
  .marker {
    position: absolute;
    top: 26px;
    bottom: 0;
    color: var(--selection);
    pointer-events: none;
  }
  .stem { position: absolute; height: 100%; width: 2px; background: currentColor; }
  .out .stem { right: 0; }
  .flag, .cap {
    position: absolute;
    width: 9px;
    height: 10px;
    background: currentColor;
    clip-path: polygon(0 0,100% 0,0 100%);
  }
  .out .flag { right: 0; transform: scaleX(-1); }
  .playhead { top: 0; color: var(--danger); }
  .playhead .stem { width: 1px; }
  .cap {
    left: -6px;
    width: 12px;
    height: 6px;
    clip-path: polygon(0 0,100% 0,50% 100%);
  }
  .marker.active { filter: brightness(1.35); }
</style>
