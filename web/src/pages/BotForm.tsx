import {useEffect, useState, type ReactNode} from 'react';
import type {NavigateFunction} from 'react-router-dom';
import {api} from '@/api';
import {limitText, pickLimit} from '@/chat/compact';
import {ModelBox, PermissionList} from '@/chat/pickers';
import type {Account, Api, Bot, Harness, Machine, Permission, SharedMachine} from '@/protocol';
import {fileName, modelName, modelsOf, nameOf, PERMISSIONS, sizeOf, useApis, type S} from '@/sync/select';
import {useStore} from '@/sync/store';
import {editText, pickOne} from '@/ui/edit';
import {BotFace, COLORS, randomFace, SHAPES} from '@/ui/Face';
import {Btn, Card, FaceEdit, Label, Row, Tick} from '@/ui/parts';
import {attempt, openPopup, Popup, useBusy, useClose} from '@/ui/popups';
import {PackRow} from '@/library/PackRow';
import {pickDirectory} from './Directory';
import {firstPath, hasBots, namePath} from './start/guide';

const PERSONA_HINT = '例如：帮我们家记账、排日程，说话简短', MOST_PERSONA = 4000;
/** Who it is, in the words of its owner; nobody else changes or sees it. */
export const editPersona = (bot: Bot) => editText({title: '人设', value: bot.persona, max: MOST_PERSONA, lines: 6, empty: true, hint: PERSONA_HINT, note: '仅自己可见，请勿填写隐私信息。', save: persona => api('PATCH', `/bots/${bot.id}`, {persona})});

// How a Bot looks and runs: the same rows when it is made and on its page later.

export interface Setup { machine_id: string | null; harness: string | null; api_id: string | null; account?: string | null; directory: string | null; model: string | null; effort: string | null; context_limit?: number | null; permission: Permission }
const STATES: Partial<Record<Harness['state'], string>> = {signed_out: '未登录', missing_part: '缺少组件', failed: '无法启动', checking: '正在检查'};
const ACCOUNT_STATES: Partial<Record<Account['state'], string>> = {signed_out: '未登录', signing_in: '正在登录', checking: '正在检查'};
export const stateText = (h: Harness) => STATES[h.state] ?? '';
export const accountName = (a: Account) => a.name || (a.id === '' ? '电脑默认登录' : '未命名账户');
export const accountStateText = (state: Account['state']) => ACCOUNT_STATES[state] ?? '';

type Runs = Machine | SharedMachine;
const lent = (m: Runs | undefined): m is SharedMachine => Boolean(m && 'owner_id' in m);
interface Place { key: string; name: string; sub: string; setup: () => Setup }
/** Where a Bot can run: my computers, those friends share with me, and my model APIs. */
const placesIn = (s: S): Place[] => {
  const own = Object.values(s.machines).filter(m => !m.removed), shared = Object.values(s.shared).filter(m => !m.revoked), apis = Object.values(s.apis).filter(a => !a.removed && a.enabled && modelsOf(a).length);
  const computers = [...own, ...shared].filter(firstOf).map(m => ({m, there: m.online && firstOf(m).state === 'ready'})).sort((a, b) => Number(b.there) - Number(a.there));
  return [
    ...computers.map(({m}) => ({key: m.id, name: m.name, sub: `${lent(m) ? `${nameOf(s, m.owner_id)}分享的，` : ''}${m.online ? '在线' : '离线'}`, setup: () => onComputer(m)})),
    ...(apis.length ? [{key: '', name: '我的模型 API', sub: apis.map(a => a.name).join('、'), setup: () => onApi(apis[0])}] : []),
  ];
};
const useBotPlaces = () => placesIn(useStore());
/** A Bot on the computer of a friend is mine, and that friend pays and keeps the records. */
export function LentNote({at}: {at: SharedMachine}) {
  const name = useStore(s => nameOf(s, at.owner_id));
  return <p className="words pt-3">使用{name}的额度，对方能看到运行记录。</p>;
}

