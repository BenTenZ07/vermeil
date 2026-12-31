<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { onMount } from 'svelte';
  import { api } from './lib/api';
  import { persistUi, store } from './lib/store.svelte';
  import Dialog from './components/Dialog.svelte';
  import Menu from './components/Menu.svelte';
  import PlayerBar from './components/PlayerBar.svelte';
  import RightPanel from './components/RightPanel.svelte';
  import Sidebar from './components/Sidebar.svelte';
  import TopBar from './components/TopBar.svelte';
  import NowPlaying from './pages/NowPlaying.svelte';
  import Home from './pages/Home.svelte';
  import Songs from './pages/Songs.svelte';
  import Albums from './pages/Albums.svelte';
  import Artists from './pages/Artists.svelte';
  import AlbumPage from './pages/Album.svelte';
  import ArtistPage from './pages/Artist.svelte';
  import PlaylistPage from './pages/Playlist.svelte';
  import Collection from './pages/Collection.svelte';
  import Search from './pages/Search.svelte';
  import Discover from './pages/Discover.svelte';
  import DiscoverItem from './pages/DiscoverItem.svelte';
  import Duplicates from './pages/Duplicates.svelte';
  import Settings from './pages/Settings.svelte';

  let width = $state(innerWidth);
  let top = $state<TopBar>();
  const narrow = $derived(width < 1120);
  const collapsed = $derived(store.ui.leftCollapsed || width < 920);
  const left = $derived(collapsed ? 68 : store.ui.leftWidth);
  const rightOpen = $derived(store.ui.right !== 'off' && !store.rightHidden);
  const r = $derived(store.route);

  $effect(() => {
    store.rightHidden = narrow;
  });
  $effect(() => {
    const t = store.current;
    const title = t && store.player.playing ? `${t.title} by ${t.artist}` : 'Vermeil';
    document.title = title;
    getCurrentWindow().setTitle(title).catch(() => {});
  });
  onMount(async () => {
    await store.start();
    await document.fonts.load('500 14px "Archivo Variable"').catch(() => {});
    getCurrentWindow().show();
  });

  function resize(e: PointerEvent, side: 'left' | 'right') {
    const from = e.clientX;
    const start = side === 'left' ? store.ui.leftWidth : store.ui.rightWidth;
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent) => {
      const d = m.clientX - from;
      if (side === 'left') store.ui.leftWidth = Math.max(210, Math.min(420, start + d));
      else store.ui.rightWidth = Math.max(280, Math.min(460, start - d));
    };
    el.addEventListener('pointermove', move);
    el.addEventListener('lostpointercapture', () => {
      el.removeEventListener('pointermove', move);
      persistUi();
    }, { once: true });
  }

  function key(e: KeyboardEvent) {
    const el = e.target as HTMLElement;
    const typing = el.matches('input:not([type=range]), textarea, select, [contenteditable]');
    const ctrl = e.ctrlKey || e.metaKey;
    if (store.ask) return;
    if (ctrl && (e.key === 'k' || e.key === 'f')) {
      store.fullscreen = false;
      top?.focus();
    } else if (e.key === 'Escape') {
      if (store.fullscreen) store.fullscreen = false;
      else if (typing) el.blur();
      else return;
    } else if (typing) return;
    else if (e.key === ' ') {
      if (el.matches('button, summary')) return;
      api.transport('toggle');
    } else if (ctrl && e.key === 'ArrowRight') api.transport('next');
    else if (ctrl && e.key === 'ArrowLeft') api.transport('previous');
    else if (ctrl && e.key === 'ArrowUp') store.setVolume(store.volume + 5);
    else if (ctrl && e.key === 'ArrowDown') store.setVolume(store.volume - 5);
    else if (e.altKey && e.key === 'ArrowLeft') store.travel(-1);
    else if (e.altKey && e.key === 'ArrowRight') store.travel(1);
    else if (ctrl && e.key === 'r') void 0; // a reload would only lose the page you're on
    else return;
    e.preventDefault();
  }
</script>

<svelte:window bind:innerWidth={width} onkeydown={key}
  onpointerup={(e) => { if (e.button === 3) store.travel(-1); if (e.button === 4) store.travel(1); }}
  oncontextmenu={(e) => { if (!(e.target as HTMLElement).matches('input')) e.preventDefault(); }} />

