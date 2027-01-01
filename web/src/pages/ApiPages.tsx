import {useEffect, useState} from 'react';
import {Navigate, Route, Routes, useNavigate, useParams} from 'react-router-dom';
import {ChartNoAxesColumn, Cloud, Ellipsis, Plus, RefreshCw, Trash2} from 'lucide-react';
import {api, randomId} from '@/api';
import {useLoad} from '@/lib/load';
import {when} from '@/lib/time';
import type {Api, Person} from '@/protocol';
import {modelsOf, nameOf, useApis, whyOf} from '@/sync/select';
import {useStore} from '@/sync/store';
import {Pending} from '@/ui/Pending';
import {Btn, Card, Empty, Ic, Label, Page, Row, Seg, Sq, Tick, Toggle} from '@/ui/parts';
import {ask, attempt, Menu, notify, openPopup, Popup, useBusy, useClose} from '@/ui/popups';
import {editName, pickOne} from '@/ui/edit';

export default function ApiPages() {
  return <Routes><Route index element={<List />} /><Route path="usage" element={<Usage />} /><Route path=":id" element={<One />} /><Route path="*" element={<Navigate to="/me/apis" replace />} /></Routes>;
}
const PROTOCOL = {openai: 'OpenAI 格式', anthropic: 'Anthropic 格式'};
const stateOf = (a: Api) => (!a.enabled ? '已停用' : a.problem ? whyOf(a.problem) : '');
const leftOf = (a: Api) => (a.balance ? (a.balance.left === null ? '不限' : `${a.balance.left.toFixed(2)} ${a.balance.unit}`) : '');

/** From wherever one is missing. `own`: one whose address is typed in. */
export const addApi = (own?: 'own') => { openPopup(<Edit own={own === 'own'} />); };
function List() {
  const list = useApis();
  return (
    <Page title="模型 API" up="/me">
      {list.map(a => <Row chev key={a.id} to={`/me/apis/${a.id}`} lead={<Sq icon={Cloud} />} t={a.name} sub={stateOf(a) ? <span className="warn">{stateOf(a)}</span> : `${modelsOf(a).length} 个模型`} right={leftOf(a)} />)}
      <Row chev lead={<Sq icon={Plus} />} t={<span className="tint">添加</span>} label="添加" onClick={() => addApi()} />
      <Row chev to="/me/apis/usage" lead={<Sq icon={ChartNoAxesColumn} />} t="用量" />
    </Page>
  );
}

