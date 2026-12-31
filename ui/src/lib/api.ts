import { invoke } from '@tauri-apps/api/core';

export interface Track {
  id: number; title: string; artist: string; artistId: number; album: string; albumId: number | null;
  trackNo: number | null; discNo: number | null; year: number | null; genre: string | null; duration: number;
  codec: string; lossless: boolean; sampleRate: number; bits: number | null; channels: number; bitrate: number;
  art: string | null; color: string | null; favorite: boolean; missing: boolean; path: string; playCount: number; addedAt: number;
}
export interface Album {
  id: number; title: string; artist: string; artistId: number | null; year: number | null; art: string | null;
  color: string | null; tracks: number; duration: number; quality: string | null;
}
export interface Artist { id: number; name: string; albums: number; tracks: number; art: string | null; color: string | null }
export interface ArtistPage { artist: Artist; top: Track[]; albums: Album[]; appearsOn: Album[] }
export interface Playlist { id: number; name: string; tracks: number; duration: number; arts: string[] }
export interface Root { id: number; path: string; tracks: number; available: boolean }
export interface Scan {
  running: boolean; found: number; toRead: number; done: number; added: number; updated: number; removed: number;
  unreadable: number; seconds: number; cancelled: boolean;
}
export interface Stats {
  tracks: number; albums: number; artists: number; favorites: number; duration: number; bytes: number;
  lossless: number; hires: number; unreadable: number;
}
export interface SourceInfo {
  codec: string; container: string; lossless: boolean; float: boolean; sampleRate: number; bits: number | null;
  channels: number; frames: number | null;
}
export interface OutputDesc {
  deviceId: string; deviceName: string; bluetooth: boolean; exclusive: boolean; sampleRate: number; validBits: number;
  containerBits: number; float: boolean; channels: number; mixerRate: number | null; bufferMs: number; fallback: string | null;
}
export interface SignalPath {
  source: SourceInfo; output: OutputDesc; verdict: 'bitPerfect' | 'lossyDirect' | 'altered'; reasons: string[];
}
export interface PlayerState {
  trackId: number | null; playing: boolean; position: number; duration: number; path: SignalPath | null; underruns: number;
}
export interface OutputConfig { deviceId: string | null; exclusive: boolean; bufferMs: number }
export interface Device { id: string; name: string; isDefault: boolean; bluetooth: boolean; bus: string }
export interface DeviceCaps {
  exclusiveAllowed: boolean; formats: { rate: number; bits: number[] }[];
  mixerRate: number; mixerBits: number; mixerChannels: number;
}
export type Repeat = 'off' | 'all' | 'one';
export interface QueueView {
  context: string; current: Track | null; manual: Track[]; upcoming: Track[]; upcomingTotal: number;
  shuffle: boolean; repeat: Repeat;
}
export interface View { sort: string; desc: boolean; quality: string; text: string }
export interface Home { recent: Album[]; added: Album[]; mostPlayed: Album[]; hires: Album[] }
export interface SearchResult { tracks: Track[]; albums: Album[]; artists: Artist[]; playlists: Playlist[] }
export interface DuplicateGroup { identical: boolean; tracks: Track[] }
export interface Integrity { checksumOk: boolean | null; decodeErrors: number; frames: number }
export interface Found { id: string; title: string; creator: string; date: string; image: string; hires: boolean }
export interface RemoteFile { name: string; title: string; track: number | null; seconds: number | null; bytes: number; md5: string }
export interface RemoteItem {
  id: string; title: string; creator: string; date: string; venue: string; description: string; license: string | null;
  image: string; page: string; restricted: string | null;
  formats: { name: string; lossless: boolean; bytes: number; files: RemoteFile[] }[];
}
export interface Download {
  id: number; item: string; title: string; creator: string; image: string; format: string; folder: string;
  inLibrary: boolean; bytes: number; total: number; filesDone: number; files: number;
  status: 'waiting' | 'active' | 'done' | 'failed' | 'cancelled'; error: string | null;
}
export interface Bootstrap {
  ui: Record<string, unknown> | null; player: PlayerState; volume: number; output: OutputConfig;
  shuffle: boolean; repeat: Repeat; roots: Root[]; scan: Scan; version: string;
}
export type PlaylistOp =
  | { op: 'create'; name: string; set?: string } | { op: 'rename'; id: number; name: string } | { op: 'delete'; id: number }
  | { op: 'add'; id: number; set: string } | { op: 'remove'; id: number; index: number }
  | { op: 'move'; id: number; from: number; to: number };
