<script lang="ts">
  import { api, type Artist } from '../lib/api';
  import { count } from '../lib/format';
  import { store } from '../lib/store.svelte';
  import Card from '../components/Card.svelte';
  import Grid from '../components/Grid.svelte';
  let all = $state.raw<Artist[] | null>(null);
  let text = $state('');
  $effect(() => {
    void store.libraryRev;
    api.artists().then((r) => {
      const first = !all;
      all = r;
      if (first) store.restore();
    });
  });
  const items = $derived.by(() => {
    const q = text.trim().toLowerCase();
    return q ? (all ?? []).filter((a) => a.name.toLowerCase().includes(q)) : (all ?? []);
  });
</script>

<div class="page">
  <div class="page-head">
    <h1>Artists</h1>
    <span class="muted small num">{all ? count(items.length, 'artist') : ''}</span>
    <input class="field" bind:value={text} placeholder="Filter artists" aria-label="Filter artists" spellcheck="false" />
  </div>
  {#if items.length}
    <Grid {items}>{#snippet item(a)}<Card title={a.name} sub={a.albums ? count(a.albums, 'album') : count(a.tracks, 'song')} art={a.art} round set={`artist:${a.id}`} open={() => store.go({ name: 'artist', id: a.id })} menu={(e) => store.openMenu(e, store.setMenu(`artist:${a.id}`))} />{/snippet}</Grid>
  {:else if all}
    <div class="empty"><h2>{text ? 'No artists match' : 'No artists yet'}</h2><p>{text ? 'Try part of the name.' : 'Add a music folder in settings to fill your library.'}</p></div>
  {/if}
</div>

<style>input { width: 180px; }</style>
