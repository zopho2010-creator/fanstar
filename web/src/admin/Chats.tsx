import {lazy, Suspense, useEffect, useRef, useState} from 'react';
import {useSearchParams} from 'react-router-dom';
import {ChevronLeft, FileText, X} from 'lucide-react';
import {api, apiUrl, useAuthMedia} from '@/api';
import {isPicture} from '@/chat/files';
import {useLoad} from '@/lib/load';
import {fileSize, moment, when} from '@/lib/time';
import {cn} from '@/lib/utils';
import type {FilePart, Message, Run} from '@/protocol';
import {active, eventText, partText, recordLines, silent, whyOf} from '@/sync/select';
import {Pending} from '@/ui/Pending';
import {Btn, Empty, Ic, Row, Search, Sq} from '@/ui/parts';
import {attempt, notify, useBusy} from '@/ui/popups';
import {download} from '@/ui/save';
import {viewPictures} from '@/ui/viewer';
import {Box, Head} from './parts';
import {UserChoice} from './Runs';
import {RunView} from './RunView';
import {useUsers} from './Users';
import {FaceIn, nameIn, useWorld, type Named} from './who';

const Markdown = lazy(() => import('@/chat/Markdown'));
interface ChatRow { id: string; kind: 'direct' | 'group'; title: string | null; parent_id: string | null; gone: boolean; other_id: string | null; count: number; last_at: number | null }
interface List extends Named { items: ChatRow[] }
interface Talk extends Named { id: string; kind: string; title: string | null; messages: Message[]; runs: Run[]; more: boolean }
interface Hit { id: string; chat_id: string; seq: number; text: string; created_at: number }

