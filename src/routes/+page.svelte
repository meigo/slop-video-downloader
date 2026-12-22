<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import Film from "@lucide/svelte/icons/film";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import { record, sameSelections, type History } from "$lib/history";
  import ClipList from "$lib/components/ClipList.svelte";
  import { viewport, fitSelection, type Clip, type Peaks } from "$lib/timeline";
  import { readSession, saveSession } from "$lib/session";
  import ExportPanel from "$lib/components/ExportPanel.svelte";
  import MissingDeps from "$lib/components/MissingDeps.svelte";
  import StatusLine from "$lib/components/StatusLine.svelte";
  import Timeline from "$lib/components/Timeline.svelte";
  import UrlBar from "$lib/components/UrlBar.svelte";
  import VideoPlayer from "$lib/components/VideoPlayer.svelte";
  import {
    cancelExport,
    checkDeps,
    defaultSaveDir,
    exportClip,
    fetchMetadata,
    loadSettings,
    openLocal,
    localProxy,
    previewPeaks,
    resolvePreview,
    revealInFolder,
    saveSettings,
  } from "$lib/tauri";
  import { clampRange, formatTimestamp } from "$lib/time";
  import type { AppSettings, DepsStatus, ExportKind, PreviewResult, VideoMeta } from "$lib/types";
  import { isSupportedUrl, UNSUPPORTED_SITE_MESSAGE } from "$lib/source";

  let deps = $state<DepsStatus | null>(null);
  let checkingDeps = $state(true);

  let url = $state("");
  let meta = $state<(VideoMeta & { sourceUrl: string }) | null>(null);
  let preview = $state<PreviewResult | null>(null);
  let status = $state("Paste a YouTube, Vimeo, or X URL and click Fetch");
  let error = $state<string | null>(null);
  let busy = $state(false);
  let openingLocal = $state(false);
  let dropping = $state(false);
  let lastLocal = $state("");
  let choosing = false;
  let unlistenOpen: UnlistenFn | undefined;
  let unlistenDrop: UnlistenFn | undefined;
  const local = $derived(meta?.sourceUrl.startsWith("local:") ?? false);
  let exporting = $state(false);
  let cancelling = $state(false);

  async function onCancel() {
    cancelling = true;
    status = "Cancelling export…";
    try {
      await cancelExport();
    } catch (e) {
      cancelling = false;
      error = String(e);
    }
  }

  let view = $state({ start: 0, span: 0 });
  let clips = $state<Clip[]>([]);
  let peaks = $state.raw<Peaks | null>(null);
  let inPoint = $state(0);
  let outPoint = $state(0);
  let currentTime = $state(0);
  let maxHeight = $state<number | null>(1080);
  let includeAudio = $state(true);
  let exportKind = $state<ExportKind>("video");
  let savePath = $state("");

  let player = $state<ReturnType<typeof VideoPlayer> | null>(null);
  let timeline = $state<ReturnType<typeof Timeline>>();
  const fps = $derived(meta?.fps || 30);

  function stepFrame(direction: number) {
    if (!player) return;
    player.pause();
    onSeek(currentTime + direction / fps);
  }

  let loopSelection = $state(false);
  let playerPlaying = $state(false);
  let forceFileFallbackBusy = $state(false);

  const depsOk = $derived(!!deps?.ffmpeg);
  const duration = $derived(meta?.duration_secs ?? 0);
  const canExport = $derived(
    !!meta && !!preview && outPoint > inPoint && savePath.trim().length > 0 && !busy && !exporting,
  );
  /** UI chrome: which play mode is live (null when paused/idle). */
  const playbackMode = $derived(
    !playerPlaying ? null : loopSelection ? ("selection" as const) : ("full" as const),
  );
  const selectionPlaying = $derived(playerPlaying && loopSelection);

  let unlistenProgress: UnlistenFn | null = null;

  async function refreshDeps() {
    checkingDeps = true;
    error = null;
    try {
      deps = await checkDeps();
    } catch (e) {
      deps = {
        ytdlp: false,
        ffmpeg: false,
        ytdlp_path: null,
        ffmpeg_path: null,
        ytdlp_version: null,
        ytdlp_stale: false,
        install_hint: "install yt-dlp and ffmpeg",
        upgrade_hint: "update yt-dlp",
      };
      error = e instanceof Error ? e.message : String(e);
    } finally {
      checkingDeps = false;
    }
  }

  async function initSettings() {
    try {
      const settings: AppSettings = await loadSettings();
      maxHeight = settings.max_height;
      includeAudio = settings.include_audio ?? true;
      if (settings.last_save_dir) {
        savePath = settings.last_save_dir;
      } else {
        savePath = await defaultSaveDir();
      }
    } catch {
      try {
        savePath = await defaultSaveDir();
      } catch {
        savePath = "";
      }
    }
  }

  let history = $state.raw<History>({ entries: [], index: -1 });
  let editing = $state(false);
  let results = $state<string[]>([]);
  let help: HTMLDialogElement;

  $effect(() => {
    if (!preview || busy || editing) return;
    const edit = { start: inPoint, end: outPoint, clips: clips.map(c => ({ ...c })) };
    untrack(() => {
      const next = record(history, edit);
      if (next !== history) {
        if (!sameSelections(history.entries[history.index]?.clips ?? [], edit.clips)) results = [];
        history = next;
      }
    });
  });

  function travel(direction: number) {
    if (editing || exporting) return;
    const index = history.index + direction;
    const edit = history.entries[index];
    if (!edit) return;
    history = { ...history, index };
    if (!sameSelections(clips, edit.clips)) results = [];
    clips = edit.clips.map(c => ({ ...c }));
    inPoint = edit.start;
    outPoint = edit.end;
    if (outPoint <= view.start || inPoint >= view.start + view.span) {
      view = fitSelection(duration, inPoint, outPoint);
    }
  }

  let clipList = $state<ReturnType<typeof ClipList>>();

  async function addClip() {
    clips.push({ start: inPoint, end: outPoint });
    await tick();
    clipList?.revealLatest();
  }

  function selectClip(clip: Clip) {
    player?.pause();
    inPoint = clip.start;
    outPoint = clip.end;
    view = fitSelection(duration, inPoint, outPoint);
    onSeek(inPoint);
  }

  $effect(() => {
    if (!meta || !preview || busy || editing || outPoint <= inPoint) return;
    saveSession({
      url: meta.sourceUrl, id: meta.id, duration, selection: { start: inPoint, end: outPoint },
      clips, view, maxHeight, includeAudio, exportKind, savePath,
    });
  });

  $effect(() => {
    peaks = null;
    if (preview?.mode !== "file" || !meta) return;
    let active = true;
    void previewPeaks(meta.sourceUrl).then(result => {
      if (active) peaks = result;
    }).catch(() => { /* The filmstrip works without audio. */ });
    return () => { active = false; };
  });

  async function chooseFile() {
    if (busy || exporting || choosing || !depsOk) return;
    choosing = true;
    try {
      const file = await open({
        title: "Open local video",
        directory: false,
        multiple: false,
        defaultPath: lastLocal || undefined,
        filters: [{ name: "Videos", extensions: ["mp4", "mov", "m4v", "mkv", "webm", "avi", "mpg", "mpeg"] }],
      });
      if (typeof file === "string") await loadVideo(file);
    } catch (e) {
      error = String(e);
    } finally {
      choosing = false;
    }
  }

  async function onlineVideo(source: string) {
    status = "Fetching metadata…";
    const info = await fetchMetadata(source);
    status = "Resolving preview…";
    return { key: source, meta: info, preview: await resolvePreview(source) };
  }

  async function loadVideo(path?: string) {
    if (busy || exporting || !depsOk || editing) return;
    const source = url.trim();
    if (!path && !isSupportedUrl(source)) {
      error = UNSUPPORTED_SITE_MESSAGE;
      return;
    }
    error = null;
    busy = true;
    openingLocal = !!path;
    player?.pause();
    status = "Opening video…";
    try {
      // Keep the previous selection and preview intact until both stages succeed.
      const next = path ? await openLocal(path) : await onlineVideo(source);
      const saved = readSession(next.key);
      playerPlaying = false;
      loopSelection = false;
      forceFileFallbackBusy = false;
      history = { entries: [], index: -1 };
      results = [];
      clips = [];
      meta = { ...next.meta, sourceUrl: next.key };
      preview = next.preview;
      if (path) lastLocal = path;
      inPoint = 0;
      outPoint = duration;
      view = viewport(duration, duration, 0);
      currentTime = 0;
      if (saved && saved.id === meta.id && saved.duration === duration) {
        clips = saved.clips;
        inPoint = saved.selection.start;
        outPoint = saved.selection.end;
        view = viewport(duration, saved.view.span, saved.view.start, 0);
        maxHeight = saved.maxHeight;
        includeAudio = saved.includeAudio;
        exportKind = saved.exportKind;
        savePath = saved.savePath;
        status = "Restored last edit";
      } else {
        status = preview.note ? `Ready — ${preview.note}` : "Ready";
      }
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
      status = "Could not open video";
    } finally {
      busy = false;
      openingLocal = false;
    }
  }

  async function onPreviewError() {
    if (!preview || forceFileFallbackBusy) return;
    if (preview.mode === "file" && (!local || preview.url_or_path !== meta?.sourceUrl.slice(6))) {
      error = "This preview could not play. You can still enter trim times and export the clip.";
      return;
    }
    const source = meta;
    if (!source) return;

    forceFileFallbackBusy = true;
    status = local ? "Creating compatible preview…" : "Stream preview failed — downloading local preview…";
    error = null;
    try {
      const fallback = local ? await localProxy(source.sourceUrl) : await resolvePreview(source.sourceUrl, true);
      if (meta !== source) return;
      preview = fallback;
      if (preview.note) {
        status = `Ready — ${preview.note}`;
      } else {
        status = "Ready — local preview file";
      }
    } catch (e) {
      if (meta !== source) return;
      const msg = e instanceof Error ? e.message : String(e);
      error = msg;
      status = "Error";
    } finally {
      if (meta === source) forceFileFallbackBusy = false;
    }
  }

  function setInFromPlayhead() {
    if (!(duration > 0)) return;
    const { start, end } = clampRange(currentTime, outPoint, duration);
    inPoint = start;
    outPoint = end;
  }

  function setOutFromPlayhead() {
    if (!(duration > 0)) return;
    const { start, end } = clampRange(inPoint, currentTime, duration);
    inPoint = start;
    outPoint = end;
  }

  /**
   * Seek playhead across the full video (0…duration).
   * Selection in/out only affects export / Play selection — not free scrubbing.
   * Manual seeks exit selection-loop mode so scrubbing past out is never blocked.
   */
  function onSeek(t: number) {
    loopSelection = false;
    const max = duration > 0 ? duration : t;
    const clamped = Math.min(Math.max(0, t), max);
    currentTime = clamped;
    player?.seek(clamped);
  }

  /** Fixed skip amounts — standard for most video UIs (YouTube etc. use ~5s). */
  const SKIP_SHORT_SECS = 5;
  const SKIP_LONG_SECS = 10;

  function skipBy(deltaSecs: number) {
    if (!(duration > 0)) return;
    const next = Math.min(Math.max(0, currentTime + deltaSecs), duration);
    onSeek(next);
  }

  function onPlayPause() {
    if (loopSelection && player && !player.isPaused()) {
      loopSelection = false;
      player.pause();
      if (!exporting) status = "Paused";
      return;
    }
    loopSelection = false;
    const willPlay = player?.isPaused() ?? true;
    player?.togglePlay();
    if (!exporting) status = willPlay ? "Playing full video" : "Paused";
  }

  function onStop() {
    loopSelection = false;
    player?.pause();
    onSeek(0);
  }

  function onPlayState(playing: boolean) {
    playerPlaying = playing;
    // Pause from the player chrome ends selection loop (same as Space while looping).
    if (!playing && loopSelection) {
      loopSelection = false;
    }
  }

  function onPlaySelection() {
    // Toggle off if selection loop is already running.
    if (loopSelection && player && !player.isPaused()) {
      loopSelection = false;
      player.pause();
      if (!exporting) status = "Paused";
      return;
    }
    if (!(outPoint > inPoint)) return;
    loopSelection = true;
    player?.seek(inPoint);
    currentTime = inPoint;
    player?.play();
    if (!exporting) status = "Looping selection";
  }

  /** Navigation only — never start playback (unlike Play selection). */
  function jumpToIn() {
    loopSelection = false;
    onSeek(inPoint);
  }

  function jumpToOut() {
    loopSelection = false;
    onSeek(outPoint);
  }

  // Loop only while "Play selection" is actively playing — never while paused/scrubbing.
  // Selection range must not prevent watching or scrubbing the full video.
  $effect(() => {
    if (!loopSelection) return;
    if (!player || player.isPaused()) return;
    if (currentTime < outPoint) return;
    // Keep loop mode (do not go through onSeek, which clears it).
    player.seek(inPoint);
    currentTime = inPoint;
    player.play();
  });

  function onKeyDown(event: KeyboardEvent) {
    if (event.defaultPrevented || event.altKey || help?.open || busy || editing) return;
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "o") {
      event.preventDefault();
      void chooseFile();
      return;
    }
    const target = event.target as HTMLElement | null;
    const tag = target?.tagName?.toLowerCase();
    if (tag === "input" || tag === "textarea" || tag === "select" || target?.isContentEditable) {
      return;
    }

    if (event.metaKey || event.ctrlKey) {
      const key = event.key.toLowerCase();
      if (key === "z" || key === "y") {
        event.preventDefault();
        travel(event.shiftKey || key === "y" ? 1 : -1);
      }
      return;
    }
    if (event.key === "?") {
      event.preventDefault();
      help.showModal();
      return;
    }
    if (timeline?.shortcut(event.key.toLowerCase())) {
      event.preventDefault();
      return;
    }
    if (event.key === "," || event.key === ".") {
      event.preventDefault();
      stepFrame(event.key === "," ? -1 : 1);
      return;
    }
    if (event.key === " " || event.code === "Space") {
      if (tag === "button" && target?.matches(":focus-visible")) return;
      if (!player) return;
      event.preventDefault();
      onPlayPause();
      return;
    }

    // ← / → skip a fixed step (not % of duration): predictable on short and long clips.
    // Shift+arrow uses a longer step for coarse scrubbing.
    if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
      event.preventDefault();
      const step = event.shiftKey ? SKIP_LONG_SECS : SKIP_SHORT_SECS;
      skipBy(event.key === "ArrowLeft" ? -step : step);
      return;
    }

    if (event.key === "i" || event.key === "I") {
      event.preventDefault();
      setInFromPlayhead();
      return;
    }

    if (event.key === "o" || event.key === "O") {
      event.preventDefault();
      setOutFromPlayhead();
    }
  }

  async function onExport(ranges?: Clip[], retryIndex?: number) {
    const batch = !!ranges;
    ranges ??= [{ start: inPoint, end: outPoint }];
    if (!meta || !canExport || !ranges.length) return;
    const source = meta;
    const queue = ranges.map(({ start, end, name }, i) => ({
      start, end, index: retryIndex ?? i,
      title: batch ? String((retryIndex ?? i) + 1).padStart(2, "0") + "_" + (name || source.title) : source.title,
    }));
    if (batch && retryIndex === undefined) results = queue.map(() => "Queued");
    let activeIndex = queue[0].index;
    let completed = 0;
    let prefix = "";
    let lastPath = "";

    error = null;
    exporting = true;
    status = "Exporting…";

    try {
      unlistenProgress?.();
      unlistenProgress = await listen<{ phase: string; message: string; pct?: number | null }>(
        "export-progress",
        (event) => {
          if (cancelling) return;
          const p = event.payload;
          const pct =
            p.pct != null && Number.isFinite(p.pct) ? ` (${Math.round(p.pct)}%)` : "";
          if (batch && p.phase !== "done") results[activeIndex] = p.phase === "download" ? "Downloading" : "Encoding";
          status = `${prefix}${p.message}${pct}`;
        },
      );

      for (const clip of queue) {
        if (batch && retryIndex === undefined && results[clip.index] === "Cancelled") continue;
        activeIndex = clip.index;
        if (cancelling) throw new Error("Export cancelled");
        if (batch) results[activeIndex] = "Exporting";
        prefix = queue.length > 1 ? `Clip ${clip.index + 1} of ${queue.length} · ` : "";
        status = prefix + "Exporting…";
        const result = await exportClip({
          url: source.sourceUrl,
          title: clip.title,
          start_secs: clip.start,
          end_secs: clip.end,
          max_height: exportKind === "audio" ? null : maxHeight,
          include_audio: exportKind === "audio" ? true : includeAudio,
          out_dir: savePath.trim(),
          export_kind: exportKind,
        });
        if (batch) results[activeIndex] = "Saved";
        completed++;
        lastPath = result.output_path;
      }

      status = completed > 1 ? `Saved ${completed} clips in ${savePath}` : `Saved: ${lastPath}`;

      try {
        await revealInFolder(lastPath);
      } catch {
        // Non-fatal: export succeeded
      }

      try {
        await saveSettings({
          last_save_dir: savePath.trim(),
          max_height: maxHeight,
          include_audio: includeAudio,
        });
      } catch {
        // Non-fatal
      }
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      if (batch) {
        results[activeIndex] = msg === "Export cancelled" ? "Cancelled" : "Failed";
        results = results.map(r => r === "Queued" ? "Cancelled" : r);
      }
      const progress = completed ? ` · ${completed} of ${queue.length} saved` : "";
      error = msg === "Export cancelled" ? null : prefix + msg + progress;
      status = error ? "Export failed" : "Export cancelled" + progress;
    } finally {
      cancelling = false;
      exporting = false;
      unlistenProgress?.();
      unlistenProgress = null;
    }
  }

  onMount(() => {
    const saved = readSession();
    if (saved?.url.startsWith("local:")) {
      lastLocal = saved.url.slice(6);
      status = "Reopen your local file to restore the last edit";
    } else if (saved) {
      url = saved.url;
      status = "Fetch to restore your last edit";
    }
    let disposed = false;
    if ("__TAURI_INTERNALS__" in window) {
      void listen("open-video", () => void chooseFile()).then(stop => {
        if (disposed) stop();
        else unlistenOpen = stop;
      });
      void getCurrentWebview().onDragDropEvent(({ payload }) => {
        dropping = !busy && !exporting && (payload.type === "enter" || payload.type === "over");
        if (payload.type === "drop") {
          if (payload.paths.length !== 1) error = "Drop one video at a time.";
          else void loadVideo(payload.paths[0]);
        }
      }).then(stop => {
        if (disposed) stop();
        else unlistenDrop = stop;
      }).catch(() => { /* Open file remains available when native drop is unavailable. */ });
    }
    window.addEventListener("keydown", onKeyDown);
    void (async () => {
      await refreshDeps();
      if (deps?.ffmpeg) {
        await initSettings();
      }
    })();
    return () => {
      disposed = true;
      unlistenDrop?.();
      unlistenOpen?.();
    };
  });

  onDestroy(() => {
    window.removeEventListener("keydown", onKeyDown);
    unlistenProgress?.();
  });
