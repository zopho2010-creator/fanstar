import {useState, type ReactNode} from 'react';
import {cn} from '@/lib/utils';
import {when} from '@/lib/time';

// What only the pages for administrators need: tables, figures, and one line over time.

/** The head of a page: its name, what can be chosen, and what is at the right. */
export const Head = ({title, children}: {title: string; children?: ReactNode}) => <header className="flex min-h-11 flex-none flex-wrap items-center gap-2.5"><h1 className="mr-1 text-[20px] font-semibold">{title}</h1>{children}</header>;
export const Box = ({title, children, className}: {title?: string; children: ReactNode; className?: string}) => <section className={cn('min-w-0 rounded-2xl border border-line p-4', className)}>{title ? <h2 className="pb-2 text-[14px] font-semibold">{title}</h2> : null}{children}</section>;
export const Fact = ({name, children}: {name: string; children: ReactNode}) => <div className="flex min-h-8 items-center justify-between gap-4 text-[14px]"><span className="dim flex-none">{name}</span><span className="min-w-0 text-right wrap-anywhere">{children}</span></div>;
export const Figure = ({name, value, bad}: {name: string; value: number; bad?: boolean}) => <div className="rounded-2xl border border-line px-4 py-3"><div className="dim text-[13px]">{name}</div><div className={cn('text-[24px] font-semibold tabular-nums', bad && value > 0 && 'bad')}>{value.toLocaleString('zh-CN')}</div></div>;

export interface Column<T> { name: string; cell: (row: T) => ReactNode; end?: boolean; grow?: boolean }
/** Wider than a phone, it is moved sideways. */
export function Table<T extends {id: string}>({columns, rows, on, open, none}: {columns: Column<T>[]; rows: T[]; on?: string | null; open: (row: T) => void; none: string}) {
  return (
    <div className="flex-none overflow-x-auto">
      <table className="w-full border-collapse text-[14px] tabular-nums">
        <thead><tr>{columns.map(c => <th key={c.name} className={cn('dim border-b border-line px-2.5 py-2 text-left text-[13px] font-normal whitespace-nowrap', c.end && 'text-right')}>{c.name}</th>)}</tr></thead>
        <tbody>{rows.map(row => (
          <tr key={row.id} className={cn('cursor-pointer border-b border-line hover:bg-fill', on === row.id && 'bg-fill')} onClick={() => open(row)}>
            {columns.map(c => <td key={c.name} className={cn('px-2.5 py-2.5 whitespace-nowrap', c.end && 'text-right', c.grow && 'w-full max-w-0 truncate')}>{c.cell(row)}</td>)}
          </tr>
        ))}</tbody>
      </table>
      {rows.length ? null : <p className="dim py-8 text-center text-[14px]">{none}</p>}
    </div>
  );
}

const W = 600, H = 130;
/** How many at once, over a day. Pointing at it shows the number of that stretch. */
export function Line({from, until, values}: {from: number; until: number; values: number[]}) {
  const [held, setAt] = useState<number | null>(null), top = Math.max(4, ...values), x = (k: number) => k / Math.max(1, values.length - 1) * W, y = (v: number) => H - v / top * (H - 10), at = (part: number) => from + (until - from) * part;
  return (
    <div className="relative">
      <div className="dim absolute -top-7 right-0 text-[13px] tabular-nums">{held === null ? `最多 ${Math.max(0, ...values)} 个` : `${when(at(held / values.length))}，${values[held]} 个`}</div>
      <div className="flex gap-2">
        <div className="dim flex flex-col justify-between text-right text-[12px] leading-none tabular-nums"><span>{top}</span><span>0</span></div>
        <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" className="h-[130px] min-w-0 flex-1" role="img" aria-label={`最近 24 小时最多同时运行 ${Math.max(0, ...values)} 个`} onPointerLeave={() => setAt(null)}
          onPointerMove={e => { const r = e.currentTarget.getBoundingClientRect(); setAt(Math.max(0, Math.min(values.length - 1, Math.round((e.clientX - r.left) / r.width * (values.length - 1))))); }}>
          <line x1="0" x2={W} y1={H - .5} y2={H - .5} stroke="var(--line)" vectorEffect="non-scaling-stroke" />
          <polyline points={values.map((v, k) => `${x(k).toFixed(1)},${y(v).toFixed(1)}`).join(' ')} fill="none" stroke="var(--ink)" strokeWidth="2" strokeLinejoin="round" vectorEffect="non-scaling-stroke" />
          {held === null ? null : <line x1={x(held)} x2={x(held)} y1="0" y2={H} stroke="var(--ink3)" vectorEffect="non-scaling-stroke" />}
        </svg>
      </div>
      <div className="dim flex justify-between pt-1.5 pl-5 text-[12px]">{[0, .25, .5, .75].map(p => <span key={p}>{new Date(at(p)).toLocaleTimeString('zh-CN', {hour: '2-digit', minute: '2-digit', hour12: false})}</span>)}<span>现在</span></div>
    </div>
  );
}
