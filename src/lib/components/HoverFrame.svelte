<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { timecode } from "$lib/timeline";
  import type { PreviewResult } from "$lib/types";

  let { preview, time, x }: { preview: PreviewResult; time: number; x: number } = $props();
  const src = $derived(preview.mode === "file" ? convertFileSrc(preview.url_or_path) : preview.url_or_path);
  let video = $state<HTMLVideoElement>();
  let ready = $state(false);
  let failed = $state(false);

  $effect(() => {
    const target = time;
    if (!ready) return;
    const timer = setTimeout(() => {
      if (!video) return;
      video.currentTime = Math.max(0, Math.min(target, video.duration - 0.001));
    }, 45);
    return () => clearTimeout(timer);
  });
</script>

<div class="hover" style:left="{x}px" aria-hidden="true">
  {#if !failed}
    <video bind:this={video} {src} muted playsinline preload="auto"
      onloadedmetadata={() => ready = true} onerror={() => failed = true}></video>
  {/if}
  {timecode(time)}
</div>

<style>
  .hover {
    position: absolute;
    bottom: calc(100% + 6px);
    transform: translateX(-50%);
    pointer-events: none;
    z-index: 8;
    padding: 4px;
    background: var(--surface);
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: 6px;
    box-shadow: 0 3px 12px #0008;
    font: 11px ui-monospace, monospace;
    text-align: center;
  }
  video { display: block; width: 144px; height: 81px; object-fit: contain; background: black; margin-bottom: 4px; }
</style>
