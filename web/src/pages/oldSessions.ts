import {api} from '@/api';
import {moment} from '@/lib/time';
import {directWith} from '@/sync/select';
import {useStore} from '@/sync/store';

// Conversations a program on a computer had before it was connected.

export interface OldSession { id: string; title: string | null; directory: string; updated_at: string | null; refused: string | null; /** Of the maker's desktop app: it can be read, and is gone on with in a new conversation. */ foreign?: boolean }

const at = (machine: string, harness: string) => `/machines/${machine}/harnesses/${encodeURIComponent(harness)}/sessions`;
export const sessionsPath = (machine: string, harness: string, account: string) => `${at(machine, harness)}${account ? `?${new URLSearchParams({account})}` : ''}`;
export const saidPath = (machine: string, harness: string, account: string, {id, directory, foreign}: OldSession) => `${at(machine, harness)}/said?${new URLSearchParams({id, directory, ...(account ? {account} : {}), ...(foreign ? {foreign: 'true'} : {})})}`;

export const dateOf = (value: string | null | undefined) => {
  if (!value) return '';
  const time = Date.parse(value);
  return Number.isNaN(time) ? value : moment(time);
};

/** It becomes a topic of that Bot. Gives the topic's chat. */
export async function importSession(bot: string, harness: string, account: string, {id, directory, title, foreign}: OldSession): Promise<string> {
  const chat = directWith(useStore.getState(), bot)?.id ?? (await api<{id: string}>('POST', '/chats', {bot_id: bot})).id;
  const made = await api<{chat_id: string}>('POST', `/chats/${encodeURIComponent(chat)}/bots/${encodeURIComponent(bot)}/sessions/import`, {harness, account: account || null, id, directory, title: title || '', foreign: Boolean(foreign), topic: true});
  return made.chat_id;
}
