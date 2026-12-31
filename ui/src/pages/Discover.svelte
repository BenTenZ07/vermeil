<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type Download } from '../lib/api';
  import { found } from '../lib/discover.svelte';
  import { bytes } from '../lib/format';
  import { pickAudio } from '../lib/folders';
  import { store } from '../lib/store.svelte';
  import Grid from '../components/Grid.svelte';
  import Icon from '../components/Icon.svelte';

  let turn = 0;
  let timer: ReturnType<typeof setTimeout>;
  async function load(more = false) {
    const mine = ++turn;
    found.loading = true;
    found.error = '';
    if (!more) found.page = 1;
    try {
      const r = await api.discover(found.section, found.text.trim(), found.hires, found.sort, more ? found.page + 1 : 1);
      if (mine !== turn) return;
      if (more) found.page++;
      found.total = r.total;
      const seen = new Set(more ? found.items.map((x) => x.id) : []);
      found.items = [...(more ? found.items : []), ...r.items.filter((x) => !seen.has(x.id))];
      found.loaded = true;
    } catch (e) {
      if (mine === turn) found.error = String(e);
    }
    if (mine === turn) found.loading = false;
  }
  function set(o: Partial<typeof found>) {
    Object.assign(found, o);
    load();
  }
  onMount(() => {
    if (found.loaded) store.restore();
    else load();
  });
  async function bring(root: number) {
    const files = await pickAudio();
    if (!files.length) return;
    const n = await store.try(api.importFiles(files, root));
    if (n !== undefined) store.toast(`Copied ${n} ${n === 1 ? 'file' : 'files'} into your library`);
  }
  function importMenu(e: MouseEvent) {
    const roots = store.roots.filter((r) => r.available);
    if (!roots.length) store.toast('Add a music folder in settings first.');
    else if (roots.length === 1) bring(roots[0].id);
    else store.openMenu(e, roots.map((r) => ({ label: `Copy into ${r.path}`, run: () => bring(r.id) })), e.currentTarget as HTMLElement);
  }
  const state = (d: Download) =>
    ({ waiting: 'Waiting', active: `${bytes(d.bytes)} of ${bytes(d.total)}`, done: d.inLibrary ? 'In your library' : 'Saved', failed: d.error ?? 'Failed', cancelled: 'Cancelled' })[d.status];
</script>

