import {useState, type CSSProperties} from 'react';
import {ChevronRight} from 'lucide-react';
import {useLoad} from '@/lib/load';
import {tokensText} from '@/sync/select';
import {Loading} from '@/ui/Mark';
import {Card, Row} from '@/ui/parts';
import {openPopup, Popup} from '@/ui/popups';

// What takes up the context of a Bot in a chat.
interface Amount { name: string; tokens: number }
interface Part { kind: string; tokens: number; items?: Amount[] }
interface Contents { used: number; size?: number | null; parts: Part[]; exact: boolean }

const NAMES: Record<string, string> = {talk: '对话', results: '工具结果', files: '图片和文件', tools: '工具', skills: 'Skill', notes: '说明文件', system: '系统提示和人设', role: '人设和记忆'};
const SHOWN = 20;
const nameOf = (part: Part, exact: boolean) => NAMES[part.kind] ?? (exact ? '其他' : '系统提示、工具和其他');
/** Small ones with a decimal: next to large ones they would all be 0K or 1K. */
const small = (n: number) => (n < 9950 ? `${Math.max(.1, Math.round(n / 100) / 10)}K` : tokensText(n));
/** Each kind has its colour (colors.css); what a program told beside these is grey. */
const COLOURS: Record<string, string> = {system: 'system', role: 'notes', notes: 'notes', tools: 'tools', skills: 'skills', talk: 'talk', results: 'results', files: 'files'};
const colour = (kind: string) => ({background: `var(--part-${COLOURS[kind] ?? 'other'})`});

const Dot = ({style}: {style: CSSProperties}) => <span className="size-2.5 flex-none rounded-full" style={style} />;
/** `room`: others in the list can be opened, and the numbers stay below each other. */
const Much = ({text, part, room}: {text: string; part: number; room: boolean}) => <><span className="tabular-nums">{text}<span className="inline-block w-13 text-right">{(part * 100).toFixed(1)}%</span></span>{room ? <ChevronRight className="i chev invisible" /> : null}</>;

export const openContents = (chat: string, bot: string) => { openPopup(<ContentsBox path={`/chats/${chat}/bots/${bot}/context`} />); };
function ContentsBox({path}: {path: string}) {
  const {data, error} = useLoad<Contents>(path), [inside, setInside] = useState<string | null>(null), part = data?.parts.find(p => p.kind === inside);
  const full = data?.size && data.size > data.used ? data.size : 0, all = full || data?.used || 1, opens = Boolean(data?.parts.some(p => p.items?.length));
  if (data && part?.items) {
    const more = part.items.slice(SHOWN), rest = more.reduce((n, i) => n + i.tokens, 0);
    return (
      <Popup title={`${nameOf(part, data.exact)}，${small(part.tokens)}`} back={() => setInside(null)}>
        <Card>
          {part.items.slice(0, SHOWN).map((item, k) => <Row key={k} s t={item.name} right={small(item.tokens)} />)}
          {more.length ? <Row s t={`其他 ${more.length} 个`} right={small(rest)} /> : null}
        </Card>
      </Popup>
    );
  }
  return (
    <Popup title="上下文">
      {!data ? (error ? <p className="words py-6 text-center">{error.message}</p> : <Loading compact text="正在读取上下文…" />) : (
        <>
          <div className="flex items-baseline justify-between px-1 pb-2.5 tabular-nums">{full ? <b className="text-[20px] font-semibold">{Math.round(data.used / full * 100)}%</b> : null}<span className="dim text-[14px]">{full ? `${tokensText(data.used)} / ${tokensText(full)}` : `已用 ${tokensText(data.used)}`}</span></div>
          <div className="mb-3 flex h-2.5 gap-0.5 overflow-hidden rounded-full bg-fill2" aria-hidden>
            {data.parts.map(p => <span key={p.kind} className="min-w-1" style={{...colour(p.kind), width: `${p.tokens / all * 100}%`}} />)}
          </div>
          <Card>
            {data.parts.map(p => <Row key={p.kind} s lead={<Dot style={colour(p.kind)} />} t={nameOf(p, data.exact)} right={<Much text={`${data.exact ? '' : '约 '}${small(p.tokens)}`} part={p.tokens / all} room={opens && !p.items?.length} />} chev={Boolean(p.items?.length)} onClick={p.items?.length ? () => setInside(p.kind) : undefined} />)}
            {full ? <Row s lead={<Dot style={{background: 'var(--fill2)'}} />} t={<span className="dim">剩余</span>} right={<Much text={tokensText(full - data.used)} part={1 - data.used / full} room={opens} />} /> : null}
          </Card>
          {data.exact ? null : <p className="words px-1 pt-3">分项是估算，总数由程序给出。</p>}
        </>
      )}
    </Popup>
  );
}
