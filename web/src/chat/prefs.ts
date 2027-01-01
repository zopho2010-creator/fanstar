import {api} from '@/api';
import type {Pref} from '@/protocol';
import {setPref, useStore, type Chat} from '@/sync/store';
import {attempt} from '@/ui/popups';

/** Pinned, muted or read: shown at once, and taken back when it could not be saved. */
export async function setPrefs(chat: Chat, change: Partial<Pick<Pref, 'muted' | 'pinned' | 'read_seq'>>) {
  const now = useStore.getState().prefs[chat.id], old = Object.fromEntries(Object.keys(change).map(key => [key, now?.[key as keyof typeof change]]));
  setPref(chat.id, change);
  const ok = await attempt(api('PATCH', `/chats/${chat.id}`, change));
  if (!ok) setPref(chat.id, old);
  return ok;
}
