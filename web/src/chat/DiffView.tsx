import {useMemo} from 'react';
import {diffLines} from 'diff';
import type {Diff} from '@/protocol';

const AROUND = 3;
type Line = [kind: '' | 'a' | 'd' | 'c', number: number | '', text: string];
/** Changed lines with a few around them; long stretches without a change are folded into one line. */
export function linesOf({old, new: now}: Pick<Diff, 'old' | 'new'>): Line[] {
  const out: Line[] = [];
  let a = 1, b = 1;
  const parts = diffLines(old, now);
  parts.forEach((part, k) => {
    const lines = part.value.replace(/\n$/, '').split('\n');
    if (part.added) for (const text of lines) out.push(['a', b++, text]);
    else if (part.removed) for (const text of lines) out.push(['d', a++, text]);
    else {
      const head = k ? AROUND : 0, tail = k < parts.length - 1 ? AROUND : 0;
      lines.forEach((text, n) => {
        if (lines.length > head + tail + 1 && n >= head && n < lines.length - tail) { if (n === head) out.push(['c', '', `${lines.length - head - tail} 行未变更`]); } else out.push(['', b + n, text]);
      });
      a += lines.length; b += lines.length;
    }
  });
  return out;
}
export function DiffView({diff}: {diff: Pick<Diff, 'old' | 'new'>}) {
  const lines = useMemo(() => linesOf(diff), [diff]);
  if (!lines.length) return <p className="dim py-6 text-center">内容无变更</p>;
  return <div className="diff"><div>{lines.map(([kind, n, text], k) => <div key={k} className={`ln ${kind}`}>{kind === 'c' ? text : <><i>{n}</i>{kind === 'a' ? '+ ' : kind === 'd' ? '− ' : '  '}{text}</>}</div>)}</div></div>;
}
