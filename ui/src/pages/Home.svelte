<script lang="ts">
  import { api, type Album, type Home } from '../lib/api';
  import { addFolder } from '../lib/folders';
  import { store } from '../lib/store.svelte';
  import AlbumCard from '../components/AlbumCard.svelte';
  import Art from '../components/Art.svelte';
  import Grid from '../components/Grid.svelte';
  import Icon from '../components/Icon.svelte';

  let home = $state.raw<Home | null>(null);
  $effect(() => {
    void [store.libraryRev, store.historyRev];
    api.home().then((h) => {
      const first = !home;
      home = h;
      if (first) store.restore();
    });
  });
  const hour = new Date().getHours();
  const hello = hour < 5 ? 'Late listening' : hour < 12 ? 'Good morning' : hour < 18 ? 'Good afternoon' : 'Good evening';
  const none = $derived(home && !home.added.length);
</script>

{#snippet shelf(title: string, items: Album[], rows = 1)}
  {#if items.length}
    <section><h2>{title}</h2><Grid {items} {rows}>{#snippet item(a)}<AlbumCard album={a} />{/snippet}</Grid></section>
  {/if}
{/snippet}

<div class="page">
  {#if !store.roots.length}
    <div class="empty start">
      <svg viewBox="0 0 200 200" aria-hidden="true">{#each Array(14) as _, i (i)}<circle cx="100" cy="100" r={22 + i * 5.6} />{/each}<circle class="hub" cx="100" cy="100" r="5" /></svg>
      <h1>Add your music</h1>
      <p>Choose the folder where you keep your albums. Vermeil reads it and never changes, moves or renames your files.</p>
      <button class="btn primary" onclick={addFolder}><Icon name="folder" />Choose folder</button>
    </div>
  {:else if none}
    <div class="empty">
      {#if store.scan?.running}
        <h2>Reading your library</h2><p>Albums appear here as they're found. You can start playing before it finishes.</p>
      {:else}
        <h2>No music found yet</h2><p>The folders you added don't contain any FLAC, WAV, AIFF, ALAC, MP3, AAC, OGG or Opus files.</p>
        <button class="btn" onclick={() => store.go({ name: 'settings' })}>Manage folders</button>
      {/if}
    </div>
  {:else if home}
    <h1>{hello}</h1>
    {#if home.recent.length}
      <div class="recent">
        {#each home.recent.slice(0, 8) as a (a.id)}
          {@const set = `album:${a.id}`}
          <div class="tile">
            <button class="open" onclick={() => store.go({ name: 'album', id: a.id })} oncontextmenu={(e) => store.openMenu(e, store.setMenu(set))}>
              <span class="cover"><Art hash={a.art} /></span><span class="name" class:gold={store.queue?.context === set}>{a.title}</span>
            </button>
            <button class="play" class:on={store.isPlaying(set)} onclick={() => store.playSet(set)} aria-label={`${store.isPlaying(set) ? 'Pause' : 'Play'} ${a.title}`}><Icon name={store.isPlaying(set) ? 'pause' : 'play'} /></button>
          </div>
        {/each}
      </div>
    {/if}
    {@render shelf('Recently added', home.added, 2)}
    {@render shelf('Most played', home.mostPlayed)}
    {@render shelf('High-resolution albums', home.hires)}
  {/if}
</div>

<style>
  h1 { font-size: 30px; margin-bottom: 18px; }
  section { margin-top: 32px; }
  section h2 { margin-bottom: 8px; }
  .recent { display: grid; grid-template-columns: repeat(auto-fill, minmax(240px, 1fr)); gap: 8px; }
  .tile { position: relative; background: var(--wash); border-radius: 5px; overflow: hidden; }
  .tile:hover { background: var(--wash-hi); }
  .open { width: 100%; display: flex; align-items: center; gap: 12px; padding-right: 60px; }
  .open:focus-visible { outline-offset: -2px; }
  .cover { width: 60px; flex: none; }
  .cover :global(.art) { border-radius: 0; }
  .name { font-weight: 550; line-height: 1.25; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; }
  .tile .play { position: absolute; right: 12px; top: 12px; width: 36px; height: 36px; font-size: 18px; opacity: 0; }
  .tile:hover .play, .tile .play:focus-visible, .play.on { opacity: 1; }
  .start { padding-top: 7vh; }
  .start h1 { color: var(--ink); margin: 28px 0 10px; font-size: 34px; }
  svg { width: 190px; }
  circle { fill: none; stroke: var(--gold); stroke-width: 0.6; opacity: 0.55; }
  .hub { fill: var(--gold); opacity: 1; }
</style>
