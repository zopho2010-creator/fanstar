import {useEffect, useMemo, useState, type ReactNode} from 'react';
import {useNavigate, useParams} from 'react-router-dom';
import {Eye} from 'lucide-react';
import {goThere} from '@/chat/topics';
import {api, ApiError} from '@/api';
import {useLoad} from '@/lib/load';
import type {Harness, Machine} from '@/protocol';
import {fileName, nameOf, useMyBots} from '@/sync/select';
import {useStore} from '@/sync/store';
import {pickOne} from '@/ui/edit';
import {Loading, StarRing} from '@/ui/Mark';
import {Btn, Card, Empty, Gap, Ic, Page, Row, Tick} from '@/ui/parts';
import {notify, openPopup, Popup, useBusy} from '@/ui/popups';
import {cn} from '@/lib/utils';
import {notePast} from './start/Checklist';
import {dateOf, importSession, type OldSession, saidPath, sessionsPath} from './oldSessions';

/** Conversations a program on a computer had before, several at once. */
export default function MachineImport() {
  const {id = '', harness = ''} = useParams(), m = useStore(s => s.machines[id]), h = m && !m.removed ? m.harnesses.find(x => x.id === harness) : undefined;
  return <Page title="导入会话" up={`/me/machines/${id}/h/${encodeURIComponent(harness)}`}>{m && h ? <Past m={m} h={h} /> : <Empty>这台电脑上未安装该程序</Empty>}</Page>;
}

