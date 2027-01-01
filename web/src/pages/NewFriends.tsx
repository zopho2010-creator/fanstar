import {Ban, Ellipsis, EyeOff} from 'lucide-react';
import {api} from '@/api';
import {nameOf} from '@/sync/select';
import {useStore} from '@/sync/store';
import {PersonFace} from '@/ui/Face';
import {Btn, Empty, Ic, Page, Row} from '@/ui/parts';
import {attempt, Menu, useBusy} from '@/ui/popups';

export default function NewFriends() {
  const s = useStore(), [busy, run] = useBusy(), list = Object.values(s.requests).sort((a, b) => b.created_at - a.created_at);
  return (
    <Page title="好友申请" up="/contacts">
      {list.map(r => {
        const name = nameOf(s, r.from_id), answer = (what: string) => run(() => attempt(api('POST', `/friend-requests/${r.id}/${what}`)));
        return <Row key={r.id} lead={<PersonFace name={name} avatar={s.people[r.from_id]?.avatar} />} t={name} sub={r.note || (s.people[r.from_id]?.username ? `@${s.people[r.from_id].username}` : '')} to={r.state === 'accepted' ? `/person/${r.from_id}` : undefined}
          right={r.state === 'accepted' ? '已添加' : r.state === 'ignored' ? <>已忽略<Btn size="sm" disabled={busy} onClick={() => void answer('accept')}>同意</Btn></> : (
            <><Btn kind="main" size="sm" disabled={busy} onClick={() => void answer('accept')}>同意</Btn><Menu trigger={<Ic icon={Ellipsis} label="更多" />} items={() => [
              {icon: EyeOff, label: '忽略', on: () => void answer('ignore')}, {icon: Ban, label: '加入黑名单', danger: true, on: () => void answer('ignore').then(() => attempt(api('PATCH', `/contacts/user/${r.from_id}`, {blocked: true}), '已加入黑名单'))}]} /></>)} />;
      })}
      {list.length ? null : <Empty>暂无好友申请</Empty>}
    </Page>
  );
}
