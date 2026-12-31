<script lang="ts">
  import { api, type Device, type DeviceCaps, type OutputConfig, type Stats } from '../lib/api';
  import { bytes, count, khz, span } from '../lib/format';
  import { addFolder } from '../lib/folders';
  import { persistUi, store } from '../lib/store.svelte';

  let devices = $state.raw<Device[]>([]);
  let caps = $state.raw<DeviceCaps | null>(null);
  let capsError = $state('');
  let stats = $state.raw<Stats | null>(null);
  let problems = $state.raw<{ path: string; reason: string }[]>([]);

  const loadDevices = async () => (devices = (await store.try(api.devices())) ?? []);
  $effect(() => { loadDevices(); });
  $effect(() => {
    void store.libraryRev;
    api.stats().then((s) => (stats = s));
    api.problems().then((p) => (problems = p));
  });
  $effect(() => {
    const id = store.output.deviceId;
    caps = null;
    capsError = '';
    let live = true;
    api.deviceCaps(id).then((c) => live && (caps = c), (e) => live && (capsError = String(e)));
    return () => (live = false);
  });
  async function output(o: Partial<OutputConfig>) {
    const next = { ...$state.snapshot(store.output), ...o };
    store.output = next;
    await store.try(api.setOutput(next));
  }
  const device = $derived(devices.find((d) => (store.output.deviceId ? d.id === store.output.deviceId : d.isDefault)));
  const scan = $derived(store.scan);
  function remove(id: number, path: string) {
    store.ask = {
      title: 'Remove this folder?', body: `Songs in ${path} leave your library, along with their play counts. The files themselves aren't touched.`,
      confirm: 'Remove folder', danger: true,
      run: async () => {
        await store.try(api.removeRoot(id));
        store.roots = await api.roots();
      },
    };
  }
</script>

