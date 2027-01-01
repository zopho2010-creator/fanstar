import {chatName, inside} from '@/sync/select';
import {useStore} from '@/sync/store';
import {ChatFace} from '@/ui/Face';
import {Empty, Page, Row} from '@/ui/parts';

export default function Groups() {
  const s = useStore(), groups = Object.values(s.chats).filter(c => c.kind === 'group' && inside(c).some(m => m.id === s.me?.id)).sort((a, b) => chatName(s, a).localeCompare(chatName(s, b), 'zh-CN'));
  return (
    <Page title="群聊" up="/contacts">
      {groups.map(c => { const all = inside(c), people = all.filter(m => m.kind === 'user').length; return <Row key={c.id} to={`/chat/${c.id}`} lead={<ChatFace chat={c} />} t={chatName(s, c)} sub={`${people} 人，${all.length - people} 个 Bot`} />; })}
      {groups.length ? null : <Empty>暂无群聊</Empty>}
    </Page>
  );
}