/** Where and with what it runs, in one line. */
export function useRunText(setup: Pick<Setup, 'machine_id' | 'harness' | 'api_id'> | null) {
  const api = useStore(s => s.apis[setup?.api_id ?? '']), machine: Runs | undefined = useStore(s => s.machines[setup?.machine_id ?? ''] ?? s.shared[setup?.machine_id ?? '']);
  if (!setup?.machine_id) return api?.name ?? '未设置';
  return [machine?.name, machine?.harnesses.find(h => h.id === setup.harness)?.name].filter(Boolean).join('，') || '未设置';
}
/** `change` says what is different; choosing another place or program resets what belonged to the old one. */
export function SetupRows({setup, change, creating, tuning}: {setup: Setup; change: (what: Partial<Setup>) => void; creating?: boolean; /** Only what can be changed where it runs now. */ tuning?: boolean}) {
  const apis = useApis(), shared = useStore(s => s.shared), machines = useStore(s => s.machines), places = useBotPlaces(), chosen = apis.find(a => a.id === setup.api_id), machine: Runs | undefined = machines[setup.machine_id ?? ''] ?? shared[setup.machine_id ?? ''], own = machine?.harnesses.find(h => h.id === setup.harness);
  const lost = lent(machine) && machine.revoked;
  // With an API its models take the place of those the program has.
  const harness = setup.api_id ? {...(own ?? API), models: chosen ? modelsOf(chosen) : [], efforts: []} : own;
  const useApi = (id: string) => change({api_id: id, model: modelsOf(apis.find(a => a.id === id)!)[0]?.id ?? null, effort: null});
  const pickApi = (list: typeof apis, none = false) => pickOne({title: '模型 API', value: setup.api_id ?? '', list: [...(none ? [{value: '', name: '不使用，改用电脑上的账户'}] : []), ...list.map(a => ({value: a.id, name: a.name, sub: a.enabled ? '' : '已停用'}))], done: id => (id ? useApi(id) : change({api_id: null, model: null, effort: null}))});
  const model = setup.model ?? harness?.model ?? null, effort = setup.effort ?? harness?.effort ?? null;
  const visible = (machine?.harnesses ?? []).filter(h => !h.hidden || (!creating && h.id === setup.harness));
  const accounts = lent(machine) ? [] : harness?.accounts ?? [], chosenAccount = accounts.find(a => a.id === (setup.account ?? ''));
  const pickPlace = () => pickOne({title: setup.machine_id ? '电脑' : '在哪里运行', value: lost ? null : setup.machine_id ?? '', list: places.map(p => ({value: p.key, name: p.name, sub: p.sub})), done: key => {
    const next = places.find(p => p.key === key)!.setup(), to = [...Object.values(machines), ...Object.values(shared)].find(m => m.id === key), same = to?.harnesses.some(h => h.id === setup.harness && (!creating || !h.hidden));
    return change(same ? {machine_id: key, directory: null, account: null, ...(to && lent(to) ? {api_id: null, ...(setup.api_id ? {model: null, effort: null} : {})} : {})} : next);
  }});
  const pickHarness = () => pickOne({title: '运行程序', value: setup.harness, list: visible.map(h => ({value: h.id, name: h.name, sub: h.hidden ? '已隐藏' : stateText(h)})), done: id => change({harness: id, account: null, api_id: null, model: null, effort: null, permission: careful(visible.find(h => h.id === id), setup.permission)})});
  const pickAccount = () => pickOne({title: '账户', value: setup.account ?? '', list: accounts.map(a => ({value: a.id, name: accountName(a), sub: [a.id === '' && a.name ? '电脑默认登录' : '', accountStateText(a.state)].filter(Boolean).join('，') || undefined})), done: id => change({account: id || null})});
  const computer = Boolean(setup.machine_id), other = places.length > 1 || lost;
  const where = creating ? null : <Row s chev={other} t={computer ? '电脑' : '在哪里运行'} sub={lost ? <span className="warn">已停止分享</span> : lent(machine) ? '好友分享的电脑' : undefined} right={machine?.name ?? (computer ? '选择电脑' : '我的模型 API')} onClick={other ? pickPlace : undefined} />;
  const size = useStore(s => sizeOf(s, computer ? setup.harness : setup.api_id && 'api', model, setup.api_id));
  if (lost) return <Card>{where}</Card>;
  const usable = lent(machine) ? [] : apis.filter(a => a.mine && own?.apis?.includes(a.protocol));
  const account = accounts.length > 1 ? <Row s chev t="账户" sub={chosenAccount && chosenAccount.state !== 'ready' ? <span className="warn">{accountStateText(chosenAccount.state)}</span> : undefined} right={chosenAccount ? accountName(chosenAccount) : '电脑默认登录'} onClick={pickAccount} /> : null;
  const place = (
    <>
      {where}
      {computer ? <Row s chev t="程序" sub={harness ? <span className="warn">{harness.hidden ? '已隐藏' : stateText(harness)}</span> : undefined} right={harness?.name ?? (setup.harness && !visible.length ? '连接电脑后显示' : '选择程序')} onClick={pickHarness} /> : null}
      {account}
      {!computer ? <Row s chev t="模型 API" right={chosen?.name ?? '选择模型'} onClick={() => pickApi(apis)} /> : usable.length || setup.api_id ? <Row s chev t="模型 API" right={chosen?.name ?? '不使用'} onClick={() => pickApi(usable, true)} /> : null}
    </>
  );
  const directory = !computer || lent(machine) ? null : <Row s chev t="目录" right={setup.directory ? fileName(setup.directory) : '独立文件夹'} onClick={() => pickDirectory({machine: setup.machine_id ?? '', value: setup.directory, none: '不指定，使用独立文件夹', done: directory => change({directory})})} />;
  const models = <Row s chev t="模型" right={modelName(harness, computer ? model : setup.model, computer ? effort : null)} onClick={() => openPopup(<BotModel harness={harness} setup={setup} change={change} />)} />;
  if (tuning) return <Card>{account}{models}</Card>;
  const permission = computer ? <Row s chev t="操作权限" right={PERMISSIONS[setup.permission][0]} onClick={() => openPopup(<PermissionBox harness={harness} setup={setup} change={change} />)} /> : null;
  const note = lent(machine) ? <LentNote at={machine} /> : null;
  if (creating) return <><Card>{place}{models}{directory}{permission}</Card>{note}</>;
  return (
    <>
      <Label>位置</Label><Card>{place}{directory}</Card>{note}
      <Label>默认设置</Label>
      <Card>{models}<Row s chev t="自动压缩" right={limitText(setup.context_limit, size, harness?.shortens)} onClick={() => pickLimit({value: setup.context_limit, size, itself: harness?.shortens, save: async context_limit => change({context_limit})})} /></Card>
      {permission ? <><Label>权限</Label><Card>{permission}</Card></> : null}
    </>
  );
}
interface Box { harness?: Harness; setup: Setup; change: (what: Partial<Setup>) => void }
function BotModel({harness, setup, change}: Box) {
  const [now, setNow] = useState({model: setup.model ?? harness?.model ?? null, effort: setup.effort ?? harness?.effort ?? null});
  return <ModelBox title="模型" harness={harness} {...now} onChange={what => { setNow({...now, ...what}); change(what); }} />;
}
function PermissionBox({harness, setup, change}: Box) {
  const close = useClose();
  return <Popup title="操作权限"><div className="pb-2"><PermissionList harness={harness} value={setup.permission} onChange={permission => { change({permission}); close(); }} /></div></Popup>;
}

