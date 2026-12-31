<script lang="ts">
  import { store } from '../lib/store.svelte';
  import Art from './Art.svelte';
  import Icon from './Icon.svelte';
  let { title, sub = '', note = '', art = null, round = false, set, open, menu }: {
    title: string; sub?: string; note?: string; art?: string | null; round?: boolean; set: string; open: () => void;
    menu?: (e: MouseEvent) => void;
  } = $props();
  const playing = $derived(store.isPlaying(set));
</script>

<article class="card" oncontextmenu={menu}>
  <div class="cover">
    <Art hash={art} size="m" {round} icon={round ? 'artist' : 'album'} />
    <button class="play" class:on={playing} onclick={() => store.playSet(set)} aria-label={`${playing ? 'Pause' : 'Play'} ${title}`}><Icon name={playing ? 'pause' : 'play'} /></button>
  </div>
  <button class="open ell" class:gold={store.queue?.context === set && store.current} onclick={open} title={title}>{title}</button>
  <div class="line muted small"><span class="ell">{sub}</span>{#if note}<span class="note">{note}</span>{/if}</div>
</article>

<style>
  .card { position: relative; padding: 10px; border-radius: 8px; min-width: 0; }
  .card:hover, .card:focus-within { background: var(--wash); }
  .cover { position: relative; margin-bottom: 10px; }
  .cover .play {
    position: absolute; right: 8px; bottom: 8px; z-index: 1; width: 44px; height: 44px; opacity: 0; translate: 0 6px;
    box-shadow: 0 6px 14px rgb(0 0 0 / 0.5); transition: opacity 0.18s, translate 0.18s var(--ease), background 0.15s, transform 0.15s;
  }
  .card:hover .play, .play:focus-visible, .play.on { opacity: 1; translate: 0; }
  .open { display: block; width: 100%; font-weight: 550; }
  /* The whole card opens; the play button sits above this. */
  .open::after { content: ''; position: absolute; inset: 0; border-radius: 8px; }
  .open:focus-visible { outline: 0; }
  .open:focus-visible::after { outline: 2px solid var(--gold-hi); }
  .line { display: flex; gap: 8px; justify-content: space-between; }
  .note { flex: none; color: var(--dim); }
</style>
