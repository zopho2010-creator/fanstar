import {useEffect, useState} from 'react';
import {useNavigate, useParams} from 'react-router-dom';
import {Brain, CircleUser} from 'lucide-react';
import {api} from '@/api';
import {moment} from '@/lib/time';
import {useLoad} from '@/lib/load';
import type {Harness, Machine} from '@/protocol';
import {nameOf, useMyBots} from '@/sync/select';
import {useStore} from '@/sync/store';
import {pickOne} from '@/ui/edit';
import {Loading, StarRing} from '@/ui/Mark';
import {Pending} from '@/ui/Pending';
import {Btn, Card, Empty, Gap, Hero, Label, Page, Row, Sq, Tick} from '@/ui/parts';
import {ask, attempt, useBusy} from '@/ui/popups';
import {notePast} from './start/Checklist';

// What a program remembered before: choosing from it, and what became of it.

interface Project { id: string; name: string; directory: string | null; updated_at: number | null; count: number; fresh: number }
type Why = 'duplicate' | 'outdated' | 'trivial' | 'secret' | 'deleted';
interface Import { id: string; bot_id: string; state: 'working' | 'done' | 'failed' | 'undone'; note: string; created_at: number; read: number; saved: {user: number; persona: number; bot: number}; skipped: Array<{text: string; why: Why; back: boolean}> }
const WHY: Record<Why, string> = {duplicate: '重复，已有相同的', outdated: '过时', trivial: '没有长期用处', secret: '含密码，不保存', deleted: '以前删除过'};
const MONTH = 30 * 86_400_000, OLD = 6 * MONTH;
const total = (i: Import) => i.saved.user + i.saved.persona + i.saved.bot;

const useProgram = () => {
  const {id = '', harness = ''} = useParams(), m = useStore(s => s.machines[id]), h = m && !m.removed ? m.harnesses.find(x => x.id === harness) : undefined;
  return {m, h, up: `/me/machines/${id}/h/${encodeURIComponent(harness)}`};
};
/** Choosing the projects, and the Bot that gets what is about them. */
export function ChooseMemories() {
  const {m, h, up} = useProgram();
  return <Page title="导入记忆" up={up}>{m && h ? <Choose m={m} h={h} up={up} /> : <Empty>这台电脑上未安装该程序</Empty>}</Page>;
}
function Choose({m, h, up}: {m: Machine; h: Harness; up: string}) {
  const s = useStore(), go = useNavigate(), path = `/machines/${m.id}/harnesses/${encodeURIComponent(h.id)}/memories`, {data, error, loading, reload} = useLoad<{projects: Project[]; last: Import | null}>(path);
  const bots = useMyBots(), there = [...bots].sort((a, b) => Number(b.machine_id === m.id) - Number(a.machine_id === m.id) || Number(b.harness === h.id) - Number(a.harness === h.id));
  const [now] = useState(Date.now), [touched, setTouched] = useState<Record<string, boolean>>({}), [into, setInto] = useState(''), [busy, run] = useBusy();
  if (loading) return <Loading text="正在扫描可导入的记忆…" />;
  if (!data) return <Pending of={{error, reload}} />;
  const projects = [...data.projects].sort((a, b) => Number(Boolean(a.directory)) - Number(Boolean(b.directory)) || (b.updated_at ?? 0) - (a.updated_at ?? 0));
  const age = (p: Project) => now - (p.updated_at ?? now), on = (p: Project) => p.fresh > 0 && (touched[p.id] ?? age(p) < OLD), picked = projects.filter(on), bot = there.find(b => b.id === into) ?? there[0];
  const last = data.last, start = () => void run(async () => {
    let id = '';
    if (await attempt(api<{id: string}>('POST', path, {bot_id: bot.id, projects: picked.map(p => p.id)}).then(r => { id = r.id; }))) { notePast(); go(`${up}/memories/${id}`); }
  });
  const about = (p: Project) => [p.fresh === p.count ? `${p.count} 条` : p.fresh ? `${p.fresh} 条新的` : '已导入', age(p) >= 2 * MONTH ? `${Math.floor(age(p) / MONTH)} 个月没有更新` : ''].filter(Boolean).join('，');
  return (
    <>
      {last ? <><Card><Row s chev t={last.state === 'working' ? '正在导入' : '上次导入'} sub={moment(last.created_at)} right={last.state === 'working' ? <span className="inline-flex items-center gap-1.5 tint"><StarRing size={15} label="整理中" />整理中</span> : `${total(last)} 条`} to={`${up}/memories/${last.id}`} /></Card><Gap /></> : null}
      {!projects.length ? <Empty>暂无可导入的记忆</Empty> : (
        <>
          <Label>来源</Label>
          <Card inset={44}>{projects.map(p => <Row s key={p.id} lead={<Tick on={on(p)} />} t={p.directory ? p.name : '所有项目通用'} sub={about(p)} onClick={p.fresh && !busy ? () => setTouched({...touched, [p.id]: !on(p)}) : undefined} />)}</Card>
          <Gap />
          {bot ? <Card><Row s chev t="项目内容归属" right={nameOf(s, bot.id)} onClick={() => pickOne({title: '选择 Bot', value: bot.id, list: there.map(b => ({value: b.id, name: nameOf(s, b.id)})), done: setInto})} /></Card> : <p className="words">请先新建一个 Bot，用来保存项目里的内容。</p>}
          <Btn kind="main" size="lg" wide className="mt-6" disabled={busy || !bot || !picked.length || last?.state === 'working'} onClick={start}>整理并导入</Btn>
          <p className="words mt-3">由 {h.name} 整理，会用一些额度。</p>
        </>
      )}
    </>
  );
}