interface Old { account: string; session: OldSession }
const AT_ONCE = 8;
/** The same conversation may be seen from two accounts. The latest come first. */
const joined = (old: Old[], more: Old[]) => { const time = (o: Old) => Date.parse(o.session.updated_at ?? '') || 0; return [...old, ...more.filter(x => !old.some(o => o.session.id === x.session.id))].sort((a, b) => time(b) - time(a)); };
/** With `into` the Bot is settled. `more` stands below the list, `beside` next to the button, also when there is nothing to bring. */
export function Past({m, h, into: given, more, beside, done}: {m: Machine; h: Harness; into?: string; more?: ReactNode; beside?: ReactNode; done?: () => void}) {
  const s = useStore(), go = useNavigate(), all = useMyBots(), bots = useMemo(() => all.filter(b => b.machine_id === m.id).sort((a, b) => Number(b.harness === h.id) - Number(a.harness === h.id)), [all, m.id, h.id]);
  const [list, setList] = useState<Old[]>([]), [left, setLeft] = useState(1), [wrong, setWrong] = useState(''), [picked, setPicked] = useState<string[]>([]), [into, setInto] = useState(''), [shown, setShown] = useState(AT_ONCE), [progressState, setProgressState] = useState<{current: number; total: number; title: string} | null>(null), [busy, run] = useBusy();
  const accounts = h.accounts?.length ? h.accounts.map(a => a.id) : [''], key = accounts.join(' '), bot = given ? bots.find(b => b.id === given) : bots.find(b => b.id === into) ?? bots[0];
  useEffect(() => {
    let on = true;
    setList([]); setWrong(''); setLeft(accounts.length);
    // Each account is shown as soon as it answers, and does not hold up the others.
    for (const account of accounts) void api<{sessions: OldSession[]}>('GET', sessionsPath(m.id, h.id, account)).then(
      r => { if (on) setList(old => joined(old, r.sessions.filter(x => !x.refused).map(session => ({account, session})))); },
      (error: ApiError) => { if (on) setWrong(error.message); },
    ).finally(() => { if (on) setLeft(n => n - 1); });
    return () => { on = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- asked again only when another account comes in
  }, [m.id, h.id, key]);

  const chosen = list.filter(o => picked.includes(o.session.id));
  const bring = () => void run(async () => {
    let last = '', failed = '';
    for (const [n, o] of chosen.entries()) {
      setProgressState({current: n + 1, total: chosen.length, title: o.session.title || o.session.id});
      try { last = await importSession(bot!.id, h.id, o.account, o.session); setPicked(old => old.filter(k => k !== o.session.id)); setList(old => old.filter(x => x !== o)); }
      catch (error) { failed = error instanceof ApiError ? error.message : '导入失败，请重试'; }
    }
    setProgressState(null);
    if (failed) { notify(`部分会话未导入：${failed}`, {tone: 'danger'}); return; }
    notify(`已导入 ${chosen.length} 段会话`, {tone: 'good'});
    notePast();
    if (done) done(); else await goThere(last, to => go(to, {replace: true}));
  });
  if (!list.length) {
    if (left > 0) return <><Loading text="正在读取会话…" detail={accounts.length > 1 ? `已完成 ${accounts.length - left}/${accounts.length} 个账户` : undefined} />{more}{beside ? <div className="my-6">{beside}</div> : null}</>;
    return <><Empty>{wrong || '暂无可导入的会话'}</Empty>{more}{beside ? <div className="my-6">{beside}</div> : null}</>;
  }
  return (
    <>
      {progressState ? (
        <>
          <Card>
            <Loading compact text={`正在导入会话 ${progressState.current}/${progressState.total}`} detail={progressState.title} progress={(progressState.current / progressState.total) * 100} />
          </Card>
          <Gap />
        </>
      ) : null}
      <Card inset={44}>
        {list.slice(0, shown).map(o => { const id = o.session.id, on = picked.includes(id); return <Row s key={id} lead={<Tick on={on} />} t={o.session.title || id} sub={[fileName(o.session.directory), dateOf(o.session.updated_at)].filter(Boolean).join('，')} onClick={busy ? undefined : () => setPicked(on ? picked.filter(k => k !== id) : [...picked, id])} right={<Ic icon={Eye} label="预览" onClick={() => openPopup(<Preview path={saidPath(m.id, h.id, o.account, o.session)} title={o.session.title || '预览会话'} />)} />} />; })}
        {list.length > shown ? <Row s t={<span className="tint">显示更多</span>} label="显示更多" right={`还有 ${list.length - shown} 段${left > 0 ? '，读取中' : ''}`} onClick={() => setShown(shown + AT_ONCE)} /> : null}
      </Card>
      {left > 0 ? <div className="dim small mt-2 flex items-center justify-center gap-2"><StarRing size={15} label="正在读取" />正在读取其余账户的会话…</div> : null}
      {given ? more : <><Gap />{bot ? <Card><Row s chev t="导入到" right={nameOf(s, bot.id)} onClick={() => pickOne({title: '选择 Bot', value: bot.id, list: bots.map(b => ({value: b.id, name: nameOf(s, b.id), sub: b.harness === h.id ? undefined : '用其他程序，带上内容继续'})), done: setInto})} /></Card> : <p className="words">请先在这台电脑上新建一个 Bot。</p>}</>}
      <div className={cn('my-6', beside && 'pairbtn')}>{beside}<Btn kind="main" size="lg" wide disabled={busy || !bot || !chosen.length} onClick={bring}>{progressState ? <><StarRing size={16} label="正在导入" />正在导入 {progressState.current}/{progressState.total}</> : `导入${chosen.length ? ` ${chosen.length} 段` : ''}`}</Btn></div>
    </>
  );
}

function Preview({path, title}: {path: string; title: string}) {
  const {data, error, loading} = useLoad<{cut: boolean; items: Array<{who: string; text: string}>}>(path);
  return (
    <Popup title={title} cancel="关闭">
      <div className="pb-3">
        {loading ? <Loading compact text="正在读取会话内容…" /> : error ? <Empty>{error.code === 'unreadable' ? '该程序不支持读取历史内容' : error.message}</Empty> : !data?.items.length ? <Empty>该会话无可显示的内容</Empty> : (
          <div className="box flex flex-col gap-2 text-[13px]">
            {data.cut ? <span className="dim">内容较长，仅显示部分</span> : null}
            {data.items.map((item, n) => <div key={n} className="break-words whitespace-pre-wrap"><b className="font-medium">{item.who === 'user' ? '我' : 'AI'}：</b>{item.text}</div>)}
          </div>
        )}
      </div>
    </Popup>
  );
}
