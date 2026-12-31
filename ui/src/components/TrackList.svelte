<script lang="ts">
  import { untrack } from 'svelte';
  import { api, type Track, type View } from '../lib/api';
  import { clock, isHires, quality } from '../lib/format';
  import { store, type MenuItem } from '../lib/store.svelte';
  import Art from './Art.svelte';
  import Icon from './Icon.svelte';

  let { ids, set, view, album = false, art = true, sortable = false, sort = '', desc = false, onsort, onmove, extraMenu, discs = false }: {
    ids: number[]; set: string; view?: View;
    /** Show track numbers and hide the album column. */ album?: boolean;
    art?: boolean; sortable?: boolean; sort?: string; desc?: boolean; onsort?: (key: string) => void;
    onmove?: (from: number, to: number) => void; extraMenu?: (indices: number[]) => MenuItem[]; discs?: boolean;
  } = $props();

  let el = $state<HTMLElement>();
  let range = $state({ from: 0, to: 30 });
  let selected = $state.raw(new Set<number>());
  let anchor = -1;
  let dropAt = $state<number | null>(null);
  let dragging: number | null = null;
  const H = $derived(store.ui.compact ? 36 : 54);
  const visible = $derived.by(() => {
    const from = Math.max(0, Math.min(range.from, ids.length));
    return { from, ids: ids.slice(from, range.to) };
  });

  function measure() {
    if (!el || !store.scroller) return;
    const top = store.scroller.getBoundingClientRect().top - el.getBoundingClientRect().top;
    const from = Math.max(0, Math.floor(top / H) - 12);
    const to = Math.ceil((top + store.scroller.clientHeight) / H) + 12;
    if (Math.abs(from - range.from) > 5 || Math.abs(to - range.to) > 5 || from === 0) range = { from, to };
  }
  $effect(() => {
    const s = store.scroller;
    s?.addEventListener('scroll', measure, { passive: true });
    addEventListener('resize', measure);
    untrack(measure);
    return () => {
      s?.removeEventListener('scroll', measure);
      removeEventListener('resize', measure);
    };
  });
  $effect(() => {
    void [H, ids];
    untrack(measure);
  });
  $effect(() => {
    void ids;
    selected = new Set();
    anchor = -1;
  });
  $effect(() => {
    void store.libraryRev;
    const want = visible.ids;
    untrack(() => store.load(want));
  });

  const isCurrent = (id: number) => store.player.trackId === id;
  function play(i: number) {
    if (isCurrent(ids[i]) && store.queue?.context === set) api.transport('toggle');
    else store.try(api.play(set, { view, index: i, id: ids[i] }));
  }
  function select(e: MouseEvent, i: number) {
    if ((e.target as HTMLElement).closest('button')) return;
    if (e.shiftKey && anchor >= 0) {
      const [a, b] = [Math.min(anchor, i), Math.max(anchor, i)];
      selected = new Set(Array.from({ length: b - a + 1 }, (_, n) => a + n));
    } else if (e.ctrlKey) {
      const s = new Set(selected);
      if (!s.delete(i)) s.add(i);
      selected = s;
      anchor = i;
    } else {
      selected = new Set([i]);
      anchor = i;
    }
  }
  const chosen = (i: number) => (selected.has(i) ? [...selected].sort((a, b) => a - b) : [i]);
  async function menu(e: MouseEvent, i: number, from?: HTMLElement) {
    e.preventDefault();
    if (!selected.has(i)) selected = new Set([i]);
    const at = chosen(i);
    const { clientX, clientY } = e;
    await store.load(at.map((n) => ids[n]));
    const tracks = at.map((n) => store.tracks.get(ids[n])).filter((t): t is Track => !!t);
    if (tracks.length) store.openMenu(new MouseEvent('x', { clientX, clientY }), store.trackMenu(tracks, extraMenu?.(at) ?? []), from);
  }
  function dragstart(e: DragEvent, i: number) {
    const at = chosen(i);
    dragging = at.length === 1 ? i : null;
    e.dataTransfer!.setData('text/vermeil', `tracks:${at.map((n) => ids[n]).join(',')}`);
    e.dataTransfer!.effectAllowed = 'copyMove';
    const ghost = document.createElement('div');
    ghost.className = 'drag-ghost';
    ghost.textContent = at.length === 1 ? (store.tracks.get(ids[i])?.title ?? '1 song') : `${at.length} songs`;
    document.body.append(ghost);
    e.dataTransfer!.setDragImage(ghost, -8, 12);
    setTimeout(() => ghost.remove());
  }
  function dragover(e: DragEvent, i: number) {
    if (!onmove || dragging === null) return;
    e.preventDefault();
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    dropAt = e.clientY > r.top + r.height / 2 ? i + 1 : i;
  }
  function drop() {
    if (onmove && dragging !== null && dropAt !== null) {
      const to = dropAt > dragging ? dropAt - 1 : dropAt;
      if (to !== dragging) onmove(dragging, to);
    }
    dragging = dropAt = null;
  }
  function key(e: KeyboardEvent) {
    if (!['ArrowDown', 'ArrowUp', 'Enter', 'a'].includes(e.key) || !ids.length) return;
    if (e.key === 'a') {
      if (!e.ctrlKey) return;
      selected = new Set(ids.keys());
    } else if (e.key === 'Enter') {
      if (e.target !== el || anchor < 0) return;
      play(anchor);
    } else {
      anchor = Math.max(0, Math.min(ids.length - 1, anchor + (e.key === 'ArrowDown' ? 1 : -1)));
      selected = new Set([anchor]);
      const s = store.scroller!;
      const y = el!.getBoundingClientRect().top - s.getBoundingClientRect().top + anchor * H;
      if (y < 100) s.scrollBy(0, y - 100);
      else if (y + H > s.clientHeight) s.scrollBy(0, y + H - s.clientHeight);
    }
    e.preventDefault();
    e.stopPropagation();
  }
  const cols = [['title', 'Title'], ['album', 'Album'], ['quality', 'Quality'], ['duration', 'Time']] as const;
