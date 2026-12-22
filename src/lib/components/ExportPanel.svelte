<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import Download from "@lucide/svelte/icons/download";
  import Film from "@lucide/svelte/icons/film";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Music from "@lucide/svelte/icons/music";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import { parseTimecode, timecode } from "$lib/timeline";
  import { buildClipFilename } from "$lib/filename";
  import type { ExportKind, VideoMeta } from "$lib/types";

  interface Props {
    meta: VideoMeta | null;
    onSeek: (time: number) => void;
    inPoint: number;
    outPoint: number;
    duration: number;
    maxHeight: number | null;
    includeAudio: boolean;
    exportKind: ExportKind;
    savePath: string;
    canExport: boolean;
    cancelling: boolean;
    onCancel: () => void;
    exporting?: boolean;
    onExport?: () => void;
  }

  let {
    meta,
    onSeek,
    inPoint = $bindable(),
    outPoint = $bindable(),
    duration,
    maxHeight = $bindable(),
    includeAudio = $bindable(),
    exportKind = $bindable("video" as ExportKind),
    savePath = $bindable(),
    canExport,
    cancelling,
    onCancel,
    exporting = false,
    onExport,
  }: Props = $props();

  const clipDuration = $derived(Math.max(0, outPoint - inPoint));
  const audioOnly = $derived(exportKind === "audio");
  const ICON = 16;
  const filename = $derived(buildClipFilename(meta?.title ?? "", inPoint, outPoint, audioOnly ? "m4a" : "mp4"));
  const suffixAt = $derived(filename.lastIndexOf("_"));
  // CRF has no fixed bitrate. Use a rough 1080p30 baseline scaled by pixel count.
  const height = $derived(Math.min(meta?.height || 1080, maxHeight ?? Infinity));
  const videoKbps = $derived(5000 * (height / 1080) ** 2 * Math.sqrt((meta?.fps || 30) / 30));
  const kbps = $derived(audioOnly ? 192 : videoKbps + (includeAudio ? 128 : 0));
  const mb = $derived(clipDuration * kbps / 8000);
  let warning = $state("");

  function edit(input: HTMLInputElement, edge: "In" | "Out", frames = 0) {
    const original = edge === "In" ? inPoint : outPoint;
    const t = frames ? original + frames / (meta?.fps || 30) : parseTimecode(input.value);
    warning = "";
    if (t === null || t < 0 || t > duration || (edge === "In" ? t >= outPoint : t <= inPoint)) {
      warning = "Enter a time within the video, with In before Out.";
      input.value = timecode(original);
      return;
    }
    if (edge === "In") inPoint = t;
    else outPoint = t;
    input.value = timecode(t);
    onSeek(t);
  }

  function onHeightChange(event: Event) {
    const value = (event.currentTarget as HTMLSelectElement).value;
    maxHeight = value === "source" ? null : Number(value);
  }

  async function pickFolder() {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        defaultPath: savePath || undefined,
        title: "Choose export folder",
      });
      if (typeof selected === "string" && selected.length > 0) {
        savePath = selected;
      }
    } catch {
      // User cancel or dialog unavailable in non-Tauri env
    }
  }
</script>

