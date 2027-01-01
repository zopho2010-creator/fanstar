import {Navigate, useNavigate, useParams} from 'react-router-dom';
import {Ban, Ellipsis, Trash2} from 'lucide-react';
import {openDirect} from '@/chat/topics';
import {useStore} from '@/sync/store';
import {PersonFace} from '@/ui/Face';
import {Btn, Empty, Hero, Ic, Page} from '@/ui/parts';
import {Menu, useBusy} from '@/ui/popups';
import {editRemark} from './names';
import {PersonProfileRows, requestFriend, usePersonInfo} from './personParts';
import {shareWith} from './share';

export default function PersonPage() {
  const {id = ''} = useParams(), s = useStore(), go = useNavigate(), [busy, run] = useBusy();
  const {person, contact, friend, blocked, left, groups, name, said, assistant, block, askBlock, remove} = usePersonInfo(id);
  if (id === s.me?.id) return <Navigate to="/me/profile" replace />;
  if (!person) return <Page up="/contacts"><Empty>未找到该用户</Empty></Page>;
  const talk = () => run(() => openDirect(id, false, go));
  return (
    <Page up="/contacts" right={<Menu trigger={<Ic icon={Ellipsis} label="更多" />} items={() => [
      blocked ? {icon: Ban, label: '移出黑名单', on: () => void block(false)} : {icon: Ban, label: '加入黑名单', danger: true, on: askBlock},
      friend && {icon: Trash2, label: '删除好友', danger: true, on: () => void remove(() => go('/contacts', {replace: true}))},
    ]} />}>
      <Hero face={<PersonFace name={name} avatar={person.avatar} size={88} />} title={name} titleLabel="修改备注" onTitle={friend ? () => editRemark(id) : undefined} sub={<>{[contact?.remark ? person.name : '', person.username ?? '', blocked ? '已加入黑名单' : ''].filter(Boolean).join('，')}{said ? <span className="block max-w-[420px] px-4 pt-1 whitespace-pre-wrap text-ink">{said}</span> : null}</>}>
        {friend ? <><Btn kind="main" disabled={busy} onClick={() => void talk()}>发消息</Btn>{left.length ? <Btn onClick={() => shareWith(id, left)}>分享电脑</Btn> : null}</> : blocked ? null : <Btn kind="main" onClick={() => requestFriend({id}, person.name)}>添加好友</Btn>}
      </Hero>
      <PersonProfileRows id={id} assistant={assistant} groups={groups} />
    </Page>
  );
}
