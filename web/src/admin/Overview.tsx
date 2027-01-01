import {useEffect} from 'react';
import {useNavigate} from 'react-router-dom';
import {fileSize, when} from '@/lib/time';
import {useLoad} from '@/lib/load';
import type {Run} from '@/protocol';
import {whyOf} from '@/sync/select';
import {Meter} from '@/ui/Meter';
import {Pending} from '@/ui/Pending';
import {Box, Fact, Figure, Head, Line, Table} from './parts';
import {nameIn, type Named} from './who';

interface Load { host: string | null; cpu: number; memory: [number, number]; disk: [number, number] | null }
export type RunRow = Pick<Run, 'id' | 'bot_id' | 'requested_by' | 'state' | 'reason' | 'model' | 'created_at' | 'ended_at'> & {chat_id: string};
interface Report {
  people: number; active: number; queued: number; messages: number; failed: number; at_once: {from: number; until: number; most: number[]};
  failures: Named & {items: RunRow[]}; machines: {online: number; all: number}; database: {size: number; open: number; most: number};
  gateways: Array<{version: string; started_at: number; pages: number; load: Load | null}>; counts: Record<string, Record<string, number>>;
}
const gb = (n: number) => (n / 2 ** 30).toFixed(1);
const midnight = () => new Date().setHours(0, 0, 0, 0);
const age = (at: number) => { const h = Math.floor((Date.now() - at) / 3_600_000); return h < 1 ? '不到 1 小时' : h < 48 ? `${h} 小时` : `${Math.floor(h / 24)} 天`; };
/** So long 95 of 100 took at most; the gateway only counts a few steps. */
function most95(counts: Record<string, number> | undefined): string {
  const steps = Object.entries(counts ?? {}).map(([ms, n]) => [Number(ms), n] as const).sort((a, b) => a[0] - b[0]), all = steps.reduce((n, s) => n + s[1], 0);
  let sum = 0;
  for (const [ms, n] of steps) if ((sum += n) >= all * .95) return ms < 1000 ? `${ms} 毫秒内` : ms <= 10_000 ? `${ms / 1000} 秒内` : '超过 10 秒';
  return '暂无';
}

export function Overview() {
  const go = useNavigate(), {data, error, reload} = useLoad<Report>(`/admin/overview?from=${midnight()}`);
  useEffect(() => { const timer = window.setInterval(() => { if (!document.hidden) void reload(); }, 30_000); return () => clearInterval(timer); }, [reload]);
  if (!data) return <><Head title="概览" /><Pending of={{data, error, reload}} /></>;
  const hosts = [...new Map(data.gateways.flatMap(g => (g.load ? [[g.load.host ?? '', g.load] as const] : []))).values()], broken = data.counts.requests?.broken ?? 0;
  return (
    <>
      <Head title="概览" />
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 xl:grid-cols-5">
        <Figure name="在线用户" value={data.people} /><Figure name="正在运行" value={data.active} /><Figure name="排队" value={data.queued} /><Figure name="今日消息" value={data.messages} /><Figure name="今日失败" value={data.failed} bad />
      </div>
      <div className="grid items-start gap-3 xl:grid-cols-[1.5fr_1fr]">
        <div className="flex min-w-0 flex-col gap-3">
          <Box title="同时运行"><Line from={data.at_once.from} until={data.at_once.until} values={data.at_once.most} /></Box>
          <Box title="最近失败">
            <Table rows={data.failures.items} open={r => go(`/admin/runs?id=${r.id}`)} none="暂无" columns={[
              {name: '时间', cell: r => when(r.created_at)}, {name: 'Bot', cell: r => nameIn(data.failures, r.bot_id)}, {name: '原因', grow: true, cell: r => (r.state === 'unknown' ? '状态未知' : whyOf(r.reason))},
            ]} />
          </Box>
        </div>
        <div className="flex min-w-0 flex-col gap-3">
          {hosts.map(l => (
            <Box key={l.host ?? ''} title={hosts.length > 1 && l.host ? `服务器 ${l.host}` : '服务器'}><div className="flex flex-col gap-3 py-1 [&_.dim]:w-11 [&>span>span:last-child]:min-w-[104px] [&>span>span:last-child]:text-right">
              <Meter name="处理器" part={l.cpu} text={`${l.cpu}%`} tone={l.cpu >= 85 ? 'warn' : ''} />
              <Meter name="内存" part={l.memory[0] / l.memory[1] * 100} text={`${gb(l.memory[0])} / ${gb(l.memory[1])} GB`} tone={l.memory[0] / l.memory[1] >= .9 ? 'warn' : ''} />
              {l.disk ? <Meter name="硬盘" part={l.disk[0] / l.disk[1] * 100} text={`${gb(l.disk[0])} / ${gb(l.disk[1])} GB`} tone={l.disk[0] / l.disk[1] >= .85 ? 'warn' : ''} /> : null}
            </div></Box>
          ))}
          <Box title="数据库"><Fact name="大小">{fileSize(data.database.size)}</Fact><Fact name="连接">{data.database.open} / {data.database.most}</Fact></Box>
          <Box title="今日请求"><Fact name="出错">{broken}</Fact><Fact name="95% 的请求">{most95(data.counts.answers)}</Fact><Fact name="95% 的消息送达">{most95(data.counts.messages)}</Fact></Box>
          <Box title="运行环境">
            <Fact name="网关">{data.gateways.length} 个，已运行 {age(Math.min(...data.gateways.map(g => g.started_at)))}</Fact>
            <Fact name="已打开页面">{data.gateways.reduce((n, g) => n + g.pages, 0)}</Fact>
            <Fact name="电脑">{data.machines.online} 台在线，共 {data.machines.all} 台</Fact>
          </Box>
        </div>
      </div>
    </>
  );
}
