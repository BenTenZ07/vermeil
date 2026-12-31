<script lang="ts">
  import { api, type Album } from '../lib/api';
  import { count } from '../lib/format';
  import { persistUi, store } from '../lib/store.svelte';
  import AlbumCard from '../components/AlbumCard.svelte';
  import Grid from '../components/Grid.svelte';
  let all = $state.raw<Album[] | null>(null);
  let text = $state('');
  $effect(() => {
    void store.libraryRev;
    api.albums(store.ui.albumSort, store.ui.albumDesc).then((r) => {
      const first = !all;
      all = r;
      if (first) store.restore();
    });
  });
  const items = $derived.by(() => {
    const q = text.trim().toLowerCase();
    return q ? (all ?? []).filter((a) => `${a.title} ${a.artist}`.toLowerCase().includes(q)) : (all ?? []);
  });
</script>

<div class="page">
  <div class="page-head">
    <h1>Albums</h1>
    <span class="muted small num">{all ? count(items.length, 'album') : ''}</span>
    <input class="field" bind:value={text} placeholder="Filter albums" aria-label="Filter albums" spellcheck="false" />
    <select class="field" aria-label="Sort by" value={store.ui.albumSort} onchange={(e) => { store.ui.albumSort = e.currentTarget.value; store.ui.albumDesc = ['added', 'year'].includes(store.ui.albumSort); persistUi(); }}>
      <option value="artist">Artist</option><option value="title">Title</option><option value="year">Newest release</option><option value="added">Date added</option>
    </select>
  </div>
  {#if items.length}
    <Grid {items}>{#snippet item(a)}<AlbumCard album={a} />{/snippet}</Grid>
  {:else if all}
    <div class="empty"><h2>{text ? 'No albums match' : 'No albums yet'}</h2><p>{text ? 'Try part of the title or the artist’s name.' : 'Songs tagged with an album name are grouped here.'}</p></div>
  {/if}
</div>

<style>input { width: 180px; }</style>
