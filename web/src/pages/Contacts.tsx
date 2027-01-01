import {useMemo, useState, type ReactNode} from 'react';
import {useLocation, useNavigate} from 'react-router-dom';
import {Archive, Bot, MessagesSquare, Plus, UserPlus} from 'lucide-react';
import {useKeepScroll} from '@/lib/keepScroll';
import {inside, nameOf, pendingRequests, placeOf, useFriends, useMyBots} from '@/sync/select';
import {useStore} from '@/sync/store';
import {Face, PersonFace} from '@/ui/Face';
import {Badge, Empty, Ic, Row, Search, Sec, Sq} from '@/ui/parts';
import {Menu} from '@/ui/popups';
import {newBot} from './BotForm';
import {newGroup} from './NewGroup';

const FOLDED = 'fan-folded';
const folded = (): string[] => { try { return JSON.parse(localStorage.getItem(FOLDED) ?? '[]'); } catch { return []; } };

export function Contacts() {
  const s = useStore(), go = useNavigate(), {pathname} = useLocation(), box = useKeepScroll('contacts'), [find, setFind] = useState(''), [shut, setShut] = useState(folded);
  const friends = useFriends(), bots = useMyBots(), archived = useMyBots(true), requests = pendingRequests(s), groups = Object.values(s.chats).filter(c => c.kind === 'group' && inside(c).some(m => m.id === s.me?.id)).length;
  const wanted = find.trim().toLocaleLowerCase(), fits = (x: {name: string; duty?: string; username?: string}) => [x.name, x.duty, x.username].some(t => t?.toLocaleLowerCase().includes(wanted));
  // One group for each computer, and one for those without; those come first.
  const places = useMemo(() => {
    return [...new Set(bots.map(b => b.machine_id))].map(id => ({id, name: id ? placeOf(s, id)?.name ?? '电脑' : '', list: bots.filter(b => b.machine_id === id)})).sort((a, b) => a.name.localeCompare(b.name, 'zh-CN'));
  }, [bots, s.machines, s.shared]);
  const toggle = (key: string) => { const next = shut.includes(key) ? shut.filter(k => k !== key) : [...shut, key]; localStorage.setItem(FOLDED, JSON.stringify(next)); setShut(next); };
  const part = (key: string, name: string, rows: ReactNode[]) => (rows.length ? <div key={key}><Sec n={rows.length} open={Boolean(wanted) || !shut.includes(key)} onToggle={() => toggle(key)}>{name}</Sec>{wanted || !shut.includes(key) ? rows : null}</div> : null);
  const bot = (b: {id: string; name: string; duty: string}) => <Row key={b.id} to={`/bot/${b.id}`} on={pathname === `/bot/${b.id}`} lead={<Face id={b.id} size={40} />} t={nameOf(s, b.id)} sub={b.duty} />;
  const parts = [
    ...places.map(p => part(p.id ?? 'talk', p.name && places.length > 1 ? `我的 Bot，${p.name}` : '我的 Bot', p.list.filter(fits).map(b => bot(b)))),
    part('friends', '好友', friends.filter(fits).map(f => <Row key={f.id} to={`/person/${f.id}`} on={pathname === `/person/${f.id}`} lead={<PersonFace name={f.name} avatar={f.avatar} size={40} />} t={f.name} />)),
    wanted ? part('archived', '已归档的 Bot', archived.filter(fits).map(b => bot(b))) : null,
  ];
  return (
    <>
      <header className="top"><h1 className="big">通讯录</h1><Menu trigger={<Ic icon={Plus} label="添加" />} items={() => [{icon: UserPlus, label: '添加好友', on: () => go('/contacts/add')}, {icon: Bot, label: '新建 Bot', on: () => newBot(go)}, {icon: MessagesSquare, label: '创建群聊', on: () => newGroup(go)}]} /></header>
      <div className="list scrolls" ref={box}>
        <div className="px-1 pt-0.5 pb-2"><Search value={find} onChange={setFind} placeholder="搜索人和 Bot" /></div>
        {wanted ? null : (
          <><Row s chev on={pathname === '/contacts/new'} to="/contacts/new" lead={<Sq icon={UserPlus} />} t="好友申请" right={<Badge n={requests} />} />
            <Row s chev on={pathname === '/contacts/groups'} to="/contacts/groups" lead={<Sq icon={MessagesSquare} />} t="群聊" right={groups ? String(groups) : ''} />
            {archived.length ? <Row s chev on={pathname === '/contacts/archived'} to="/contacts/archived" lead={<Sq icon={Archive} />} t="已归档的 Bot" right={String(archived.length)} /> : null}</>
        )}
        {parts}
        {parts.some(Boolean) ? null : <Empty>{wanted ? '无搜索结果' : '暂无好友和 Bot'}</Empty>}
      </div>
    </>
  );
}
