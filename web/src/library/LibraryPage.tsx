import {Route, useNavigate, useParams} from 'react-router-dom';
import {Plus} from 'lucide-react';
import {api, ApiError} from '@/api';
import {useLoad} from '@/lib/load';
import type {AbilityDetail, Pack} from '@/protocol';
import {nameOf, useProposed} from '@/sync/select';
import {useStore} from '@/sync/store';
import {editName, editText, pickOne} from '@/ui/edit';
import {Face} from '@/ui/Face';
import {Pending} from '@/ui/Pending';
import {Btn, Card, Empty, Gap, Ic, Label, Page, Row, Toggle} from '@/ui/parts';
import {ask, attempt, useBusy} from '@/ui/popups';
import {HolderRoutes, HolderTabs, KindRows, useId, useKindTab} from './Items';
import {NAME, newPack, savePack, UP, useHeld, usePacks, useUsers} from './parts';

// All my packs, skills and MCP servers. Packs are the parent; the library of skills and MCP sits below.

const MINE = {at: UP, mine: true};

export default function LibraryPages() {
  return (
    <HolderRoutes holder={MINE} more={<><Route path="pack/:id/*" element={<PackPage />} /><Route path=":id" element={<AbilityPage />} /></>}>
      <List />
    </HolderRoutes>
  );
}

function List() {
  const s = useStore(), go = useNavigate(), proposed = useProposed(), packs = usePacks();
  const add = () => editText({title: '新建能力包', value: '', max: 30, hint: '名称', save: name => newPack(name).then(id => go(`${UP}/pack/${id}`))});
  return (
    <Page title="能力包" up="/me" right={<Ic icon={Plus} label="新建能力包" onClick={add} />}>
      {proposed.length ? <><Label>Bot 提议</Label><Card inset={62}>{proposed.map(a => <Row chev key={a.id} to={`${UP}/${a.id}`} lead={<Face id={a.proposed_by ?? ''} size={40} still />} t={a.name} sub={`${nameOf(s, a.proposed_by)}：${a.why || a.about}`} />)}</Card><Gap /></> : null}
      <Label>能力包</Label>
      {packs.length ? <Card>{packs.map(p => <PackLine key={p.id} pack={p} />)}</Card> : <Empty>暂无能力包</Empty>}
      <Label>能力库</Label>
      <KindRows holder={MINE} prefix="全部 " />
    </Page>
  );
}
function PackLine({pack}: {pack: Pack}) {
  const n = useUsers(pack.id), holder = {at: `${UP}/pack/${pack.id}`, pack}, skills = useHeld(holder, 'skill').length, mcps = useHeld(holder, 'mcp').length;
  return <Row s chev to={`${UP}/pack/${pack.id}`} t={pack.name} sub={`${skills} 个 Skill，${mcps} 个 MCP`} right={n ? `${n} 个 Bot` : '未使用'} />;
}

