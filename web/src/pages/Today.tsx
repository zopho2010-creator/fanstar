import {useEffect, useState} from 'react';
import {lasting} from '@/chat/steps';
import {when} from '@/lib/time';
import {active, chatName, isTopic, nameOf, previewOf, topicName, useTodo, type S} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import type {Run} from '@/protocol';
import {Face} from '@/ui/Face';
import {Mark} from '@/ui/Mark';
import {Card, Label, Row} from '@/ui/parts';
import {Todo} from './Todo';

const MOST = 8;
const titleOf = (s: S, chat: Chat, run: Run) => (chat.kind === 'group' ? chatName(s, chat) : isTopic(s, chat) || chat.title ? topicName(chat) : nameOf(s, run.bot_id, chat));
/** What goes on and what was done today, beside the list while no chat is open. */
export default function Today() {
  const s = useStore(), todo = useTodo(), [now, setNow] = useState(() => Date.now()), begin = new Date(now).setHours(0, 0, 0, 0);
  // Of each chat the newest answer; chats with the Bot of somebody else are not among mine.
  const last = Object.values(s.chats).filter(c => !c.guest_until && s.prefs[c.id] && !s.prefs[c.id].gone).flatMap(chat => {
    const runs = Object.values(chat.runs).sort((a, b) => b.created_at - a.created_at);
    return runs.length ? [{chat, run: runs.find(active) ?? runs[0]}] : [];
  });
  const working = last.filter(x => active(x.run) && x.run.state !== 'waiting').sort((a, b) => a.run.created_at - b.run.created_at);
  const done = last.filter(x => x.run.state === 'done' && (x.run.ended_at ?? 0) >= begin).sort((a, b) => (b.run.ended_at ?? 0) - (a.run.ended_at ?? 0)).slice(0, MOST), any = working.length > 0;
  useEffect(() => { const timer = setInterval(() => setNow(Date.now()), any ? 1000 : 60_000); return () => clearInterval(timer); }, [any]);
  if (!todo && !any && !done.length) return <div className="grid h-full place-items-center" style={{color: 'var(--fill2)'}}><Mark width={160} /></div>;
  const row = ({chat, run}: {chat: Chat; run: Run}, right: string) => <Row key={chat.id} to={`/chat/${chat.id}`} lead={<Face id={run.bot_id} chat={chat} size={40} />} t={titleOf(s, chat, run)} sub={previewOf(s, chat).text} right={right} />;
  return (
    <div className="page today scrolls"><div>
      <h1 className="big">今日</h1>
      {todo ? <><Label>待处理</Label><Todo brief /></> : null}
      {any ? <><Label>正在处理</Label><Card inset={62}>{working.map(x => row(x, lasting(now - x.run.created_at)))}</Card></> : null}
      {done.length ? <><Label>今日完成</Label><Card inset={62}>{done.map(x => row(x, when(x.run.ended_at!)))}</Card></> : null}
    </div></div>
  );
}
