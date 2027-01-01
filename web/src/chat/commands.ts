import {useMemo} from 'react';
import {Cpu, FoldVertical, MessageSquarePlus, Sparkles, SquareSlash, type LucideIcon} from 'lucide-react';
import {active} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {notify} from '@/ui/popups';
import {useBotCommands} from './chips';
import {compact} from './compact';
import {pickModel} from './pickers';
import {openTopic} from './topics';

// What a `/` offers: a few things fan does itself, then what the program on the computer says it has.

/** `on`: done at once. Without it the name goes into the message. */
export interface Offer { name: string; group: string; about: string; icon: LucideIcon; also?: string[]; on?: () => void }

export function useCommands(chat: Chat, bot: string | undefined, wanted: boolean, go: (to: string) => void): Offer[] {
  const own = useStore(s => (bot ? s.bots[bot] : undefined)), busy = Object.values(chat.runs).some(r => r.bot_id === bot && active(r));
  const known = useBotCommands(chat, bot, wanted, true);
  return useMemo(() => {
    if (!own || !bot) return [];
    const ours: Offer[] = chat.kind === 'group' ? [] : [
      {name: '压缩', also: ['compact', 'yasuo'], group: '繁星', about: '压缩本话题的上下文', icon: FoldVertical, on: () => { if (busy) notify('正在处理，结束后再压缩'); else if (chat.slots[bot]?.fresh !== false) notify('上下文为空，无需压缩'); else void compact(chat, bot); }},
      {name: '模型', also: ['model', 'effort', 'moxing'], group: '繁星', about: '更换当前模型和强度', icon: Cpu, on: () => pickModel(chat.id, bot)},
      {name: '新话题', also: ['new', 'clear', 'xinhuati'], group: '繁星', about: '从空白开始', icon: MessageSquarePlus, on: () => void openTopic(chat, go)},
    ];
    const theirs = (known ?? []).map(c => ({name: c.name, group: c.skill ? 'Skill' : '电脑上的程序', about: c.about ?? '', icon: c.skill ? Sparkles : SquareSlash}));
    return [...ours, ...theirs.filter(c => c.group !== 'Skill'), ...theirs.filter(c => c.group === 'Skill')];
  }, [own, bot, chat, busy, known, go]);
}
/** Names that begin with it come first in each group. */
export function matching(offers: Offer[], find: string) {
  const what = find.toLowerCase(), names = (o: Offer) => [o.name, ...o.also ?? []].map(n => n.toLowerCase()), begins = (o: Offer) => names(o).some(n => n.startsWith(what));
  const all = offers.filter(o => names(o).some(n => n.includes(what)));
  return [...new Set(all.map(o => o.group))].flatMap(g => { const of = all.filter(o => o.group === g); return [...of.filter(begins), ...of.filter(o => !begins(o))]; });
}
/** Written out in full, one of fan's own is done and not sent. */
export const oursIn = (offers: Offer[], text: string) => { const name = /^\/(\S+)$/.exec(text.trim())?.[1].toLowerCase(); return name ? offers.find(o => o.on && (o.name === name || o.also?.includes(name))) : undefined; };
