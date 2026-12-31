<script lang="ts">
  import { store, type MenuItem } from '../lib/store.svelte';
  import Icon from './Icon.svelte';
  let el = $state<HTMLElement>();
  let pos = $state({ x: 0, y: 0 });
  let nested = $state.raw<{ title: string; items: MenuItem[] } | null>(null);
  const m = $derived(store.menu);
  let before: HTMLElement | null = null;

  $effect(() => {
    if (!m) return;
    nested = null;
    before = document.activeElement as HTMLElement;
    pos = { x: m.x, y: m.y };
  });
  $effect(() => {
    void nested;
    if (!m || !el) return;
    pos = { x: Math.max(8, Math.min(m.x, innerWidth - el.offsetWidth - 8)), y: Math.max(8, Math.min(m.y, innerHeight - el.offsetHeight - 8)) };
    el.querySelector<HTMLElement>('button:not(:disabled)')?.focus();
  });
  function close() {
    store.menu = null;
    before?.focus?.();
  }
  function pick(i: MenuItem) {
    if (i.sub) nested = { title: i.label, items: i.sub };
    else {
      close();
      i.run?.();
    }
  }
  function key(e: KeyboardEvent) {
    const all = [...el!.querySelectorAll<HTMLElement>('button:not(:disabled)')];
    const at = all.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'ArrowDown') all[(at + 1) % all.length].focus();
    else if (e.key === 'ArrowUp') all[(at - 1 + all.length) % all.length].focus();
    else if (e.key === 'ArrowRight') (document.activeElement as HTMLElement)?.dataset.sub && (document.activeElement as HTMLElement).click();
    else if (e.key === 'ArrowLeft' && nested) nested = null;
    else if (e.key === 'Escape' || e.key === 'Tab') close();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

{#if m}
  <div class="veil" role="presentation" onpointerdown={close} oncontextmenu={(e) => { e.preventDefault(); close(); }}></div>
  <div class="menu scroll" role="menu" tabindex="-1" bind:this={el} style:left="{pos.x}px" style:top="{pos.y}px" onkeydown={key}>
    {#if nested}
      <button class="up" role="menuitem" onclick={() => (nested = null)}><Icon name="back" />{nested.title}</button>
    {/if}
    {#each nested?.items ?? m.items as i, n (n)}
      <button role="menuitem" class:danger={i.danger} disabled={i.disabled} data-sub={i.sub ? '1' : undefined} onclick={() => pick(i)}>
        <span class="ell">{i.label}</span>{#if i.sub}<Icon name="forward" />{/if}
      </button>
    {/each}
  </div>
{/if}

<style>
  .veil { position: fixed; inset: 0; z-index: 90; }
  .menu {
    position: fixed; z-index: 91; min-width: 210px; max-width: 300px; max-height: min(420px, 80vh); padding: 5px; border-radius: 9px;
    background: var(--raised-hi); box-shadow: 0 12px 32px rgb(0 0 0 / 0.6), 0 0 0 1px var(--line); animation: in 0.12s var(--ease);
  }
  .menu:focus { outline: 0; }
  button { width: 100%; min-height: 34px; padding: 6px 11px; border-radius: 5px; display: flex; align-items: center; justify-content: space-between; gap: 12px; font-size: 13.5px; }
  button:is(:hover, :focus-visible):not(:disabled) { background: var(--wash-hi); outline: 0; }
  .danger { color: var(--copper); }
  .up { justify-content: flex-start; color: var(--muted); }
  @keyframes in { from { opacity: 0; transform: translateY(-4px); } }
</style>