function AbilityPage() {
  const {id = ''} = useParams(), s = useStore(), go = useNavigate(), a = s.abilities[id], [busy, run] = useBusy(), {data, error, reload} = useLoad<AbilityDetail>(a && !a.removed ? `/abilities/${id}` : null), path = `/abilities/${id}`;
  if (!a || a.removed) return <Page title="能力包" up={UP}><Empty>已删除</Empty></Page>;
  const change = (what: object) => attempt(api('PATCH', path, what)).then(ok => { if (ok) void reload(); return ok; });
  const main = data?.body.files?.find(f => f.path === 'SKILL.md');
  const decode = (b64: string) => { try { return new TextDecoder().decode(Uint8Array.from(atob(b64), c => c.charCodeAt(0))); } catch { return ''; } };
  const text = main ? decode(main.data) : JSON.stringify(data?.body ?? {}, null, 2);
  const remove = async () => { if (await ask({title: `删除 ${a.name}？`, body: '将同时从相关能力包中移除，并删除密钥。', yes: '删除'}) && await attempt(api('DELETE', path))) go(UP, {replace: true}); };
  // Taken in for the Bot that asked for it.
  const by = s.bots[a.proposed_by ?? ''], into = s.packs[by?.pack_id ?? ''];
  const accept = async () => {
    const at = {id: ''};
    if (await attempt(api<{id: string}>('POST', `${path}/accept`).then(async r => { at.id = r.id; if (by) await api('POST', `/bots/${by.id}/abilities`, {ids: [r.id]}); }), '已接受')) go(`${UP}/${at.id}`, {replace: true});
  };
  return (
    <Page title={a.name} up={UP}>
      <p className="words pb-3">{a.about}</p>
      {a.proposed_by ? <div className="pairbtn pb-3"><Btn onClick={() => void remove()}>拒绝</Btn><Btn kind="main" disabled={busy} onClick={() => void run(accept)}>接受</Btn></div> : null}
      <Card>
        {by ? <Row s t="添加到" right={into && !into.removed ? into.name : `新建能力包“${by.name}”`} /> : null}
        <Row s t="许可证" right={a.license || '未填写'} />
        {a.source ? <Row s t="来自" right={a.source} /> : null}
        {a.only_for ? <Row s t="适用范围" right={a.only_for} /> : null}
        {a.kind === 'mcp' ? <Row s wrap t="仅查询，不做修改" sub="开启后，只读的 Bot 也可使用，且无需确认" right={<Toggle on={a.looks} label="仅查询" onChange={looks => change({looks})} />} /> : null}
        {data && data.versions.length > 1 ? <Row s chev t="版本" right={String(a.version)} onClick={() => pickOne({title: '选择版本', value: a.version, list: data.versions.map(v => ({value: v.version, name: `版本 ${v.version}`})), done: version => change({version})})} /> : null}
      </Card>
      {a.secrets.length ? <><Label>密钥</Label><Card>{a.secrets.map(x => <Row s chev key={x.name} t={x.name} right={x.set ? '已填' : <span className="warn">未填写</span>} onClick={() => editText({title: x.name, value: '', type: 'password', max: 20_000, save: value => api('PUT', `${path}/secrets/${encodeURIComponent(x.name)}`, {value})})} />)}</Card></> : null}
      <Label>内容</Label>
      {data ? <div className="box"><div className="code">{text}</div></div> : <Pending of={{error, reload}} />}
      {a.builtin || a.proposed_by ? null : <Card>
        {data ? <Row s chev t="修改" onClick={() => editText({title: a.name, value: text, max: 200_000, lines: 16, save: async next => {
          let body: object;
          if (a.kind === 'skill') {
            body = {files: [...(data.body.files ?? []).filter(f => f !== main), {path: 'SKILL.md', data: btoa(Array.from(new TextEncoder().encode(`${next}\n`), b => String.fromCharCode(b)).join(''))}]};
          } else {
            try { body = {launch: JSON.parse(next)}; } catch { throw new ApiError('格式错误', 422, 'invalid'); }
          }
          await api('PATCH', path, {body}); void reload();
        }})} /> : null}
        <Row s danger t="删除" onClick={() => void remove()} />
      </Card>}
    </Page>
  );
}

function PackPage() {
  const id = useId(), pack = useStore(s => s.packs[id]), go = useNavigate(), at = `${UP}/pack/${id}`, [kind, setKind] = useKindTab();
  if (!pack || pack.removed) return <Page title="能力包" up={UP}><Empty>该能力包已删除</Empty></Page>;
  const holder = {at, pack};
  const remove = async () => { if (await ask({title: `删除 ${pack.name}？`, yes: '删除'}) && await attempt(api('DELETE', `/packs/${id}`))) go(UP, {replace: true}); };
  return (
    <HolderRoutes holder={holder}>
      <Page title={pack.name} onTitle={() => editName(pack.name, name => savePack(pack, {name}), {max: 30})} up={UP} right={<Ic icon={Plus} label={`添加 ${NAME[kind]}`} onClick={() => go(`${at}/${kind}/add`)} />}>
        <HolderTabs holder={holder} kind={kind} onKind={setKind} />
        <Gap />
        <Card><Row s danger t="删除能力包" onClick={() => void remove()} /></Card>
      </Page>
    </HolderRoutes>
  );
}
