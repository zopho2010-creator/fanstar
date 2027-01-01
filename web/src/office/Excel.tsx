import {useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode} from 'react';
import {Empty} from '@/ui/parts';
import {cn} from '@/lib/utils';
import {broad, columnName, openBook, type Book, type Cell, type Merge, type Sheet} from './book';
import {enlarge} from './enlarge';

const HEAD = 24;   // the names of the columns
/** Where each row or column begins; the last one is the end. */
const starts = (sizes: number[]) => { const all = [0]; for (const s of sizes) all.push(all.at(-1)! + s); return all; };
/** The one at this place. */
const at = (begin: number[], x: number) => { let low = 0, high = begin.length - 2; while (low < high) { const mid = (low + high + 1) >> 1; if (begin[mid] <= x) low = mid; else high = mid - 1; } return Math.max(0, low); };

/** A number that is too long for its cell has fewer digits after the point; if that is not enough, signs stand in its place. */
const fitting = (one: Cell, size: number, wide: number) => {
  const room = Math.max(1, Math.floor(one.plain === undefined ? wide / size / .5 : (wide - 6) / size / .56));   // ours are wider than those the columns were made for
  if (one.text.length <= room) return one.text;
  if (one.plain !== undefined) for (let n = Math.min(10, room); n >= 0; n--) { const short = one.plain.toFixed(n); if (short.length <= room) return n ? short.replace(/\.?0+$/, '') : short; }
  return '#'.repeat(room);
};

/** An Excel file: one of its sheets, with the names of rows and columns staying in sight, and below the others. `onRead` hears what there is. */
export default function Excel({blob, fingers, onRead}: {blob: Blob; fingers?: boolean; onRead?: (sheets: number) => void}) {
  const [book, setBook] = useState<Book | null>(null), [n, setN] = useState(0), [sheet, setSheet] = useState<Sheet | null>(null), [wrong, setWrong] = useState(''), told = useRef(onRead);
  told.current = onRead;
  const failed = (e: unknown) => setWrong(e instanceof Error && /[，。]/.test(e.message) ? e.message : '无法显示该文件，请下载后查看');
  useEffect(() => {
    let on = true;
    void blob.arrayBuffer().then(openBook).then(b => { if (on) { setBook(b); told.current?.(b.names.length); } }).catch(e => { if (on) failed(e); });
    return () => { on = false; };
  }, [blob]);
  useEffect(() => {
    if (!book) return;
    let on = true;
    setSheet(null);
    setWrong('');
    book.sheet(n).then(s => { if (on) setSheet(s); }).catch(e => { if (on) failed(e); });
    return () => { on = false; };
  }, [book, n]);
  const notes = sheet && [sheet.drawn && '图表和图片未显示', sheet.open && '部分公式尚未计算', sheet.cut && '仅显示前一部分'].filter(Boolean).join('，');
  return (
    <div className="xls">
      {notes ? <p className="dim small px-[18px] pb-2">{notes}</p> : null}
      {wrong ? <div className="flex-1"><Empty>{wrong}</Empty></div> : !sheet ? <div className="flex-1"><Empty>正在读取文件</Empty></div> : sheet.heights.length ? <Grid key={n} sheet={sheet} fingers={fingers} /> : <div className="flex-1"><Empty>空白工作表</Empty></div>}
      {book && book.names.length > 1 ? <div className="xlstabs" role="tablist" aria-label="工作表">{book.names.map((name, k) => <button key={k} type="button" role="tab" aria-selected={k === n} className={cn(k === n && 'on')} onClick={e => { setN(k); e.currentTarget.scrollIntoView({block: 'nearest', inline: 'nearest'}); }}>{name}</button>)}</div> : null}
    </div>
  );
}

