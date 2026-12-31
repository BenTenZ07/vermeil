<script lang="ts">
  import { api } from '../lib/api';
  import { count, span } from '../lib/format';
  import { store } from '../lib/store.svelte';
  import Hero from '../components/Hero.svelte';
  import TrackList from '../components/TrackList.svelte';
  let { id }: { id: number } = $props();
  let ids = $state.raw<number[] | null>(null);
  const set = $derived(`playlist:${id}`);
  const p = $derived(store.playlists.find((x) => x.id === id));
  $effect(() => {
    void [store.libraryRev, store.playlistRev];
    api.trackIds(set).then((r) => {
      const first = !ids;
      ids = r;
      if (first) store.restore();
    });
  });
  async function remove(at: number[]) {
    for (const i of [...at].sort((a, b) => b - a)) await api.playlistEdit({ op: 'remove', id, index: i }).catch((e) => store.toast(String(e)));
    store.playlistRev++;
    store.refreshPlaylists();
  }
</script>

<div class="page">
  {#if p && ids}
    <Hero title={p.name} {set} arts={p.arts} icon="songs" disabled={!ids.length} color={store.tracks.get(ids[0])?.color}>
      {#snippet meta()}<p class="num">{count(p!.tracks, 'song')}{p!.duration ? `, ${span(p!.duration)}` : ''}</p>{/snippet}
    </Hero>
    {#if ids.length}
      <TrackList {ids} {set} onmove={(from, to) => store.editPlaylist({ op: 'move', id, from, to })} extraMenu={(at) => [{ label: 'Remove from this playlist', run: () => remove(at) }]} />
    {:else}
      <div class="empty"><h2>Nothing in this playlist yet</h2><p>Drag songs onto it in the sidebar, or right-click any song or album and choose Add to playlist.</p><button class="btn" onclick={() => store.go({ name: 'songs' })}>Browse songs</button></div>
    {/if}
  {:else if ids}
    <div class="empty"><h2>This playlist was deleted</h2></div>
  {/if}
</div>