<div class="page">
  <div class="page-head">
    <div class="t"><h1>Discover</h1><p class="muted">Concerts and netlabel releases shared freely on the Internet Archive.</p></div>
    <div class="acts"><button class="btn" onclick={importMenu}><Icon name="folder" />Import downloads</button>
    <button class="btn" onclick={() => store.try(api.openLink('https://bandcamp.com/discover'))}>Browse Bandcamp<Icon name="external" /></button></div>
  </div>

  {#if store.downloads.length}
    <section class="dl">
      <div class="line"><h2>Downloads</h2>{#if store.downloads.some((d) => !['active', 'waiting'].includes(d.status))}<button class="link muted small" onclick={() => api.downloadsClear()}>Clear finished</button>{/if}</div>
      {#each store.downloads as d (d.id)}
        <div class="job">
          <img src={d.image} alt="" loading="lazy" />
          <div class="info"><button class="ell link" onclick={() => store.go({ name: 'discoverItem', item: d.item })}>{d.title}</button>
            <span class="ell small" class:muted={d.status !== 'failed'} class:copper={d.status === 'failed'}>{d.format}, <span class="num">{state(d)}</span></span>
            {#if d.status === 'active' || d.status === 'waiting'}<progress max={d.total || 1} value={d.bytes}></progress>{/if}</div>
          {#if d.status === 'active' || d.status === 'waiting'}<button class="btn quiet" onclick={() => api.downloadCancel(d.id)}>Cancel</button>
          {:else if d.status === 'done'}<button class="btn quiet" onclick={() => store.try(api.reveal({ path: d.folder }))}>Show in folder</button>{/if}
        </div>
      {/each}
    </section>
  {/if}

  <div class="tools">
    <button class="chip" class:on={found.section === 'live'} aria-pressed={found.section === 'live'} onclick={() => set({ section: 'live' })}>Live concerts</button>
    <button class="chip" class:on={found.section === 'netlabels'} aria-pressed={found.section === 'netlabels'} onclick={() => set({ section: 'netlabels' })}>Netlabel releases</button>
    <button class="chip gap" class:on={found.hires} aria-pressed={found.hires} onclick={() => set({ hires: !found.hires })}>24-bit</button>
    <input class="field" bind:value={found.text} oninput={() => { clearTimeout(timer); timer = setTimeout(load, 450); }} placeholder="Artist, title or venue" aria-label="Search the Internet Archive" spellcheck="false" />
    <select class="field" aria-label="Sort by" value={found.sort} onchange={(e) => set({ sort: e.currentTarget.value })}><option value="popular">Most downloaded</option><option value="newest">Newest recordings</option><option value="added">Recently added</option></select>
  </div>

  {#if found.error}
    <div class="empty"><h2>Couldn't reach the Internet Archive</h2><p>{found.error}</p><button class="btn" onclick={() => load()}>Try again</button></div>
  {:else if found.loading && !found.items.length}
    <div class="skel" aria-label="Loading">{#each Array(12) as _, i (i)}<i></i>{/each}</div>
  {:else if found.items.length}
    <div class:busy={found.loading && found.page === 1}>
      <Grid items={found.items} extra={76}>
        {#snippet item(x)}
          <button class="card" onclick={() => store.go({ name: 'discoverItem', item: x.id })}>
            <img src={x.image} alt="" loading="lazy" decoding="async" />
            <span class="name">{x.title}</span><span class="ell muted small">{x.creator}{x.hires ? ', 24-bit' : ''}</span>
          </button>
        {/snippet}
      </Grid>
    </div>
    {#if found.items.length < found.total}<div class="more"><button class="btn" disabled={found.loading} onclick={() => load(true)}>{found.loading ? 'Loading' : 'Show more'}</button></div>{/if}
  {:else if found.loaded}
    <div class="empty"><h2>No recordings found</h2><p>Try a different name, or turn off the 24-bit filter.</p></div>
  {/if}
</div>

<style>
  .t { flex: 1 1 260px; }
  .acts { display: flex; gap: 8px; }
  .t p { margin-top: 4px; }
  .tools { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin-bottom: 16px; }
  .tools input { flex: 1; min-width: 160px; max-width: 320px; margin-left: auto; height: 32px; }
  .tools select { height: 32px; }
  .gap { margin-left: 8px; }
  .card { padding: 10px; border-radius: 8px; min-width: 0; display: flex; flex-direction: column; justify-content: flex-start; }
  .card:hover { background: var(--wash); }
  .card:focus-visible { outline-offset: -2px; }
  .card img { width: 100%; aspect-ratio: 1; object-fit: cover; border-radius: 3px; background: var(--raised-hi); margin-bottom: 10px; }
  .card .ell { max-width: 100%; }
  .name { font-weight: 550; line-height: 1.3; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; overflow-wrap: anywhere; }
  .skel { display: grid; grid-template-columns: repeat(auto-fill, minmax(156px, 1fr)); gap: 20px; }
  .skel i { aspect-ratio: 1; border-radius: 3px; background: var(--raised); animation: pulse 1.4s ease-in-out infinite alternate; }
  @keyframes pulse { to { background: var(--raised-hi); } }
  .busy { opacity: 0.5; }
  .more { display: grid; place-items: center; padding-top: 16px; }
  .dl { background: var(--raised); border-radius: 8px; padding: 16px; margin-bottom: 24px; }
  .line { display: flex; justify-content: space-between; align-items: baseline; margin-bottom: 8px; }
  .line h2 { font-size: 15px; }
  .job { display: flex; align-items: center; gap: 12px; padding: 6px 0; }
  .job img { width: 44px; height: 44px; object-fit: cover; border-radius: 3px; background: var(--raised-hi); }
  .info { flex: 1; min-width: 0; display: grid; justify-items: start; }
  .info > * { max-width: 100%; }
  progress { width: 100%; height: 3px; margin-top: 5px; appearance: none; }
  progress::-webkit-progress-bar { background: var(--wash-hi); border-radius: 2px; }
  progress::-webkit-progress-value { background: var(--gold); border-radius: 2px; }
</style>
