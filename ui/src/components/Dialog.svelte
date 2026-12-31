<script lang="ts">
  import { store } from '../lib/store.svelte';
  let value = $state('');
  let busy = $state(false);
  let el = $state<HTMLDialogElement>();
  const a = $derived(store.ask);
  $effect(() => {
    if (!a) return;
    value = a.input?.value ?? '';
    el?.showModal();
    el?.querySelector('input')?.select();
  });
  async function submit(e: Event) {
    e.preventDefault();
    if (!a || (a.input && !value.trim())) return;
    busy = true;
    const run = a.run;
    store.ask = null;
    await run(value);
    busy = false;
  }
</script>

{#if a}
  <dialog bind:this={el} oncancel={() => (store.ask = null)} onclose={() => (store.ask = null)}>
    <form onsubmit={submit}>
      <h2>{a.title}</h2>
      {#if a.body}<p class="muted">{a.body}</p>{/if}
      {#if a.input}<input class="field" bind:value placeholder={a.input.placeholder} aria-label={a.input.placeholder} maxlength="200" />{/if}
      <div class="row">
        <button type="button" class="btn quiet" onclick={() => (store.ask = null)}>Cancel</button>
        <button class="btn primary" disabled={busy || (!!a.input && !value.trim())}>{a.confirm}</button>
      </div>
    </form>
  </dialog>
{/if}

<style>
  dialog { border: 0; border-radius: 12px; background: var(--raised); color: var(--ink); padding: 24px; width: 400px; box-shadow: 0 24px 64px #000; }
  dialog::backdrop { background: rgb(0 0 0 / 0.65); }
  p { margin-top: 8px; }
  .field { margin-top: 16px; }
  .row { display: flex; justify-content: flex-end; gap: 8px; margin-top: 22px; }
</style>
