import {useEffect} from 'react';
import {useLocation, useNavigate, useParams} from 'react-router-dom';
import {homeOf} from '@/sync/select';
import {useStore} from '@/sync/store';
import {Empty, Page} from '@/ui/parts';
import {Desk} from './Desk';
import {keepSeat, seatOf} from './layout';

/** Where there is no room beside the chat: a page. Coming from the chat, the plugin that was open last opens again. */
export default function DeskPage() {
  const {id = ''} = useParams(), chat = useStore(s => s.chats[id]), go = useNavigate(), {state} = useLocation(), last = seatOf(id).open, there = useStore(s => (s.chats[id] ? homeOf(s, s.chats[id]).placements[last ?? ''] : undefined)), resume = state?.resume && there && !there.removed_at ? last : null;
  useEffect(() => {
    // Coming back to this entry must not open it once more.
    if (state?.resume) go(`/chat/${id}/desk`, {replace: true});
    if (resume) go(`/chat/${id}/c/${resume}`); else keepSeat(id, {open: null});
  }, []);   // once: later it is a click that opens one
  if (!chat) return <Page up="/"><Empty>该聊天已不存在</Empty></Page>;
  return resume ? null : <div className="mx-auto flex h-full w-full max-w-[460px] flex-col"><Desk chat={chat} up={`/chat/${id}`} onOpen={p => go(`/chat/${id}/c/${p.id}`)} /></div>;
}
