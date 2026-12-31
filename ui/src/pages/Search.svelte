<script lang="ts">
  import { api, type SearchResult } from '../lib/api';
  import { count } from '../lib/format';
  import { store } from '../lib/store.svelte';
  import AlbumCard from '../components/AlbumCard.svelte';
  import Card from '../components/Card.svelte';
  import Grid from '../components/Grid.svelte';
  import TrackList from '../components/TrackList.svelte';
  let { q }: { q: string } = $props();
  let r = $state.raw<SearchResult | null>(null);
  let ids = $state.raw<number[]>([]);
  let shown = $state('');
  let all = $state(false);
  let turn = 0;
  const view = $derived({ sort: '', desc: false, quality: 'all', text: shown });
  $effect(() => {
    void store.libraryRev;
    const text = q;
    const mine = ++turn;
    if (!text) {
      r = null;
      return;
    }
    const timer = setTimeout(async () => {
      const [a, b] = await Promise.all([api.search(text), api.trackIds('search', { sort: '', desc: false, quality: 'all', text })]);
      if (mine !== turn) return;
      const first = !r;
      if (text !== shown) all = false;
      [r, ids, shown] = [a, b, text];
      if (first) store.restore();
    }, 60);
    return () => clearTimeout(timer);
  });
  const nothing = $derived(r && !ids.length && !r.albums.length && !r.artists.length && !r.playlists.length);
</script>

<div class="page">
  {#if !q}
    <div class="empty"><h2>Search your library</h2><p>Find songs, albums, artists and playlists. Part of a word is enough, and accents don't matter.</p></div>
  {:else if nothing}
    <div class="empty"><h2>Nothing matches “{shown}”</h2><p>Check the spelling, or look for it on Discover.</p><button class="btn" onclick={() => store.go({ name: 'discover' })}>Open Discover</button></div>
  {:else if r}
    {#if r.artists.length}<h2>Artists</h2><Grid items={r.artists} rows={1}>{#snippet item(a)}<Card title={a.name} sub={count(a.tracks, 'song')} art={a.art} round set={`artist:${a.id}`} open={() => store.go({ name: 'artist', id: a.id })} />{/snippet}</Grid>{/if}
    {#if r.albums.length}<h2>Albums</h2><Grid items={r.albums} rows={1}>{#snippet item(a)}<AlbumCard album={a} />{/snippet}</Grid>{/if}
    {#if r.playlists.length}<h2>Playlists</h2><Grid items={r.playlists} rows={1}>{#snippet item(p)}<Card title={p.name} sub={count(p.tracks, 'song')} art={p.arts[0]} set={`playlist:${p.id}`} open={() => store.go({ name: 'playlist', id: p.id })} />{/snippet}</Grid>{/if}
    {#if ids.length}
      <div class="line"><h2>Songs</h2>{#if !all && ids.length > 8}<button class="link muted small" onclick={() => (all = true)}>Show all {ids.length.toLocaleString()}</button>{/if}</div>
      <TrackList ids={all ? ids : ids.slice(0, 8)} set="search" {view} />
    {/if}
  {/if}
</div>

<style>
  h2 { margin: 28px 0 8px; }
  .page > h2:first-child, .line:first-child h2 { margin-top: 0; }
  .line { display: flex; justify-content: space-between; align-items: baseline; }
</style>
