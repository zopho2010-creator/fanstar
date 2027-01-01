import {useState} from 'react';
import {api, ApiError} from '@/api';
import {useLoad} from '@/lib/load';
import type {Harness} from '@/protocol';
import {PERMISSIONS} from '@/sync/select';
import {editName, editText} from '@/ui/edit';
import {StarRing} from '@/ui/Mark';
import {Btn, Card, Label, Row} from '@/ui/parts';
import {ask, attempt, Popup, useBusy, useClose} from '@/ui/popups';
import {stateText} from './BotForm';

// Programs the owner adds to a computer. Known ones that are there are found; any other is told by its command.

interface Added { found: Array<{name: string; line: string}>; own: Array<{id: string; name: string | null; line: string}> }
const FIND = {op: 'acp.find', args: {}};
const send = <T,>(machine: string, op: string, args: object) => api<T>('POST', `/machines/${machine}/ask`, {op, args});
/** Starts it once. One that does not answer as it should is no program to add. */
const look = async (machine: string, args: {id?: string; line: string; name?: string}) => {
  const seen = await send<Harness>(machine, 'acp.try', args);
  if (seen.state !== 'ready' && seen.state !== 'signed_out') throw new ApiError(seen.note || '程序启动失败，请检查启动命令', 409, 'failed');
  return seen;
};

export function AddProgram({machine}: {machine: string}) {
  const close = useClose(), {data, error, loading} = useLoad<Added>(`/machines/${machine}/ask`, FIND), [added, setAdded] = useState<string[]>([]);
  const [line, setLine] = useState(''), [name, setName] = useState(''), [seen, setSeen] = useState<Harness | null>(null), [wrong, setWrong] = useState(''), [busy, run] = useBusy();
  const typed = line.trim(), set = (args: {line: string; name?: string}) => attempt(send(machine, 'acp.set', args), '已添加');
  const addFound = (one: string) => void run(async () => { if (await set({line: one})) setAdded(list => [...list, one]); });
  const check = () => { if (typed) void run(async () => {
    setWrong('');
    try { setSeen(await look(machine, {line: typed, name: name.trim()})); } catch (e) { setWrong(e instanceof ApiError ? e.message : '检查失败，请重试'); }
  }); };
  const add = () => void run(async () => { if (await set({line: typed, name: name.trim()})) close(); });
  const action = <Btn kind="main" disabled={!typed || busy} onClick={seen ? add : check}>{seen ? '添加' : '检查'}</Btn>;
  return (
    <Popup title="添加程序" action={action} cancel={added.length ? '完成' : '取消'}>
      <div className="pb-3" aria-busy={busy}>
        {seen ? null : loading ? <p className="words flex items-center gap-2 pb-1"><StarRing size={16} label="正在查找" />正在查找电脑上的程序</p>
          : error ? <p className="words bad pb-1" role="alert">{error.message}</p>
          : data?.found.length ? <><Label>这台电脑上已有</Label><Card>{data.found.map(f => <Row s wrap key={f.line} t={f.name} sub={<span className="font-mono">{f.line}</span>}
            right={added.includes(f.line) ? <span className="good">已添加</span> : <Btn size="sm" disabled={busy} aria-label={`添加 ${f.name}`} onClick={() => addFound(f.line)}>添加</Btn>} />)}</Card></> : null}
        <Label>其他支持 ACP 的程序</Label>
        {wrong ? <p className="words bad pb-2" role="alert">{wrong}</p> : null}
        <div className="flex flex-col gap-2">
          <input className="field font-mono placeholder:font-sans" value={line} maxLength={1000} placeholder="启动命令，例如 my-agent acp" aria-label="启动命令" autoComplete="off" autoCapitalize="none" spellCheck={false} disabled={busy}
            onChange={e => { setLine(e.target.value); setSeen(null); setWrong(''); }} onKeyDown={e => { if (e.key === 'Enter' && !e.nativeEvent.isComposing) check(); }} />
          <input className="field" value={name} maxLength={40} placeholder="名称（选填）" aria-label="名称" autoComplete="off" disabled={busy} onChange={e => setName(e.target.value)} />
        </div>
        {busy && typed && !seen ? <p className="words flex items-center gap-2 pt-3"><StarRing size={16} label="正在检查" />正在检查，约需几秒到一分钟</p> : null}
        {seen ? <><Label>检查结果</Label><Card>
          <Row s t="状态" right={seen.state === 'ready' ? <span className="good">可用</span> : <span className="warn">{stateText(seen)}</span>} />
          {seen.version ? <Row s t="版本" right={seen.version} /> : null}
          {seen.models.length ? <Row s t="模型" right={`${seen.models.length} 个`} /> : null}
          {seen.permissions.length ? <Row s wrap t="权限" right={seen.permissions.map(p => PERMISSIONS[p][0]).join('、')} /> : null}
        </Card></> : null}
      </div>
    </Popup>
  );
}

/** The name and the command of one that was added. */
export function OwnRows({machine, harness: h, online}: {machine: string; harness: Harness; online: boolean}) {
  const {data, reload} = useLoad<Added>(online ? `/machines/${machine}/ask` : null, FIND), own = data?.own.find(o => o.id === h.id);
  const save = async (args: {line: string; name?: string}) => { await send(machine, 'acp.set', {id: h.id, ...args}); await reload(); };
  const rename = own && (() => editName(own.name || h.name, name => save({line: own.line, name})));
  const change = own && (() => editText({title: '启动命令', value: own.line, max: 1000, note: '保存前会先检查，约需几秒到一分钟。', save: async line => { const args = {line, name: own.name ?? ''}; await look(machine, {id: h.id, ...args}); await save(args); }}));
  return <><Row s chev={Boolean(own)} t="名称" right={h.name} onClick={rename} />{own ? <Row s wrap chev t="启动命令" sub={<span className="font-mono">{own.line}</span>} onClick={change} /> : null}</>;
}
/** Whether it was removed. */
export const removeProgram = async (machine: string, h: Harness, bots: number) =>
  await ask({title: `移除 ${h.name}？`, body: `${bots ? `使用它的 ${bots} 个 Bot 将不可用。` : ''}电脑上的程序本身不会删除。`, yes: '移除'}) && attempt(send(machine, 'acp.remove', {id: h.id}), '已移除');
