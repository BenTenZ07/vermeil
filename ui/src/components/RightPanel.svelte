<script lang="ts">
  import { api, type Track } from '../lib/api';
  import { contextName, contextRoute, persistUi, store } from '../lib/store.svelte';
  import Art from './Art.svelte';
  import Icon from './Icon.svelte';
  import SignalPath from './SignalPath.svelte';
  const t = $derived(store.current);
  const q = $derived(store.queue);
  const next = $derived(q?.manual[0] ?? q?.upcoming[0] ?? null);
  const from = $derived(q?.context ? contextRoute(q.context) : null);
  let grab = $state<number | null>(null);
</script>

{#snippet item(x: Track, play: () => void, remove?: () => void)}
  <div class="item" role="group" oncontextmenu={(e) => store.openMenu(e, store.trackMenu([x], remove ? [{ label: 'Remove from queue', run: remove }] : []))}>
    <button class="hit" onclick={play}>
      <span class="cover"><Art hash={x.art} /></span>
      <span class="txt"><span class="ell">{x.title}</span><span class="ell muted small">{x.artist}</span></span>
    </button>
    {#if remove}<button class="ib rm" onclick={remove} aria-label={`Remove ${x.title} from queue`}><Icon name="close" /></button>{/if}
  </div>
{/snippet}

<div class="panel">
  <header>
    {#if store.ui.right === 'queue'}<h3>Queue</h3>
    {:else if from}<button class="ell link wide" onclick={() => store.go(from)}>{contextName(q!.context)}</button>
    {:else}<h3 class="ell">{q?.context && t ? contextName(q.context) : 'Now playing'}</h3>{/if}
    <button class="ib" onclick={() => { store.ui.right = 'off'; persistUi(); }} aria-label="Close panel"><Icon name="close" /></button>
  </header>
  <div class="body scroll">
    {#if !t}
      <p class="muted none">Play something and its details, signal path and queue will show here.</p>
    {:else if store.ui.right === 'queue'}
      <h4 class="muted">Now playing</h4>
      {@render item(t, () => api.transport('toggle'))}
      {#if q?.manual.length}
        <div class="split"><h4 class="muted">Next in queue</h4><button class="link muted small" onclick={() => api.queueEdit({ op: 'clearManual' })}>Clear</button></div>
        {#each q.manual as x, i (i)}
          <div role="listitem" draggable="true" class:over={grab !== null && grab !== i} ondragstart={() => (grab = i)} ondragend={() => (grab = null)}
            ondragover={(e) => grab !== null && e.preventDefault()} ondrop={() => { if (grab !== null) api.queueEdit({ op: 'moveManual', from: grab, to: i }); grab = null; }}>
            {@render item(x, () => api.queueEdit({ op: 'jumpManual', index: i }), () => api.queueEdit({ op: 'removeManual', index: i }))}
          </div>
        {/each}
      {/if}
      {#if q?.upcoming.length}
        <h4 class="muted ell">Next from {contextName(q.context)}</h4>
        {#each q.upcoming as x, i (i)}
          {@render item(x, () => api.queueEdit({ op: 'jumpUpcoming', index: i }), () => api.queueEdit({ op: 'removeUpcoming', index: i }))}
        {/each}
        {#if q.upcomingTotal > q.upcoming.length}<p class="muted small more">and {(q.upcomingTotal - q.upcoming.length).toLocaleString()} more</p>{/if}
      {:else if !q?.manual.length}
        <p class="muted small more">Nothing after this song.</p>
      {/if}
    {:else}
      <button class="big" onclick={() => (store.fullscreen = true)} aria-label="Open full-screen view"><Art hash={t.art} size="l" /></button>
      <div class="head">
        <div class="txt">
          <h2 class="title">{t.title}</h2>
          <button class="ell link muted" onclick={() => store.go({ name: 'artist', id: t.artistId })}>{t.artist}</button>
        </div>
        <button class="ib" class:on={t.favorite} onclick={() => store.favorite([t.id], !t.favorite)} aria-label={t.favorite ? 'Remove from favourites' : 'Add to favourites'}><Icon name={t.favorite ? 'heartOn' : 'heart'} /></button>
      </div>
      {#if store.player.path}<div class="box"><SignalPath path={store.player.path} /></div>{/if}
      {#if next}
        <div class="box">
          <div class="split top"><h3>Next</h3><button class="link muted small" onclick={() => { store.ui.right = 'queue'; persistUi(); }}>Open queue</button></div>
          {@render item(next, () => api.transport('next'))}
        </div>
      {/if}
    {/if}
  </div>
</div>

<style>
  .panel { height: 100%; background: var(--panel); border-radius: 8px; display: flex; flex-direction: column; overflow: hidden; }
  header { display: flex; align-items: center; gap: 8px; padding: 12px 10px 10px 18px; }
  header .ib { margin-left: auto; }
  header button.wide { font-size: 15px; min-width: 0; }
  .body .item:last-child { margin-bottom: 0; }
  .body { flex: 1; min-height: 0; padding: 0 18px 18px; }
  .none { padding-top: 12px; }
  .big { width: 100%; display: block; border-radius: 4px; }
  .head { display: flex; align-items: center; gap: 8px; margin: 14px 0 18px; }
  .txt { min-width: 0; flex: 1; display: grid; justify-items: start; }
  .txt > * { max-width: 100%; }
  .title { font-size: 19px; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; }
  .box { background: var(--raised); border-radius: 8px; padding: 16px; margin-top: 10px; }
  .box .item { margin: 6px -8px -8px; }
  h4 { margin: 18px 0 6px; font-weight: 500; font-size: 13px; }
  .body > h4:first-child { margin-top: 0; }
  .split { display: flex; justify-content: space-between; align-items: baseline; }
  .item { display: flex; align-items: center; border-radius: 6px; margin: 0 -8px; }
  .item:hover, .item:focus-within { background: var(--wash); }
  .hit { flex: 1; min-width: 0; display: flex; align-items: center; gap: 12px; padding: 7px 8px; }
  .cover { width: 42px; flex: none; }
  .rm { opacity: 0; font-size: 15px; }
  .item:hover .rm, .rm:focus-visible { opacity: 1; }
  .more { padding: 10px 0; }
</style>