export const pickFace = (value: {shape: number; color: number}, done: (value: {shape: number; color: number}) => void) => { openPopup(<FaceBox value={value} done={done} />); };
function FaceBox({value, done}: {value: {shape: number; color: number}; done: (value: {shape: number; color: number}) => void}) {
  const [now, setNow] = useState(value), close = useClose();
  return (
    <Popup title="头像" action={<Btn kind="main" onClick={() => { done(now); close(); }}>好</Btn>}>
      <div className="flex flex-col items-center gap-5 pt-1 pb-4">
        <BotFace {...now} size={88} />
        <div className="grid grid-cols-4 gap-4">{SHAPES.map((_, shape) => <button type="button" key={shape} aria-label={`形状 ${shape + 1}`} aria-pressed={shape === now.shape} className="rounded-2xl p-2 aria-pressed:bg-fill2" onClick={() => setNow({...now, shape})}><BotFace shape={shape} color={now.color} size={44} still /></button>)}</div>
        <div className="grid grid-cols-5 gap-3">{COLORS.map((color, k) => <button type="button" key={color} aria-label={`颜色 ${k + 1}`} aria-pressed={k === now.color} className="tap size-9 rounded-full aria-pressed:shadow-[0_0_0_3px_var(--pop),0_0_0_5px_var(--tint)]" style={{background: color}} onClick={() => setNow({...now, color: k})} />)}</div>
      </div>
    </Popup>
  );
}