const titleOf = (list: List, c: ChatRow) => (c.kind === 'group' ? c.title || '群聊' : nameIn(list, c.other_id));
/** `user`, `chat`, `at` and `run` are in the address: whoever comes from a feedback or a run lands at the right place. */
export function Chats() {
  const [query, setQuery] = useSearchParams(), user = query.get('user'), chat = query.get('chat'), at = query.get('at'), run = query.get('run'), people = useUsers(), users = people.data?.items ?? [], [find, setFind] = useState(''), text = useSlow(find.trim());
  const set = (what: Record<string, string | null>) => setQuery(old => { for (const [name, value] of Object.entries(what)) if (value) old.set(name, value); else old.delete(name); return old; });
  const lists = useLoad<List>(user ? `/admin/users/${user}/chats` : null), list = lists.data;
  return (
    <>
      <Head title="聊天">
        <UserChoice users={users} value={user} choose={id => { setFind(''); set({user: id, chat: null, at: null, run: null}); }} />
        {user ? <div className="ml-auto w-full sm:w-[220px]"><Search value={find} onChange={setFind} placeholder="搜索消息" /></div> : null}
      </Head>
      {!user ? (people.data ? <Empty>请选择用户</Empty> : <Pending of={people} />) : (
        <div className={cn('grid min-h-0 flex-1 gap-3 min-[900px]:grid-cols-[230px_1fr]', run && 'xl:grid-cols-[230px_1fr_320px]')}>
          <div className={cn('scrolls min-h-0', chat && 'hidden min-[900px]:block')}>
            {text ? <Hits user={user} text={text} list={list} open={hit => set({chat: hit.chat_id, at: String(hit.seq), run: null})} /> : list ? <Rooms list={list} on={chat} open={id => set({chat: id, at: null, run: null})} /> : <Pending of={lists} />}
          </div>
          {chat ? <section className={cn('flex min-h-0 min-w-0 flex-col rounded-2xl border border-line', run && 'hidden xl:flex')}><Room key={`${chat} ${at ?? ''}`} id={chat} user={user} at={at ? Number(at) : null} run={run} leave={() => set({chat: null, at: null, run: null})} latest={() => set({at: null})} openRun={id => set({run: id})} /></section> : <div className="hidden min-[900px]:block"><Empty>请选择聊天</Empty></div>}
          {chat && run ? <Box className="scrolls min-h-0"><div className="flex items-center"><h2 className="flex-1 text-[15px] font-semibold">运行过程</h2><Ic icon={X} label="关闭" onClick={() => set({run: null})} /></div><RunView key={run} id={run} /></Box> : null}
        </div>
      )}
    </>
  );
}
function useSlow(text: string) {
  const [slow, setSlow] = useState(text);
  useEffect(() => { const timer = setTimeout(() => setSlow(text), 300); return () => clearTimeout(timer); }, [text]);
  return slow;
}
/** Topics stand below the chat they belong to. */
function Rooms({list, on, open}: {list: List; on: string | null; open: (id: string) => void}) {
  const homes = list.items.filter(c => !c.parent_id || !list.items.some(p => p.id === c.parent_id)), kids = (id: string) => list.items.filter(c => c.parent_id === id);
  if (!homes.length) return <Empty>暂无聊天</Empty>;
  return homes.map(c => {
    const topics = kids(c.id), shown = on === c.id || topics.some(t => t.id === on), all = c.count + topics.reduce((n, t) => n + t.count, 0);
    return (
      <div key={c.id}>
        <Row s on={on === c.id && !topics.length} lead={c.kind === 'group' ? <span className="grid size-9 place-items-center rounded-xl bg-fill text-[14px]">群</span> : <FaceIn from={list} id={c.other_id} size={36} />} t={titleOf(list, c)} sub={[topics.length ? `${topics.length + 1} 个话题` : '', `${all} 条消息`, c.gone ? '已离开' : ''].filter(Boolean).join('，')} onClick={() => open(c.id)} />
        {shown && topics.length ? <div className="pl-6">{[c, ...topics].map(t => <Row s key={t.id} on={on === t.id} t={t.title && t.kind === 'direct' ? t.title : t === c ? '第一个话题' : '新话题'} right={t.last_at ? when(t.last_at) : ''} onClick={() => open(t.id)} />)}</div> : null}
      </div>
    );
  });
}
function Hits({user, text, list, open}: {user: string; text: string; list: List | undefined; open: (hit: Hit) => void}) {
  const {data, error, reload} = useLoad<{items: Hit[]; next?: string | null}>(`/admin/users/${user}/search`, {text}), [more, setMore] = useState<{of?: unknown; items: Hit[]; next?: string | null}>({items: []}), [busy, run] = useBusy();
  const rest = more.of === data ? more : {items: [], next: data?.next}, items = [...data?.items ?? [], ...rest.items], where = (id: string) => { const c = list?.items.find(x => x.id === id); return c && list ? titleOf(list, c) : '聊天'; };
  if (!data) return <Pending of={{error, reload}} />;
  if (!items.length) return <Empty>无搜索结果</Empty>;
  return <>{items.map(hit => <Row s key={hit.id} t={where(hit.chat_id)} sub={hit.text} right={when(hit.created_at)} onClick={() => open(hit)} />)}{rest.next ? <div className="text-center"><Btn kind="text" disabled={busy} onClick={() => void run(() => attempt(api<{items: Hit[]; next?: string | null}>('POST', `/admin/users/${user}/search`, {text, before: rest.next}).then(page => setMore({of: data, items: [...rest.items, ...page.items], next: page.next}))))}>更多</Btn></div> : null}</>;
}

