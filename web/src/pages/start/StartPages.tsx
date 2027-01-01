import {useEffect, useState, type ReactNode} from 'react';
import {Navigate, Route, Routes, useNavigate, useParams, useSearchParams} from 'react-router-dom';
import {ArrowUpRight, Brain, ChevronRight, Cloud, Monitor, Users, type LucideIcon} from 'lucide-react';
import {api, randomId} from '@/api';
import {nameOf} from '@/sync/select';
import {useStore} from '@/sync/store';
import type {Harness} from '@/protocol';
import {Loading} from '@/ui/Mark';
import {Btn, Card, Empty, Label, Page, Row, Sq, Tick} from '@/ui/parts';
import {attempt, notify, useBusy} from '@/ui/popups';
import {addApi, KNOWN} from '../ApiPages';
import {BotFields, LentNote, makeBot, onApi, onComputer, runsOn, stateText, useBotDraft} from '../BotForm';
import {useHere} from '../here';
import {Past} from '../MachineImport';
import {scanPrograms, signIn} from '../programs';
import {hasBots, namePath, pastPath, programPath, programsOf} from './guide';
import {setGuide} from './Checklist';

/** To the first Bot, one question at a time. The steps take each other's place, so that back from the chat leads to the chats. */
export default function StartPages() {
  return (
    <Routes>
      <Route index element={<Ways />} /><Route path="api" element={<WithApi />} /><Route path="program/:id" element={<Programs />} /><Route path="name" element={<Name />} /><Route path="past/:bot" element={<Before />} />
      <Route path="*" element={<Navigate to="/start" replace />} />
    </Routes>
  );
}
const useStep = () => { const go = useNavigate(); return (to: string) => go(to, {replace: true}); };
const Title = ({children, sub}: {children: ReactNode; sub?: ReactNode}) => <div className="mx-1 mt-1 mb-4"><h2 className="text-[20px] leading-snug font-semibold">{children}</h2>{sub ? <p className="dim mt-1 text-[14px]">{sub}</p> : null}</div>;

function Way({icon, t, tag, sub, needs, onClick}: {icon: LucideIcon; t: string; tag?: string; sub: string; needs: string; onClick?: () => void}) {
  return (
    <button type="button" className="way" onClick={onClick} disabled={!onClick}>
      <Sq icon={icon} /><span className="min-w-0 flex-1"><b>{t}{tag ? <i>{tag}</i> : null}</b><span className="dim">{sub}</span><span>{needs}</span></span>{onClick ? <ChevronRight className="i chev" /> : null}
    </button>
  );
}
function Ways() {
  const s = useStore(), step = useStep(), here = useHere(), own = Object.values(s.machines).filter(m => !m.removed), mine = own.find(m => m.online) ?? own[0], lent = Object.values(s.shared).filter(m => !m.revoked), friend = lent.find(m => m.online) ?? lent[0];
  return (
    <Page title="新建 Bot" up="/">
      <Title>选择运行方式</Title>
      <Way icon={Cloud} t="模型 API" tag="最快" sub="聊天、看图、做插件，电脑关机也能用。" needs="需要：服务商的密钥，按用量付费" onClick={() => step('/start/api')} />
      <Way icon={Monitor} t="我的电脑" sub="还能修改电脑上的文件、运行命令。" needs={mine ? `已添加：${mine.name}${mine.online ? '' : '，离线'}` : '需要：电脑上装有 AI 程序'}
        onClick={() => { if (here.state === 'free') { if (!here.busy) here.add(); } else step(mine ? programPath(mine.id) : '/me/machines/new'); }} />
      <Way icon={Users} t="好友的电脑" sub="使用好友电脑上的程序和额度。" needs={friend ? `${nameOf(s, friend.owner_id)}分享的：${friend.name}` : '需要：好友在自己的电脑页面选“分享给好友”'} onClick={friend ? () => step(programPath(friend.id)) : undefined} />
    </Page>
  );
}

