<script lang="ts">
  import { tint } from '../lib/format';
  import { store } from '../lib/store.svelte';
  import Art from '../components/Art.svelte';
  import Icon from '../components/Icon.svelte';
  import SignalPath from '../components/SignalPath.svelte';
  const t = $derived(store.current);
  let el = $state<HTMLElement>();
  $effect(() => el?.focus());
</script>

{#if t}
  <div class="full" style:--tint={tint(t.color, 17)} tabindex="-1" bind:this={el} role="region" aria-label="Full-screen view">
    <button class="ib close" onclick={() => (store.fullscreen = false)} aria-label="Close full-screen view"><Icon name="down" /></button>
    <div class="cover"><Art hash={t.art} size="l" /></div>
    <div class="txt">
      <h1>{t.title}</h1>
      <p class="by">
        <button class="link" onclick={() => store.go({ name: 'artist', id: t.artistId })}>{t.artist}</button>
        {#if t.albumId}<button class="link muted" onclick={() => store.go({ name: 'album', id: t.albumId! })}>{t.album}{t.year ? ` (${t.year})` : ''}</button>{/if}
      </p>
      <button class="btn" aria-pressed={t.favorite} onclick={() => store.favorite([t.id], !t.favorite)}><Icon name={t.favorite ? 'heartOn' : 'heart'} />{t.favorite ? 'In favourites' : 'Add to favourites'}</button>
      {#if store.player.path}<div class="path"><SignalPath path={store.player.path} /></div>{/if}
    </div>
  </div>
{/if}

<style>
  .full {
    position: absolute; inset: 56px 0 84px; z-index: 30; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); align-items: center;
    gap: clamp(28px, 5vw, 88px); padding: 24px clamp(28px, 6vw, 104px); outline: 0; overflow: auto;
    background: linear-gradient(105deg, color-mix(in oklab, var(--tint) 80%, #000), #000 78%); animation: in 0.28s var(--ease);
  }
  .close { position: absolute; top: 12px; left: 18px; width: 40px; height: 40px; font-size: 22px; }
  .cover { justify-self: end; width: min(100%, 64vh); box-shadow: 0 32px 80px rgb(0 0 0 / 0.6); border-radius: 3px; }
  .txt { max-width: 480px; min-width: 0; }
  h1 { font-size: clamp(26px, 3.6vw, 52px); line-height: 1.06; text-wrap: balance; overflow-wrap: anywhere; }
  .by { display: grid; justify-items: start; margin: 14px 0 20px; font-size: 17px; }
  .path { margin-top: 32px; padding-top: 24px; border-top: 1px solid var(--line); }
  .path :global(ol > li::before) { background: #000; }
  @keyframes in { from { opacity: 0; transform: translateY(12px); } }
</style>
