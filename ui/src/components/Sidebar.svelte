<script lang="ts">
  import { store, persistUi, type Route } from '../lib/store.svelte';
  import { count } from '../lib/format';
  import type { IconName } from '../lib/icons';
  import type { Playlist } from '../lib/api';
  import Art from './Art.svelte';
  import Icon from './Icon.svelte';

  const links: { label: string; icon: IconName; route: Route }[] = [
    { label: 'Songs', icon: 'songs', route: { name: 'songs' } },
    { label: 'Albums', icon: 'album', route: { name: 'albums' } },
    { label: 'Artists', icon: 'artist', route: { name: 'artists' } },
    { label: 'Favourites', icon: 'heart', route: { name: 'favorites' } },
    { label: 'Recently played', icon: 'history', route: { name: 'history' } },
    { label: 'Discover', icon: 'discover', route: { name: 'discover' } },
  ];
  let { collapsed }: { collapsed: boolean } = $props();
  let over = $state<number | null>(null);
  const here = (r: Route) => store.route.name === r.name || (r.name === 'discover' && store.route.name === 'discoverItem');
  const scan = $derived(store.scan);

  function menu(e: MouseEvent, p: Playlist) {
    store.openMenu(e, [
      ...store.setMenu(`playlist:${p.id}`),
      {
        label: 'Rename', run: () => (store.ask = {
          title: 'Rename playlist', input: { value: p.name, placeholder: 'Name' }, confirm: 'Rename',
          run: async (name) => void (await store.editPlaylist({ op: 'rename', id: p.id, name })),
        }),
      },
      {
        label: 'Delete playlist', danger: true, run: () => (store.ask = {
          title: `Delete ${p.name}?`, body: 'The songs stay in your library. This can’t be undone.', confirm: 'Delete playlist', danger: true,
          run: async () => {
            await store.editPlaylist({ op: 'delete', id: p.id });
            if (store.route.name === 'playlist' && store.route.id === p.id) store.go({ name: 'home' }, true);
          },
        }),
      },
    ]);
  }
  function drop(e: DragEvent, id: number, name: string) {
    e.preventDefault();
    over = null;
    const set = e.dataTransfer?.getData('text/vermeil');
    if (set) store.editPlaylist({ op: 'add', id, set }, `Added to ${name}`);
  }
</script>

<nav class="panel" class:collapsed aria-label="Library">
  <div class="head">
    <button class="title" onclick={() => { store.ui.leftCollapsed = !store.ui.leftCollapsed; persistUi(); }} aria-label={collapsed ? 'Expand library' : 'Collapse library'} title={collapsed ? 'Expand library' : 'Collapse library'}>
      <Icon name="library" />{#if !collapsed}<span class="wide">Library</span>{/if}
    </button>
  </div>
  <ul class="links">
    {#each links as l (l.label)}
      <li><button class="row" class:here={here(l.route)} aria-current={here(l.route) ? 'page' : undefined} onclick={() => store.go(l.route)} title={collapsed ? l.label : undefined} aria-label={l.label}>
        <Icon name={l.icon} />{#if !collapsed}<span>{l.label}</span>{/if}
      </button></li>
    {/each}
  </ul>
  <div class="sub">
    {#if !collapsed}<span class="muted">Playlists</span>{/if}
    <button class="ib" onclick={() => store.newPlaylist()} aria-label="New playlist" title="New playlist"><Icon name="plus" /></button>
  </div>
  <ul class="lists scroll">
    {#each store.playlists as p (p.id)}
      {@const active = store.route.name === 'playlist' && store.route.id === p.id}
      <li>
        <button class="pl" class:here={active} class:over={over === p.id} title={collapsed ? p.name : undefined} aria-label={p.name}
          onclick={() => store.go({ name: 'playlist', id: p.id })} oncontextmenu={(e) => menu(e, p)}
          ondragover={(e) => { if (e.dataTransfer?.types.includes('text/vermeil')) { e.preventDefault(); over = p.id; } }}
          ondragleave={() => (over = null)} ondrop={(e) => drop(e, p.id, p.name)}>
          <span class="cover"><Art hashes={p.arts} icon="songs" /></span>
          {#if !collapsed}<span class="txt"><span class="ell" class:gold={store.queue?.context === `playlist:${p.id}`}>{p.name}</span><span class="ell muted small">{count(p.tracks, 'song')}</span></span>{/if}
        </button>
      </li>
    {/each}
    {#if !store.playlists.length && !collapsed}<li class="hint muted small">Playlists you make appear here. Drag songs onto one to add them.</li>{/if}
  </ul>
  {#if scan?.running}
    <button class="scan" onclick={() => store.go({ name: 'settings' })} title="Scanning your music folders">
      {#if collapsed}<span class="num small">{scan.toRead ? Math.floor((scan.done / scan.toRead) * 100) + '%' : '…'}</span>
      {:else}
        <span class="small">{scan.toRead ? `Reading ${scan.done.toLocaleString()} of ${scan.toRead.toLocaleString()}` : `Found ${scan.found.toLocaleString()} files`}</span>
      {/if}
      <i style:width="{scan.toRead ? (scan.done / scan.toRead) * 100 : 0}%"></i>
    </button>
  {/if}
</nav>

<style>
  .panel { height: 100%; background: var(--panel); border-radius: 8px; display: flex; flex-direction: column; overflow: hidden; }
  .head { padding: 14px 10px 8px; }
  .title { display: flex; align-items: center; gap: 14px; font-size: 20px; padding: 4px 10px; color: var(--muted); }
  .title:hover { color: var(--ink); }
  .title span { font-size: 16px; color: var(--ink); }
  .links { padding: 0 8px; }
  .row { width: 100%; height: 36px; display: flex; align-items: center; gap: 14px; padding: 0 12px; border-radius: 6px; color: var(--muted); font-weight: 500; font-size: 14px; }
  .row :global(svg) { font-size: 20px; }
  .row:hover { color: var(--ink); }
  .row.here { background: var(--wash-hi); color: var(--ink); }
  .sub { display: flex; align-items: center; justify-content: space-between; padding: 18px 12px 4px 20px; font-size: 13px; }
  .lists { flex: 1; min-height: 0; padding: 0 8px 8px; }
  .pl { width: 100%; display: flex; align-items: center; gap: 12px; padding: 6px 8px; border-radius: 6px; }
  .pl:hover { background: var(--wash); }
  .pl.here { background: var(--wash-hi); }
  .pl.over { background: var(--wash-hi); outline: 1.5px solid var(--gold); outline-offset: -1.5px; }
  .cover { width: 40px; flex: none; }
  .txt { min-width: 0; display: grid; }
  .hint { padding: 6px 12px; }
  .scan { position: relative; padding: 10px 20px 12px; color: var(--muted); border-top: 1px solid var(--line); }
  .scan i { position: absolute; left: 0; bottom: 0; height: 2px; background: var(--gold); transition: width 0.3s; }
  .collapsed .title, .collapsed .row { justify-content: center; padding-inline: 0; width: 100%; }
  .collapsed .sub { justify-content: center; padding: 14px 0 4px; }
  .collapsed .pl { justify-content: center; padding: 5px 0; }
  .collapsed .scan { padding-inline: 0; text-align: center; }
</style>