</script>

{#if checkingDeps && !deps}
  <div class="boot">
    <LoaderCircle class="spin" size={22} strokeWidth={2} aria-hidden="true" />
    <span>Checking tools…</span>
  </div>
{:else if deps && !depsOk}
  <MissingDeps
    {deps}
    onRecheck={() => {
      void (async () => {
        await refreshDeps();
        if (deps?.ffmpeg) {
          await initSettings();
        }
      })();
    }}
  />
{:else}
  <div class="app">
    {#if dropping}<div class="drop" role="status">Drop a video to open</div>{/if}
    <header class="top">
      {#if deps && !deps.ytdlp && !local}
        <p class="stale">Local editing available. Install yt-dlp for URLs.
          <button onclick={() => void refreshDeps()}>Recheck</button>
        </p>
      {:else if deps?.ytdlp_stale && !local}
        <p class="stale">
          <TriangleAlert size={15} strokeWidth={2} aria-hidden="true" />
          <span>
            yt-dlp {deps.ytdlp_version} is over two months old — YouTube regularly breaks
            older builds. Update with <code>{deps.upgrade_hint}</code>.
          </span>
        </p>
      {/if}
      <div class="source-row">
        <button class="open-file" title="Open local video (⌘/Ctrl O)" disabled={busy || exporting} onclick={chooseFile}>
          <FolderOpen size={16} /> {openingLocal ? "Opening…" : "Open file"}
        </button>
        <UrlBar online={!!deps?.ytdlp} bind:url busy={busy && !openingLocal} disabled={busy || exporting || !deps?.ytdlp} onFetch={() => void loadVideo()} />
        <button class="help" aria-label="Keyboard shortcuts" title="Keyboard shortcuts (?)" onclick={() => help.showModal()}>?</button>
      </div>
      <StatusLine
        {status}
        {error}
        title={meta?.title ?? null}
        durationLabel={meta ? formatTimestamp(meta.duration_secs) : null}
      />
    </header>

    <div class="main">
      <section class="preview" aria-label="Video preview">
        {#if preview}
          {#key preview}
          <VideoPlayer
            bind:this={player}
            fps={meta?.fps ?? null}
            onStep={stepFrame}
            onSkip={skipBy}
            {onStop}
            {onPlayPause}
            src={preview.url_or_path}
            mode={preview.mode}
            bind:currentTime
            {playbackMode}
            onError={onPreviewError}
            onPlayState={onPlayState}
          />
          {/key}
        {:else}
          <div class="preview-placeholder">
            <Film size={36} strokeWidth={1.5} class="placeholder-icon" aria-hidden="true" />
            <p>{busy ? "Loading preview…" : "Drop a video here"}</p>
            <p class="muted">{busy ? status : "Open a local file or fetch a video URL"}</p>
            {#if lastLocal && !busy}
              <button class="open-file" onclick={() => loadVideo(lastLocal)}>Reopen {lastLocal.split(/[\\/]/).pop()}</button>
            {/if}
          </div>
        {/if}
      </section>

      <ExportPanel
        {meta}
        bind:inPoint
        bind:outPoint
        onSeek={onSeek}
        {duration}
        bind:maxHeight
        bind:includeAudio
        bind:exportKind
        bind:savePath
        {canExport}
        {exporting}
        {cancelling}
        {onCancel}
        onExport={() => void onExport()}
      />
    </div>

    {#if preview && clips.length}
      <ClipList bind:this={clipList} {results} skip={i => results[i] = "Cancelled"} retry={i => void onExport([clips[i]], i)}
        bind:clips {inPoint} {outPoint} {canExport} {exporting}
        onSelect={selectClip} onBatch={() => void onExport(clips)} />
    {/if}

    <Timeline
      {travel} {addClip} {exporting}
      canUndo={history.index > 0} canRedo={history.index < history.entries.length - 1}
      {clips} {fps} bind:editing
      bind:view
      {peaks}
      bind:this={timeline}
      {preview}
      playing={playerPlaying}
      {duration}
      bind:currentTime
      bind:inPoint
      bind:outPoint
      {selectionPlaying}
      onSeek={onSeek}
      onSetIn={setInFromPlayhead}
      onSetOut={setOutFromPlayhead}
      onJumpToIn={jumpToIn}
      onJumpToOut={jumpToOut}
      onPlaySelection={onPlaySelection}
    />
  </div>
{/if}

<dialog bind:this={help} aria-label="Keyboard shortcuts">
  <h2>Keyboard shortcuts</h2>
  {#each [
    ["Open file", "⌘ or Ctrl + O"], ["Play / pause", "Space"], ["Step one frame", ",  /  ."], ["Skip 5 or 10 seconds", "← →  /  Shift + ← →"],
    ["Save selection", "B"], ["Set In / Out", "I  /  O"], ["Fit selection / all", "F  /  0"], ["Zoom in / out", "+  /  −"],
    ["Pan", "Middle drag or Shift + drag empty track"], ["Bypass snapping", "Shift while trimming"],
    ["Undo / redo", "⌘ or Ctrl + Z / Shift + Z"], ["Shortcuts", "?"]
  ] as row}
    <div><span>{row[0]}</span><kbd>{row[1]}</kbd></div>
  {/each}
  <form method="dialog"><button>Close</button></form>
</dialog>

<style>
  .drop {
    position: fixed; inset: 12px; z-index: 20; display: grid; place-items: center;
    background: rgb(16 16 19 / 90%); border: 2px dashed var(--accent); border-radius: 12px;
    font-size: 20px; pointer-events: none;
  }
  .open-file { display: flex; align-items: center; gap: 6px; flex: none; background: var(--surface); border-color: var(--border); color: var(--text); }
  .open-file:hover:not(:disabled) { background: var(--border); }
  .source-row { display: flex; gap: 6px; }
  .help { background: var(--surface); color: var(--text); border-color: var(--border); }
  dialog { width: min(500px, 90vw); color: var(--text); background: var(--surface); border: 1px solid var(--border); border-radius: 10px; padding: 20px; }
  dialog::backdrop { background: #0009; }
  dialog h2 { margin: 0 0 12px; font-size: 17px; }
  dialog div { display: flex; justify-content: space-between; gap: 12px; padding: 7px 0; border-top: 1px solid var(--border); }
  dialog kbd { color: var(--muted); font-size: 12px; }
  dialog form { margin-top: 12px; text-align: right; }
  .boot {
    min-height: 100vh;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.65rem;
    color: var(--muted);
  }

  .boot :global(.spin) {
    animation: spin 0.9s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .app {
    min-height: 100vh;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    padding: 0.75rem;
    max-width: 1500px;
    margin: 0 auto;
  }

  .top {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .stale {
    margin: 0;
    padding: 0.5rem 0.75rem;
    display: flex;
    align-items: center;
    gap: 0.45rem;
    background: var(--surface);
    border: 1px solid var(--border);
    border-left: 3px solid var(--danger);
    border-radius: 8px;
    color: var(--muted);
    font-size: 0.875rem;
  }

  .stale :global(svg) {
    flex-shrink: 0;
    color: var(--danger);
  }

  .stale code {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    color: var(--text);
  }

  .main {
    display: grid;
    grid-template-columns: minmax(0, 1.6fr) minmax(240px, 0.95fr);
    gap: 0.75rem;
    flex: 1;
    min-height: 280px;
    min-width: 0;
    align-items: stretch;
  }

  .preview {
    min-height: 240px;
    min-width: 0;
  }

  .main :global(.export-panel) {
    min-height: 0;
  }

  .preview-placeholder {
    height: 100%;
    min-height: 240px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 1rem;
    text-align: center;
  }

  .preview-placeholder :global(.placeholder-icon) {
    color: var(--muted);
    opacity: 0.7;
    margin-bottom: 0.35rem;
  }

  .preview-placeholder p { margin: 0; }

  .muted {
    color: var(--muted);
    font-size: 0.9rem;
  }

  @media (max-height: 780px) {
    .app { gap: 5px; padding: 7px; }
    .top { gap: 3px; }
  }

  @media (max-width: 680px) {
    .main {
      grid-template-columns: 1fr;
    }
  }
</style>
