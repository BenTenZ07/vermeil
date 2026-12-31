<script lang="ts">
  import { icons, type IconName } from '../lib/icons';
  let { name }: { name: IconName } = $props();
  const raw = $derived(icons[name]);
  const filled = $derived(raw.startsWith('f:'));
</script>

<svg viewBox="0 0 24 24" aria-hidden="true" class:filled><path d={filled ? raw.slice(2) : raw} /></svg>

<style>
  svg {
    width: 1em; height: 1em; display: block; flex: none; fill: none; stroke: currentColor; stroke-width: 1.6;
    stroke-linecap: round; stroke-linejoin: round;
  }
  .filled { fill: currentColor; stroke: none; }
</style>
