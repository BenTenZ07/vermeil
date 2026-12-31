<script lang="ts">
  import { api, type ArtistPage } from '../lib/api';
  import { count } from '../lib/format';
  import { store } from '../lib/store.svelte';
  import AlbumCard from '../components/AlbumCard.svelte';
  import Grid from '../components/Grid.svelte';
  import Hero from '../components/Hero.svelte';
  import TrackList from '../components/TrackList.svelte';
  let { id }: { id: number } = $props();
  let p = $state.raw<ArtistPage | null | undefined>();
  let all = $state.raw<number[] | null>(null);
  const set = $derived(`artist:${id}`);
  $effect(() => {
    void store.libraryRev;
    api.artist(id).then((r) => {
      const first = p === undefined;
      p = r;
      if (first) store.restore();
    });
  });
  let some = $state.raw<number[]>([]);
  const played = $derived(!!p?.top.length);
  const top = $derived(played ? p!.top.map((t) => t.id) : some);
  $effect(() => {
    if (p && !p.top.length) api.trackIds(set).then((r) => (some = r.slice(0, 5)));
  });
</script>

<div class="page">
  {#if p}
    <Hero title={p.artist.name} {set} color={p.artist.color} art={p.artist.art} round icon="artist">
      {#snippet meta()}<p>{p!.artist.albums ? count(p!.artist.albums, 'album') + ', ' : ''}{count(p!.artist.tracks, 'song')}</p>{/snippet}
    </Hero>
    {#if all}
      <div class="line"><h2>All songs</h2><button class="link muted small" onclick={() => (all = null)}>Show fewer</button></div>
      <TrackList ids={all} {set} />
    {:else if top.length}
      <div class="line"><h2>{played ? 'Most played' : 'Songs'}</h2>{#if p.artist.tracks > top.length}<button class="link muted small" onclick={async () => (all = await api.trackIds(set))}>Show all {p.artist.tracks}</button>{/if}</div>
      <TrackList ids={top} set={`tracks:${top.join(',')}`} />
    {/if}
    {#if p.albums.length}<h2>Albums</h2><Grid items={p.albums}>{#snippet item(a)}<AlbumCard album={a} by="year" />{/snippet}</Grid>{/if}
    {#if p.appearsOn.length}<h2>Appears on</h2><Grid items={p.appearsOn}>{#snippet item(a)}<AlbumCard album={a} />{/snippet}</Grid>{/if}
  {:else if p === null}
    <div class="empty"><h2>This artist is no longer in your library</h2><p>Their files were moved or removed.</p></div>
  {/if}
</div>

<style>
  h2 { margin: 36px 0 8px; }
  .line { display: flex; align-items: baseline; justify-content: space-between; margin-bottom: 8px; }
  .line h2 { margin: 0; }
</style>
