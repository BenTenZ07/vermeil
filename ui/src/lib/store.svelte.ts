import { listen } from '@tauri-apps/api/event';
import { SvelteMap } from 'svelte/reactivity';
import {
  api, type Download, type OutputConfig, type PlayerState, type Playlist, type QueueView, type Repeat, type Root,
  type Scan, type Track,
} from './api';

export type Route =
  | { name: 'home' | 'songs' | 'albums' | 'artists' | 'favorites' | 'history' | 'duplicates' | 'settings' }
  | { name: 'album' | 'artist' | 'playlist'; id: number }
  | { name: 'search'; q: string }
  | { name: 'discover' }
  | { name: 'discoverItem'; item: string };

export interface MenuItem { label: string; run?: () => void; sub?: MenuItem[]; danger?: boolean; disabled?: boolean }
export interface Ask {
  title: string; body?: string; input?: { value: string; placeholder: string }; confirm: string; danger?: boolean;
  run: (value: string) => void | Promise<void>;
}

interface Ui {
  leftWidth: number; leftCollapsed: boolean; right: 'now' | 'queue' | 'off'; rightWidth: number; compact: boolean;
  albumSort: string; albumDesc: boolean; songSort: string; songDesc: boolean;
}

const emptyPlayer: PlayerState = { trackId: null, playing: false, position: 0, duration: 0, path: null, underruns: 0 };

class Store {
  ready = $state(false);
  failed = $state('');
  version = $state('');
  player = $state.raw<PlayerState>(emptyPlayer);
  position = $state(0);
  volume = $state(100);
  lastVolume = 70;
  shuffle = $state(false);
  repeat = $state<Repeat>('off');
  output = $state<OutputConfig>({ deviceId: null, exclusive: true, bufferMs: 40 });
  queue = $state.raw<QueueView | null>(null);
  roots = $state.raw<Root[]>([]);
  scan = $state.raw<Scan | null>(null);
  playlists = $state.raw<Playlist[]>([]);
  downloads = $state.raw<Download[]>([]);
  /** Bumped when library contents change, so pages reload. */
  libraryRev = $state(0);
  historyRev = $state(0);
  favoritesRev = $state(0);
  playlistRev = $state(0);
  tracks = new SvelteMap<number, Track>();
  toasts = $state<{ id: number; text: string }[]>([]);
  menu = $state.raw<{ x: number; y: number; items: MenuItem[] } | null>(null);
  ask = $state.raw<Ask | null>(null);
  fullscreen = $state(false);
  /** Set while the window is too narrow to show the right panel beside the page. */
  rightHidden = $state(false);
  ui = $state<Ui>({
    leftWidth: 264, leftCollapsed: false, right: 'now', rightWidth: 320, compact: false,
    albumSort: 'artist', albumDesc: false, songSort: 'artist', songDesc: false,
  });

  current = $derived(this.player.trackId === null ? null : (this.tracks.get(this.player.trackId) ?? null));

  // ---- navigation ----
  stack = $state.raw<{ route: Route; scroll: number }[]>([{ route: { name: 'home' }, scroll: 0 }]);
  at = $state(0);
  route = $derived(this.stack[this.at].route);
  scroller = $state.raw<HTMLElement | null>(null);

  go(route: Route, replace = false) {
    this.fullscreen = false;
    if (JSON.stringify(route) === JSON.stringify(this.route)) return;
    this.stack[this.at].scroll = this.scroller?.scrollTop ?? 0;
    if (replace) {
      this.stack = this.stack.with(this.at, { route, scroll: 0 });
    } else {
      this.stack = [...this.stack.slice(Math.max(0, this.at - 60), this.at + 1), { route, scroll: 0 }];
      this.at = this.stack.length - 1;
    }
    this.scroller?.scrollTo(0, 0);
  }
  travel(by: number) {
    const to = this.at + by;
    if (to < 0 || to >= this.stack.length) return;
    this.stack[this.at].scroll = this.scroller?.scrollTop ?? 0;
    this.at = to;
  }
  /** Scroll offset to return to; pages apply it once their content is in. */
  restore() {
    const y = this.stack[this.at].scroll;
    if (y) requestAnimationFrame(() => this.scroller?.scrollTo(0, y));
  }

