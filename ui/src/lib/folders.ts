import { open } from '@tauri-apps/plugin-dialog';
import { api } from './api';
import { store } from './store.svelte';

export async function pickFolder(title: string): Promise<string | null> {
  return (await open({ directory: true, title })) as string | null;
}
export async function addFolder() {
  const path = await pickFolder('Choose a folder with music');
  if (!path) return;
  await store.try(api.addRoot(path));
  store.roots = await api.roots();
}
export async function pickAudio(): Promise<string[]> {
  return ((await open({
    multiple: true, title: 'Choose downloaded music',
    filters: [{ name: 'Music and ZIP files', extensions: ['zip', 'flac', 'wav', 'aif', 'aiff', 'm4a', 'mp3', 'aac', 'ogg', 'opus'] }],
  })) as string[] | null) ?? [];
}