function WithApi() {
  const step = useStep(), have = useStore(s => s.apis), [before] = useState(() => new Set(Object.keys(have))), [service, setService] = useState(KNOWN[0]), [key, setKey] = useState(''), [client_id, setClient] = useState(randomId), [busy, run] = useBusy();
  // One with an address of its own is added in the form for that, and goes on from here as well.
  const added = Object.values(have).find(a => !before.has(a.id) && a.mine && !a.removed);
  useEffect(() => { if (added && !busy) step(namePath({api: added.id})); }, [added, busy]);   // eslint-disable-line react-hooks/exhaustive-deps -- `step` is new every time
  const next = () => void run(async () => {
    const draft = {name: service.name, protocol: 'openai', base_url: service.base_url, typed: [], chosen: null, balance_from: null, key: key.trim()};
    let open = false, id = '';
    if (!await attempt(api<{open: boolean}>('POST', '/apis/test', {draft}).then(r => { open = r.open; }), undefined, '正在测试…')) return;
    if (!await attempt(api<{id: string}>('POST', '/apis', {...draft, client_id}).then(r => { id = r.id; }))) return;
    if (open) notify('该服务商不验证密钥，将在首次使用时验证');
    step(namePath({api: id}));
  });
  return (
    <Page title="模型 API" up="/start" onBack={() => step('/start')}>
      <Label>服务商</Label>
      <Card inset={44}>
        {KNOWN.map(k => <Row s key={k.name} lead={<Tick on={k === service} />} t={k.name} onClick={busy ? undefined : () => { setService(k); setClient(randomId()); }} />)}
        <Row s chev lead={<span className="w-[22px]" />} t="其他服务商" onClick={() => addApi('own')} />
      </Card>
      <Label>密钥</Label>
      <input className="field" type="password" value={key} onChange={e => { setKey(e.target.value); setClient(randomId()); }} placeholder="粘贴密钥" aria-label="密钥" autoComplete="new-password" />
      <div className="mt-2 flex items-center justify-between gap-3 px-1"><span className="dim text-[13px]">密钥加密保存，之后不再显示</span><a className="tap flex flex-none items-center gap-1 text-[14px] font-medium" href={service.keys} target="_blank" rel="noopener noreferrer">获取密钥<ArrowUpRight className="i size-4!" /></a></div>
      <Btn kind="main" size="lg" wide className="mt-6" disabled={busy || !key.trim()} onClick={next}>{busy ? '正在测试' : '测试并继续'}</Btn>
    </Page>
  );
}

const LOOKING = 12_000;
/** The programs found on a computer. It has just been added, so they may take a moment. */
function Programs() {
  const {id = ''} = useParams(), s = useStore(), step = useStep(), own = s.machines[id], lent = s.shared[id], m = own && !own.removed ? own : lent && !lent.revoked ? lent : undefined;
  const [picked, setPicked] = useState(''), [busy, run] = useBusy(), [late, setLate] = useState(false);
  useEffect(() => { const timer = setTimeout(() => setLate(true), LOOKING); return () => clearTimeout(timer); }, []);
  const list = m ? programsOf(m) : [], ready = list.filter(h => h.state === 'ready'), chosen = ready.find(h => h.id === picked) ?? ready[0], mine = Boolean(own && m === own);
  const before = (h: Harness) => (mine && h.state === 'ready' && (h.history || h.remembered) ? `有以前的${[h.history ? '会话' : '', h.remembered ? '记忆' : ''].filter(Boolean).join('和')}` : h.state === 'ready' ? h.version : h.note || stateText(h));
  const right = (h: Harness) => (h.state === 'ready' ? <span className="good">可用</span> : h.state === 'signed_out' && h.login && mine ? <Btn size="sm" disabled={busy || !m?.online} onClick={() => void run(() => signIn(id, h.id))}>登录</Btn> : <span className="warn">{stateText(h)}</span>);
  return (
    <Page title="新建 Bot" up="/start" onBack={() => step('/start')}>
      {!m ? <Empty>该电脑已不可用</Empty> : (
        <>
          <Title sub={!m.online ? `${m.name} 已离线，连接后可继续` : list.length ? `${m.name} 已连接，找到 ${list.length} 个程序` : `${m.name} 已连接`}>选择程序</Title>
          {list.length ? <Card inset={44}>{list.map(h => <Row s wrap key={h.id} lead={<Tick on={h === chosen} />} t={h.name} sub={before(h) || undefined} right={right(h)} onClick={h.state === 'ready' ? () => setPicked(h.id) : undefined} />)}</Card>
            : m.online && !late ? <Loading text="正在查找电脑上的程序…" /> : <Empty>未找到可用程序，请先在电脑上安装 AI 程序并登录</Empty>}
          {mine ? <div className="mt-2 flex items-center justify-between gap-3 px-1"><span className="dim text-[13px]">刚装好的程序没有列出？</span><Btn kind="text" size="sm" disabled={busy || !m.online} onClick={() => void run(() => scanPrograms(id))}>重新检查</Btn></div> : null}
          <Btn kind="main" size="lg" wide className="mt-5" disabled={!chosen} onClick={() => step(namePath({machine: id, harness: chosen.id}))}>继续</Btn>
        </>
      )}
    </Page>
  );
}

