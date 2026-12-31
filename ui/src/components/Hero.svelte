<script lang="ts">
  import type { Snippet } from 'svelte';
  import { tint } from '../lib/format';
  import { store } from '../lib/store.svelte';
  import Art from './Art.svelte';
  import Icon from './Icon.svelte';
  import type { IconName } from '../lib/icons';
  let { title, set, color = null, art = null, arts, round = false, icon = 'album', meta, actions, disabled = false }: {
    title: string; set: string; color?: string | null; art?: string | null; arts?: string[]; round?: boolean; icon?: IconName;
    meta: Snippet; actions?: Snippet; disabled?: boolean;
  } = $props();
  const playing = $derived(store.isPlaying(set));
</script>

<section class="hero" style:--tint={tint(color)}>
  <div class="cover" class:round><Art hash={art} hashes={arts} size="l" {round} {icon} /></div>
  <div class="txt">
    <h1 class:long={title.length > 28}>{title}</h1>
    <div class="meta muted">{@render meta()}</div>
    <div class="acts">
      <button class="play" onclick={() => store.playSet(set)} {disabled} aria-label={playing ? 'Pause' : 'Play'}><Icon name={playing ? 'pause' : 'play'} /></button>
      <button class="btn" onclick={() => store.playSet(set, true)} {disabled}><Icon name="shuffle" />Shuffle</button>
      {@render actions?.()}
    </div>
  </div>
</section>

<style>
  .hero {
    display: flex; align-items: flex-end; gap: 28px; margin: -20px calc(var(--pad) * -1) 20px; padding: 40px var(--pad) 28px;
    background: linear-gradient(var(--tint), color-mix(in oklab, var(--tint) 45%, var(--panel)) 60%, var(--panel));
  }
  .cover { width: clamp(140px, 22cqw, 232px); flex: none; box-shadow: 0 16px 48px rgb(0 0 0 / 0.5); border-radius: 3px; }
  .cover.round { border-radius: 50%; }
  .txt { min-width: 0; flex: 1; }
  h1 { font-size: clamp(28px, 5cqw, 56px); line-height: 1.04; text-wrap: balance; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; overflow: hidden; padding-bottom: 0.08em; }
  h1.long { font-size: clamp(24px, 3.6cqw, 40px); }
  .meta { margin-top: 10px; color: color-mix(in oklab, var(--ink) 78%, transparent); }
  .acts { display: flex; align-items: center; gap: 10px; margin-top: 20px; }
</style>
