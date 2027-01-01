import {useTodo} from '@/sync/select';
import {Empty, Page} from '@/ui/parts';
import {Todo} from './Todo';

/** Everything that stands still until I answer, from all chats. */
export default function Waiting() {
  const n = useTodo();
  return <Page title="待处理" up="/">{n ? <Todo /> : <Empty>暂无待处理事项</Empty>}</Page>;
}
