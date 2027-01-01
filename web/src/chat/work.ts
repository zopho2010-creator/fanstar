import type {NavigateFunction} from 'react-router-dom';
import {ArrowRightLeft} from 'lucide-react';
import {botOf, closedOf} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import type {Item} from '@/ui/popups';
import {openHandover} from './Handover';
import {goThere} from './topics';

/** What can be done with the work in one chat with a Bot of mine, a topic or not. Nothing before anything was said. */
export function workActions(chat: Chat, go: NavigateFunction): Item[] {
  const s = useStore.getState(), bot = s.bots[botOf(chat)?.id ?? ''];
  if (!bot || bot.deleted || !chat.last_seq || closedOf(s, chat)) return [];
  return [
    {icon: ArrowRightLeft, label: '转交给其他 Bot', on: () => openHandover({chat, fromBot: bot.id, onDone: to => { if (to && to !== chat.id) void goThere(to, go); }})},
  ];
}
