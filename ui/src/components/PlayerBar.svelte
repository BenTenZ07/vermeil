<script lang="ts">
  import { api } from '../lib/api';
  import { clock } from '../lib/format';
  import { persistUi, store } from '../lib/store.svelte';
  import Art from './Art.svelte';
  import Icon from './Icon.svelte';
  import SignalLamp from './SignalLamp.svelte';

  let { rightOpen, bare = false }: { rightOpen: boolean; bare?: boolean } = $props();
  const t = $derived(store.current);
  const duration = $derived(store.player.duration || t?.duration || 0);
  // While dragging, the handle follows the pointer, not playback.
  let drag = $state<number | null>(null);
  const pos = $derived(Math.min(drag ?? store.position, duration || 0));

  function commit() {
    if (drag !== null) {
      api.seek(drag);
      store.position = drag;
      drag = null;
    }
  }
  function panel(which: 'now' | 'queue') {
    store.ui.right = rightOpen && store.ui.right === which ? 'off' : which;
    store.fullscreen = store.rightHidden = false;
    persistUi();
  }
  const db = $derived(store.volume === 0 ? 'Muted' : store.volume === 100 ? 'Full volume, samples untouched' : `${(60 * Math.log10(store.volume / 100)).toFixed(1)} dB`);
</script>

<footer class="bar" class:bare aria-label="Player">
  <div class="now">
    {#if t && !bare}
      <button class="cover" onclick={() => (store.fullscreen = true)} aria-label="Open full-screen view"><Art hash={t.art} /></button>
      <div class="txt">
        <button class="ell link title" onclick={() => t.albumId && store.go({ name: 'album', id: t.albumId })}>{t.title}</button>
        <button class="ell link muted small" onclick={() => store.go({ name: 'artist', id: t.artistId })}>{t.artist}</button>
      </div>
      <button class="ib" class:on={t.favorite} onclick={() => store.favorite([t.id], !t.favorite)} aria-label={t.favorite ? 'Remove from favourites' : 'Add to favourites'} aria-pressed={t.favorite}>
        <Icon name={t.favorite ? 'heartOn' : 'heart'} />
      </button>
    {/if}
  </div>

  <div class="mid">
    <div class="btns">
      <button class="ib dot" class:on={store.shuffle} aria-pressed={store.shuffle} onclick={() => store.toggleShuffle()} aria-label="Shuffle" title="Shuffle"><Icon name="shuffle" /></button>
      <button class="ib" onclick={() => api.transport('previous')} disabled={!t} aria-label="Previous"><Icon name="prev" /></button>
      <button class="play" onclick={() => api.transport('toggle')} disabled={!t} aria-label={store.player.playing ? 'Pause' : 'Play'}><Icon name={store.player.playing ? 'pause' : 'play'} /></button>
      <button class="ib" onclick={() => api.transport('next')} disabled={!t} aria-label="Next"><Icon name="next" /></button>
      <button class="ib dot" class:on={store.repeat !== 'off'} onclick={() => store.cycleRepeat()} aria-label={`Repeat: ${store.repeat}`} title={{ off: 'Repeat is off', all: 'Repeating everything', one: 'Repeating this song' }[store.repeat]}>
        <Icon name={store.repeat === 'one' ? 'repeatOne' : 'repeat'} />
      </button>
    </div>
    <div class="time num small muted">
      <span>{clock(pos)}</span>
      <input type="range" min="0" max={duration || 1} step="0.1" value={pos} disabled={!duration} aria-label="Seek" aria-valuetext={`${clock(pos)} of ${clock(duration)}`}
        style:--v="{duration ? (pos / duration) * 100 : 0}%" oninput={(e) => (drag = +e.currentTarget.value)} onchange={commit} />
      <span>{clock(duration)}</span>
    </div>
  </div>

  <div class="end">
    <SignalLamp on={rightOpen && store.ui.right === 'now'} onclick={() => panel('now')} />
    <button class="ib dot" class:on={rightOpen && store.ui.right === 'queue'} onclick={() => panel('queue')} aria-label="Queue" title="Queue"><Icon name="queue" /></button>
    <button class="ib" onclick={() => store.toggleMute()} aria-label={store.volume ? 'Mute' : 'Unmute'}><Icon name={store.volume === 0 ? 'muted' : store.volume < 50 ? 'volumeLow' : 'volume'} /></button>
    <input class="vol" type="range" min="0" max="100" value={store.volume} style:--v="{store.volume}%" title={db} aria-label="Volume" aria-valuetext={db}
      oninput={(e) => store.setVolume(+e.currentTarget.value, false)} onchange={(e) => store.setVolume(+e.currentTarget.value)}
      onwheel={(e) => store.setVolume(store.volume + (e.deltaY < 0 ? 4 : -4))} />
    <button class="ib" onclick={() => (store.fullscreen = !store.fullscreen)} disabled={!t} aria-label={store.fullscreen ? 'Close full-screen view' : 'Open full-screen view'} title="Full-screen view"><Icon name={store.fullscreen ? 'down' : 'expand'} /></button>
  </div>
</footer>

<style>
  .bar { grid-area: player; display: grid; grid-template-columns: minmax(0, 3fr) minmax(300px, 4fr) minmax(0, 3fr); align-items: center; gap: 16px; padding: 0 10px; height: 100%; }
  .now { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .cover { width: 54px; flex: none; border-radius: 3px; }
  .txt { min-width: 0; display: grid; justify-items: start; }
  .txt button { max-width: 100%; }
  .title { font-weight: 550; }
  .mid { max-width: 680px; width: 100%; margin: auto; }
  .btns { display: flex; justify-content: center; align-items: center; gap: 10px; margin-bottom: 2px; }
  .btns .play { width: 36px; height: 36px; font-size: 18px; margin: 0 4px; }
  .time { display: flex; align-items: center; gap: 10px; }
  .time input { flex: 1; }
  .time span { min-width: 38px; }
  .time span:first-child { text-align: right; }
  .end { display: flex; justify-content: flex-end; align-items: center; gap: 2px; min-width: 0; }
  .end :global(.lamp) { margin-right: 6px; }
  .vol { width: 100px; flex: 0 1 100px; margin-right: 4px; }
  @media (max-width: 960px) { .end :global(.lamp .word), .end :global(.lamp svg) { display: none; } .vol { flex-basis: 64px; } }
</style>
