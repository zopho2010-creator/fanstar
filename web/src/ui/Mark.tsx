import {MARK_HALF, MARK_RING, MARK_SPARKS, MARK_STAR} from './logo';
import {cn} from '@/lib/utils';

const [x, y] = MARK_HALF;
/** The logo in the colour of the text around it. */
export function Mark({width, className}: {width: number; className?: string}) {
  return <svg className={className} width={width} height={width * y / x} viewBox={`${-x} ${-y} ${2 * x} ${2 * y}`} fill="currentColor" aria-hidden="true"><path d={MARK_RING + MARK_STAR + MARK_SPARKS} /></svg>;
}
/** Only the star of it. */
export const Star = ({size}: {size: number}) => <svg width={size} height={size} viewBox="-87 -87 174 174" fill="currentColor" aria-hidden="true"><path d={MARK_STAR} /></svg>;

export const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
/** The logo with its small star going round: something is under way. */
export function StarRing({size = 20, className, label = '加载中'}: {size?: number; className?: string; label?: string}) {
  const height = Math.round(size * y / x);
  const large = size >= 28, rests = still();
  return (
    <span className={cn('star-ring', className)} style={{width: size, height}} role="status" aria-label={label}>
      <svg width={size} height={height} viewBox={`${-x} ${-y} ${2 * x} ${2 * y}`} fill="currentColor" aria-hidden="true">
        <path d={MARK_RING} opacity={large ? 0.34 : 0.42} />
        {large ? <path d={MARK_STAR} className="star-ring-core" /> : null}
        <g transform="rotate(-28)">
          <circle r={large ? 16 : 22} cx={rests ? 125 : 0}>
            {rests ? null : <animateMotion dur="2s" repeatCount="indefinite" path="M125 0A125 58 0 1 1 -125 0A125 58 0 1 1 125 0" />}
          </circle>
        </g>
      </svg>
    </span>
  );
}

/** Unified loading block with the star-ring animation, text, and optional determinate progress bar. */
export function Loading({text = '正在加载…', detail, progress, size, compact, className}: {
  text?: string; detail?: string; progress?: number | null; size?: number; compact?: boolean; className?: string;
}) {
  const pct = progress == null ? null : Math.max(0, Math.min(100, Math.round(progress)));
  return (
    <div className={cn('flex flex-col items-center justify-center text-center', compact ? 'gap-2 py-4' : 'gap-2.5 py-10', className)}>
      <StarRing size={size ?? (compact ? 26 : 44)} label={text} />
      {text ? <div className="dim text-[14px]">{text}{pct != null ? ` ${pct}%` : ''}</div> : null}
      {pct != null ? (
        <div className="meter w-48 max-w-[75%] flex-none!" role="progressbar" aria-label={text} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}>
          <i style={{width: `${pct}%`, background: 'var(--ink)'}} />
        </div>
      ) : null}
      {detail ? <div className="dim small">{detail}</div> : null}
    </div>
  );
}
