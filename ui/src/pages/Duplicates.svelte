<script lang="ts">
  import { api, type DuplicateGroup } from '../lib/api';
  import { clock, count, quality } from '../lib/format';
  import { store } from '../lib/store.svelte';
  import Art from '../components/Art.svelte';
  let groups = $state.raw<DuplicateGroup[] | null>(null);
  let limit = $state(100);
  $effect(() => {
    void store.libraryRev;
    store.try(api.duplicates()).then((g) => (groups = g ?? []));
  });
</script>

<div class="page">
  <div class="page-head"><h1>Duplicates</h1><span class="muted small">{groups?.length ? count(groups.length, 'group') : ''}</span></div>
  {#if !groups}<p class="muted">Comparing songs</p>
  {:else if !groups.length}<div class="empty"><h2>No duplicates found</h2><p>No two songs share the same audio, or the same title, artist and length.</p></div>
  {:else}
    <p class="muted lead">Vermeil never deletes your files. Show a copy in its folder to decide what to keep.</p>
    {#each groups.slice(0, limit) as g (g.tracks[0].id)}
      <section>
        <div class="head"><div class="cover"><Art hash={g.tracks[0].art} /></div><div><h3>{g.tracks[0].title}</h3><p class="muted small">{g.tracks[0].artist}. {g.identical ? 'Identical audio' : 'Same title and length, different audio'}</p></div></div>
        {#each g.tracks as t (t.id)}
          <div class="copy"><button class="btn quiet" onclick={() => store.try(api.play(`track:${t.id}`))}>Play</button><span class="num q">{quality(t)}</span><span class="num muted">{clock(t.duration)}</span><span class="ell muted small path" title={t.path}>{t.path}</span><button class="btn quiet" onclick={() => store.try(api.reveal({ track: t.id }))}>Show in folder</button></div>
        {/each}
      </section>
    {/each}
    {#if groups.length > limit}<button class="btn" onclick={() => (limit += 100)}>Show more</button>{/if}
  {/if}
</div>

<style>
  .lead { margin: -8px 0 20px; }
  section { padding: 16px 0; border-top: 1px solid var(--line); }
  .head { display: flex; gap: 12px; align-items: center; margin-bottom: 6px; }
  .cover { width: 44px; }
  .copy { display: grid; grid-template-columns: auto 76px 48px minmax(0, 1fr) auto; gap: 10px; align-items: center; }
  .path { direction: rtl; text-align: left; }
</style>
