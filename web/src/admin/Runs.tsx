import {useEffect, useState} from 'react';
import {useSearchParams} from 'react-router-dom';
import {ChevronDown, X} from 'lucide-react';
import {api} from '@/api';
import {lasting} from '@/chat/steps';
import {moment} from '@/lib/time';
import {whyOf} from '@/sync/select';
import {Pending} from '@/ui/Pending';
import {Btn, Ic} from '@/ui/parts';
import {attempt, Menu} from '@/ui/popups';
import type {RunRow} from './Overview';
import {Box, Head, Table} from './parts';
import {RunView} from './RunView';
import {useUsers} from './Users';
import {nameIn, STATES, type Named} from './who';

const SHOWN = [['', '全部'], ['active', '进行中'], ['failed', '失败']] as const;
interface Rows extends Named { items: RunRow[]; more: boolean }

export function Runs() {
  const [query, setQuery] = useSearchParams(), state = query.get('state') ?? '', user = query.get('user'), id = query.get('id'), users = useUsers().data?.items ?? [];
  const set = (name: string, value: string | null) => setQuery(old => { if (value) old.set(name, value); else old.delete(name); return old; }, {replace: name !== 'id'});
  const {rows, next, error, reload} = useRows(state, user);
  return (
    <>
      <Head title="运行">
        <Menu align="start" trigger={<Btn size="sm">{SHOWN.find(s => s[0] === state)?.[1] ?? '全部'}<ChevronDown className="i" /></Btn>} items={() => SHOWN.map(([value, label]) => ({label, chosen: value === state, on: () => set('state', value)}))} />
        <UserChoice users={users} value={user} all choose={value => set('user', value)} />
      </Head>
      <div className={id ? 'grid items-start gap-3 xl:grid-cols-[1.4fr_1fr]' : ''}>
        <div className={id ? 'hidden min-w-0 xl:block' : 'min-w-0'}>
          {rows ? <Table rows={rows.items} on={id} open={r => set('id', r.id)} none="暂无" columns={[
            {name: '时间', cell: r => moment(r.created_at)}, {name: 'Bot', cell: r => nameIn(rows, r.bot_id)}, {name: '发起人', cell: r => nameIn(rows, r.requested_by)},
            {name: '状态', cell: r => <span className={r.state === 'failed' || r.state === 'unknown' ? 'bad' : ''}>{r.state === 'failed' ? whyOf(r.reason) : STATES[r.state]}</span>}, {name: '用时', end: true, cell: r => (r.ended_at ? lasting(r.ended_at - r.created_at) : '')},
          ]} /> : <Pending of={{error, reload}} />}
          {rows?.more ? <div className="pt-3 text-center"><Btn onClick={next}>更多</Btn></div> : null}
        </div>
        {id ? <Box><div className="flex items-center"><h2 className="flex-1 text-[15px] font-semibold">运行过程</h2><Ic icon={X} label="关闭" onClick={() => set('id', null)} /></div><RunView key={id} id={id} link /></Box> : null}
      </div>
    </>
  );
}
export function UserChoice({users, value, all, choose}: {users: Array<{id: string; name: string}>; value: string | null; all?: boolean; choose: (id: string | null) => void}) {
  return <Menu align="start" trigger={<Btn size="sm">{users.find(u => u.id === value)?.name ?? (all ? '全部用户' : '选择用户')}<ChevronDown className="i" /></Btn>} items={() => [...(all ? [{label: '全部用户', chosen: !value, on: () => choose(null)}] : []), ...users.map(u => ({label: u.name, chosen: u.id === value, on: () => choose(u.id)}))]} />;
}
function useRows(state: string, user: string | null) {
  const [got, setGot] = useState<{key: string; rows: Rows | null; error?: Error}>({key: '', rows: null}), key = `${state} ${user ?? ''}`, [again, setAgain] = useState(0);
  const ask = (before: string) => api<Rows>('GET', `/admin/runs?${new URLSearchParams({state, before, ...(user ? {user} : {})})}`);
  useEffect(() => { let on = true; ask('').then(rows => { if (on) setGot({key, rows}); }, (e: Error) => { if (on) setGot({key, rows: null, error: e}); }); return () => { on = false; }; }, [key, again]);   // eslint-disable-line react-hooks/exhaustive-deps
  const rows = got.key === key ? got.rows : null;
  const next = () => { const last = rows?.items.at(-1)?.id; if (last) void attempt(ask(last).then(more => setGot(old => (old.key === key && old.rows ? {key, rows: {items: [...old.rows.items, ...more.items], more: more.more, people: [...old.rows.people, ...more.people], bots: [...old.rows.bots, ...more.bots]}} : old)))); };
  return {rows, next, error: got.key === key ? got.error : undefined, reload: () => { setGot({key: '', rows: null}); setAgain(n => n + 1); }};
}