{#if store.failed}
  <div class="empty"><h2>Vermeil couldn't start</h2><p class="selectable">{store.failed}</p></div>
{:else if store.ready}
  <div class="shell" class:overlay={narrow} style:--left="{left}px" style:--right="{rightOpen && !narrow ? store.ui.rightWidth : 0}px" style:--rw="{store.ui.rightWidth}px">
    <TopBar bind:this={top} />
    <div class="left">
      <Sidebar {collapsed} />
      {#if !collapsed}<div class="grip" role="presentation" onpointerdown={(e) => resize(e, 'left')}></div>{/if}
    </div>
    <main class="main scroll" bind:this={store.scroller}>
      {#key store.stack[store.at]}
        {#if r.name === 'home'}<Home />
        {:else if r.name === 'songs'}<Songs />
        {:else if r.name === 'albums'}<Albums />
        {:else if r.name === 'artists'}<Artists />
        {:else if r.name === 'album'}<AlbumPage id={r.id} />
        {:else if r.name === 'artist'}<ArtistPage id={r.id} />
        {:else if r.name === 'playlist'}<PlaylistPage id={r.id} />
        {:else if r.name === 'favorites' || r.name === 'history'}<Collection kind={r.name} />
        {:else if r.name === 'discover'}<Discover />
        {:else if r.name === 'discoverItem'}<DiscoverItem id={r.item} />
        {:else if r.name === 'duplicates'}<Duplicates />
        {:else if r.name === 'settings'}<Settings />{/if}
      {/key}
      {#if r.name === 'search'}<Search q={r.q} />{/if}
    </main>
    {#if rightOpen}
      <aside class="right" aria-label="Now playing">
        <RightPanel />
        {#if !narrow}<div class="grip r" role="presentation" onpointerdown={(e) => resize(e, 'right')}></div>{/if}
      </aside>
    {/if}
    {#if store.fullscreen}<NowPlaying />{/if}
    <PlayerBar {rightOpen} bare={store.fullscreen} />
  </div>
  <Menu />
  <Dialog />
{/if}
<div class="toasts" role="status" aria-live="polite">
  {#each store.toasts as t (t.id)}<p>{t.text}</p>{/each}
</div>

<style>
  .shell {
    height: 100%; display: grid; position: relative; padding: 0 var(--gap);
    grid-template: 'top top top' 56px 'left main right' minmax(0, 1fr) 'player player player' 84px / var(--left) minmax(0, 1fr) var(--right);
    column-gap: var(--gap);
  }
  .left { grid-area: left; position: relative; min-height: 0; }
  .main { grid-area: main; background: var(--panel); border-radius: 8px; container-type: inline-size; min-height: 0; position: relative; overflow-x: hidden; }
  .right { grid-area: right; position: relative; min-height: 0; }
  .overlay { grid-template-columns: var(--left) minmax(0, 1fr) 0; }
  .overlay .main { grid-column: main / right-end; }
  .overlay .right { position: absolute; right: 0; top: 0; bottom: 0; width: var(--rw); z-index: 20; box-shadow: -20px 0 48px rgb(0 0 0 / 0.7); }
  .grip { position: absolute; top: 0; bottom: 0; right: calc(var(--gap) * -1); width: var(--gap); cursor: col-resize; touch-action: none; z-index: 3; }
  .grip.r { right: auto; left: calc(var(--gap) * -1); }
  .grip::after { content: ''; position: absolute; inset: 6px 2.5px; background: var(--muted); opacity: 0; transition: opacity 0.15s; }
  .grip:hover::after, .grip:active::after { opacity: 0.6; }
  .toasts { position: fixed; left: 50%; bottom: 100px; translate: -50% 0; z-index: 100; display: grid; gap: 8px; justify-items: center; pointer-events: none; }
  .toasts p { padding: 10px 16px; border-radius: 8px; background: var(--ink); color: #14120f; font-weight: 500; max-width: 520px; box-shadow: 0 8px 24px rgb(0 0 0 / 0.5); animation: rise 0.2s var(--ease); }
  @keyframes rise { from { opacity: 0; transform: translateY(8px); } }
</style>
