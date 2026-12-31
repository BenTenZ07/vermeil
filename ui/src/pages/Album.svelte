<script lang="ts">
  import { api, type Album } from '../lib/api';
  import { albumQuality, count, span } from '../lib/format';
  import { store } from '../lib/store.svelte';
  import AlbumCard from '../components/AlbumCard.svelte';
  import Grid from '../components/Grid.svelte';
  import Hero from '../components/Hero.svelte';
  import Icon from '../components/Icon.svelte';
  import TrackList from '../components/TrackList.svelte';
  let { id }: { id: number } = $props();
  let a = $state.raw<Album | null | undefined>();
  let ids = $state.raw<number[]>([]);
  let more = $state.raw<Album[]>([]);
  const set = $derived(`album:${id}`);
  $effect(() => {
    void store.libraryRev;
    Promise.all([api.album(id), api.trackIds(set)]).then(async ([x, t]) => {
      const first = a === undefined;
      ids = t;
      a = x;
      if (first) store.restore();
      if (x?.artistId) more = ((await api.artist(x.artistId))?.albums ?? []).filter((o) => o.id !== id);
    });
  });
  const multi = $derived(new Set(ids.map((i) => store.tracks.get(i)?.discNo ?? 1)).size > 1);
</script>

<div class="page">
  {#if a}
    <Hero title={a.title} {set} color={a.color} art={a.art}>
      {#snippet meta()}
        <p class="by">{#if a!.artistId}<button class="link" onclick={() => store.go({ name: 'artist', id: a!.artistId! })}>{a!.artist}</button>{:else}{a!.artist}{/if}</p>
        <p class="num">{a!.year ? `${a!.year}, ` : ''}{count(a!.tracks, 'song')}, {span(a!.duration)}{#if a!.quality}<span class="q">{albumQuality(a!.quality)}</span>{/if}</p>
      {/snippet}
      {#snippet actions()}<button class="ib" aria-label="More for this album" onclick={(e) => store.openMenu(e, store.setMenu(set), e.currentTarget)}><Icon name="more" /></button>{/snippet}
    </Hero>
    <TrackList {ids} {set} album art={false} discs={multi} />
    {#if more.length}
      <h2>More by {a.artist}</h2>
      <Grid items={more} rows={1}>{#snippet item(x)}<AlbumCard album={x} by="year" />{/snippet}</Grid>
    {/if}
  {:else if a === null}
    <div class="empty"><h2>This album is no longer in your library</h2><p>Its files were moved or removed.</p></div>
  {/if}
</div>

<style>
  .by { font-weight: 600; color: var(--ink); }
  .q { margin-left: 14px; color: var(--gold); font-weight: 550; }
  h2 { margin: 40px 0 8px; }
</style>