function useImport() {
  const {id = '', harness = '', done = ''} = useParams(), up = `/me/machines/${id}/h/${encodeURIComponent(harness)}`, got = useLoad<Import>(`/memory-imports/${done}`), {data, reload} = got, working = data?.state === 'working';
  useEffect(() => { if (!working) return; const timer = setInterval(() => void reload(), 2000); return () => clearInterval(timer); }, [working, reload]);
  return {...got, up, here: `${up}/memories/${done}`};
}
/** How it goes, then where everything went. */
export function MemoriesDone() {
  const {data, error, up, here} = useImport(), s = useStore(), go = useNavigate(), [busy, run] = useBusy();
  if (!data) return <Page title="导入记忆" up={`${up}/memories`}>{error ? <Empty>{error.message}</Empty> : <Loading text="正在读取导入状态…" />}</Page>;
  const bot = nameOf(s, data.bot_id), n = total(data), left = data.skipped.length;
  const undo = () => void run(async () => { if (await ask({title: '撤销这次导入？', body: `删除这次导入的 ${n} 条记忆，电脑上的文件不变。`, yes: '撤销'}) && await attempt(api('DELETE', `/memory-imports/${data.id}`), '已撤销')) go(`${up}/memories`, {replace: true}); });
  if (data.state !== 'done') return (
    <Page title="导入记忆" up={`${up}/memories`}>
      {data.state === 'working' ? <Hero face={<StarRing size={52} label="正在整理记忆" />} title="正在整理记忆" sub="由程序逐条筛选去重，完成后自动显示结果" /> : data.state === 'failed' ? <><Hero title="导入失败" sub={data.note} /><Btn kind="main" size="lg" wide onClick={() => go(`${up}/memories`, {replace: true})}>重新导入</Btn></> : <Empty>已撤销</Empty>}
    </Page>
  );
  const to = `/bot/${data.bot_id}`;
  return (
    <Page title="导入记忆" up={up}>
      <Hero title={`已导入 ${n} 条`} sub={`共读取 ${data.read} 条`} />
      <Card inset={54}>
        {data.saved.user ? <Row s chev lead={<Sq icon={CircleUser} />} t="个人偏好" right={`${data.saved.user} 条提议`} to="/waiting" /> : null}
        <Row s chev lead={<Sq icon={Brain} />} t={`${bot}的记忆`} right={`${data.saved.persona + data.saved.bot} 条`} to={`${to}/memory`} />
      </Card>
      {left ? <><Label>未导入</Label><Card><Row s chev t="重复或过时" right={`${left} 条`} to={`${here}/left`} /></Card></> : null}
      <Gap />
      <Card><Row s t={<span className="bad">撤销这次导入</span>} label="撤销这次导入" onClick={busy ? undefined : undo} /></Card>
    </Page>
  );
}
/** What was left out, and why. */
export function MemoriesLeft() {
  const {data, error, here, reload} = useImport(), [busy, run] = useBusy();
  const back = (n: number) => void run(async () => { if (await attempt(api('POST', `/memory-imports/${data!.id}/back`, {n}), '已加回')) await reload(); });
  return (
    <Page title="未导入" up={here}>
      {!data ? (error ? <Empty>{error.message}</Empty> : <Loading text="正在读取…" />) : <Card>{data.skipped.map((item, n) => <Row s wrap key={n} t={item.text} sub={WHY[item.why]} right={item.why === 'secret' ? undefined : item.back ? '已加回' : <Btn size="sm" disabled={busy} onClick={() => back(n)}>加回</Btn>} />)}</Card>}
    </Page>
  );
}