function Grid({sheet, fingers}: {sheet: Sheet; fingers?: boolean}) {
  const box = useRef<HTMLDivElement>(null), all = useRef<HTMLDivElement>(null), [scale, setScale] = useState(1), now = useRef(1), [seen, setSeen] = useState({x: 0, y: 0, w: 0, h: 0});
  const look = () => { const el = box.current; if (el) setSeen(old => (old.x === el.scrollLeft && old.y === el.scrollTop && old.w === el.clientWidth && old.h === el.clientHeight ? old : {x: el.scrollLeft, y: el.scrollTop, w: el.clientWidth, h: el.clientHeight})); };
  // Some empty room behind what is written, as Excel has it, until the window is full.
  const {down, across, hidden, heads} = useMemo(() => {
    const heights = [...sheet.heights, ...Array.from({length: Math.max(10, 60 - sheet.heights.length)}, () => 20)], widths = [...sheet.widths, ...Array.from({length: Math.max(3, 20 - sheet.widths.length)}, () => 64)];
    const covered = new Set<string>(), first = new Map<string, Merge>();
    for (const m of sheet.merges) { first.set(`${m.top} ${m.left}`, m); for (let r = m.top; r <= m.bottom && r < m.top + 2000; r++) for (let c = m.left; c <= m.right; c++) if (r !== m.top || c !== m.left) covered.add(`${r} ${c}`); }
    return {down: starts(heights), across: starts(widths), hidden: covered, heads: first};
  }, [sheet]);
  const rail = String(down.length - 1).length * 8 + 18, px = (v: number) => Math.round(v * scale);
  useLayoutEffect(() => {
    look();
    const size = new ResizeObserver(look);
    size.observe(box.current!);
    return () => size.disconnect();
  }, []);
  useEffect(() => {
    if (!fingers) return;
    const zoom = enlarge(box.current!, {now: () => now.current, least: () => 1, under: () => all.current!,
      // Drawn at once, because where it is scrolled to depends on how large it is.
      set: next => { now.current = next; const el = all.current!; el.style.width = `${Math.round((rail + across.at(-1)!) * next)}px`; el.style.height = `${Math.round((HEAD + down.at(-1)!) * next)}px`; setScale(next); }});
    return zoom.end;
  }, [fingers, rail, across, down]);

  const far = 120, top = at(down, (seen.y - far) / scale), bottom = at(down, (seen.y + seen.h + far) / scale), left = at(across, (seen.x - far) / scale), right = at(across, (seen.x + seen.w + far) / scale);
  const cells: ReactNode[] = [];
  const draw = (r: number, c: number, one: Cell | undefined, m?: Merge) => {
    const style = one && sheet.looks[one.look], x = across[c], y = down[r], w = across[(m?.right ?? c) + 1] - x, h = down[(m?.bottom ?? r) + 1] - y;
    if (w <= 0 || h <= 0 || (!one && !m)) return;
    const size = (style?.size ?? 11) * 4 / 3, side = style?.across === 'center' || style?.across === 'centerContinuous' ? 'center' : style?.across === 'right' || (one?.number && (!style?.across || style.across === 'general')) ? 'right' : 'left';
    // A long text goes on over the empty cells beside it.
    let room = w;
    if (one && !m && side === 'left' && !style?.wrap && !one.number && broad(one.text) * size * .56 > w) for (let k = c + 1; k < across.length - 1 && k < c + 40 && !sheet.rows.get(r)?.get(k)?.text && !hidden.has(`${r} ${k}`); k++) room += across[k + 1] - across[k];
    const line = style?.lines, css: CSSProperties = {left: px(rail + x), top: px(HEAD + y), width: px(rail + x + w) - px(rail + x), height: px(HEAD + y + h) - px(HEAD + y), background: style?.fill ?? (m ? '#fff' : undefined), borderTop: line?.top, borderLeft: line?.left, borderRight: line?.right, borderBottom: line?.bottom};
    cells.push(
      <div key={`${r} ${c}`} className="xc" data-cell={`${columnName(c)}${r + 1}`} style={css}>
        {one?.text ? <span style={{width: px(room), textAlign: side, fontSize: size * scale, paddingInline: 3 * scale, paddingLeft: (3 + (style?.indent ?? 0) * 9) * scale, color: one.color ?? (one.open ? '#8a8a92' : style?.color), fontWeight: style?.bold ? 600 : undefined, fontStyle: style?.italic ? 'italic' : undefined,
          textDecoration: [style?.under && 'underline', style?.strike && 'line-through'].filter(Boolean).join(' ') || undefined, whiteSpace: style?.wrap ? 'pre-wrap' : 'pre', overflowWrap: style?.wrap ? 'anywhere' : undefined, alignSelf: style?.down === 'top' ? 'flex-start' : style?.down === 'center' ? 'center' : 'flex-end'}}>{one.number ? fitting(one, size, w) : style?.wrap ? one.text : one.text.replace(/\n/g, '')}</span> : null}
      </div>);
  };
  for (let r = top; r <= bottom; r++) for (const [c, one] of sheet.rows.get(r) ?? []) if (c <= right && !hidden.has(`${r} ${c}`) && !heads.has(`${r} ${c}`) && (c >= left || across[c] < across[left])) draw(r, c, one);
  for (const m of sheet.merges) if (m.top <= bottom && m.bottom >= top && m.left <= right && m.right >= left) draw(m.top, m.left, sheet.rows.get(m.top)?.get(m.left), m);
  const names = [], numbers = [], rules = [];
  for (let c = left; c <= right; c++) if (across[c + 1] > across[c]) { const x = px(rail + across[c]), end = px(rail + across[c + 1]); names.push(<span key={c} style={{left: x, width: end - x}}>{columnName(c)}</span>); rules.push(<i key={`c${c}`} style={{left: end - 1, top: 0, bottom: 0, width: 1}} />); }
  for (let r = top; r <= bottom; r++) if (down[r + 1] > down[r]) { const y = px(HEAD + down[r]), end = px(HEAD + down[r + 1]); numbers.push(<span key={r} style={{top: y - px(HEAD), height: end - y}}>{r + 1}</span>); rules.push(<i key={`r${r}`} style={{top: end - 1, left: 0, right: 0, height: 1}} />); }
  return (
    <div ref={box} className="xg" onScroll={look} tabIndex={-1}>
      <div ref={all} className="relative" style={{width: px(rail + across.at(-1)!), height: px(HEAD + down.at(-1)!), fontSize: 12 * scale}}>
        {rules}{cells}
        <div className="xh" style={{height: px(HEAD)}}>{names}<b style={{width: px(rail)}} /></div>
        <div className="xr" style={{width: px(rail), height: px(down.at(-1)!)}}>{numbers}</div>
      </div>
    </div>
  );
}
