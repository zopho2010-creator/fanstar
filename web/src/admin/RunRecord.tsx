import {openPopup, Popup} from '@/ui/popups';
import {Fact} from './parts';

interface Place { kind: 'directory' | 'own'; path: string }
interface Range { write: Place[]; read: Place[] }
export interface RecordData {
  requested_by: string | null; decider: string | null; role: string; inputs: string[] | null; machine: string | null; harness: string | null; place: Place | null; branch: string | null;
  limits: {commands: boolean; range: Range | Place[] | null}; usage: Record<string, number> | null; detail: string | null;
}
const USAGE: Record<string, string> = {input: '输入', output: '输出', cached: '缓存', used: '上下文已用', size: '上下文上限'};
const amount = (n: number) => (n >= 10_000 ? `${(n / 10_000).toFixed(n % 10_000 === 0 ? 0 : 1)} 万` : String(n));
const where = (p: Place) => (p.kind === 'directory' ? p.path : `独立目录（${p.path}）`);
const read = (title: string, texts: string[]) => openPopup(<Popup title={title} width={760}><div className="flex flex-col gap-2 pb-3">{texts.map((text, k) => <div key={k} className="box"><div className="code">{text || '（空）'}</div></div>)}</div></Popup>);
const Open = ({title, texts}: {title: string; texts: string[]}) => <Fact name={title}>{texts.length ? <button type="button" className="tap underline" onClick={() => read(title, texts)}>查看</button> : '无'}</Fact>;

/** What a run was told and allowed to do. */
export function Told({data}: {data: RecordData}) {
  const {range} = data.limits, places = range && !Array.isArray(range) ? [...range.write.map(p => `可读写  ${where(p)}`), ...range.read.map(p => `只读  ${where(p)}`)] : [];
  return (
    <>
      <Fact name="程序">{data.harness || '未知'}</Fact>
      {data.machine ? <Fact name="电脑">{data.machine}</Fact> : null}
      {data.place ? <Fact name="工作目录">{where(data.place)}</Fact> : null}
      {data.branch ? <Fact name="分支">{data.branch}</Fact> : null}
      <Fact name="决定人">{data.decider || '未知'}</Fact>
      <Fact name="运行命令">{data.limits.commands ? '允许' : '不允许'}</Fact>
      {range ? <Open title="可访问的目录" texts={places} /> : null}
      {Object.entries(data.usage ?? {}).filter(([key]) => key in USAGE).map(([key, n]) => <Fact key={key} name={USAGE[key]}>{amount(n)}</Fact>)}
      <Open title="收到的输入" texts={data.inputs ?? []} />
      <Open title="系统设定" texts={data.role ? [data.role] : []} />
      {data.detail ? <Open title="错误详情" texts={[data.detail]} /> : null}
    </>
  );
}
