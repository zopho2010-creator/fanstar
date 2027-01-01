import {BookMarked, ChevronRight, X} from 'lucide-react';
import type {Memory} from '@/protocol';
import {useStore, type Chat} from '@/sync/store';
import {Pending} from '@/ui/Pending';
import {Card, Ic, Row} from '@/ui/parts';
import {openPopup, Popup} from '@/ui/popups';
import {placeName, useFresh} from './load';
import {forget, openMemory} from './Memory';

/** Only the owner of a Bot knows what it was given and what it saved. */
const useUses = (chat: Chat, run: string) => { const own = useStore(s => Boolean(s.bots[chat.runs[run]?.bot_id ?? ''])); return own ? chat.uses[run] : undefined; };
export const useSaved = (chat: Chat, run: string) => useUses(chat, run)?.saved ?? 0;

/** In the card about the work: how many memories the Bot was given for it, and how many it saved. */
export function Used({chat, run}: {chat: Chat; run: string}) {
  const uses = useUses(chat, run), row = (text: string, saved: boolean) => <button type="button" className="jobrow tap" onClick={() => openPopup(<Which run={run} saved={saved} />)}><BookMarked className="i dim" /><span className="cut flex-1">{text}</span><ChevronRight className="i dim" /></button>;
  return uses?.count || uses?.saved ? <div className="jobpart">{uses.count ? row(`引用了 ${uses.count} 条记忆`, false) : null}{uses.saved ? row(savedText(uses.saved), true) : null}</div> : null;
}
export const savedText = (n: number) => `保存了 ${n} 条记忆`;
/** Below an answer without such a card. */
export function Saved({chat, run}: {chat: Chat; run: string}) {
  const n = useSaved(chat, run);
  return n ? <button type="button" className="behind" onClick={() => openPopup(<Which run={run} saved />)}><BookMarked className="i" />{savedText(n)}<ChevronRight className="i" /></button> : null;
}
function Which({run, saved}: {run: string; saved: boolean}) {
  const s = useStore(), {data, error, reload} = useFresh<{items: Memory[]; saved?: Memory[]}>(`/runs/${run}/memories`), list = data && (saved ? data.saved ?? [] : data.items);
  return (
    <Popup title={saved ? '保存的记忆' : '引用的记忆'}><div className="min-h-24 pb-2">{list ? (
      <Card>{list.map(m => (m.deleted ? <Row s key={m.id} t={<span className="dim">该记忆已删除</span>} />
        : <Row s chev={!saved} key={m.id} t={m.text} label={m.text.slice(0, 60)} sub={[saved && m.scope === 'bot' ? '' : placeName(s, m), m.always ? '始终生效' : '', m.instead ? '替换了以前的一条' : '', m.changed ? '已更新' : ''].filter(Boolean).join('，')}
            onClick={() => openMemory(m.id)} right={saved ? <Ic icon={X} label="删除" onClick={() => void forget(m)} /> : undefined} />))}</Card>
    ) : <Pending of={{error, reload}} />}</div></Popup>
  );
}
