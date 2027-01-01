import {useState} from 'react';
import {Navigate, Route, Routes, useNavigate, useParams, useSearchParams} from 'react-router-dom';
import {Plus, X} from 'lucide-react';
import {api, ApiError} from '@/api';
import {useLoad} from '@/lib/load';
import type {BotStock, StockItem} from '@/protocol';
import {SOURCES} from '@/sync/deeds';
import {useMyMachines} from '@/sync/select';
import {useStore} from '@/sync/store';
import {editText, pickOne} from '@/ui/edit';
import {Pending} from '@/ui/Pending';
import {Btn, Card, Empty, Gap, Ic, Label, Page, Row, Sec, Seg, Tick} from '@/ui/parts';
import {ask, attempt, useBusy} from '@/ui/popups';
import {give, licensed, NAME, savePack, UP, useHeld, useLeave, useUsers, type Holder, type Kind} from './parts';

// Skills on one page, MCP servers on another; inside a pack or a Bot they switch in place.

/** The two rows that open them. */
export function KindRows({holder, prefix = ''}: {holder: Holder; prefix?: string}) {
  const skills = useHeld(holder, 'skill').length, servers = useHeld(holder, 'mcp').length;
  return <Card><Row s chev t={`${prefix}Skill`} right={`${skills} 个`} to={`${holder.at}/skill`} /><Row s chev t={`${prefix}MCP`} right={`${servers} 个`} to={`${holder.at}/mcp`} /></Card>;
}
/** Which kind is shown inside a pack or Bot library, kept in `?tab=` so returning from “添加” lands back on it. */
export function useKindTab(): [Kind, (kind: Kind) => void] {
  const [params, setParams] = useSearchParams();
  const kind: Kind = params.get('tab') === 'mcp' ? 'mcp' : 'skill';
  const setKind = (next: Kind) => setParams(old => { const p = new URLSearchParams(old); if (next === 'skill') p.delete('tab'); else p.set('tab', next); return p; }, {replace: true});
  return [kind, setKind];
}
/** Switch between Skill and MCP right inside a pack or a Bot's abilities page. */
export function HolderTabs({holder, kind, onKind}: {holder: Holder; kind: Kind; onKind: (kind: Kind) => void}) {
  const skills = useHeld(holder, 'skill').length, servers = useHeld(holder, 'mcp').length;
  return (
    <>
      <Seg className="mb-3" value={kind} list={[['skill', `Skill · ${skills}`], ['mcp', `MCP · ${servers}`]]} onChange={onKind} />
      <KindItems holder={holder} kind={kind} />
    </>
  );
}
/** The pages below `holder.at`; `children` is the one there itself. */
export function HolderRoutes({holder, more, children}: {holder: Holder; more?: React.ReactNode; children: React.ReactNode}) {
  return (
    <Routes>
      <Route index element={children} />
      {(['skill', 'mcp'] as Kind[]).map(kind => <Route key={kind} path={kind} element={<List holder={holder} kind={kind} />} />)}
      {(['skill', 'mcp'] as Kind[]).map(kind => <Route key={kind} path={`${kind}/add`} element={<Add key={kind} holder={holder} kind={kind} />} />)}
      {more}
      <Route path="*" element={<Navigate to={holder.at} replace />} />
    </Routes>
  );
}

export function KindItems({holder, kind}: {holder: Holder; kind: Kind}) {
  const items = useHeld(holder, kind), users = useUsers(holder.pack?.id), {pack, bot} = holder;
  const onComputer = useStore(s => Boolean(bot && s.bots[bot]?.machine_id)), {data, error, reload} = useLoad<BotStock>(onComputer ? `/bots/${bot}/inventory` : null);
  const state = (name: string) => data?.inventory?.items.find(i => i.source === 'pack' && i.kind === kind && i.name === name && !['ready', 'unknown'].includes(i.state));
  const remove = async (id: string, name: string) => {
    if (!pack || (users > 1 && !await ask({title: `从“${pack.name}”移除 ${name}？`, body: `${users} 个 Bot 使用该能力包。`, yes: '移除'}))) return;
    await attempt(savePack(pack, {items: pack.items.filter(i => i !== id)}));
  };
  return (
    <>
      {items.length ? <Card>{items.map(a => {
        const lacks = a.secrets.some(x => !x.set), why = lacks ? '缺少密钥' : state(a.name)?.note;
        return <Row s key={a.id} chev={!pack} to={`${UP}/${a.id}`} t={a.name} sub={why ? <span className="warn">{why}</span> : undefined} right={pack ? <Ic icon={X} label={`移除 ${a.name}`} onClick={() => void remove(a.id, a.name)} /> : undefined} />;
      })}</Card> : <Empty>暂无 {NAME[kind]}</Empty>}
      {kind === 'mcp' ? data?.problems.filter(p => p.code === 'own_servers').map(p => <p key={p.code} className="words warn pt-3">{p.text}</p>) : null}
      {error ? <Pending of={{data, error, reload}} /> : null}
      {data?.inventory ? <Own items={data.inventory.items.filter(i => OWN[kind].includes(i.kind) && i.source !== 'pack')} /> : null}
      {data?.inventory?.unread.includes(kind) ? <p className="words pt-3">无法读取程序自带的 {NAME[kind]}</p> : null}
    </>
  );
}

