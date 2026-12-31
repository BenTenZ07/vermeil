<script lang="ts">
  import { api } from '../lib/api';
  import { count } from '../lib/format';
  import { persistUi, store } from '../lib/store.svelte';
  import Icon from '../components/Icon.svelte';
  import TrackList from '../components/TrackList.svelte';

  let ids = $state.raw<number[] | null>(null);
  let quality = $state('all');
  let text = $state('');
  const view = $derived({ sort: store.ui.songSort, desc: store.ui.songDesc, quality, text });
  let turn = 0;
  $effect(() => {
    void store.libraryRev;
    const mine = ++turn;
    api.trackIds('songs', view).then((r) => {
      if (mine !== turn) return;
      const first = !ids;
      ids = r;
      if (first) store.restore();
    });
  });
  function sort(key: string) {
    if (store.ui.songSort === key) store.ui.songDesc = !store.ui.songDesc;
    else [store.ui.songSort, store.ui.songDesc] = [key, ['added', 'plays', 'quality'].includes(key)];
    persistUi();
  }
  const sorts = { artist: 'Artist', title: 'Title', album: 'Album', added: 'Date added', plays: 'Plays', quality: 'Quality', duration: 'Length' };
</script>

<div class="page">
  <div class="page-head">
    <h1>Songs</h1>
    <span class="muted small num">{ids ? count(ids.length, 'song') : ''}</span>
    <button class="btn" disabled={!ids?.length} onclick={() => store.try(api.play('songs', { view, shuffle: true }))}><Icon name="shuffle" />Shuffle all</button>
  </div>
  <div class="tools">
    {#each [['all', 'All'], ['lossless', 'Lossless'], ['hires', 'High-res'], ['lossy', 'Lossy']] as [k, l] (k)}<button class="chip" class:on={quality === k} aria-pressed={quality === k} onclick={() => (quality = k)}>{l}</button>{/each}
    <input class="field filter" bind:value={text} placeholder="Filter songs" aria-label="Filter songs" spellcheck="false" />
    <select class="field" aria-label="Sort by" value={store.ui.songSort} onchange={(e) => { store.ui.songSort = ''; sort(e.currentTarget.value); }}>{#each Object.entries(sorts) as [k, l] (k)}<option value={k}>{l}</option>{/each}</select>
    <button class="ib" onclick={() => { store.ui.compact = !store.ui.compact; persistUi(); }} aria-label={store.ui.compact ? 'Comfortable rows' : 'Compact rows'} title={store.ui.compact ? 'Comfortable rows' : 'Compact rows'}><Icon name={store.ui.compact ? 'rowsWide' : 'rows'} /></button>
  </div>
  {#if ids?.length}
    <TrackList {ids} set="songs" {view} sortable sort={store.ui.songSort} desc={store.ui.songDesc} onsort={sort} />
  {:else if ids}
    <div class="empty"><h2>{text || quality !== 'all' ? 'No songs match' : 'No songs yet'}</h2><p>{text || quality !== 'all' ? 'Try another word or show all qualities.' : 'Add a music folder in settings to fill your library.'}</p></div>
  {/if}
</div>

<style>
  .tools { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; margin-bottom: 14px; }
  .filter { width: 180px; height: 30px; border-radius: 15px; margin-left: 6px; }
  .filter { flex: 0 1 180px; min-width: 110px; }
  select { height: 30px; margin-left: auto; }
</style>