</script>

{#snippet head(key: string, label: string)}
  {#if sortable}
    <button class="sort" class:active={sort === key} onclick={() => onsort?.(key)} aria-label={`Sort by ${label}`}>{label}{#if sort === key}<i class:desc><Icon name="down" /></i>{/if}</button>
  {:else}<span>{label}</span>{/if}
{/snippet}

<div class="table" class:album class:compact={store.ui.compact} style:--n="{ids.length > 9999 ? 44 : 28}px">
  <div class="row thead muted small">
    <span class="idx">#</span>
    {#each cols as [k, label] (k)}{#if !(album && k === 'album')}<span class={k}>{@render head(k, label)}</span>{/if}{/each}
    <span></span>
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="body" bind:this={el} style:height="{ids.length * H}px" role="grid" tabindex="0" aria-rowcount={ids.length} aria-label="Songs" onkeydown={key} ondragleave={(e) => { if (!el?.contains(e.relatedTarget as Node)) dropAt = null; }}>
    {#each visible.ids as id, n (visible.from + n)}
      {@const i = visible.from + n}
      {@const t = store.tracks.get(id)}
      {@const on = isCurrent(id)}
      <div class="row track" class:on class:sel={selected.has(i)} class:gone={t?.missing} class:drop={dropAt === i} class:drop-end={dropAt === i + 1 && i === ids.length - 1}
        role="row" tabindex="-1" aria-rowindex={i + 1} aria-selected={selected.has(i)} style:top="{i * H}px" style:height="{H}px" draggable="true"
        onclick={(e) => select(e, i)} onkeydown={() => {}} ondblclick={(e) => { if (!(e.target as HTMLElement).closest('button')) play(i); }}
        oncontextmenu={(e) => menu(e, i)} ondragstart={(e) => dragstart(e, i)} ondragover={(e) => dragover(e, i)} ondrop={drop} ondragend={() => (dropAt = dragging = null)}>
        {#if t}
          <span class="idx num" role="gridcell">
            <button onclick={() => play(i)} aria-label={`${on && store.player.playing ? 'Pause' : 'Play'} ${t.title}`}>
              <span class="n">{#if on && store.player.playing}<i class="eq"><b></b><b></b><b></b></i>{:else}{album ? (t.trackNo ?? i + 1) : i + 1}{/if}</span>
              <span class="p"><Icon name={on && store.player.playing ? 'pause' : 'play'} /></span>
            </button>
          </span>
          <span class="title" role="gridcell">
            {#if art && !store.ui.compact}<span class="cover"><Art hash={t.art} /></span>{/if}
            <span class="txt">
              <span class="ell name">{t.title}</span>
              <span class="ell small muted">{#if t.missing}File not found, {/if}<button class="link" onclick={() => store.go({ name: 'artist', id: t.artistId })}>{t.artist}</button>{#if discs && t.discNo}<span class="disc">Disc {t.discNo}</span>{/if}</span>
            </span>
          </span>
          {#if !album}<span class="album ell muted" role="gridcell">{#if t.albumId}<button class="link ell" onclick={() => store.go({ name: 'album', id: t.albumId! })}>{t.album}</button>{/if}</span>{/if}
          <span class="quality num small" class:hi={isHires(t)} role="gridcell">{quality(t)}</span>
          <span class="duration num muted" role="gridcell">{clock(t.duration)}</span>
          <span class="tools" role="gridcell">
            <button class="ib heart" class:on={t.favorite} onclick={() => store.favorite([t.id], !t.favorite)} aria-label={t.favorite ? 'Remove from favourites' : 'Add to favourites'} aria-pressed={t.favorite}><Icon name={t.favorite ? 'heartOn' : 'heart'} /></button>
            <button class="ib" onclick={(e) => menu(e, i, e.currentTarget)} aria-label={`More for ${t.title}`}><Icon name="more" /></button>
          </span>
        {/if}
      </div>
    {/each}
  </div>
</div>

<style>
  .table { container: table / inline-size; }
  .row { display: grid; align-items: center; column-gap: 16px; padding: 0 8px 0 14px; grid-template-columns: var(--n) minmax(140px, 5fr) minmax(100px, 3fr) 84px 52px 68px; }
  .album .row { grid-template-columns: var(--n) minmax(140px, 1fr) 84px 52px 68px; }
  .thead { height: 34px; position: sticky; top: 0; z-index: 2; background: var(--panel); border-bottom: 1px solid var(--line); margin-bottom: 6px; }
  .thead .duration { text-align: right; }
  .sort { display: inline-flex; align-items: center; gap: 3px; }
  .sort:hover, .sort.active { color: var(--ink); }
  .sort i { font-size: 13px; rotate: 180deg; }
  .sort i.desc { rotate: none; }
  .body { position: relative; border-radius: 6px; }
  .body:focus-visible { outline-offset: 4px; }
  .track { position: absolute; left: 0; right: 0; border-radius: 6px; }
  .track:hover, .track:focus-within { background: var(--wash); }
  .track.sel { background: var(--wash-hi); }
  .track.gone .txt, .track.gone .album { opacity: 0.45; }
  .drop::before, .drop-end::after { content: ''; position: absolute; left: 8px; right: 8px; height: 2px; background: var(--gold); top: -1px; }
  .drop-end::after { top: auto; bottom: -1px; }
  .idx { text-align: center; color: var(--muted); }
  .idx button { width: var(--n); height: 32px; display: grid; place-items: center; }
  .idx .p { display: none; font-size: 17px; color: var(--ink); }
  .track:hover .p, .idx button:focus-visible .p { display: block; }
  .track:hover .n, .idx button:focus-visible .n { display: none; }
  .title { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .cover { width: 40px; flex: none; }
  .txt { min-width: 0; display: grid; }
  .txt .small { line-height: 1.35; }
  .name { font-weight: 500; }
  .disc { margin-left: 8px; color: var(--dim); }
  .compact .txt { display: flex; gap: 10px; align-items: baseline; }
  .compact .name { flex: 0 1 auto; }
  .album .link { max-width: 100%; display: block; }
  .on .name, .on .idx { color: var(--gold); }
  .quality { color: var(--dim); }
  .quality.hi { color: var(--ink); }
  .thead .quality { color: inherit; }
  .duration { text-align: right; }
  .tools { display: flex; justify-content: flex-end; }
  .tools .ib { opacity: 0; }
  .track:hover .tools .ib, .track:focus-within .tools .ib, .tools .ib.on { opacity: 1; }
  .eq { display: flex; align-items: flex-end; gap: 2px; height: 12px; }
  .eq b { width: 2.5px; height: 100%; background: var(--gold); transform-origin: bottom; animation: eq 1.1s ease-in-out infinite alternate; }
  .eq b:nth-child(2) { animation-duration: 0.8s; animation-delay: -0.4s; }
  .eq b:nth-child(3) { animation-duration: 1.3s; animation-delay: -0.7s; }
  @keyframes eq { from { transform: scaleY(0.25); } to { transform: scaleY(1); } }
  @container table (max-width: 640px) {
    .row { grid-template-columns: var(--n) minmax(100px, 1fr) 76px 48px 64px; column-gap: 10px; }
    span.album { display: none; }
  }
  :global(.drag-ghost) { position: fixed; top: -100px; padding: 6px 12px; border-radius: 6px; background: var(--gold); color: #17120a; font-weight: 550; }
</style>