/** Services whose address nobody should have to look up, and where each gives out its keys. */
export const KNOWN = [
  {name: 'DeepSeek', base_url: 'https://api.deepseek.com/v1', keys: 'https://platform.deepseek.com/api_keys'},
  {name: 'Kimi', base_url: 'https://api.moonshot.cn/v1', keys: 'https://platform.moonshot.cn/console/api-keys'},
  {name: '智谱', base_url: 'https://open.bigmodel.cn/api/paas/v4', keys: 'https://bigmodel.cn/usercenter/proj-mgmt/apikeys'},
  {name: '通义千问', base_url: 'https://dashscope.aliyuncs.com/compatible-mode/v1', keys: 'https://bailian.console.aliyun.com/'},
  {name: 'OpenRouter', base_url: 'https://openrouter.ai/api/v1', keys: 'https://openrouter.ai/settings/keys'},
];
const OWN = '自定义';
const draftOf = (a: Api) => ({name: a.name, protocol: a.protocol, base_url: a.base_url ?? '', typed: a.models.filter(m => m.typed).map(m => m.id), chosen: a.chosen, balance_from: a.balance_from ?? null});
function Edit({old, own: typing}: {old?: Api; own?: boolean}) {
  const [draft, setDraft] = useState(() => (old ? draftOf(old) : {name: '', protocol: 'openai' as Api['protocol'], base_url: '', typed: [] as string[], chosen: null, balance_from: null})), [key, setKey] = useState(''), [typed, setTyped] = useState(draft.typed.join('，'));
  const [balPath, setBalPath] = useState(draft.balance_from?.path ?? ''), [balField, setBalField] = useState(draft.balance_from?.field ?? ''), [balUnit, setBalUnit] = useState(draft.balance_from?.unit ?? '');
  const [service, setService] = useState(old || typing ? OWN : ''), own = service === OWN;
  const choose = () => pickOne({title: '选择服务商', value: service, list: [...KNOWN.map(k => ({value: k.name, name: k.name})), {value: OWN, name: OWN, sub: '自己填写地址'}], done: name => { const k = KNOWN.find(x => x.name === name); setService(name); setDraft({...draft, protocol: 'openai', name: k?.name ?? '', base_url: k?.base_url ?? ''}); }});
  const [client_id] = useState(() => randomId()), close = useClose(), [busy, run] = useBusy();
  const balance_from = balPath.trim() || balField.trim() ? {path: balPath.trim(), field: balField.trim(), unit: balUnit.trim()} : null;
  const whole = {...draft, ...(key || !old ? {key} : {}), typed: typed.split(/[\s,，]+/).filter(Boolean), balance_from}, ready = draft.name.trim() && draft.base_url.trim();
  const test = () => void run(() => attempt(api<{models: unknown[]; open: boolean}>('POST', '/apis/test', {id: old?.id, draft: whole}).then(r => { notify(`可用，共 ${r.models.length} 个模型${r.open ? '。该服务的模型列表无需密钥，密钥有效性将在使用时验证' : ''}`); }), undefined, '正在测试…'));
  const save = () => void run(async () => { if (await attempt(old ? api('PATCH', `/apis/${old.id}`, {draft: whole}) : api('POST', '/apis', {...whole, client_id}), old ? '已保存' : '已添加', '正在连接…')) close(); });
  return (
    <Popup title={old ? '修改' : '添加模型 API'} action={<Btn kind="main" disabled={!ready || busy} onClick={save}>{old ? '保存' : '添加'}</Btn>}>
      <div className="flex flex-col gap-2.5 pb-3">
        {old ? null : <Card><Row s chev t="服务商" right={service || '选择'} onClick={choose} /></Card>}
        {own ? <>{old ? null : <input className="field" value={draft.name} onChange={e => setDraft({...draft, name: e.target.value})} placeholder="名称" aria-label="名称" maxLength={40} />}
        <Seg value={draft.protocol} list={Object.entries(PROTOCOL) as Array<[Api['protocol'], string]>} onChange={protocol => setDraft({...draft, protocol})} />
        <input className="field" value={draft.base_url} onChange={e => setDraft({...draft, base_url: e.target.value})} placeholder="地址，例如 https://api.example.com/v1" aria-label="地址" autoCapitalize="none" spellCheck={false} /></> : null}
        <input className="field" type="password" value={key} onChange={e => setKey(e.target.value)} placeholder={old ? '密钥，留空则不修改' : '密钥'} aria-label="密钥" autoComplete="new-password" />
        {own ? <><input className="field" value={typed} onChange={e => setTyped(e.target.value)} placeholder="模型名，无法读取列表时填写" aria-label="模型名" autoCapitalize="none" spellCheck={false} />
        <input className="field" value={balPath} onChange={e => setBalPath(e.target.value)} placeholder="自定义余额路径（可选），如 /my/balance" aria-label="自定义余额路径" autoCapitalize="none" spellCheck={false} />
        {balPath.trim() || balField.trim() ? <div className="flex gap-2">
          <input className="field flex-1" value={balField} onChange={e => setBalField(e.target.value)} placeholder="余额字段，如 data.left" aria-label="余额字段" autoCapitalize="none" spellCheck={false} />
          <input className="field w-20" value={balUnit} onChange={e => setBalUnit(e.target.value)} placeholder="单位" aria-label="余额单位" maxLength={10} />
        </div> : null}</> : null}
        <Btn disabled={!ready || busy} onClick={test}>测试</Btn>
      </div>
    </Popup>
  );
}

