<script lang="ts">
  import type { SignalPath } from '../lib/api';
  import { channels, khz } from '../lib/format';
  import { store } from '../lib/store.svelte';
  let { path }: { path: SignalPath } = $props();

  const s = $derived(path.source);
  const o = $derived(path.output);
  const altered = $derived(path.verdict === 'altered');
  const title = $derived(
    { bitPerfect: 'Bit-perfect to the driver', lossyDirect: 'Direct from a lossy file', altered: 'Altered on the way' }[path.verdict],
  );
  // The break is drawn where the change happens.
  const mixer = $derived(!o.exclusive);
  const atPlayer = $derived(store.volume < 100 || (s.lossless && o.exclusive && (s.float || (s.bits ?? 0) > o.validBits)) || (s.channels !== o.channels && o.exclusive));
</script>

<section class="path" aria-label="Signal path">
  <h3 class:gold={path.verdict === 'bitPerfect'} class:copper={altered}>{title}</h3>
  <ol>
    <li class:broken={atPlayer}>
      <b>{s.codec} file</b>
      <span>{s.lossless ? (s.float ? 'Floating point, ' : `${s.bits ?? 'Unknown'}-bit, `) : 'Lossy, '}{khz(s.sampleRate)} kHz, {channels(s.channels)}</span>
    </li>
    <li class:broken={mixer}>
      <b>{store.volume < 100 ? `Player at ${store.volume}% volume` : 'Player, no processing'}</b>
      <span>{o.exclusive ? 'Exclusive mode, Windows mixer bypassed' : `Windows mixer${o.mixerRate ? ` at ${khz(o.mixerRate)} kHz` : ''}`}</span>
    </li>
    <li>
      <b>{o.deviceName}</b>
      <span>
        {#if o.exclusive}Receives {o.validBits}-bit, {khz(o.sampleRate)} kHz{:else if o.mixerRate}Receives {khz(o.mixerRate)} kHz from Windows{/if}
      </span>
    </li>
  </ol>
  {#if path.reasons.length}
    <ul>{#each path.reasons as r (r)}<li>{r}</li>{/each}</ul>
  {:else if path.verdict === 'bitPerfect'}
    <p>The file's exact samples reach the driver. Vermeil can't see what the device itself does after that.</p>
  {:else}
    <p>The decoded signal reaches the driver unchanged, but this format discarded detail when it was made.</p>
  {/if}
</section>

<style>
  h3 { margin-bottom: 14px; }
  ol > li { position: relative; padding: 0 0 16px 22px; display: grid; }
  ol > li:last-child { padding-bottom: 4px; }
  ol > li::before {
    content: ''; position: absolute; left: 0; top: 5px; width: 9px; height: 9px; border-radius: 50%; border: 2px solid var(--gold);
    background: var(--raised);
  }
  ol > li:not(:last-child)::after {
    content: ''; position: absolute; left: 4px; top: 16px; bottom: -3px; width: 1.5px; background: var(--gold);
  }
  ol > li.broken::after {
    background: repeating-linear-gradient(var(--copper) 0 3px, transparent 3px 7px);
  }
  b { font-weight: 550; }
  span, p, ul { color: var(--muted); font-size: 12.5px; }
  p, ul { margin-top: 12px; padding-top: 12px; border-top: 1px solid var(--line); }
  ul li + li { margin-top: 6px; }
</style>
