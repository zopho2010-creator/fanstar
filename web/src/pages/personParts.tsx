import {useNavigate} from 'react-router-dom';
import {api} from '@/api';
import {visit, type PersonCard} from '@/chat/visit';
import {useLoad} from '@/lib/load';
import {chatName, inside, isFriend, nameOf, sharesOf, useMyMachines} from '@/sync/select';
import {useStore} from '@/sync/store';
import {editText} from '@/ui/edit';
import {BotFace, ChatFace} from '@/ui/Face';
import {Card, Gap, Label, Row} from '@/ui/parts';
import {ask, attempt, notify} from '@/ui/popups';
import {SharedBetween} from './share';

/** Who may be asked: someone found by their full username, or met in a group. */
export function requestFriend(who: {id: string} | {username: string}, name: string) {
  const from = useStore.getState().me?.name ?? '';
  editText({title: `添加${name}为好友`, value: '', empty: true, max: 100, hint: `我是${from}`, save: async note => {
    const {friends} = await api<{friends: boolean}>('POST', '/friend-requests', {...('id' in who ? {user_id: who.id} : who), note});
    notify(friends ? '你们已经是好友了' : '已发送，等对方同意', {tone: 'good'});
  }});
}

export function usePersonInfo(id: string) {
  const s = useStore(), person = s.people[id], contact = s.contacts[id], friend = isFriend(s, id), blocked = contact?.state === 'blocked';
  const machines = useMyMachines(), given = machines.filter(m => sharesOf(s, m.id).some(x => x.user_id === id)), left = machines.filter(m => !given.includes(m) && m.harnesses.some(h => !h.hidden)), theirs = Object.values(s.shared).filter(m => m.owner_id === id && !m.revoked);
  const groups = Object.values(s.chats).filter(c => c.kind === 'group' && inside(c).some(m => m.id === id)), name = nameOf(s, id);
  const card = useLoad<PersonCard>(friend ? `/contacts/user/${id}` : null);
  const block = (on: boolean) => attempt(api('PATCH', `/contacts/user/${id}`, {blocked: on}), on ? '已加入黑名单' : '已移出黑名单');
  const lost = [given.length && `你分享的 ${given.length} 台电脑`, theirs.length && `对方分享的 ${theirs.length} 台电脑`].filter(Boolean).join('和');
  const askBlock = () => void ask({title: `将 ${name} 加入黑名单？`, body: `对方将无法向你发送消息和好友申请，且不会收到通知。${lost ? `${lost}将同时收回。` : ''}`, yes: '加入黑名单'}).then(yes => { if (yes) void block(true); });
  const remove = async (onDone?: () => void) => {
    if (await ask({title: `删除好友 ${name}？`, body: `删除后不能私聊，双方聊天记录保留。${lost ? `${lost}将同时收回。` : ''}`, yes: '删除'}) && await attempt(api('DELETE', `/contacts/user/${id}`), '已删除')) onDone?.();
  };
  return {person, contact, friend, blocked, left, groups, name, said: card.data?.about, assistant: card.data?.assistant, block, askBlock, remove};
}

export function PersonProfileRows({id, assistant, groups}: {id: string; assistant: PersonCard['assistant']; groups: ReturnType<typeof usePersonInfo>['groups']}) {
  const s = useStore(), go = useNavigate();
  return (
    <>
      {assistant ? <><Card><Row chev lead={<BotFace shape={assistant.shape} color={assistant.color} size={40} still />} t="留言助手" onClick={() => void visit(assistant.bot_id, go)} /></Card><Gap /></> : null}
      <SharedBetween user={id} />
      {groups.length ? <><Label>共同群聊</Label><Card inset={54}>{groups.map(c => <Row s chev key={c.id} lead={<ChatFace chat={c} size={32} />} t={chatName(s, c)} to={`/chat/${c.id}`} />)}</Card></> : null}
    </>
  );
}