<div class="page narrow">
  <h1>Settings</h1>

  <section>
    <h2>Music folders</h2>
    {#each store.roots as r (r.id)}
      <div class="row"><div class="grow"><p class="ell" title={r.path}>{r.path}</p><p class="small" class:muted={r.available} class:copper={!r.available}>{r.available ? count(r.tracks, 'song') : 'Not connected. Its songs stay in your library until it returns.'}</p></div>
        <button class="btn quiet" onclick={() => store.try(api.reveal({ path: r.path }))} disabled={!r.available}>Open</button><button class="btn quiet" onclick={() => remove(r.id, r.path)}>Remove</button></div>
    {:else}<p class="muted">No folders yet. Vermeil only reads from the folders you add, and never changes the files in them.</p>{/each}
    <div class="acts">
      <button class="btn" class:primary={!store.roots.length} onclick={addFolder}>Add folder</button>
      {#if scan?.running}<button class="btn" onclick={() => api.cancelScan()}>Stop scanning</button><span class="muted small num">{scan.toRead ? `${scan.done.toLocaleString()} of ${scan.toRead.toLocaleString()} files read` : `${scan.found.toLocaleString()} files found`}</span>
      {:else if store.roots.length}<button class="btn" onclick={() => store.try(api.rescan())}>Rescan now</button><span class="muted small">New and changed files are picked up on their own.</span>{/if}
    </div>
    {#if stats?.tracks}<p class="muted small stat num">{count(stats.tracks, 'song')}, {count(stats.albums, 'album')} and {count(stats.artists, 'artist')}. {span(stats.duration)} of music in {bytes(stats.bytes)}, {Math.floor((stats.lossless / stats.tracks) * 100)}% lossless{stats.hires ? `, ${stats.hires.toLocaleString()} in high resolution` : ''}.</p>
      <button class="link muted small u" onclick={() => store.go({ name: 'duplicates' })}>Find duplicate songs</button>{/if}
    {#if problems.length}
      <details><summary>{count(problems.length, 'file')} couldn't be read</summary><ul class="selectable small">{#each problems.slice(0, 200) as p (p.path)}<li>{p.path}<span class="muted">{p.reason}</span></li>{/each}</ul></details>
    {/if}
  </section>

  <section>
    <h2>Output</h2>
    <label class="row"><span class="grow">Device<small class="muted">{device?.bluetooth ? 'Bluetooth compresses audio before sending it, so it can’t be bit-perfect at the headphones.' : 'Following Windows switches along with your default device.'}</small></span>
      <select class="field dev" value={store.output.deviceId ?? ''} onfocus={loadDevices} onchange={(e) => output({ deviceId: e.currentTarget.value || null })}>
        <option value="">Follow Windows{devices.find((d) => d.isDefault) ? ` (${devices.find((d) => d.isDefault)!.name})` : ''}</option>
        {#each devices as d (d.id)}<option value={d.id}>{d.name}</option>{/each}
        {#if store.output.deviceId && devices.length && !devices.some((d) => d.id === store.output.deviceId)}<option value={store.output.deviceId}>Chosen device (not connected)</option>{/if}
      </select></label>
    <label class="row"><input type="radio" name="mode" checked={store.output.exclusive} onchange={() => output({ exclusive: true })} /><span class="grow">Exclusive mode<small class="muted">Sends each file to the device at its own sample rate, past the Windows mixer. Other apps are silent on this device while music plays.</small></span></label>
    <label class="row"><input type="radio" name="mode" checked={!store.output.exclusive} onchange={() => output({ exclusive: false })} /><span class="grow">Shared mode<small class="muted">Other apps can play at the same time. Windows mixes and may resample the sound, so it isn't bit-perfect.</small></span></label>
    <label class="row"><span class="grow">Buffer<small class="muted">Raise this if you hear clicks or dropouts.{store.player.underruns ? ` ${count(store.player.underruns, 'dropout')} since playback started.` : ''}</small></span>
      <select class="field" value={String(store.output.bufferMs)} onchange={(e) => output({ bufferMs: +e.currentTarget.value })}>{#each [10, 20, 40, 80, 150, 200] as n (n)}<option value={String(n)}>{n} ms</option>{/each}</select></label>
    <div class="caps">
      <h3>{device?.name ?? 'This device'}</h3>
      {#if capsError}<p class="muted small">{capsError}</p>
      {:else if !caps}<p class="muted small">Checking what it accepts</p>
      {:else}
        {#if caps.exclusiveAllowed && caps.formats.length}
          <p class="muted small">In exclusive mode it accepts:</p>
          <ul class="num">{#each caps.formats as f (f.rate)}<li><b>{khz(f.rate)} kHz</b><span class="muted small">{f.bits.join(', ')}-bit</span></li>{/each}</ul>
        {:else}<p class="copper small">{caps.exclusiveAllowed ? 'This device reports no exclusive formats, so shared mode is used.' : 'Windows blocks exclusive mode for this device. Allow it under the device’s Advanced properties in Sound settings.'}</p>{/if}
        <p class="muted small">The Windows mixer runs it at {khz(caps.mixerRate)} kHz, {caps.mixerBits}-bit. Files outside the list above play through the mixer.</p>
      {/if}
    </div>
  </section>

  <section>
    <h2>Volume</h2>
    <p class="muted">At 100% Vermeil leaves samples untouched. Below that it scales them, which alters the signal. For bit-perfect playback keep it at 100% and use your DAC or amplifier to set the level.</p>
    {#if store.volume < 100}<div class="acts"><button class="btn" onclick={() => (store.ask = { title: 'Set volume to 100%?', body: 'Turn your amplifier or headphones down first. This can be loud.', confirm: 'Set to 100%', run: () => store.setVolume(100) })}>Set volume to 100%</button></div>{/if}
  </section>

  <section>
    <h2>Display and history</h2>
    <label class="row"><span class="grow">Compact song rows<small class="muted">Fits more songs on screen by hiding artwork in lists.</small></span><input type="checkbox" bind:checked={store.ui.compact} onchange={persistUi} /></label>
    <div class="row"><span class="grow">Listening history<small class="muted">Kept only on this computer.</small></span><button class="btn" onclick={() => (store.ask = { title: 'Clear listening history?', body: 'Recently played and play counts are erased. This can’t be undone.', confirm: 'Clear history', danger: true, run: async () => { await store.try(api.clearHistory(), 'History cleared'); store.historyRev++; } })}>Clear history</button></div>
  </section>

  <section>
    <h2>Keyboard</h2>
    <dl>{#each [['Play or pause', 'Space'], ['Next or previous song', 'Ctrl + Right or Left'], ['Volume', 'Ctrl + Up or Down'], ['Search', 'Ctrl + K'], ['Back or forward', 'Alt + Left or Right'], ['Close full-screen view', 'Esc']] as [a, b] (a)}<dt>{a}</dt><dd class="muted">{b}</dd>{/each}</dl>
  </section>
  <p class="muted small">Vermeil {store.version}</p>
</div>

<style>
  .narrow { max-width: 780px; margin: 0 auto; }
  h1 { font-size: 30px; }
  section { padding: 28px 0; border-bottom: 1px solid var(--line); }
  section + p { padding-top: 20px; }
  h2 { margin-bottom: 14px; }
  .row { display: flex; align-items: center; gap: 12px; padding: 10px 0; }
  .grow { flex: 1; min-width: 0; }
  small { display: block; font-size: 12.5px; max-width: 60ch; }
  .acts { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; margin-top: 12px; }
  .stat { margin-top: 18px; }
  .u { text-decoration: underline; text-underline-offset: 2px; margin-top: 4px; }
  .dev { max-width: 340px; }
  input[type='radio'], input[type='checkbox'] { accent-color: var(--gold); width: 18px; height: 18px; margin: 0; flex: none; cursor: pointer; }
  .caps { background: var(--raised); border-radius: 8px; padding: 18px; margin-top: 14px; display: grid; gap: 10px; }
  .caps ul { display: flex; flex-wrap: wrap; gap: 10px 28px; }
  .caps li { display: grid; }
  .caps b { font-weight: 550; }
  details { margin-top: 16px; }
  summary { cursor: pointer; color: var(--copper); }
  details li { padding: 8px 0; overflow-wrap: anywhere; }
  details li span { display: block; }
  dl { display: grid; grid-template-columns: 1fr auto; gap: 8px 24px; margin: 0; }
  dd { margin: 0; }
</style>
