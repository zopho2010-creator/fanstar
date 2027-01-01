import {useState} from 'react';
import {useNavigate} from 'react-router-dom';
import {Link as LinkIcon} from 'lucide-react';
import {api} from '@/api';
import {useLoad} from '@/lib/load';
import {when} from '@/lib/time';
import type {Person} from '@/protocol';
import {directWith, isFriend} from '@/sync/select';
import {useStore} from '@/sync/store';
import {PersonFace} from '@/ui/Face';
import {Pending} from '@/ui/Pending';
import {Btn, Card, Empty, Label, Page, Row, Search, Sq} from '@/ui/parts';
import {attempt, useBusy} from '@/ui/popups';
import {inviteFriend} from './invite';
import {requestFriend} from './personParts';

interface Invite { id: string; expires_at: number; revoked: boolean; used_by: string | null }
export default function AddFriend() {
  const [name, setName] = useState(''), [found, setFound] = useState<{name: string; person: Person | null} | null>(null), [busy, run] = useBusy(), s = useStore(), go = useNavigate();
  const {data, error, reload} = useLoad<{items: Invite[]; open: boolean}>('/invites'), wanted = name.trim().replace(/^@/, ''), open = data && (data.open || s.me?.role === 'admin');
  const look = () => { if (wanted) void run(async () => { let person: Person | null = null; const ok = await attempt(api<Person>('GET', `/users/find?${new URLSearchParams({username: wanted})}`).then(p => { person = p; }, error => { if (error.status !== 404) throw error; })); if (ok) setFound({name: wanted, person}); }); };
  const person = found?.name === wanted ? found.person : undefined;
  return (
    <Page title="添加好友" up="/contacts">
      <form className="flex items-center gap-2" onSubmit={e => { e.preventDefault(); look(); }}>
        <div className="flex-1 [&_.search]:h-11"><Search value={name} onChange={setName} placeholder="对方的完整账户名" autoFocus /></div><Btn type="submit" kind="main" disabled={!wanted || busy}>查找</Btn>
      </form>
      <div className="pt-3.5">
        {person ? <Card><Row lead={<PersonFace name={person.name} avatar={person.avatar} />} t={person.name} sub={person.username}
          right={person.id === s.me?.id ? '这是你的账户' : isFriend(s, person.id) ? <Btn size="sm" onClick={() => { const chat = directWith(s, person.id)?.id; go(chat ? `/chat/${chat}` : `/person/${person.id}`); }}>已是好友</Btn> : <Btn kind="main" size="sm" onClick={() => requestFriend({username: person.username!}, person.name)}>添加好友</Btn>} /></Card> : person === null ? <Empty>账户名不存在</Empty> : null}
      </div>
      {error ? <Pending of={{data, error, reload}} /> : null}
      {open ? (
        <><Label>邀请新用户</Label>
          <Card inset={54}>
            <Row s chev lead={<Sq icon={LinkIcon} />} t="新建邀请链接" onClick={() => inviteFriend(() => void reload())} />
            {data.items.filter(i => !i.revoked && (i.used_by || i.expires_at > Date.now())).slice(0, 20).map(i => (i.used_by
              ? <Row s key={i.id} t={`${i.used_by}已使用`} /> : <Row s key={i.id} t="未使用" sub={`${when(i.expires_at)}过期`} right={<Btn size="sm" onClick={() => void attempt(api('DELETE', `/invites/${i.id}`), '已作废').then(reload)}>作废</Btn>} />))}
          </Card>
          <p className="words mt-3">每个链接限注册一人，7 天内有效。链接仅在创建时显示一次。</p></>
      ) : null}
    </Page>
  );
}