function List({holder, kind}: {holder: Holder; kind: Kind}) {
  const go = useNavigate(), {at} = holder;
  return (
    <Page title={NAME[kind]} up={at} right={<Ic icon={Plus} label={`添加 ${NAME[kind]}`} onClick={() => go(`${at}/${kind}/add`)} />}>
      <KindItems holder={holder} kind={kind} />
    </Page>
  );
}
const OWN: Record<Kind, Array<StockItem['kind']>> = {skill: ['skill', 'plugin'], mcp: ['mcp', 'app', 'tool']};
/** What the program has without a pack, as it said the last time it worked. */
function Own({items}: {items: StockItem[]}) {
  const [open, setOpen] = useState(false);
  return items.length ? (
    <><Sec n={items.length} open={open} onToggle={() => setOpen(!open)}>程序自带</Sec>{open ? <Card>{items.map(i => <Row s wrap key={i.kind + i.source + i.name} t={i.name} sub={i.note} right={i.state === 'failed' || i.state === 'missing' ? <span className="warn">未连接</span> : SOURCES.find(([id]) => id === i.source)?.[1]} />)}</Card> : null}</>
  ) : null;
}

interface Found { id: string; kind: Kind; name: string; about: string; license: string; from: string[]; needs: string[]; wrong: string | null }
const SKILL = '---\nname: \ndescription: \n---\n\n', SERVER = '{\n  "name": "",\n  "about": "",\n  "launch": {"command": "", "args": [], "env": {}}\n}';
const bodyOf = (kind: Kind, text: string) => { if (kind === 'skill') return {body: {text}}; try { const {launch, ...rest} = JSON.parse(text); return {...rest, body: {launch}}; } catch { throw new ApiError('格式错误', 422, 'invalid'); } };

/** From what I have, or from a computer: chosen, taken in and put together in one step. */
function Add({holder, kind}: {holder: Holder; kind: Kind}) {
  const {bot, pack, mine, at} = holder, leave = useLeave(), [busy, run] = useBusy();
  const machines = useMyMachines().filter(m => m.online), own = useStore(s => (bot ? s.bots[bot]?.machine_id : null)), [chosen, setChosen] = useState(''), machine = machines.find(m => m.id === (chosen || own)) ?? machines[0];
  const held = useHeld(holder, kind), all = useHeld({at, mine: true}, kind), rest = mine ? [] : all.filter(a => !held.includes(a));
  const [ids, setIds] = useState<string[]>([]), {data, error, loading, reload} = useLoad<{items: Found[]}>(machine ? `/machines/${machine.id}/ask` : null, {op: 'library.scan'});
  const items = (data?.items ?? []).filter(f => f.kind === kind), places = [...new Set(items.flatMap(f => f.from))];
  const flip = (id: string) => setIds(old => (old.includes(id) ? old.filter(x => x !== id) : [...old, id]));
  const list = mine ? `${at}/${kind}` : kind === 'mcp' ? `${at}?tab=mcp` : at, add = async () => {
    const known = ids.filter(id => rest.some(a => a.id === id)), found = ids.filter(id => !known.includes(id));
    if (known.length && !await attempt(give(holder, known))) return;
    if (found.length && !await licensed(unlicensed => api('POST', `/machines/${machine.id}/abilities`, {ids: found, unlicensed, bot_id: bot, pack_id: bot ? undefined : pack?.id}))) return;
    leave(list);
  };
  const write = () => editText({title: kind === 'skill' ? '编写 Skill' : '填写 MCP', value: kind === 'skill' ? SKILL : SERVER, max: 100_000, lines: 14, save: async text => {
    const {id} = await api<{id: string}>('POST', '/abilities', bodyOf(kind, text));
    await give(holder, [id]);
    leave(list);
  }});
  return (
    <Page title={`添加 ${NAME[kind]}`} up={list} right={ids.length ? <Btn kind="main" size="sm" disabled={busy} onClick={() => void run(add)}>添加 {ids.length} 个</Btn> : null}>
      <Card>
        {machine ? <Row s chev={machines.length > 1} t="电脑" right={machine.name} onClick={machines.length > 1 ? () => pickOne({title: '电脑', value: machine.id, list: machines.map(m => ({value: m.id, name: m.name})), done: id => { setIds(old => old.filter(x => rest.some(a => a.id === x))); setChosen(id); }}) : undefined} /> : <Row s t="电脑" right="暂无在线电脑" />}
        <Row s chev t={kind === 'skill' ? '编写 Skill' : '手动填写'} onClick={write} />
      </Card>
      {rest.length ? <><Label>我的 {NAME[kind]}</Label><Card inset={44}>{rest.map(a => <Row s key={a.id} lead={<Tick on={ids.includes(a.id)} />} t={a.name} onClick={() => flip(a.id)} />)}</Card></> : null}
      {error || loading ? <Pending of={{error, reload}} text="正在查找…" /> : data && !items.length ? <Empty>这台电脑上没有 {NAME[kind]}</Empty> : null}
      {places.map(place => (
        <div key={place}><Label>{place}</Label><Card inset={44}>{items.filter(f => f.from.includes(place)).map(f => {
          const has = held.some(a => a.name === f.name);
          return <Row s wrap key={f.id} lead={<Tick on={has || ids.includes(f.id)} />} t={f.name} sub={f.wrong ? <span className="warn">{f.wrong}</span> : undefined}
            right={has ? '已添加' : f.needs.length ? <span className="warn">需要密钥</span> : undefined} onClick={f.wrong || has ? undefined : () => flip(f.id)} />;
        })}</Card></div>
      ))}
      <Gap />
    </Page>
  );
}
/** `:id` of the page of a pack or a Bot. */
export const useId = () => useParams().id ?? '';
