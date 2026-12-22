<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import type { PreviewResult } from "$lib/types";
  import type { View } from "$lib/timeline";

  let { preview, view, width }: { preview: PreviewResult; view: View; width: number } = $props();
  let canvas: HTMLCanvasElement;
  const src = $derived(preview.mode === "file" ? convertFileSrc(preview.url_or_path) : preview.url_or_path);

  // A separate decoder keeps thumbnail seeks independent of playback. Drawing
  // directly to canvas works for remote media without reading back pixels.
  $effect(() => {
    const url = src;
    const { start, span } = view;
    const count = Math.min(24, Math.ceil(width / 78));
    const ctx = canvas.getContext("2d");
    if (!ctx || !count || !span) return;
    canvas.width = width * 2;
    const tile = canvas.width / count;
    const video = document.createElement("video");
    video.muted = true;
    video.playsInline = true;
    video.preload = "metadata";
    let index = 0;
    let timeout: ReturnType<typeof setTimeout>;
    function stop() {
      clearTimeout(timeout);
      video.onloadedmetadata = video.onseeked = video.onerror = null;
      video.removeAttribute("src");
      video.load();
    }
    function next() {
      clearTimeout(timeout);
      if (index >= count || !Number.isFinite(video.duration)) return stop();
      timeout = setTimeout(stop, 8000);
      video.currentTime = Math.min(video.duration - 0.001, start + span * (index + 0.5) / count);
    }
    video.onloadedmetadata = next;
    video.onerror = stop;
    video.onseeked = () => {
      const w = video.videoWidth;
      const h = video.videoHeight;
      if (!w || !h) return stop();
      const scale = Math.max(tile / w, canvas.height / h);
      const sw = tile / scale;
      const sh = canvas.height / scale;
      ctx.drawImage(video, (w - sw) / 2, (h - sh) / 2, sw, sh, index * tile, 0, tile, canvas.height);
      index++;
      next();
    };
    timeout = setTimeout(() => {
      timeout = setTimeout(stop, 10000);
      video.src = url;
    }, 250);
    return stop;
  });
</script>

<canvas bind:this={canvas} height="88" aria-hidden="true"></canvas>

<style>
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; opacity: 0.75; }
</style>
