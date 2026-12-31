<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { store } from '../lib/store.svelte';
  import Icon from './Icon.svelte';
  const win = getCurrentWindow();
  let input = $state<HTMLInputElement>();
  let text = $state('');

  $effect(() => {
    const r = store.route;
    if (r.name === 'search') { if (r.q !== text.trim()) text = r.q; }
    else if (document.activeElement !== input) text = '';
  });
  function search() {
    store.go({ name: 'search', q: text.trim() }, store.route.name === 'search');
  }
  export function focus() {
    input?.focus();
    input?.select();
  }
</script>

<header class="bar" data-tauri-drag-region>
  <div class="side" data-tauri-drag-region>
    <span class="wide brand" data-tauri-drag-region>Vermeil</span>
    <button class="ib" onclick={() => store.travel(-1)} disabled={store.at === 0} aria-label="Back"><Icon name="back" /></button>
    <button class="ib" onclick={() => store.travel(1)} disabled={store.at >= store.stack.length - 1} aria-label="Forward"><Icon name="forward" /></button>
  </div>
  <div class="mid">
    <button class="ib home" class:here={store.route.name === 'home'} onclick={() => store.go({ name: 'home' })} aria-label="Home"><Icon name="home" /></button>
    <label class="search">
      <Icon name="search" />
      <input bind:this={input} bind:value={text} oninput={search} onfocus={() => text && search()} placeholder="Search your library" aria-label="Search your library" spellcheck="false" />
      {#if text}<button class="ib" onclick={() => { text = ''; search(); input?.focus(); }} aria-label="Clear search"><Icon name="close" /></button>{/if}
    </label>
  </div>
  <div class="side end" data-tauri-drag-region>
    <button class="ib" class:on={store.route.name === 'settings'} onclick={() => store.go({ name: 'settings' })} aria-label="Settings" title="Settings"><Icon name="settings" /></button>
    <button class="win" onclick={() => win.minimize()} aria-label="Minimise"><Icon name="winMin" /></button>
    <button class="win" onclick={() => win.toggleMaximize()} aria-label="Maximise"><Icon name="winMax" /></button>
    <button class="win close" onclick={() => win.close()} aria-label="Close"><Icon name="close" /></button>
  </div>
</header>

<style>
  .bar { grid-area: top; display: grid; grid-template-columns: 1fr minmax(260px, 480px) 1fr; align-items: center; gap: 12px; }
  .side, .mid { display: flex; align-items: center; gap: 4px; min-width: 0; height: 100%; }
  .brand { font-size: 16px; padding: 0 14px 0 14px; font-stretch: 122%; color: var(--gold); }
  .end { justify-content: flex-end; }
  .mid { gap: 6px; }
  .home { width: 40px; height: 40px; font-size: 21px; background: var(--raised); }
  .home.here { color: var(--ink); }
  .search {
    flex: 1; min-width: 0; height: 40px; display: flex; align-items: center; gap: 10px; padding: 0 6px 0 14px; border-radius: 20px;
    background: var(--raised); font-size: 18px; color: var(--muted); border: 1px solid transparent;
  }
  .search:hover { background: var(--raised-hi); }
  .search:focus-within { border-color: var(--gold); color: var(--ink); }
  input { flex: 1; min-width: 0; background: none; border: 0; outline: 0; font-size: 14px; color: var(--ink); }
  input::placeholder { color: var(--muted); }
  .win { width: 42px; height: 34px; display: grid; place-items: center; font-size: 16px; color: var(--muted); border-radius: 6px; }
  .win:hover { background: var(--wash-hi); color: var(--ink); }
  .close:hover { background: #b3261e; color: #fff; }
</style>