/** What was said, the newest at the bottom; from `at` it begins a little below that message. */
function Room({id, user, at, run, leave, latest, openRun}: {id: string; user: string; at: number | null; run: string | null; leave: () => void; latest: () => void; openRun: (id: string) => void}) {
  const {data, error, reload} = useLoad<Talk>(`/admin/chats/${id}/messages${at ? `?before=${at + 20}` : ''}`), [old, setOld] = useState<Talk[]>([]), [busy, start] = useBusy(), box = useRef<HTMLDivElement>(null), all = data ? [...old, data] : [];
  const from: Named & {messages: Message[]; runs: Run[]} = {messages: all.flatMap(t => t.messages).filter(m => !silent(m)), runs: all.flatMap(t => t.runs), people: all.flatMap(t => t.people), bots: all.flatMap(t => t.bots)}, world = useWorld(from), first = all[0];
  useEffect(() => { if (!data || !box.current) return; const mark = at ? box.current.querySelector(`[data-seq="${at}"]`) : null; if (mark) mark.scrollIntoView({block: 'center'}); else box.current.scrollTop = box.current.scrollHeight; }, [data, at]);
  const more = () => void start(async () => {
    const page = await api<Talk>('GET', `/admin/chats/${id}/messages?before=${first.messages[0].seq}`).catch((e: Error) => { notify(e.message, {tone: 'danger'}); return null; }), el = box.current, below = el ? el.scrollHeight - el.scrollTop : 0;
    if (!page) return;
    setOld(o => [page, ...o]);
    requestAnimationFrame(() => { if (el) el.scrollTop = el.scrollHeight - below; });
  });
  return (
    <>
      <div className="flex min-h-11 items-center gap-1 px-2 min-[900px]:hidden"><Ic icon={ChevronLeft} label="返回" onClick={leave} /></div>
      <div ref={box} className="scrolls flex min-h-0 flex-1 flex-col gap-2.5 p-4">
        <Pending of={{data, error, reload}} />
        {first?.more ? <div className="text-center"><Btn size="sm" disabled={busy} onClick={more}>更早的消息</Btn></div> : null}
        {data && !from.messages.length ? <Empty>暂无消息</Empty> : null}
        {from.messages.map((m, k) => <Said key={m.id} m={m} from={from} world={world} mine={m.sender_id === user} marked={m.seq === at} late={!k || m.created_at - from.messages[k - 1].created_at > 600_000} run={from.runs.find(r => r.replies?.some(x => x.message_id === m.id))} chosen={run} openRun={openRun} />)}
        {at && data ? <div className="text-center"><Btn size="sm" onClick={latest}>最新消息</Btn></div> : null}
      </div>
    </>
  );
}
function Said({m, from, world, mine, marked, late, run, chosen, openRun}: {m: Message; from: Named; world: ReturnType<typeof useWorld>; mine: boolean; marked: boolean; late: boolean; run?: Run; chosen: string | null; openRun: (id: string) => void}) {
  const time = late ? <div className="ev pt-1!">{moment(m.created_at)}</div> : null;
  if (m.sender_kind === 'system') return <>{time}<div data-seq={m.seq} className="ev pt-0!">{m.parts.map(p => (p.kind === 'event' ? eventText(world, p) : partText(world, p))).join('，')}</div></>;
  const bot = m.sender_kind === 'bot', texts = m.parts.flatMap(p => (p.kind === 'text' ? [p.text] : p.kind === 'card' ? [partText(world, p)] : p.kind === 'record' ? [[p.title, ...recordLines(world, p)].join(bot ? '\n\n' : '\n')] : p.kind === 'file' && p.text ? [p.text] : [])), files = m.parts.flatMap(p => (p.kind === 'record' ? p.items.flatMap(item => item.parts) : [p])).filter((p): p is FilePart => p.kind === 'file');
  const how = !run ? '' : active(run) ? '进行中' : run.state === 'failed' ? `${whyOf(run.reason)}，未完成` : run.state === 'stopped' ? '已停止' : run.state === 'unknown' ? '状态未知' : '';
  return (
    <>
      {time}
      <div data-seq={m.seq} className={cn('m', mine && 'me', marked && 'rounded-xl bg-fill/50')}>
        {mine ? null : <FaceIn from={from} id={m.sender_id} size={28} />}
        <div className="mb">
          {mine ? null : <span className="dim text-[12px]">{nameIn(from, m.sender_id)}</span>}
          {m.recalled ? <span className="dim text-[13px]">消息已撤回</span> : null}
          {m.quote?.part ? <span className="dim line-clamp-2 text-[13px]">引用 {nameIn(from, m.quote.sender_id)}：{partText(world, m.quote.part)}</span> : null}
          {texts.map((text, k) => <div key={k} className="bub">{bot ? <Suspense fallback={<div className="say whitespace-pre-wrap">{text}</div>}><Markdown text={text} /></Suspense> : text}</div>)}
          {files.map(f => <Attached key={f.id} file={f} />)}
          {run ? <button type="button" className="tap dim text-[13px]" aria-pressed={chosen === run.id} onClick={() => openRun(run.id)}>{how ? `${how}，` : ''}<span className="underline">运行过程</span></button> : null}
        </div>
      </div>
    </>
  );
}
function Attached({file}: {file: FilePart}) {
  const url = apiUrl(`/admin/files/${file.id}`), picture = isPicture(file.mime), src = useAuthMedia(picture ? url : null);
  if (picture) return <button type="button" aria-label={`查看图片 ${file.name}`} onClick={() => src && viewPictures([{src, name: file.name}])}><img src={src ?? undefined} alt={file.name} className="h-[120px] min-w-[80px] rounded-xl bg-fill object-cover" /></button>;
  return <div className="card w-[260px] max-w-full"><Row s lead={<Sq icon={FileText} />} t={file.name} sub={file.seconds ? `语音，${file.seconds} 秒` : fileSize(file.size)} onClick={() => void download(url, file.name)} /></div>;
}
