import {useEffect, useMemo, useState} from 'react';
import type {NavigateFunction} from 'react-router-dom';
import {api} from '@/api';
import type {FriendBot} from '@/protocol';
import {inside, placeOf, useFriends, useMyBots} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {BotFace, Face} from '@/ui/Face';
import {Btn, Empty, Row, Search, Sec, Tick} from '@/ui/parts';
import {attempt, notify, openPopup, Popup, useBusy, useClose} from '@/ui/popups';

interface Guest { id: string; kind: 'user' | 'bot'; name: string; sub: string; look?: FriendBot }
/** Friends and Bots in one list: a group is made of both. A Bot of a friend only when it may, and its owner comes along or is there. */
function useGuests(picked: string[], chat?: Chat): Guest[] {
  const friends = useFriends(), bots = useMyBots(), machines = useStore(s => s.machines), lent = useStore(s => s.shared), me = useStore(s => s.me?.id), boss = !chat || chat.owner_id === me;
  const owners = boss ? friends.filter(f => picked.includes(f.id) || (chat && inside(chat).some(m => m.id === f.id))) : [], theirs = useTheirs(owners.map(f => f.id).join(' '));
  return useMemo(() => {
    const there = new Set(chat ? inside(chat).map(m => m.id) : []);
    return [...bots.map((b): Guest => ({id: b.id, kind: 'bot', name: b.name, sub: b.duty || placeOf({machines, shared: lent}, b.machine_id)?.name || '我的 Bot'})),
      ...(boss ? friends.map((f): Guest => ({id: f.id, kind: 'user', name: f.name, sub: '好友'})) : []), ...owners.flatMap(f => (theirs[f.id] ?? []).map((b): Guest => ({id: b.id, kind: 'bot', name: b.name, sub: `${f.name}的 Bot`, look: b})))].filter(g => !there.has(g.id));
  }, [chat, friends, bots, machines, lent, boss, theirs, owners.length]);   // eslint-disable-line react-hooks/exhaustive-deps
}
/** The Bots these friends let others bring into a group. */
function useTheirs(owners: string) {
  const [known, setKnown] = useState<Record<string, FriendBot[]>>({});
  useEffect(() => {
    for (const id of owners.split(' ').filter(o => o && !known[o])) void api<{bots: FriendBot[]}>('GET', `/friends/${id}/bots`).then(r => setKnown(old => ({...old, [id]: r.bots.filter(b => b.joinable)})), (e: Error) => notify(e.message, {tone: 'danger'}));
  }, [owners]);   // eslint-disable-line react-hooks/exhaustive-deps
  return known;
}
const Look = ({of: g, size}: {of: Guest; size: number}) => (g.look ? <BotFace shape={g.look.shape} color={g.look.color} size={size} still /> : <Face id={g.id} size={size} still />);
function Pick({guests, picked, change}: {guests: Guest[]; picked: string[]; change: (picked: string[]) => void}) {
  const [find, setFind] = useState(''), wanted = find.trim().toLocaleLowerCase(), shown = guests.filter(g => g.name.toLocaleLowerCase().includes(wanted));
  const list = (kind: Guest['kind']) => shown.filter(g => g.kind === kind).map(g => <Row key={g.id} lead={<><Tick on={picked.includes(g.id)} /><Look of={g} size={40} /></>} t={g.name} sub={g.sub} onClick={() => change(picked.includes(g.id) ? picked.filter(p => p !== g.id) : [...picked, g.id])} />);
  const people = list('user'), bots = list('bot');
  return (
    <>
      {picked.length ? <div className="flex gap-3.5 overflow-x-auto overflow-y-hidden px-2.5 pt-1 pb-3.5">{picked.map(id => { const g = guests.find(x => x.id === id); return g ? <button type="button" key={id} aria-label={`移除${g.name}`} className="flex w-13 flex-none flex-col items-center gap-1 text-[12px]" onClick={() => change(picked.filter(p => p !== id))}><Look of={g} size={48} /><span className="cut max-w-full">{g.name}</span></button> : null; })}</div> : null}
      <Search value={find} onChange={setFind} placeholder="搜索好友和 Bot" />
      <div className="min-h-[34dvh]">{people.length ? <Sec n={people.length}>好友</Sec> : null}{people}{bots.length ? <Sec n={bots.length}>Bot</Sec> : null}{bots}{shown.length ? null : <Empty>{wanted ? '无搜索结果' : '暂无可添加的联系人'}</Empty>}</div>
    </>
  );
}
const split = (guests: Guest[], picked: string[]) => ({users: guests.filter(g => g.kind === 'user' && picked.includes(g.id)).map(g => g.id), bots: picked.filter(id => guests.some(g => g.id === id && g.kind === 'bot'))});

interface Made { title: string; users: string[]; bots: string[] }
export const newGroup = (go: NavigateFunction) => { openPopup(<New send={async what => { let id = ''; const ok = await attempt(api<{id: string}>('POST', '/groups', what).then(r => { id = r.id; })); if (ok) go(`/chat/${id}`); return ok; }} />); };
/** One that was proposed, to be changed first. */
export const editGroup = (init: {title: string; picked: string[]; send: (what: Made) => Promise<boolean>}) => { openPopup(<New {...init} />); };
function New({title: called = '', picked: first = [], send}: {title?: string; picked?: string[]; send: (what: Made) => Promise<boolean>}) {
  const [picked, setPicked] = useState(first), guests = useGuests(picked), [title, setTitle] = useState(called), close = useClose(), [busy, run] = useBusy(), me = useStore(s => s.me?.name ?? '');
  const valid = picked.filter(id => guests.some(g => g.id === id));
  const named = title.trim() || (valid.length ? [me, ...valid.map(id => guests.find(g => g.id === id)?.name ?? '').filter(Boolean)].join('、').slice(0, 40) : '');
  const make = () => void run(async () => { if (await send({title: named, ...split(guests, valid)})) close(); });
  return (
    <Popup title="创建群聊" action={<Btn kind="main" disabled={!valid.length || busy} onClick={make}>创建</Btn>}>
      <input className="field mb-2.5" value={title} onChange={e => setTitle(e.target.value)} maxLength={40} placeholder={named || '群名称'} aria-label="群名称" /><Pick guests={guests} picked={valid} change={setPicked} />
    </Popup>
  );
}
export const addMembers = (chat: string) => { openPopup(<Add id={chat} />); };
function Add({id}: {id: string}) {
  const chat = useStore(s => s.chats[id]), [picked, setPicked] = useState<string[]>([]), guests = useGuests(picked, chat), close = useClose(), [busy, run] = useBusy();
  const valid = picked.filter(x => guests.some(g => g.id === x));
  const add = () => void run(async () => { if (await attempt(api('POST', `/groups/${id}/members`, split(guests, valid)))) close(); });
  return <Popup title="添加成员" action={<Btn kind="main" disabled={!valid.length || busy} onClick={add}>添加</Btn>}><Pick guests={guests} picked={valid} change={setPicked} /></Popup>;
}
