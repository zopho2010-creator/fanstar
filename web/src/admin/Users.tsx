import {useEffect, useRef, useState} from 'react';
import {useNavigate, useParams} from 'react-router-dom';
import {Plus} from 'lucide-react';
import {api} from '@/api';
import {useLoad} from '@/lib/load';
import {fileSize, when} from '@/lib/time';
import {useStore} from '@/sync/store';
import {editText} from '@/ui/edit';
import {PersonFace} from '@/ui/Face';
import {Pending} from '@/ui/Pending';
import {Btn, Card, Ic, Row, Search, Toggle} from '@/ui/parts';
import {ask, attempt, openPopup, Popup, useBusy, useClose} from '@/ui/popups';
import {Box, Fact, Head, Table} from './parts';

interface User {
  id: string; username: string; name: string; role: 'admin' | 'user'; avatar: string | null; enabled: boolean; created_at: number;
  online: boolean; seen_at: number | null; logins: number; invited_by: string | null; bots: number; machines: number; chats: number; messages: number; runs: number; files: number; database: number;
}
export const useUsers = () => useLoad<{items: User[]; invites_open: boolean}>('/admin/users');
const count = (n: number) => n.toLocaleString('zh-CN'), size = (n: number) => (n ? fileSize(n) : '0');

export function Users() {
  const {id} = useParams(), go = useNavigate(), {data, error, reload} = useUsers(), [find, setFind] = useState(''), wanted = find.trim().toLocaleLowerCase(), user = data?.items.find(u => u.id === id);
  return (
    <>
      <Head title="用户">
        <div className="ml-auto w-[200px]"><Search value={find} onChange={setFind} placeholder="搜索用户" /></div>
        <Ic icon={Plus} label="新建用户" onClick={() => openPopup(<New done={() => void reload()} />)} />
      </Head>
      <Pending of={{data, error, reload}} />
      {data ? <Table rows={data.items.filter(u => (u.name + u.username).toLocaleLowerCase().includes(wanted))} on={id} open={u => go(`/admin/users/${u.id}`, {replace: Boolean(id)})} none="无搜索结果" columns={[
        {name: '用户', cell: u => <span className="flex items-center gap-2.5"><PersonFace name={u.name} avatar={u.avatar} size={26} />{u.name}{!u.enabled ? <span className="bad text-[13px]">已停用</span> : u.role === 'admin' ? <span className="dim text-[13px]">管理员</span> : null}</span>},
        {name: '最近在线', cell: u => (u.online ? '在线' : u.seen_at ? when(u.seen_at) : '从未')}, {name: 'Bot', end: true, cell: u => count(u.bots)}, {name: '聊天', end: true, cell: u => count(u.chats)}, {name: '消息', end: true, cell: u => count(u.messages)},
        {name: '运行', end: true, cell: u => count(u.runs)}, {name: '文件', end: true, cell: u => size(u.files)}, {name: '数据库', end: true, cell: u => size(u.database)},
      ]} /> : null}
      {user ? <One key={user.id} user={user} reload={reload} /> : null}
    </>
  );
}
function New({done}: {done: () => void}) {
  const [name, setName] = useState(''), [username, setUsername] = useState(''), [password, setPassword] = useState(''), close = useClose(), [busy, run] = useBusy(), ready = name.trim() && username.trim() && password.length >= 6;
  const make = () => { if (ready) void run(async () => { if (await attempt(api('POST', '/users', {username: username.trim(), display_name: name.trim(), password, role: 'user'}), '已创建')) { close(); done(); } }); };
  return (
    <Popup title="新建用户" action={<Btn kind="main" disabled={!ready || busy} onClick={make}>创建</Btn>}>
      <form className="flex flex-col gap-2.5 pb-2" onSubmit={e => { e.preventDefault(); make(); }}>
        <input className="field" value={name} onChange={e => setName(e.target.value)} placeholder="昵称" aria-label="昵称" maxLength={40} autoFocus />
        <input className="field" value={username} onChange={e => setUsername(e.target.value)} placeholder="账户名，用于登录" aria-label="账户名" autoComplete="off" autoCapitalize="none" spellCheck={false} />
        <input className="field" type="password" value={password} onChange={e => setPassword(e.target.value)} placeholder="密码，至少 6 位" aria-label="密码" autoComplete="new-password" /><button type="submit" hidden />
      </form>
    </Popup>
  );
}
function One({user, reload}: {user: User; reload: () => Promise<void>}) {
  const go = useNavigate(), self = useStore(s => s.me?.id) === user.id, path = `/users/${user.id}`, box = useRef<HTMLDivElement>(null);
  // Newer browsers answer with a promise, which is not a way to undo it.
  useEffect(() => { box.current?.scrollIntoView({block: 'nearest'}); }, []);
  const change = (what: object, done?: string) => attempt(api('PATCH', path, what), done).then(async ok => { await reload(); return ok; }), day = new Date(user.created_at).toLocaleDateString('zh-CN');
  const stop = () => void (user.enabled ? ask({title: `停用 ${user.name}？`, body: '将立即退出登录，并断开该用户的电脑。', yes: '停用'}) : Promise.resolve(true)).then(yes => { if (yes) void change({enabled: !user.enabled}); });
  const remove = () => void ask({title: `删除 ${user.name}？`, body: '删除后不能恢复。该用户在群聊中的消息会保留。', yes: '删除'}).then(async yes => { if (yes && await attempt(api('DELETE', path), '已删除')) { go('/admin/users', {replace: true}); await reload(); } });
  return (
    <div ref={box} className="grid items-start gap-3 min-[900px]:grid-cols-2">
      <Box title={user.name}>
        <Fact name="账户名">{user.username}</Fact><Fact name="注册">{day}{user.invited_by ? `，${user.invited_by}邀请` : ''}</Fact><Fact name="登录设备">{user.logins} 个</Fact><Fact name="电脑">{user.machines} 台</Fact>
      </Box>
      <Box title="操作">
        <div className="flex flex-wrap gap-2 pb-2">
          <Btn onClick={() => go(`/admin/chats?user=${user.id}`)}>查看聊天</Btn><Btn onClick={() => go(`/admin/runs?user=${user.id}`)}>查看运行</Btn>
          {self ? null : <><Btn onClick={() => editText({title: '重设密码', value: '', type: 'password', hint: '新密码，至少 6 位', max: 200, save: async password => { await api('PATCH', path, {password}); }})}>重设密码</Btn><Btn onClick={stop}>{user.enabled ? '停用账户' : '启用账户'}</Btn><Btn kind="no" onClick={remove}>删除账户</Btn></>}
        </div>
        <Card>
          <Row s t="管理员" right={<Toggle on={user.role === 'admin'} disabled={self} label="管理员" onChange={on => change({role: on ? 'admin' : 'user'})} />} />
        </Card>
      </Box>
    </div>
  );
}