function One() {
  const {id = ''} = useParams(), a = useStore(s => s.apis[id]), go = useNavigate(), [busy, run] = useBusy(), path = `/apis/${id}`, there = Boolean(a && !a.removed);
  useEffect(() => { if (there) void api('POST', `${path}/balance`, {}).catch(() => {}); }, [there, path]);
  if (!a || a.removed) return <Page up="/me/apis"><Empty>该模型 API 已不存在</Empty></Page>;
  const shown = modelsOf(a), pick = (model: string) => { const now = shown.map(m => m.id), next = now.includes(model) ? now.filter(x => x !== model) : [...now, model]; void attempt(api('PATCH', path, {draft: {...draftOf(a), chosen: next.length === a.models.length ? null : next}})); };
  const remove = async () => {
    let used = {bots: 0};
    if (!await attempt(api<typeof used>('GET', path).then(r => { used = r; }))) return;
    if (await ask({title: `删除 ${a.name}？`, body: used.bots ? `有 ${used.bots} 个 Bot 正在使用，删除后需重新选择模型 API。` : '当前没有 Bot 使用。', yes: '删除'}) && await attempt(api('DELETE', path), '已删除')) go('/me/apis', {replace: true});
  };
  const more = <Menu trigger={<Ic icon={Ellipsis} label="更多" />} items={() => [{icon: RefreshCw, label: '重新读取模型', off: busy, on: () => void run(() => attempt(api('POST', `${path}/refresh`, {}), '已更新'))}, {icon: Trash2, label: '删除', danger: true, on: () => void remove()}]} />;
  return (
    <Page title={a.name} onTitle={() => editName(a.name, name => api('PATCH', path, {draft: {...draftOf(a), name}}))} up="/me/apis" right={more}>
      {stateOf(a) ? <p className="words"><span className="warn">{stateOf(a)}</span>{a.detail ? `：${a.detail}` : ''}</p> : null}
      <Card>
        <Row s chev t="地址和密钥" sub={`${PROTOCOL[a.protocol]}，${a.base_url}`} onClick={() => openPopup(<Edit old={a} />)} />
        <Row s chev t="余额" sub={a.balance ? `${when(a.balance.at)}读取` : undefined} right={leftOf(a) || '查询'} onClick={() => void run(() => attempt(api('POST', `${path}/balance`, {now: true})))} />
        <Row s t="启用" right={<Toggle on={a.enabled} label="启用" onChange={enabled => attempt(api('PATCH', path, {enabled}))} />} />
      </Card>
      <Label>模型</Label>
      <Card inset={44}>{a.models.map(m => <Row s key={m.id} lead={<Tick on={shown.some(x => x.id === m.id)} />} t={m.name} sub={m.name === m.id ? undefined : m.id} onClick={() => pick(m.id)} />)}</Card>
    </Page>
  );
}

interface Used { api_id: string; api: string; mine: boolean; model: string; user_id: string; bot_id: string | null; runs: number; unknown: number; input: number; output: number; cached: number }
const count = (n: number) => (n >= 1e4 ? `${(n / 1e4).toFixed(1)} 万` : String(n));
function Usage() {
  const [days, setDays] = useState(30), [since, setSince] = useState(() => Date.now() - 30 * 864e5), {data, error, reload} = useLoad<{rows: Used[]; people: Person[]}>(`/usage?since=${since}`), s = useStore();
  const who = (r: Used) => [data?.people.find(p => p.id === r.user_id)?.name ?? '', r.bot_id ? s.bots[r.bot_id]?.name ?? nameOf(s, r.bot_id) : ''].filter(Boolean).join('，');
  return (
    <Page title="用量" up="/me/apis">
      <Seg value={days} list={[[1, '24 小时'], [7, '7 天'], [30, '30 天']]} onChange={n => { setDays(n); setSince(Date.now() - n * 864e5); }} />
      <div className="h-3" />
      {data?.rows.length ? <Card>{data.rows.map((r, i) => <Row s key={i} t={r.model} sub={`${r.api}，${who(r)}，${r.runs} 次`} right={`读 ${count(r.input)}，写 ${count(r.output)}`} />)}</Card> : data ? <Empty>该时段无用量</Empty> : null}
      <Pending of={{data, error, reload}} />
    </Page>
  );
}
