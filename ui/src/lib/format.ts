import type { SignalPath, Track } from './api';

export const artUrl = (hash: string, size: 's' | 'm' | 'l') => `http://art.localhost/${hash}_${size}.jpg`;

export function clock(s: number): string {
  s = Math.max(0, Math.floor(s || 0));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = String(s % 60).padStart(2, '0');
  return h ? `${h}:${String(m).padStart(2, '0')}:${sec}` : `${m}:${sec}`;
}

export function span(s: number): string {
  const min = Math.round(s / 60);
  if (min < 60) return `${min} min`;
  const h = Math.floor(min / 60);
  if (h < 48) return min % 60 ? `${h} hr ${min % 60} min` : `${h} hr`;
  return `${Math.round(h / 24)} days`;
}

export const count = (n: number, one: string, many = one + 's') => `${n.toLocaleString()} ${n === 1 ? one : many}`;

export function bytes(n: number): string {
  if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`;
  if (n >= 1e6) return `${Math.round(n / 1e6)} MB`;
  return `${Math.max(1, Math.round(n / 1e3))} KB`;
}

/** 44100 → "44.1" */
export const khz = (rate: number) => String(+(rate / 1000).toFixed(4));

/** Short form for rows: "24/96", or "MP3 320". */
export function quality(t: Pick<Track, 'lossless' | 'bits' | 'sampleRate' | 'codec' | 'bitrate'>): string {
  if (t.lossless) return `${t.bits ?? 16}/${khz(t.sampleRate)}`;
  return t.bitrate ? `${t.codec} ${t.bitrate}` : t.codec;
}
export const isHires = (t: Pick<Track, 'lossless' | 'bits' | 'sampleRate'>) =>
  t.lossless && ((t.bits ?? 16) > 16 || t.sampleRate > 48000);

export function albumQuality(q: string | null): string {
  if (!q) return '';
  if (q === 'lossless') return 'Lossless';
  const [bits, rate] = q.split('/');
  return `${bits}-bit ${khz(+rate)} kHz`;
}

export function signalLabel(p: SignalPath): string {
  const s = p.source;
  return s.lossless ? `${s.float ? 'Float' : s.bits ?? '?'}/${khz(s.sampleRate)}` : `${s.codec} ${khz(s.sampleRate)}`;
}

export const channels = (n: number) => (n === 1 ? 'mono' : n === 2 ? 'stereo' : `${n} channels`);

/** A deep, quiet version of an artwork colour ("h,s,l") for page tints. */
export function tint(color: string | null | undefined, light = 20): string {
  if (!color) return `hsl(38 10% ${light * 0.7}%)`;
  const [h, s] = color.split(',').map(Number);
  return `hsl(${h} ${Math.min(s, 42)}% ${light}%)`;
}
