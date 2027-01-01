import {useRef, useState} from 'react';
import {MessageSquarePlus} from 'lucide-react';
import {api, randomId} from '@/api';
import type {Message} from '@/protocol';
import {botOf, chatName, inside, lastAt, mainOf, partsText, rowName, topicName, topicsOf, unmarked, useChatList} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {ChatFace} from '@/ui/Face';
import {Btn, Row, Search, Tick} from '@/ui/parts';
import {ask, attempt, openPopup, Popup, useBusy, useClose} from '@/ui/popups';
import {Fold, MOST} from './topics';

export const forwardMessages = (chat: Chat, messages: Message[], done?: () => void) => {
  const what = messages.length > 1 ? `${messages.length} 条消息，合并为聊天记录` : unmarked(partsText(useStore.getState(), messages[0].parts, chat));
  openPopup(<ChatPicker title="转发给" what={what} send={to => api('POST', '/messages/forward', {...to, messages: messages.map(m => m.id)})} done="已转发" after={done} />);
};

/** One of those that were passed on together. */
export const forwardItem = (message: string, item: number, what: string) =>
  openPopup(<ChatPicker title="转发给" what={what} send={to => api('POST', '/messages/forward', {...to, messages: [message], item})} done="已转发" />);

/** Where it goes: a chat, or a topic of the Bot of that chat which is begun for it. */
interface Goal { chat: string; fresh?: boolean }
const same = (a: Goal, b: Goal) => a.chat === b.chat && Boolean(a.fresh) === Boolean(b.fresh);

