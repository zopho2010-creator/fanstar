import {useEffect, useState, type ReactNode} from 'react';
import {useNavigate} from 'react-router-dom';
import {FileText, Search as Glass} from 'lucide-react';
import {api, isNativeApp} from '@/api';
import {inClient} from '@/lib/client';
import {useLoad} from '@/lib/load';
import {when} from '@/lib/time';
import {chatName, mainOf, nameOf, unmarked} from '@/sync/select';
import {useStore} from '@/sync/store';
import {findSettings} from './settings';
import {ChatFace, Face} from '@/ui/Face';
import {Pending} from '@/ui/Pending';
import {Btn, Empty, Row, Search, Sec, Sq} from '@/ui/parts';
import {attempt, openPopup, Popup, useBusy, useClose} from '@/ui/popups';

interface Named { kind: 'user' | 'bot' | 'group' | 'topic'; id: string; chat_id: string | null; name: string; username?: string | null; of?: string }
interface Hit { id: string; chat_id: string; seq: number; sender_id: string | null; created_at: number; text?: string; name?: string }
interface Hits { items: Hit[]; next: string | null }

/** Everything one can see, in one box; with `chat` only what was said there. */
export const openSearch = (chat?: string) => { openPopup(<Finder chat={chat} />); };
export const SearchBox = ({onClick}: {onClick: () => void}) => <button type="button" className="search w-full" onClick={onClick}><Glass className="i" />搜索</button>;

function Finder({chat}: {chat?: string}) {
  const [text, setText] = useState(''), [asked, setAsked] = useState(''), close = useClose(), navigate = useNavigate(), s = useStore();
  useEffect(() => { const timer = setTimeout(() => setAsked(text.trim()), 200); return () => clearTimeout(timer); }, [text]);
  const names = useLoad<{items: Named[]}>(asked && !chat ? '/search' : null, {kind: 'names', text: asked}), named = names.data?.items ?? [];
  const go = (to: string) => { close(); navigate(to); }, words = asked.toLocaleLowerCase().split(/\s+/).filter(Boolean), settings = chat ? [] : findSettings(s, words, !inClient && !isNativeApp());
  const where = (hit: Hit) => { const c = s.chats[hit.chat_id]; return c ? chatName(s, c) : ''; };
  const said = useHits('messages', asked, chat), files = useHits('files', asked, chat), nothing = asked && !settings.length && !named.length && said.done && !said.items.length && files.done && !files.items.length;
  const asks = asked ? [...(chat ? [] : [names]), said.first, files.first] : [], out = asks.find(a => a.error) ?? asks.find(a => !a.data);
  return (
    <Popup title={chat ? '搜索聊天内容' : '搜索'} width={560}>
      <Search value={text} onChange={setText} placeholder={chat ? '聊天内容和文件' : '人、群、聊天内容、文件和设置'} autoFocus />
      <div className="scrolls mt-2 h-[60dvh]">
        {settings.length ? <><Sec>设置</Sec>{settings.map(x => <Row key={`${x.name} ${x.at}`} chev lead={<Sq icon={x.icon} />} t={<Marked text={x.name} words={words} />} label={x.name} sub={x.at} onClick={() => go(x.to)} />)}</> : null}
        {named.length ? <Sec>人、Bot、群和话题</Sec> : null}
        {named.map(n => { const c = n.chat_id ? s.chats[n.chat_id] : undefined; return (
          <Row key={n.id} lead={c ? <ChatFace chat={c} size={40} /> : <Face id={n.id} size={40} />} t={<Marked text={n.name} words={words} />} label={n.name} sub={n.of ? `${n.of}的话题` : n.username ? n.username : ''}
            onClick={() => go(c && n.kind === 'bot' ? `/chat/${mainOf(s, c).id}` : n.chat_id ? `/chat/${n.chat_id}` : n.kind === 'bot' ? `/bot/${n.id}` : `/person/${n.id}`)} />
        ); })}
        {said.items.length ? <Sec>聊天内容</Sec> : null}
        {said.items.map(hit => <Row key={hit.id} lead={<Face id={hit.sender_id ?? ''} chat={s.chats[hit.chat_id]} size={40} />} t={[...new Set([hit.sender_id === s.me?.id ? '你' : nameOf(s, hit.sender_id, s.chats[hit.chat_id]), ...(chat ? [] : [where(hit)])])].filter(Boolean).join('，')}
          sub={<Marked text={unmarked(hit.text ?? '')} words={words} />} right={when(hit.created_at)} onClick={() => go(`/chat/${hit.chat_id}?at=${hit.seq}`)} />)}
        {said.more}
        {files.items.length ? <Sec>文件</Sec> : null}
        {files.items.map(hit => <Row key={hit.id} lead={<Sq icon={FileText} />} t={<Marked text={hit.name ?? ''} words={words} />} label={hit.name} sub={where(hit)} right={when(hit.created_at)} onClick={() => go(`/chat/${hit.chat_id}?at=${hit.seq}`)} />)}
        {files.more}
        {out ? <Pending of={{...out, reload: () => Promise.all(asks.map(a => a.reload()))}} /> : nothing ? <Empty>无搜索结果</Empty> : null}
      </div>
    </Popup>
  );
}

/** `topics`: also in those below that chat. */
export function useHits(kind: 'messages' | 'files', text: string, chat_id?: string, topics?: boolean) {
  const first = useLoad<Hits>(text ? '/search' : null, {kind, text, chat_id, topics}), [rest, setRest] = useState<{of?: Hits; items: Hit[]; next: string | null}>({items: [], next: null}), [busy, run] = useBusy();
  const here = first.data && rest.of === first.data ? rest : {items: [], next: first.data?.next ?? null};
  const load = () => void run(() => attempt(api<Hits>('POST', '/search', {kind, text, chat_id, topics, before: here.next}).then(page => setRest({of: first.data, items: [...here.items, ...page.items], next: page.next}))));
  return {items: [...first.data?.items ?? [], ...here.items], done: Boolean(first.data), first, more: here.next ? <Btn kind="text" disabled={busy} onClick={load}>更多</Btn> : null};
}

/** The words that were looked for stand out. */
export function Marked({text, words}: {text: string; words: string[]}): ReactNode {
  if (!words.length) return text;
  const pieces = text.split(new RegExp(`(${words.map(w => w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|')})`, 'i'));
  return pieces.map((piece, k) => (k % 2 ? <span key={k} className="tint">{piece}</span> : piece));
}
