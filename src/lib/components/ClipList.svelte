<script lang="ts">
  import Pencil from "@lucide/svelte/icons/pencil";
  import X from "@lucide/svelte/icons/x";
  import { tick } from "svelte";
  import { timecode, type Clip } from "$lib/timeline";

  let { clips = $bindable(), inPoint, outPoint, onSelect, onBatch, canExport, exporting, results, retry, skip }: {
    clips: Clip[];
    results: string[];
    retry: (index: number) => void;
    skip: (index: number) => void;
    inPoint: number;
    outPoint: number;
    onSelect: (clip: Clip) => void;
    onBatch: () => void;
    canExport: boolean;
    exporting: boolean;
  } = $props();

  let renaming = $state<number | null>(null);
  let nameInput = $state<HTMLInputElement>();

  async function rename(index: number) {
    renaming = index;
    await tick();
    nameInput?.focus();
    nameInput?.select();
  }

  let list: HTMLDivElement;
  const matches = (clip: Clip) => clip.start === inPoint && clip.end === outPoint;

  export function revealLatest() {
    list.scrollLeft = list.scrollWidth;
  }
</script>

<div class="clips" role="group" aria-label="Saved selections">
  <span>Selections</span>
  <div bind:this={list} class="list">
    {#each clips as clip, index}
      <div class="item" class:current={matches(clip)}>
        {#if renaming === index}
          <input bind:this={nameInput} value={clip.name ?? ""} maxlength="80"
            aria-label="Selection name" placeholder="Selection name"
            onkeydown={e => {
              if (e.key === "Escape") e.currentTarget.value = clip.name ?? "";
              if (e.key === "Escape" || e.key === "Enter") e.currentTarget.blur();
            }}
            onblur={e => {
              clip.name = e.currentTarget.value.trim() || undefined;
              renaming = null;
            }} />
        {:else}
          <button disabled={exporting} onclick={() => onSelect(clip)}
            title="{clip.name || 'Selection ' + (index + 1)} · {timecode(clip.start)} – {timecode(clip.end)}">
            {index + 1} · <span class="name">{clip.name || timecode(clip.start) + " – " + timecode(clip.end)}</span>
            {#if results[index]}<span class="result">{results[index]}</span>{/if}
          </button>
          {#if exporting && results[index] === "Queued"}
            <button onclick={() => skip(index)}>Skip</button>
          {/if}
          {#if !exporting && (results[index] === "Failed" || results[index] === "Cancelled")}
            <button onclick={() => retry(index)}>Retry</button>
          {/if}
          <button disabled={exporting} aria-label="Rename selection {index + 1}" title="Rename selection" onclick={() => rename(index)}>
            <Pencil size={12} />
          </button>
        {/if}
        <button disabled={exporting} title="Remove selection" aria-label="Remove selection {index + 1}" onclick={() => clips.splice(index, 1)}>
          <X size={13} />
        </button>
      </div>
    {/each}
  </div>
  <button class="batch" disabled={!canExport} onclick={onBatch}>Export all ({clips.length})</button>
</div>

<style>
  .clips, .list, .item, button { display: flex; align-items: center; }
  .clips, .list { gap: 6px; min-width: 0; }
  .clips { font-size: 12px; color: var(--muted); }
  .list { overflow-x: auto; flex: 1; padding: 3px; }
  .item { border-radius: 5px; background: var(--surface); flex: none; font-variant-numeric: tabular-nums; }
  .current { box-shadow: inset 0 0 0 1px var(--selection); }
  button { background: transparent; color: var(--text); padding: 4px 7px; gap: 4px; white-space: nowrap; }
  .result { color: var(--selection); }
  .name { max-width: 190px; overflow: hidden; text-overflow: ellipsis; }
  input { width: 160px; background: var(--bg); border: 0; padding: 4px; color: var(--text); }
  .item button { border-color: transparent; }
  button:disabled { opacity: 0.55; }
  button:hover:not(:disabled) { background: var(--border); }
  .batch { color: var(--accent-hover); border-color: var(--accent); }
</style>
