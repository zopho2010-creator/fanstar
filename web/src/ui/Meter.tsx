import {useEffect, useState} from 'react';
import type {Quota} from '@/protocol';
import {fullTone, groupQuotas, leftOf, nextResetAt, quotaResetLine, toneOf, windowName} from './quota';

export {fullTone, leftOf, toneOf};

const MINUTE = 60_000;

/** The time as the quotas need it: goes on every minute and right after a reset, and at once when `key` changes, e.g. a popup opens.
 *  It must not depend on the list itself, which is a new one with every drawing. */
export function useQuotaNow(quotas: Quota[], key?: unknown): number {
  const [now, setNow] = useState(() => Date.now());
  const next = nextResetAt(quotas, now), some = quotas.length > 0;
  useEffect(() => { setNow(Date.now()); }, [key]);
  useEffect(() => {
    if (!some) return;
    const wait = Math.min(MINUTE, next === null ? MINUTE : next - Date.now() + 1000);
    const timer = window.setTimeout(() => setNow(Date.now()), Math.max(1000, wait));
    return () => window.clearTimeout(timer);
  }, [now, next, some]);
  return now;
}

/** A line that is so much full. */
export function Bar({part, tone}: {part: number; tone?: string}) {
  return <span className="meter"><i style={{width: `${Math.max(0, Math.min(100, part))}%`, background: tone ? `var(--${tone})` : undefined}} /></span>;
}

/** Name, line and value beside each other. */
export function Meter({name, part, text, tone}: {name: string; part: number; text: string; tone?: string}) {
  return <span className="flex items-center gap-2.5 text-[13px]"><span className="dim flex-none">{name}</span><Bar part={part} tone={tone} /><span className="flex-none tabular-nums">{text}</span></span>;
}

export const QuotaMeter = ({quota: q, now = Date.now()}: {quota: Quota; now?: number}) => {
  const remain = leftOf(q, now);
  return <Meter name={windowName(q.minutes)} part={remain} text={`剩余 ${remain}%`} tone={toneOf(remain)} />;
};

/** One quota limit bar: green/orange/red remaining bar, used %, and reset countdown. */
export function QuotaRow({quota: q, name, models = true, now = Date.now()}: {quota: Quota; name?: string; models?: boolean; now?: number}) {
  const remain = leftOf(q, now);
  const tone = toneOf(remain);
  const label = name ?? [q.group.trim(), windowName(q.minutes)].filter(Boolean).join(' · ');
  const {usedText, resetText} = quotaResetLine(q, now);
  return (
    <div className="px-2.5 py-2">
      <div className="flex items-baseline justify-between gap-2 text-[14px]">
        <span className="font-medium">{label}</span>
        <span>剩余 <b className={`font-semibold tabular-nums ${tone}`}>{remain}%</b></span>
      </div>
      <div className="mt-1.5 flex"><Bar part={remain} tone={tone} /></div>
      <div className="dim small mt-1.5 flex items-center justify-between gap-2">
        <span className="flex-none tabular-nums">{usedText}</span>
        {resetText ? <span className="cut text-right tabular-nums">{resetText}</span> : null}
      </div>
      {models && q.models.length ? <div className="dim small mt-1">适用：{q.models.join('、')}</div> : null}
    </div>
  );
}

/** Quotas grouped by model pool with shorter windows (5h) consistently ordered before longer ones (weekly). */
export function QuotaList({quotas, models = true, now = Date.now()}: {quotas: Quota[]; models?: boolean; now?: number}) {
  const groups = groupQuotas(quotas, now);
  return (
    <>
      {groups.map((g, gi) => (
        <div key={g.pool || gi}>
          {g.pool ? <div className="dim small px-2.5 pt-2 pb-0.5">{g.pool}</div> : null}
          {g.items.map((item, k) => <QuotaRow key={`${item.name}-${k}`} quota={item.quota} name={item.name} models={models} now={now} />)}
        </div>
      ))}
    </>
  );
}
