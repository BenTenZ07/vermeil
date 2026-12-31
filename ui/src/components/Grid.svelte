<script lang="ts" generics="T">
  // A grid that renders only the rows near the viewport.
  import type { Snippet } from 'svelte';
  import { untrack } from 'svelte';
  import { store } from '../lib/store.svelte';
  let { items, item, min = 176, extra = 56, rows = 0 }: {
    items: T[]; item: Snippet<[T]>; min?: number; extra?: number; /** Show only this many rows, for shelves. */ rows?: number;
  } = $props();
  let el = $state<HTMLElement>();
  let width = $state(0);
  let view = $state({ from: 0, to: 6 });
  const cols = $derived(Math.max(2, Math.floor(width / min)));
  const height = $derived(width / cols + extra);
  const total = $derived(rows ? Math.min(rows, Math.ceil(items.length / cols)) : Math.ceil(items.length / cols));
  const shown = $derived.by(() => {
    const from = rows ? 0 : Math.min(view.from, total);
    const to = rows ? total : Math.min(view.to, total);
    return { from, items: items.slice(from * cols, to * cols) };
  });
  function measure() {
    if (!el || !store.scroller || rows || !height) return;
    const top = store.scroller.getBoundingClientRect().top - el.getBoundingClientRect().top;
    const from = Math.max(0, Math.floor(top / height) - 2);
    const to = Math.ceil((top + store.scroller.clientHeight) / height) + 2;
    if (from !== view.from || to !== view.to) view = { from, to };
  }
  $effect(() => {
    void [height, items];
    untrack(measure);
  });
  $effect(() => {
    const s = store.scroller;
    s?.addEventListener('scroll', measure, { passive: true });
    addEventListener('resize', measure);
    untrack(measure);
    return () => {
      s?.removeEventListener('scroll', measure);
      removeEventListener('resize', measure);
    };
  });
</script>

<div class="outer" bind:this={el} bind:clientWidth={width} style:height="{total * height}px">
  {#if width}
    <div class="grid" style:grid-template-columns="repeat({cols}, minmax(0, 1fr))" style:grid-auto-rows="{height}px" style:transform="translateY({shown.from * height}px)">
      {#each shown.items as x (x)}{@render item(x)}{/each}
    </div>
  {/if}
</div>

<style>
  .outer { margin: 0 -10px; overflow: hidden; }
  .grid { display: grid; }
</style>
