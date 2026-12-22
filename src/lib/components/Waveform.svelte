<script lang="ts">
  import { visiblePeaks, type Peaks, type View } from "$lib/timeline";

  let { peaks, view, width }: { peaks: Peaks; view: View; width: number } = $props();
  let canvas: HTMLCanvasElement;
  $effect(() => {
    const ctx = canvas.getContext("2d");
    if (!ctx || !width) return;
    canvas.width = width * 2;
    const columns = visiblePeaks(peaks, view, canvas.width);
    ctx.fillStyle = "#7aa3ff";
    columns.forEach((value, x) => {
      const height = Math.max(1, Math.round(24 * value / 128));
      ctx.fillRect(x, 24 - height, 1, height * 2);
    });
  });
</script>

<canvas bind:this={canvas} height="48" aria-hidden="true"></canvas>

<style>
  canvas { position: absolute; bottom: 0; width: 100%; height: 24px; background: #172036; }
</style>
