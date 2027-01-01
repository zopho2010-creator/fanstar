import {flushSync} from 'react-dom';
import type {ReactNode} from 'react';
import {botOf, closedOf, otherOf, publicName} from '@/sync/select';
import {setDraft, useStore, type Chat} from '@/sync/store';
import type {Hands} from './MessageRow';
import {openTopic} from './topics';
import {visitOf} from './visit';

// What a face beside a message leads to: a tap opens the profile, people and Bots alike.

export function Avatar({name, onClick, children}: {name: string; onClick: () => void; children: ReactNode}) {
  return <button type="button" tabIndex={-1} data-hold="who" className="tap flex-none self-start" aria-label={`查看${name}的资料`} onClick={onClick}>{children}</button>;
}

/** In a private chat that is what its head opens, in a group the page of the member. */
export function openProfile(chatId: string, id: string, hands: Hands | undefined, go: (to: string) => void) {
  const chat = useStore.getState().chats[chatId];
  if (chat?.kind === 'group') go(chat.bots[id] ? `/chat/${chatId}/bot/${id}` : `/person/${id}`); else hands?.info();
}

/**
 * Held down, a face does one thing at once: in a group it calls them, beside a Bot of mine it begins a new topic,
 * and beside a friend it leads to the assistant that takes messages for them. */
export function holdFace(chat: Chat, id: string, hands: Hands, go: (to: string) => void) {
  if (chat.kind === 'group') mentionIn(chat.id, id, hands);
  else {
    const s = useStore.getState();
    if (chat.guest_until || closedOf(s, chat)) return;
    if (botOf(chat)) void openTopic(chat, go); else if (id !== s.me?.id) void visitOf(otherOf(chat, s.me?.id), go);
  }
}

function canMention(s: ReturnType<typeof useStore.getState>, chat: Chat, id: string) {
  return chat.kind === 'group' && id !== s.me?.id && !closedOf(s, chat) && Boolean(chat.members[id]) && !chat.members[id].left;
}
function mentionIn(chatId: string, id: string, hands: Hands) {
  const s = useStore.getState(), chat = s.chats[chatId];
  if (!chat || !canMention(s, chat, id)) return;
  const name = publicName(s, id, chat), draft = s.drafts[chatId], text = draft?.text ?? '';
  const already = new RegExp(`(?:^|\\s)@${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}(?=$|\\s)`).test(text);
  if (!already) flushSync(() => setDraft(chatId, {text: `${text}${text && !/\s$/.test(text) ? ' ' : ''}@${name} `, quote: draft?.quote}));
  hands.focus();
}
