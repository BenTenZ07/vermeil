<script lang="ts">
  import { artUrl } from '../lib/format';
  import Icon from './Icon.svelte';
  import type { IconName } from '../lib/icons';
  let { hash = null, hashes, size = 's', round = false, icon = 'album', alt = '' }: {
    hash?: string | null; hashes?: string[]; size?: 's' | 'm' | 'l'; round?: boolean; icon?: IconName; alt?: string;
  } = $props();
  const many = $derived((hashes?.length ?? 0) >= 4);
  const single = $derived(hash ?? hashes?.[0] ?? null);
</script>

<div class="art" class:round class:many>
  {#if many}
    {#each hashes!.slice(0, 4) as h (h)}<img src={artUrl(h, size === 's' ? 's' : 'm')} alt="" loading="lazy" decoding="async" />{/each}
  {:else if single}
    <img src={artUrl(single, size)} {alt} loading="lazy" decoding="async" />
  {:else}
    <Icon name={icon} />
  {/if}
</div>

<style>
  .art {
    width: 100%; aspect-ratio: 1; border-radius: 3px; overflow: hidden; background: var(--raised-hi); color: var(--dim);
    display: grid; place-items: center; font-size: clamp(18px, 40cqw, 72px); container-type: inline-size; flex: none;
  }
  .art :global(svg) { stroke-width: 1; width: 38cqw; height: 38cqw; }
  .round { border-radius: 50%; }
  .many { grid-template: 1fr 1fr / 1fr 1fr; }
  img { width: 100%; height: 100%; object-fit: cover; }
</style>
