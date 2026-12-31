<script lang="ts">
  import { api, type RemoteItem } from '../lib/api';
  import { bytes, clock, count } from '../lib/format';
  import { pickFolder } from '../lib/folders';
  import { store } from '../lib/store.svelte';
  import Icon from '../components/Icon.svelte';
  let { id }: { id: string } = $props();
  let it = $state.raw<RemoteItem | null>(null);
  let error = $state('');
  let format = $state('');
  let folder = $state('');
  let starting = $state(false);
  async function load() {
    error = '';
    try {
      it = await api.discoverItem(id);
      format = it.formats[0]?.name ?? '';
    } catch (e) {
      error = String(e);
    }
  }
  $effect(() => { load(); });
  const roots = $derived(store.roots.filter((r) => r.available));
  const chosen = $derived(it?.formats.find((f) => f.name === format));
  const inLibrary = $derived(roots.some((r) => r.path === folder));
  const busy = $derived(store.downloads.find((d) => d.item === id && (d.status === 'active' || d.status === 'waiting')));
  async function other() {
    const f = await pickFolder('Choose where to save');
    if (f) folder = f;
  }
  async function start() {
    if (!folder) await other();
    if (!folder) return;
    starting = true;
    await store.try(api.downloadStart(id, format, folder), 'Download started');
    starting = false;
  }
  const date = $derived(it?.date ? new Date(it.date) : null);
</script>

<div class="page">
  {#if error}
    <div class="empty"><h2>Couldn't open this recording</h2><p>{error}</p><button class="btn" onclick={load}>Try again</button></div>
  {:else if !it}
    <p class="muted">Loading from the Internet Archive</p>
  {:else}
    <div class="top">
      <img src={it.image} alt="" />
      <div class="txt">
        <h1 class="selectable">{it.title}</h1>
        <p class="by">{it.creator}</p>
        <p class="muted">{[it.venue, date && !isNaN(+date) ? date.toLocaleDateString(undefined, { dateStyle: 'long', timeZone: 'UTC' }) : ''].filter(Boolean).join(', ')}</p>
        <p class="muted small lic">
          {#if it.license}<button class="link" onclick={() => store.try(api.openLink(it!.license!))}>View licence</button>{:else}No licence stated. Its page may list the artist's terms.{/if}
          <button class="link" onclick={() => store.try(api.openLink(it!.page))}>Open on archive.org</button>
        </p>
      </div>
    </div>
    {#if it.restricted}
      <p class="note">{it.restricted}</p>
    {:else if !it.formats.length}
      <p class="note">This recording has no files Vermeil can play.</p>
    {:else}
      <div class="get">
        <fieldset><legend>Format</legend>
          {#each it.formats as f (f.name)}
            <label class="opt" class:on={format === f.name}><input type="radio" bind:group={format} value={f.name} /><span>{f.name}<small class="muted">{f.lossless ? 'Lossless' : 'Lossy'}, {bytes(f.bytes)}</small></span></label>
          {/each}
        </fieldset>
        <fieldset><legend>Save to</legend>
          {#each roots as r (r.id)}<label class="opt" class:on={folder === r.path}><input type="radio" bind:group={folder} value={r.path} /><span class="ell">{r.path}<small class="muted">Added to your library</small></span></label>{/each}
          {#if folder && !inLibrary}<label class="opt on"><input type="radio" bind:group={folder} value={folder} /><span class="ell">{folder}<small class="muted">Not added to your library</small></span></label>{/if}
          <button class="btn quiet" onclick={other}>Another folder</button>
        </fieldset>
        <button class="btn primary" disabled={starting || !!busy} onclick={start}><Icon name="download" />{busy ? 'Downloading' : folder ? `Download ${format}` : 'Choose folder and download'}</button>
      </div>
      {#if chosen}
        <h2>{count(chosen.files.length, 'track')}</h2>
        <ol>{#each chosen.files as f, i (f.name)}<li><span class="num muted">{f.track ?? i + 1}</span><span class="ell">{f.title}</span><span class="num muted">{f.seconds ? clock(f.seconds) : bytes(f.bytes)}</span></li>{/each}</ol>
      {/if}
    {/if}
    {#if it.description}<h2>About this recording</h2><p class="desc selectable muted">{it.description}</p>{/if}
  {/if}
</div>

<style>
  .top { display: flex; gap: 24px; align-items: flex-end; margin-bottom: 28px; }
  .top img { width: 180px; aspect-ratio: 1; object-fit: cover; border-radius: 3px; background: var(--raised-hi); flex: none; }
  h1 { font-size: 28px; text-wrap: balance; overflow-wrap: anywhere; }
  .by { font-weight: 600; margin-top: 8px; }
  .lic { margin-top: 10px; display: flex; gap: 14px; flex-wrap: wrap; }
  .lic .link { text-decoration: underline; text-underline-offset: 2px; }
  .note { background: var(--raised); padding: 16px; border-radius: 8px; }
  .get { background: var(--raised); border-radius: 8px; padding: 18px; display: grid; gap: 16px; justify-items: start; }
  fieldset { border: 0; padding: 0; margin: 0; min-width: 0; max-width: 100%; display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  legend { padding: 0; margin-bottom: 8px; font-weight: 550; }
  .opt { display: flex; gap: 10px; align-items: center; padding: 8px 14px 8px 12px; border: 1px solid var(--line); border-radius: 8px; cursor: pointer; max-width: 100%; }
  .opt.on { border-color: var(--gold); }
  .opt small { display: block; font-size: 12.5px; }
  .opt input { accent-color: var(--gold); }
  h2 { margin: 28px 0 8px; }
  ol li { display: grid; grid-template-columns: 28px 1fr auto; gap: 12px; padding: 7px 8px; }
  .desc { white-space: pre-line; max-width: 72ch; }
</style>