  // ---- startup ----
  async start() {
    try {
      const b = await api.bootstrap();
      Object.assign(this.ui, b.ui ?? {});
      this.version = b.version;
      this.volume = b.volume;
      this.shuffle = b.shuffle;
      this.repeat = b.repeat;
      this.output = b.output;
      this.roots = b.roots;
      this.scan = b.scan;
      await this.listen();
      this.setPlayer((await api.bootstrap()).player);
      this.refreshQueue();
      this.refreshPlaylists();
      this.downloads = await api.downloads();
      this.ready = true;
    } catch (e) {
      this.failed = String(e);
    }
  }

  private async listen() {
    await listen<{ type: string } & Record<string, any>>('player', ({ payload: e }) => {
      if (e.type === 'state') this.setPlayer(e as unknown as PlayerState);
      else if (e.type === 'position') this.position = e.seconds;
      else if (e.type === 'queueChanged') this.refreshQueue();
      else if (e.type === 'error') this.toast(e.message);
    });
    await listen<Scan>('scan', ({ payload }) => (this.scan = payload));
    await listen('library-changed', async () => {
      this.roots = await api.roots();
      await this.reloadTracks();
      this.libraryRev++;
      this.refreshPlaylists();
      this.refreshQueue();
    });
    await listen('history-changed', () => this.historyRev++);
    await listen<string>('toast', ({ payload }) => this.toast(payload));
    await listen<Download[]>('downloads', ({ payload }) => {
      for (const d of payload) {
        const old = this.downloads.find((x) => x.id === d.id);
        if (old && old.status !== d.status) {
          if (d.status === 'done') this.toast(`Downloaded ${d.title}`);
          if (d.status === 'failed') this.toast(d.error ?? `${d.title} couldn't be downloaded`);
        }
      }
      this.downloads = payload;
    });
  }

  private setPlayer(s: PlayerState) {
    const changed = s.trackId !== this.player.trackId;
    this.player = s;
    this.position = s.position;
    if (changed && s.trackId !== null) this.load([s.trackId]);
  }

  async refreshQueue() {
    const q = await api.queue();
    for (const t of [q.current, ...q.manual, ...q.upcoming]) if (t) this.tracks.set(t.id, t);
    this.queue = q;
    this.shuffle = q.shuffle;
    this.repeat = q.repeat;
  }
  async refreshPlaylists() {
    this.playlists = await api.playlists();
  }

  // ---- track rows ----
  async load(ids: number[]) {
    const need = ids.filter((id) => !this.tracks.has(id));
    if (!need.length) return;
    for (const t of await api.tracks(need)) this.tracks.set(t.id, t);
  }
  private async reloadTracks() {
    // Rows on screen refetch themselves; keep only what's playing.
    const keep = this.player.trackId;
    const fresh = keep === null ? [] : await api.tracks([keep]);
    this.tracks.clear();
    for (const t of fresh) this.tracks.set(t.id, t);
  }

  // ---- actions ----
  async try<T>(p: Promise<T>, ok?: string): Promise<T | undefined> {
    try {
      const r = await p;
      if (ok) this.toast(ok);
      return r;
    } catch (e) {
      this.toast(String(e));
    }
  }
  toast(text: string) {
    const id = Math.random();
    this.toasts = [...this.toasts.filter((t) => t.text !== text), { id, text }].slice(-3);
    setTimeout(() => (this.toasts = this.toasts.filter((t) => t.id !== id)), Math.max(4000, text.length * 65));
  }
  async favorite(ids: number[], on: boolean) {
    await this.try(api.setFavorite(ids, on));
    for (const id of ids) {
      const t = this.tracks.get(id);
      if (t) this.tracks.set(id, { ...t, favorite: on });
    }
    this.favoritesRev++;
  }
  /** Plays a set, or pauses it if it's what's playing. */
  playSet(set: string, shuffle?: boolean) {
    if (this.queue?.context === set && this.player.trackId !== null && shuffle === undefined) api.transport('toggle');
    else this.try(api.play(set, { shuffle }));
  }
  isPlaying(set: string) {
    return this.player.playing && this.queue?.context === set;
  }
  setVolume(v: number, save = true) {
    this.volume = Math.min(100, Math.max(0, Math.round(v)));
    api.setVolume(this.volume, save);
  }
  toggleMute() {
    if (this.volume) {
      this.lastVolume = this.volume;
      this.setVolume(0);
    } else this.setVolume(this.lastVolume || 70);
  }
  cycleRepeat() {
    this.repeat = ({ off: 'all', all: 'one', one: 'off' } as const)[this.repeat];
    api.setModes({ repeat: this.repeat });
  }
  toggleShuffle() {
    this.shuffle = !this.shuffle;
    api.setModes({ shuffle: this.shuffle });
  }
  async editPlaylist(op: Parameters<typeof api.playlistEdit>[0], ok?: string) {
    const id = await this.try(api.playlistEdit(op), ok);
    await this.refreshPlaylists();
    this.playlistRev++;
    return id;
  }
  newPlaylist(set?: string) {
    this.ask = {
      title: 'New playlist',
      input: { value: '', placeholder: 'Name' },
      confirm: 'Create playlist',
      run: async (name) => {
        const id = await this.editPlaylist({ op: 'create', name, set });
        if (id && !set) this.go({ name: 'playlist', id });
        else if (id) this.toast(`Added to ${name.trim()}`);
      },
    };
  }

