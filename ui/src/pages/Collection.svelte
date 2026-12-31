<script lang="ts">
  import { api } from '../lib/api';
  import { store } from '../lib/store.svelte';
  import { count } from '../lib/format';
  import Icon from '../components/Icon.svelte';
  import TrackList from '../components/TrackList.svelte';
  let { kind }: { kind: 'favorites' | 'history' } = $props();
  let ids = $state.raw<number[] | null>(null);
  $effect(() => {
    void [store.libraryRev, kind === 'favorites' ? store.favoritesRev : store.historyRev];
    api.trackIds(kind).then((r) => {
      const first = !ids;
      ids = r;
      if (first) store.restore();
    });
  });
  const playing = $derived(store.isPlaying(kind));
</script>

<div class="page">
  <div class="page-head">
    {#if ids?.length}<button class="play" onclick={() => store.playSet(kind)} aria-label={playing ? 'Pause' : 'Play'}><Icon name={playing ? 'pause' : 'play'} /></button>{/if}
    <h1>{kind === 'favorites' ? 'Favourites' : 'Recently played'}</h1>
    <span class="muted small num">{ids?.length ? count(ids.length, 'song') : ''}</span>
    {#if ids?.length}<button class="btn" onclick={() => store.playSet(kind, true)}><Icon name="shuffle" />Shuffle</button>{/if}
  </div>
  {#if ids?.length}<TrackList {ids} set={kind} />
  {:else if ids}
    <div class="empty">
      {#if kind === 'favorites'}<h2>No favourites yet</h2><p>Select the heart on any song to keep it here.</p>
      {:else}<h2>Nothing played yet</h2><p>Songs show up here once you've heard at least half of them. This history stays on your computer.</p>{/if}
    </div>
  {/if}
</div>
