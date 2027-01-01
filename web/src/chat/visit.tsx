import {api} from '@/api';
import {nameOf} from '@/sync/select';
import {useStore} from '@/sync/store';
import type {Person} from '@/protocol';
import {attempt, notify} from '@/ui/popups';
import {goThere} from './topics';

// The Bot that speaks for a friend while they are away: it only talks, and what it hears goes to them. The chat is in no list.

export interface Assistant { bot_id: string; name: string; shape: number; color: number }
export interface PersonCard { about: string; assistant?: Assistant | null }

export const visit = (bot: string, go: (to: string) => void) => attempt(api<{chat_id: string}>('POST', `/bots/${bot}/visit`, {}).then(r => goThere(r.chat_id, go)));
export async function visitOf(friend: Person['id'], go: (to: string) => void) {
  await attempt(api<PersonCard>('GET', `/contacts/user/${friend}`).then(async card => {
    if (card.assistant) await visit(card.assistant.bot_id, go); else notify(`${nameOf(useStore.getState(), friend)}未启用留言助手`);
  }));
}
