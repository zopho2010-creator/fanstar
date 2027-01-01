import type {Chat} from '@/sync/store';
import {Row} from '@/ui/parts';
import {useFresh} from './load';

interface Told { goal: string; unfinished: number }
/** Below the line that says I came into the group: what to know first. Only I see it, and it always says how things are now. */
export function Newcomer({chat}: {chat: Chat}) {
  const {data} = useFresh<Told>(chat.group ? `/chats/${chat.id}/about` : null);
  if (!data || (!data.goal && !data.unfinished)) return null;
  return (
    <div className="card mx-auto mt-3 w-[min(360px,100%)]">
      <div className="px-2.5 pt-2 pb-1"><span className="dim text-[13px]">群简介</span>{data.goal ? <p className="pt-1 whitespace-pre-wrap wrap-anywhere">{data.goal}</p> : null}</div>
      <Row s chev t="查看全部" sub={data.unfinished ? `${data.unfinished} 个未完成任务` : undefined} to={`/chat/${chat.id}/info`} />
    </div>
  );
}