/** It asks before it changes anything; a program that cannot ask only reads. */
export const careful = (h?: Harness, now: Permission = 'ask'): Permission => (!h?.permissions.length || h.permissions.includes(now) ? now : h.permissions.includes('read') ? 'read' : h.permissions[0]);
export const firstOf = (machine: Runs) => {
  const shown = machine.harnesses.filter(h => !h.hidden);
  return shown.find(h => h.state === 'ready') ?? shown[0];
};
const API: Harness = {id: 'api', name: '模型 API', version: '', state: 'ready', note: '', models: [], model: null, efforts: [], effort: null, permissions: ['read'], steer: false, ranges: true};
const NONE = {api_id: null, account: null, directory: null, model: null, effort: null};
export const onComputer = (m: Runs, h: Harness = firstOf(m)): Setup => ({...NONE, machine_id: m.id, harness: h.id, permission: careful(h)});
export const onApi = (api: Api): Setup => ({...NONE, machine_id: null, harness: null, api_id: api.id, model: modelsOf(api)[0]?.id ?? null, permission: 'read'});
/** A name is enough: where it runs is found by itself, a computer that is there first. The first Bot, and one that has nowhere to run, is made step by step. */
export function newBot(go: NavigateFunction, on?: Runs, harness: Harness | undefined = on && firstOf(on)) {
  const s = useStore.getState(), given = on && harness;
  if (!hasBots(s) || !(given || placesIn(s).length)) { go(given ? namePath({machine: on.id, harness: harness.id}) : firstPath(s)); return; }
  openPopup(<NewBot go={go} begin={given ? onComputer(on, harness) : null} />);
}
export interface BotDraft { name: string; persona: string; face: {shape: number; color: number} }
export const useBotDraft = () => useState<BotDraft>(() => ({name: '', persona: '', face: randomFace()}));
/** Who it is: its face, its name and, below what else is asked, its persona. */
export function BotFields({draft, change, label, children}: {draft: BotDraft; change: (draft: BotDraft) => void; label?: string; children?: ReactNode}) {
  const {name, persona, face} = draft;
  return (
    <>
      <div className="my-2 flex justify-center"><FaceEdit onClick={() => pickFace(face, next => change({...draft, face: next}))}><BotFace {...face} mood={name.trim() ? 'done' : 'idle'} size={80} /></FaceEdit></div>
      <div>{label ? <Label>{label}</Label> : null}<input className="field" value={name} onChange={e => change({...draft, name: e.target.value})} maxLength={40} placeholder="名称" aria-label="名称" autoFocus /></div>
      {children}
      <div><Label>人设（选填）</Label><textarea className="field" rows={3} value={persona} onChange={e => change({...draft, persona: e.target.value})} maxLength={MOST_PERSONA} placeholder={PERSONA_HINT} aria-label="人设" /></div>
    </>
  );
}
export const runsOn = (setup: Setup | null) => Boolean(setup && (setup.harness || (setup.api_id && setup.model)));
export const makeBot = ({name, persona, face}: BotDraft, setup: Setup, pack_id: string | null = null) =>
  api<{id: string; chat_id: string}>('POST', '/bots', {...face, ...setup, pack_id, name: name.trim(), persona: persona.trim(), joinable: false});
function NewBot({go, begin}: {go: NavigateFunction; begin: Setup | null}) {
  const [draft, setDraft] = useBotDraft(), places = useBotPlaces(), [chosen, setSetup] = useState(begin), [pack, setPack] = useState<string | null>(null), close = useClose(), [busy, run] = useBusy();
  const setup = chosen ?? places[0]?.setup() ?? null, borrowed = useStore(s => s.shared[setup?.machine_id ?? '']), runs = useRunText(setup), ready = draft.name.trim() && runsOn(setup);
  const make = () => void run(async () => {
    let chat = '';
    if (await attempt(makeBot(draft, setup!, pack).then(r => { chat = r.chat_id; }))) { close(); go(`/chat/${chat}`); }
  });
  return (
    <Popup title="新建 Bot" action={<Btn kind="main" disabled={!ready || busy} onClick={make}>创建</Btn>}>
      <div className="flex flex-col gap-2.5 pb-3">
        <BotFields draft={draft} change={setDraft} />
        {setup ? <div><Card><Row s chev t="运行" right={runs} onClick={() => openPopup(<RunBox setup={setup} pack={pack} change={(next, abilities) => { setSetup(next); setPack(abilities); }} />)} /></Card>{borrowed ? <LentNote at={borrowed} /> : null}</div> : null}
      </div>
    </Popup>
  );
}
function RunBox({setup: first, pack: firstPack, change}: {setup: Setup; pack: string | null; change: (setup: Setup, pack: string | null) => void}) {
  const places = useBotPlaces(), [setup, setSetup] = useState(first), [pack, setPack] = useState(firstPack);
  useEffect(() => change(setup, pack), [setup, pack]);   // eslint-disable-line react-hooks/exhaustive-deps -- only what was chosen here
  return (
    <Popup title="运行">
      <div className="flex flex-col gap-2.5 pb-3">
        {places.length > 1 ? <Card inset={44}>{places.map(p => { const on = p.key === (setup.machine_id ?? ''); return <Row s key={p.key} lead={<Tick on={on} />} t={p.name} sub={p.sub} onClick={on ? undefined : () => setSetup(p.setup())} />; })}</Card> : null}
        <div><SetupRows setup={setup} creating change={what => setSetup(old => ({...old, ...what}))} /></div>
        <Card><PackRow value={pack} change={setPack} /></Card>
      </div>
    </Popup>
  );
}
