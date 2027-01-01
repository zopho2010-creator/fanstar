import {useParams} from 'react-router-dom';
import {useStore} from '@/sync/store';
import {Empty, Page} from '@/ui/parts';
import {Info} from './Info';

export default function InfoPage() {
  const {id = ''} = useParams(), chat = useStore(s => s.chats[id]);
  return <Page up={`/chat/${id}`}>{chat ? <Info chat={chat} /> : <Empty>该聊天已不存在</Empty>}</Page>;
}
