<script lang="ts">
  import type { Album } from '../lib/api';
  import { store } from '../lib/store.svelte';
  import Card from './Card.svelte';
  let { album: a, by = 'artist' }: { album: Album; by?: 'artist' | 'year' } = $props();
  const hires = $derived(a.quality?.includes('/') ? a.quality.split('/')[0] + '-bit' : '');
</script>

<Card title={a.title} sub={by === 'year' ? String(a.year ?? 'Album') : a.artist} note={hires} art={a.art} set={`album:${a.id}`}
  open={() => store.go({ name: 'album', id: a.id })}
  menu={(e) => store.openMenu(e, store.setMenu(`album:${a.id}`, a.artistId ? [{ label: 'Go to artist', run: () => store.go({ name: 'artist', id: a.artistId! }) }] : []))} />