/** Its name, and how it calls me. That is the same for all my Bots, so it is asked once. */
function Name() {
  const [query] = useSearchParams(), s = useStore(), step = useStep(), [draft, setDraft] = useBotDraft(), [call, setCall] = useState<string | null>(null), [asks] = useState(() => !s.me?.call_name), [busy, run] = useBusy();
  const machine = query.get('machine') ?? '', own = s.machines[machine], lent = s.shared[machine], m = own && !own.removed ? own : lent && !lent.revoked ? lent : undefined, h = m && programsOf(m).find(x => x.id === query.get('harness')), using = s.apis[query.get('api') ?? ''];
  const setup = m && h ? onComputer(m, h) : using && !using.removed ? onApi(using) : null, called = (call ?? s.me?.name ?? '').trim();
  const make = () => void run(async () => {
    const first = !hasBots(s);
    let bot = '', chat = '';
    // Before the Bot: with it the guide would be over for who never touched it.
    if (first && !await attempt(setGuide('open'))) return;
    if (asks && called && !await attempt(api('PATCH', '/me', {call_name: called}))) return;
    if (!await attempt(makeBot(draft, setup!).then(r => { bot = r.id; chat = r.chat_id; }))) return;
    step(own && m === own && (h?.history || h?.remembered) ? `${pastPath(bot)}?${new URLSearchParams({chat})}` : `/chat/${chat}`);
  });
  return (
    <Page title="新建 Bot" up="/start" onBack={() => step(machine ? programPath(machine) : '/start')}>
      {(machine || query.get('api')) && !setup ? <Empty>运行方式已不可用，请返回重新选择</Empty> : !setup ? <Navigate to="/start" replace /> : (
        <>
          <BotFields draft={draft} change={setDraft} label="Bot 的名称">
            {asks ? <div><Label>Bot 对你的称呼</Label><input className="field" value={call ?? s.me?.name ?? ''} onChange={e => setCall(e.target.value)} maxLength={30} placeholder="称呼" aria-label="Bot 对你的称呼" autoComplete="off" /><p className="dim mt-2 px-1 text-[13px]">所有 Bot 共用，可在个人资料中修改</p></div> : null}
          </BotFields>
          {lent && m === lent ? <LentNote at={lent} /> : null}
          <Btn kind="main" size="lg" wide className="mt-6" disabled={busy || !draft.name.trim() || !runsOn(setup)} onClick={make}>创建</Btn>
        </>
      )}
    </Page>
  );
}

/** What the program had before. It can be left for later: it stays in the list of what is to be done. */
function Before() {
  const {bot = ''} = useParams(), [query] = useSearchParams(), s = useStore(), step = useStep(), b = s.bots[bot], m = s.machines[b?.machine_id ?? ''], h = m && !m.removed ? m.harnesses.find(x => x.id === b.harness) : undefined;
  const chat = query.get('chat') ?? Object.values(s.chats).find(c => c.kind === 'direct' && !c.parent_id && c.members[bot])?.id, on = () => step(chat ? `/chat/${chat}` : '/');
  const memories = h?.remembered ? <><Label>记忆</Label><Card inset={54}><Row s chev lead={<Sq icon={Brain} />} t="导入记忆" sub={`${h.remembered} 条，整理时使用一些额度`} to={`/me/machines/${m!.id}/h/${encodeURIComponent(h.id)}/memories`} /></Card></> : null;
  const skip = <Btn size="lg" wide onClick={on}>跳过</Btn>;
  return (
    <Page title="导入历史" up="/" onBack={on}>
      {!m || !h ? <><Empty>{b ? '该电脑已不可用' : '该 Bot 已不存在'}</Empty>{skip}</> : (
        <>
          <Title sub={`来自 ${h.name}，电脑上的原文件不变`}>导入以前的内容</Title>
          {h.history ? <><Label>会话</Label><Past m={m} h={h} into={bot} done={on} beside={skip} more={memories} /></> : <>{memories}<div className="mt-6">{skip}</div></>}
        </>
      )}
    </Page>
  );
}