export type QueueOp =
  | { op: 'jumpManual' | 'jumpUpcoming' | 'removeManual' | 'removeUpcoming'; index: number }
  | { op: 'moveManual'; from: number; to: number } | { op: 'clearManual' };

export const plainView: View = { sort: '', desc: false, quality: 'all', text: '' };

export const api = {
  bootstrap: () => invoke<Bootstrap>('bootstrap'),
  saveUi: (value: unknown) => invoke<void>('save_ui', { value }),
  play: (set: string, o: { view?: View; index?: number; id?: number; shuffle?: boolean } = {}) =>
    invoke<void>('play', { set, view: o.view ?? plainView, index: o.index, id: o.id, shuffle: o.shuffle }),
  transport: (action: 'toggle' | 'play' | 'pause' | 'next' | 'previous') => invoke<void>('transport', { action }),
  seek: (seconds: number) => invoke<void>('seek', { seconds }),
  setVolume: (percent: number, save: boolean) => invoke<void>('set_volume', { percent, save }),
  setModes: (m: { shuffle?: boolean; repeat?: Repeat }) => invoke<void>('set_modes', m),
  queue: () => invoke<QueueView>('queue'),
  queueAdd: (set: string, next: boolean) => invoke<number>('queue_add', { set, next }),
  queueEdit: (op: QueueOp) => invoke<void>('queue_edit', { op }),
  devices: () => invoke<Device[]>('devices'),
  deviceCaps: (id: string | null) => invoke<DeviceCaps>('device_caps', { id }),
  setOutput: (config: OutputConfig) => invoke<PlayerState>('set_output', { config }),
  trackIds: (set: string, view: View = plainView) => invoke<number[]>('track_ids', { set, view }),
  tracks: (ids: number[]) => invoke<Track[]>('tracks', { ids }),
  albums: (sort: string, desc: boolean) => invoke<Album[]>('albums', { sort, desc }),
  album: (id: number) => invoke<Album | null>('album', { id }),
  artists: () => invoke<Artist[]>('artists'),
  artist: (id: number) => invoke<ArtistPage | null>('artist', { id }),
  home: () => invoke<Home>('home'),
  search: (text: string) => invoke<SearchResult>('search', { text }),
  stats: () => invoke<Stats>('stats'),
  problems: () => invoke<{ path: string; reason: string }[]>('problems'),
  duplicates: () => invoke<DuplicateGroup[]>('duplicates'),
  setFavorite: (ids: number[], on: boolean) => invoke<void>('set_favorite', { ids, on }),
  clearHistory: () => invoke<void>('clear_history'),
  playlists: () => invoke<Playlist[]>('playlists'),
  playlistEdit: (op: PlaylistOp) => invoke<number>('playlist_edit', { op }),
  roots: () => invoke<Root[]>('roots'),
  addRoot: (path: string) => invoke<number>('add_root', { path }),
  removeRoot: (id: number) => invoke<void>('remove_root', { id }),
  rescan: () => invoke<void>('rescan'),
  cancelScan: () => invoke<void>('cancel_scan'),
  reveal: (o: { track?: number; path?: string }) => invoke<void>('reveal', o),
  openLink: (url: string) => invoke<void>('open_link', { url }),
  verifyTrack: (id: number) => invoke<Integrity>('verify_track', { id }),
  discover: (section: string, text: string, hires: boolean, sort: string, page: number) =>
    invoke<{ total: number; items: Found[] }>('discover', { section, text, hires, sort, page }),
  discoverItem: (id: string) => invoke<RemoteItem>('discover_item', { id }),
  importFiles: (files: string[], root: number) => invoke<number>('import_files', { files, root }),
  downloadStart: (item: string, format: string, folder: string) =>
    invoke<number>('download_start', { item, format, folder }),
  downloadCancel: (id: number) => invoke<void>('download_cancel', { id }),
  downloads: () => invoke<Download[]>('downloads'),
  downloadsClear: () => invoke<void>('downloads_clear'),
};