<aside class="export-panel" aria-label="Export">
  <header>
    <h2>Export</h2>
    <span class="codec">{audioOnly ? "Audio only" : includeAudio ? "H.264 + AAC" : "H.264"}</span>
  </header>

  <div class="kind-toggle" role="group" aria-label="Export type">
    <button class:active={!audioOnly} disabled={exporting} aria-pressed={!audioOnly}
      onclick={() => exportKind = "video"}>
      <Film size={ICON} aria-hidden="true" /> Video <small>MP4</small>
    </button>
    <button class:active={audioOnly} disabled={exporting} aria-pressed={audioOnly}
      onclick={() => exportKind = "audio"}>
      <Music size={ICON} aria-hidden="true" /> Audio <small>M4A</small>
    </button>
  </div>

  <section>
    <div class="row">
      <h3>Clip range</h3>
      <span class="duration" title="Selected duration">{meta ? timecode(clipDuration) : "—"}</span>
    </div>
    <dl class="range">
      {#each ["In", "Out"] as label}
        {@const edge = label === "In" ? "In" : "Out"}
        {@const value = timecode(edge === "In" ? inPoint : outPoint)}
        <div>
          <dt>{edge}</dt>
          <dd>
            <input type="text" class="timecode" aria-label="{edge} time" {value}
              title="Seconds or HH:MM:SS.mmm · ↑/↓ to adjust by one frame"
              disabled={!duration || exporting}
              onchange={e => edit(e.currentTarget, edge)}
              onkeydown={e => {
                const input = e.currentTarget;
                if (e.key === "Escape") input.value = value;
                if (e.key === "Enter" || e.key === "Escape") input.blur();
                if (e.key === "ArrowUp" || e.key === "ArrowDown") {
                  e.preventDefault();
                  edit(input, edge, e.key === "ArrowUp" ? 1 : -1);
                }
              }} />
          </dd>
        </div>
      {/each}
    </dl>
    {#if warning && meta}<p role="alert">{warning}</p>{/if}
  </section>

  <section>
    {#if audioOnly}
      <div class="row"><h3>Audio format</h3><span>AAC · 192 kb/s</span></div>
      <p>Save the selected soundtrack as an M4A file.</p>
    {:else}
      <label class="row">
        <span>Video preset</span>
        <span class="preset">
          <select
            title="Maximum height. Smaller videos retain their original resolution."
            value={maxHeight === null ? "source" : String(maxHeight)}
            onchange={onHeightChange} disabled={exporting}
          >
            <option value="480">Small · 480p</option>
            <option value="720">Compact · 720p</option>
            <option value="1080">Reference · 1080p</option>
            <option value="source">Source resolution</option>
          </select>
          <ChevronDown size={14} aria-hidden="true" />
        </span>
      </label>
      <label class="row audio-toggle">
        <span>Include audio</span>
        <input type="checkbox" bind:checked={includeAudio} disabled={exporting} />
      </label>
    {/if}
  </section>

  <section class="destination">
    <div class="row">
      <label for="save-folder">Save to</label>
      {#if meta}
        <span class="size" title="Estimated at {Math.round(kbps)} kb/s. Actual size varies.">
          ≈ {mb < 0.1 ? Math.ceil(mb * 1000) + " KB" : mb.toFixed(1) + " MB"}
        </span>
      {/if}
    </div>
    <div class="path-row">
      <input id="save-folder" type="text" aria-label="Export folder" disabled={exporting}
        bind:value={savePath} title={savePath} placeholder="Choose a folder" />
      <button class="browse" title="Browse folders" aria-label="Browse folders"
        onclick={() => void pickFolder()} disabled={exporting}>
        <FolderOpen size={ICON} aria-hidden="true" />
      </button>
    </div>
    {#if meta}
      <div class="filename" title={filename}>
        <span>{filename.slice(0, suffixAt)}</span><span>{filename.slice(suffixAt)}</span>
      </div>
    {/if}
  </section>

  <button
    type="button"
    class="export-btn"
    class:cancel={exporting}
    class:audio={audioOnly && !exporting}
    disabled={exporting ? cancelling : !canExport}
    onclick={() => exporting ? onCancel() : onExport?.()}
  >
    {#if exporting}
      <LoaderCircle class="spin" size={ICON} strokeWidth={2} aria-hidden="true" />
      <span>{cancelling ? "Cancelling…" : "Cancel export"}</span>
    {:else if audioOnly}
      <Music size={ICON} strokeWidth={2} aria-hidden="true" />
      <span>Export audio</span>
    {:else}
      <Download size={ICON} strokeWidth={2} aria-hidden="true" />
      <span>Export clip</span>
    {/if}
  </button>
</aside>

<style>
  .export-panel {
    --gap: clamp(8px, calc(5vh - 28px), 16px);
    --control: clamp(28px, 4vh, 34px);
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    justify-content: space-between;
    padding: clamp(10px, 1.6vh, 16px);
    min-width: 0;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 10px;
    font-size: 13px;
    container-type: inline-size;
  }

  header, .row, .path-row, button, .filename {
    display: flex;
    align-items: center;
  }

  header, .row { justify-content: space-between; gap: 6px; }
  h2, h3, p, dl, dd { margin: 0; }
  h2 { font-size: 15px; font-weight: 600; }
  h3, label { font-size: inherit; font-weight: 500; }
  .codec, .size, .filename, dt, p { font-size: 12px; color: var(--muted); }
  p[role="alert"] { color: var(--danger); }
  button { justify-content: center; gap: 6px; padding: 0 6px; min-height: var(--control); }
  .kind-toggle, .range {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .kind-toggle {
    background: var(--bg);
    border: 1px solid var(--border);
    padding: 3px;
    border-radius: 8px;
    gap: 3px;
  }
  .kind-toggle button, .browse {
    color: var(--muted);
    background: transparent;
    border: 0;
    white-space: nowrap;
  }
  .kind-toggle small { font-size: 10px; opacity: 0.8; }
  .kind-toggle button:hover:not(:disabled), .browse:hover:not(:disabled) {
    background: var(--border);
    color: var(--text);
  }
  .kind-toggle button.active, .kind-toggle button.active:hover:not(:disabled) {
    background: #29395b;
    color: #b6d0ff;
    box-shadow: inset 0 0 0 1px #405d92;
  }

  section { display: grid; gap: 7px; }
  section + section {
    border-top: 1px solid var(--border);
    padding-top: var(--gap);
  }
  .duration { font: 12px ui-monospace, monospace; color: var(--selection); }
  .range { gap: 8px; }
  .range > div {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 0 7px;
    min-height: var(--control);
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 5px;
  }
  dd { min-width: 0; flex: 1; }
  .timecode, .path-row input {
    width: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    outline: none;
  }
  .timecode { text-align: right; font: 12px ui-monospace, monospace; }
  .timecode:disabled { color: var(--muted); }
  .range > div:focus-within, .path-row:focus-within { border-color: var(--accent); }
  .preset { position: relative; flex: 1; max-width: 65%; }
  select {
    appearance: none;
    width: 100%;
    height: var(--control);
    padding: 0 23px 0 8px;
    font-weight: 400;
  }
  .preset :global(svg) { position: absolute; right: 7px; top: calc(50% - 7px); pointer-events: none; }
  .audio-toggle { cursor: pointer; min-height: 23px; }
  .audio-toggle input {
    appearance: none;
    margin: 0;
    width: 32px;
    height: 18px;
    padding: 3px;
    border-radius: 10px;
    background: var(--disabled);
    cursor: pointer;
  }
  .audio-toggle input::before {
    content: "";
    display: block;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: white;
  }
  .audio-toggle input:checked { background: var(--accent); }
  .audio-toggle input:checked::before { transform: translateX(14px); }
  .destination { grid-template-columns: minmax(0, 1fr); }
  .path-row { background: var(--bg); border: 1px solid var(--border); border-radius: 5px; padding-left: 9px; }
  .path-row input { min-width: 0; text-overflow: ellipsis; font-size: 12px; }
  .browse { min-width: 35px; border-left: 1px solid var(--border); border-radius: 0 4px 4px 0; }
  .filename { min-width: 0; flex-wrap: wrap; line-height: 1.4; }
  .filename span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .filename span:last-child { flex: none; }
  .export-btn { min-height: calc(var(--control) + 5px); font-weight: 600; }
  .export-btn.cancel { background: transparent; color: var(--danger); border-color: var(--danger); }
  .export-btn :global(.spin) { animation: spin 0.9s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @container (max-width: 265px) {
    .range > div { padding: 0 4px; gap: 2px; }
    .timecode, dt { font-size: 11px; }
    select, .row, h3 { font-size: 12px; }
    .kind-toggle button { gap: 4px; font-size: 12px; }
  }
  @media (max-height: 780px) {
    section { gap: 5px; }
    .filename { flex-wrap: nowrap; }
  }
</style>
