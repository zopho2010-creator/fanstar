import {useEffect, useMemo, type ReactNode} from 'react';
import {Sparkles, SquareSlash} from 'lucide-react';
import {create} from 'zustand';
import {api} from '@/api';
import {cn} from '@/lib/utils';
import type {Command} from '@/protocol';
import {nameOf} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {EVERYONE, type Callable} from './mentions';

// Names and commands in a text have a ground of their own, the same in every message and where one writes.

/** `me`: I am the one who is called. */
export function Chip({children, icon: Icon, me, onClick}: {children: ReactNode; icon?: typeof Sparkles; me?: boolean; onClick?: () => void}) {
  const inner = <>{Icon ? <Icon className="i" /> : null}{children}</>, look = cn('chip', me && 'me');
  return onClick ? <button type="button" className={look} onClick={onClick}>{inner}</button> : <span className={look}>{inner}</span>;
}
/** The slash is still there for whoever copies it. */
export const CommandChip = ({name, skill}: {name: string; skill?: boolean}) => <Chip icon={skill ? Sparkles : SquareSlash}><span className="sr-only">/</span>{name}</Chip>;

/** By what names those may be called: as I know them, and as all the others do. */
export function useCallable(chat: Chat, ids: string[]): Callable[] {
  const names = useStore(s => ids.flatMap(id => (id in EVERYONE ? [`${id}\t${EVERYONE[id as keyof typeof EVERYONE].name}`]
    : [...new Set([nameOf(s, id, chat), chat.members[id]?.nickname, s.people[id]?.name])].filter(Boolean).map(name => `${id}\t${name}`))).join('\n'));
  return useMemo(() => names.split('\n').filter(Boolean).map(line => { const [id, name] = line.split('\t'); return {id, name}; }), [names]);
}

/** What the programs of my Bots said they have. */
const useKnown = create<Record<string, Command[]>>(() => ({}));
const asked = new Set<string>();
/** `again`: asked once more each time it turns true; else only once. None for a Bot of somebody else, and as long as nothing came. */
export function useBotCommands(chat: Chat, bot: string | undefined, wanted: boolean, again = false): Command[] | undefined {
  const there = useStore(s => Boolean(bot && s.bots[bot]?.machine_id)), known = useKnown(s => (bot ? s[bot] : undefined));
  useEffect(() => {
    if (!bot || !there || !wanted || (!again && asked.has(bot))) return;
    asked.add(bot);
    api<{items: Command[]}>('GET', `/chats/${chat.id}/bots/${bot}/commands`).then(({items}) => useKnown.setState({[bot]: items}), () => asked.delete(bot));
  }, [chat.id, bot, there, wanted, again]);
  return there ? known : undefined;
}