  // ---- menus ----
  /** Actions for anything that resolves to tracks. */
  setMenu(set: string, extra: MenuItem[] = []): MenuItem[] {
    return [
      { label: 'Play next', run: () => this.try(api.queueAdd(set, true), 'Playing next') },
      { label: 'Add to queue', run: () => this.try(api.queueAdd(set, false), 'Added to queue') },
      {
        label: 'Add to playlist',
        sub: [
          { label: 'New playlist', run: () => this.newPlaylist(set) },
          ...this.playlists.map((p) => ({
            label: p.name,
            run: () => void this.editPlaylist({ op: 'add', id: p.id, set }, `Added to ${p.name}`),
          })),
        ],
      },
      ...extra,
    ];
  }
  trackMenu(tracks: Track[], extra: MenuItem[] = []): MenuItem[] {
    const [t] = tracks;
    const ids = tracks.map((x) => x.id);
    const liked = tracks.every((x) => x.favorite);
    const items = this.setMenu(`tracks:${ids.join(',')}`, [
      { label: liked ? 'Remove from favourites' : 'Add to favourites', run: () => this.favorite(ids, !liked) },
      ...extra,
    ]);
    if (tracks.length === 1) {
      if (t.albumId) items.push({ label: 'Go to album', run: () => this.go({ name: 'album', id: t.albumId! }) });
      items.push(
        { label: 'Go to artist', run: () => this.go({ name: 'artist', id: t.artistId }) },
        { label: 'Check file integrity', run: () => this.verify(t) },
        { label: 'Show in folder', run: () => this.try(api.reveal({ track: t.id })) },
      );
    }
    return items;
  }
  async verify(t: Track) {
    this.toast(`Checking ${t.title}`);
    const r = await this.try(api.verifyTrack(t.id));
    if (!r) return;
    if (r.checksumOk === false || r.decodeErrors) this.toast(`${t.title} is damaged: its audio doesn't match what was encoded.`);
    else if (r.checksumOk) this.toast(`${t.title} is intact. Its audio matches the encoder's checksum.`);
    else this.toast(`${t.title} decodes without errors. This file has no checksum to compare against.`);
  }
  openMenu(e: MouseEvent, items: MenuItem[], anchor?: HTMLElement) {
    e.preventDefault();
    e.stopPropagation();
    const r = anchor?.getBoundingClientRect();
    this.menu = { x: r ? r.left : e.clientX, y: r ? r.bottom + 4 : e.clientY, items };
  }
}

export const store = new Store();

let saveTimer: ReturnType<typeof setTimeout>;
export function persistUi() {
  const snapshot = $state.snapshot(store.ui);
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => api.saveUi(snapshot), 400);
}

export function contextName(ctx: string): string {
  const [kind, id] = ctx.split(':');
  switch (kind) {
    case 'songs': return 'Songs';
    case 'favorites': return 'Favourites';
    case 'history': return 'Recently played';
    case 'search': return 'Search results';
    case 'playlist': return store.playlists.find((p) => p.id === +id)?.name ?? 'Playlist';
    case 'album': {
      const hit = [store.current, ...(store.queue?.upcoming ?? [])].find((t) => t?.albumId === +id);
      return hit?.album ?? 'Album';
    }
    case 'artist': {
      const hit = [store.current, ...(store.queue?.upcoming ?? [])].find((t) => t?.artistId === +id);
      return hit?.artist ?? 'Artist';
    }
    default: return 'Selected songs';
  }
}
export function contextRoute(ctx: string): Route | null {
  const [kind, id] = ctx.split(':');
  if (kind === 'album' || kind === 'artist' || kind === 'playlist') return { name: kind, id: +id };
  if (kind === 'songs' || kind === 'favorites' || kind === 'history') return { name: kind };
  return null;
}
