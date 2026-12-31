<script lang="ts">
  import { store } from '../lib/store.svelte';
  import { signalLabel } from '../lib/format';
  let { onclick, on = false }: { onclick: () => void; on?: boolean } = $props();
  const p = $derived(store.player.path);
  const text = $derived(p && { bitPerfect: 'Bit-perfect', lossyDirect: 'Direct', altered: 'Altered' }[p.verdict]);
</script>

{#if p}
  <button class="lamp {p.verdict}" class:on {onclick} title="Show the signal path">
    <svg viewBox="0 0 46 10" aria-hidden="true">
      <line x1="6" y1="5" x2="20" y2="5" class:cut={p.verdict === 'altered' && p.output.exclusive} />
      <line x1="26" y1="5" x2="40" y2="5" class:cut={p.verdict === 'altered' && !p.output.exclusive} />
      <circle cx="4" cy="5" r="2.6" /><circle cx="23" cy="5" r="2.6" /><circle cx="42" cy="5" r="2.6" />
    </svg>
    <span class="num">{signalLabel(p)}</span>
    <span class="word">{text}</span>
  </button>
{/if}

<style>
  .lamp { display: grid; grid-template-columns: auto auto; column-gap: 8px; align-items: center; padding: 5px 9px; border-radius: 8px; font-size: 12px; line-height: 1.3; color: var(--gold); white-space: nowrap; }
  .lamp:hover, .on { background: var(--wash); }
  svg { width: 46px; height: 10px; stroke: currentColor; fill: currentColor; stroke-width: 1.4; }
  .cut { stroke-dasharray: 2 3; }
  .word { grid-column: 1 / -1; color: var(--muted); font-size: 11.5px; }
  .lossyDirect { color: var(--ink); }
  .altered { color: var(--copper); }
  .num { font-weight: 600; }
</style>
