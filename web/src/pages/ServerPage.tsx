import {Fragment, useEffect, useState} from 'react';
import {useLoad} from '@/lib/load';
import type {Motion} from '@/protocol';
import {useStore} from '@/sync/store';
import {Pending} from '@/ui/Pending';
import {Btn, Card, Empty, Label, Row} from '@/ui/parts';
import {attempt, useBusy} from '@/ui/popups';

/** One line each; none at all means the usual ones. */
export function Lines({value, save}: {value: string[]; save: (lines: string[]) => Promise<unknown>}) {
  const [text, setText] = useState(value.join('\n')), [busy, run] = useBusy();
  return (
    <div className="flex flex-col gap-2.5">
      <textarea className="field" rows={8} value={text} aria-label="每行一条" onChange={e => setText(e.target.value)} />
      <Btn kind="main" className="self-end" disabled={busy} onClick={() => void run(() => attempt(save(text.split('\n').map(l => l.trim()).filter(Boolean)), '已保存'))}>保存</Btn>
    </div>
  );
}

interface Load { host: string | null; cpu: number; memory: [number, number]; disk: [number, number] | null }
export interface Report {
  people: number; machines: {online: number; all: number}; lines: string[]; motion: Motion; speech: {base_url: string; model: string; key: boolean} | null; gateways: Array<{pages: number; load: Load | null}>;
}
const share = ([used, all]: [number, number]) => `${Math.round(used / all * 100)}%，共 ${Math.round(all / 2 ** 30)} GB`;
/** What matters at a glance: for its component in a sidebar. */
function Now({data}: {data: Report}) {
  const hosts = [...new Map(data.gateways.filter(g => g.load).map(g => [g.load!.host ?? '', g.load!])).values()];
  return (
    <>
      <Label>现在</Label>
      <Card><Row s t="在线用户" right={String(data.people)} /><Row s t="已打开页面" right={String(data.gateways.reduce((n, g) => n + g.pages, 0))} /><Row s t="网关" right={String(data.gateways.length)} /><Row s t="电脑" right={`${data.machines.online} 台在线，共 ${data.machines.all} 台`} /></Card>
      {hosts.map(l => <Fragment key={l.host}><Label>{hosts.length > 1 && l.host ? `服务器 ${l.host}` : '服务器'}</Label><Card><Row s t="处理器" right={`${l.cpu}%`} /><Row s t="内存" right={share(l.memory)} />{l.disk ? <Row s t="硬盘" right={share(l.disk)} /> : null}</Card></Fragment>)}
    </>
  );
}
/** In a sidebar. Others in the chat see that it is there, not what it shows. */
export function ServerGlance() {
  const admin = useStore(s => s.me?.role === 'admin'), {data, error, reload} = useLoad<Report>(admin ? '/server' : null);
  useEffect(() => { const timer = window.setInterval(() => { if (!document.hidden) void reload(); }, 15_000); return () => clearInterval(timer); }, [reload]);
  if (!admin) return <Empty>仅管理员可查看</Empty>;
  return data ? <Now data={data} /> : <Pending of={{error, reload}} />;
}