/** `note` goes behind it, at once: a Bot reads both before it begins. */
export interface To { client_id: string; chats: string[]; note: string }
/** Something goes to other chats, with a word of my own. It looks like the list of chats: one row for each Bot, which means a new topic; its topics unfold. */
export function ChatPicker({title, what, send: hand, done, after}: {title: string; what: string; send: (to: To) => Promise<unknown>; done: string; after?: () => void}) {
  const s = useStore(), list = useChatList(), close = useClose(), [busy, run] = useBusy(), [id] = useState(() => randomId()), begun = useRef<Record<string, string>>({});
  const [many, setMany] = useState(false), [picked, setPicked] = useState<Goal[]>([]), [find, setFind] = useState(''), [note, setNote] = useState(''), [unfolded, setUnfolded] = useState<string[]>([]);
  const topics = (home: Chat) => { const all = botOf(home) ? [mainOf(s, home), ...topicsOf(s, home.id)] : []; return all.some(t => lastAt(t)) || all.length > 1 ? all : []; };
  const wanted = find.trim().toLocaleLowerCase(), fits = (name: string) => name.toLocaleLowerCase().includes(wanted);
  const rows = list.map(home => { const all = topics(home), found = wanted ? all.filter(t => fits(topicName(t))) : []; return {home, all, found}; }).filter(r => !wanted || r.found.length || fits(rowName(s, r.home)));
  // The same number again after a lost answer: nothing arrives twice. A topic nobody wrote in is given out again as well.
  const give = (goals: Goal[], word: string) => run(async () => {
    const ok = await attempt((async () => {
      const chats: string[] = [];
      for (const {chat, fresh} of goals) chats.push(fresh ? begun.current[chat] ??= (await api<{id: string}>('POST', `/chats/${chat}/topics`, {})).id : chat);
      await hand({client_id: id, chats, note: word.trim()});
    })(), done);
    if (ok) { close(); after?.(); }
  });
  const choose = (home: Chat, goal: Goal) => {
    if (many) { setPicked(picked.some(p => same(p, goal)) ? picked.filter(p => !same(p, goal)) : [...picked, goal]); return; }
    const said = {word: ''}, to = s.chats[goal.chat];
    void ask({title: '发送给', yes: '发送', danger: false, body: <Preview home={home} topic={goal.fresh ? '新话题' : botOf(home) ? topicName(to) : undefined} what={what} onWord={word => { said.word = word; }} />}).then(yes => { if (yes) void give([goal], said.word); });
  };
  return (
    <Popup title={title} action={many ? <Btn kind="main" disabled={!picked.length || busy} onClick={() => void give(picked, note)}>{picked.length ? `发送 ${picked.length}` : '发送'}</Btn> : <Btn kind="text" onClick={() => setMany(true)}>多选</Btn>}>
      <div className="pb-2"><Search value={find} onChange={setFind} /></div>
      <div className="scrolls -mx-1 h-[56dvh] px-1">
        {rows.map(({home, all, found}) => {
          // A Bot nobody has talked to yet needs no topic for it.
          const bot = botOf(home), first: Goal = {chat: home.id, ...(bot && all.length ? {fresh: true} : {})}, open = unfolded.includes(home.id) || found.length > 0;
          const mine = picked.filter(p => p.chat === home.id || all.some(t => t.id === p.chat)), turn = () => setUnfolded(open ? unfolded.filter(x => x !== home.id) : [...unfolded, home.id]);
          const sub = !bot ? home.kind === 'group' ? `${inside(home).length} 个成员` : undefined : mine.length ? mine.map(p => (p.fresh || p.chat === home.id && !all.length ? '新话题' : topicName(s.chats[p.chat]))).join('、') : '新话题';
          return (
            <div key={home.id}>
              <Row lead={<>{many ? <Tick on={mine.length > 0} /> : null}<ChatFace chat={home} /></>} t={rowName(s, home)} sub={sub} right={all.length && !found.length ? <Fold folded={!open} turn={turn} /> : undefined}
                onClick={() => (many && mine.length ? setPicked(picked.filter(p => !mine.includes(p))) : choose(home, first))} />
              {open && all.length ? <Kids topics={found.length ? found : all} fresh={!found.length} picked={many ? mine : undefined} onPick={goal => choose(home, goal.fresh ? first : goal)} home={home} /> : null}
            </div>
          );
        })}
      </div>
      {many ? <Word value={note} onChange={setNote} /> : null}
    </Popup>
  );
}
function Kids({home, topics, fresh, picked, onPick}: {home: Chat; topics: Chat[]; fresh: boolean; picked?: Goal[]; onPick: (goal: Goal) => void}) {
  const [all, setAll] = useState(false), s = useStore(), tick = (goal: Goal) => (picked ? <Tick on={picked.some(p => same(p, goal))} /> : null), begin: Goal = {chat: home.id, fresh: true};
  return (
    <div className="kids">
      {fresh ? <Row lead={tick(begin) ?? <MessageSquarePlus className="i dim" />} t="新话题" onClick={() => onPick(begin)} /> : null}
      {(all ? topics : topics.slice(0, MOST)).map(t => <Row key={t.id} lead={tick({chat: t.id})} t={chatName(s, t)} onClick={() => onPick({chat: t.id})} />)}
      {topics.length > MOST && !all ? <Row t={<span className="dim">全部话题</span>} label="全部话题" right={<span className="dim small">{topics.length}</span>} onClick={() => setAll(true)} /> : null}
    </div>
  );
}
function Preview({home, topic, what, onWord}: {home: Chat; topic?: string; what: string; onWord: (word: string) => void}) {
  const name = useStore(s => rowName(s, home)), [word, setWord] = useState('');
  return (
    <div className="text-ink">
      <Row s lead={<ChatFace chat={home} size={40} />} t={name} sub={topic} className="px-0!" />
      <div className="box mt-1.5 line-clamp-3 px-3 py-2 text-[14px] text-ink2">{what}</div>
      <Word value={word} onChange={text => { setWord(text); onWord(text); }} />
    </div>
  );
}
const Word = ({value, onChange}: {value: string; onChange: (word: string) => void}) => <textarea className="field mt-2.5" rows={1} placeholder="添加留言" aria-label="添加留言" value={value} onChange={e => onChange(e.target.value)} />;
