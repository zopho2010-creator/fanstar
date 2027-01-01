import {useState} from 'react';
import {Plus, Sparkles} from 'lucide-react';
import {api} from '@/api';
import {useLoad} from '@/lib/load';
import type {Run, RunPart} from '@/protocol';
import {useStore} from '@/sync/store';
import {editText} from '@/ui/edit';
import {Pending} from '@/ui/Pending';
import {Btn, Card, Label, Row, Tick} from '@/ui/parts';
import {notify, openPopup, Popup, useBusy, useClose} from '@/ui/popups';
import {licensed, newPack, usePacks, useUsers} from './parts';

const bare = (name: string) => name.split(':').at(-1) ?? name;

/** Skills of the computer that were used in this run and are in no pack: only the owner of the Bot can add them. */
export function UsedSkills({run, parts}: {run: Run; parts: RunPart[]}) {
  const mine = useStore(s => Boolean(s.bots[run.bot_id])), all = useStore(s => s.abilities), packs = usePacks();
  if (!mine) return null;
  const packed = new Set(packs.flatMap(p => p.items).map(id => all[id]?.name));
  const names = [...new Set(parts.flatMap(({body}) => (body.kind === 'step' && body.source?.kind === 'skill' && body.source.source === 'machine' ? [body.source.name] : [])))].filter(n => !packed.has(bare(n)));
  return names.length ? <div className="jobpart">{names.map(name => <div key={name} className="jobrow"><Sparkles className="i dim" /><span className="cut flex-1">{bare(name)}</span><Btn size="sm" onClick={() => openPopup(<Keep run={run} name={name} />)}>添加到能力包</Btn></div>)}</div> : null;
}

interface Seen { id: string; name: string; license: string; source: string; scripts: number; names: string[]; text: string; wrong: string | null }
const OWN = '';
function Keep({run, name}: {run: Run; name: string}) {
  const close = useClose(), [busy, start] = useBusy(), packs = usePacks(), bot = useStore(s => s.bots[run.bot_id]), path = `/runs/${run.id}/skills/${encodeURIComponent(name)}`;
  const {data, error, reload} = useLoad<Seen>(path), has = packs.find(p => p.id === bot?.pack_id), [to, setTo] = useState(has?.id ?? OWN);
  const add = async () => { if (data && await licensed(unlicensed => api('POST', path, {id: data.id, unlicensed, ...(to === OWN ? {bot_id: run.bot_id} : {pack_id: to})}))) { close(); notify('已添加'); } };
  return (
    <Popup title="添加到能力包" action={<Btn kind="main" disabled={busy || !data || Boolean(data.wrong)} onClick={() => void start(add)}>添加</Btn>}>
      {!data ? <Pending of={{error, reload}} /> : (
        <div className="pb-2">
          <Card>
            <Row s wrap t={data.name} sub={data.wrong ? <span className="warn">{data.wrong}</span> : undefined} right="Skill" />
            <Row s t="来源" right={data.source} />
            <Row s t="许可证" right={data.license || <span className="warn">未声明</span>} />
            {data.scripts ? <Row s t="包含脚本" right={<span className="warn">{data.scripts} 个</span>} /> : null}
            <Row s chev t="查看内容" onClick={() => openPopup(<Popup title={data.name} width={640}><div className="pb-2"><div className="box"><div className="code">{data.text}</div></div>{data.names.length > 1 ? <><Label>文件</Label><Card>{data.names.map(n => <Row s wrap key={n} t={n} />)}</Card></> : null}</div></Popup>)} />
          </Card>
          <Label>能力包</Label>
          <Card inset={44}>
            {has ? null : <Row s lead={<Tick on={to === OWN} />} t={bot?.name ?? '新建'} right="新建" onClick={() => setTo(OWN)} />}
            {packs.map(p => <PackChoice key={p.id} id={p.id} name={p.name} on={to === p.id} pick={() => setTo(p.id)} />)}
            <Row s lead={<Plus className="i dim" />} t="新建能力包" onClick={() => editText({title: '新建能力包', value: '', max: 30, hint: '名称', save: n => newPack(n).then(setTo)})} />
          </Card>
        </div>
      )}
    </Popup>
  );
}
function PackChoice({id, name, on, pick}: {id: string; name: string; on: boolean; pick: () => void}) {
  const n = useUsers(id);
  return <Row s lead={<Tick on={on} />} t={name} right={n ? `${n} 个 Bot` : '未使用'} onClick={pick} />;
}
