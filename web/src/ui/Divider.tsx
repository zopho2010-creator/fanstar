import {useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent} from 'react';

/** As narrow as a phone: neither side of it gets narrower. The same width as in media.ts and app.css. */
const LEAST = 360, KEPT = 'fan-side-width', AROUND = 16;   // around: the divider itself and the margin of the column
const kept = () => Number(localStorage.getItem(KEPT)) || LEAST;

/**
 * Between two parts of a row: drawn, it changes the width of the one behind it (`--side` of the row). Every device remembers its own.
 * The row is not drawn anew while it moves, so a long chat follows at once.
 */
export function Divider({label}: {label: string}) {
  const bar = useRef<HTMLDivElement>(null), from = useRef<{x: number; width: number} | null>(null);
  const [wish, setWish] = useState(kept), [room, setRoom] = useState(Infinity), most = Math.max(LEAST, room - LEAST - AROUND), within = (n: number) => Math.round(Math.min(most, Math.max(LEAST, n))), width = within(wish);
  useLayoutEffect(() => {
    const row = bar.current!.parentElement!, measure = () => setRoom(row.clientWidth), watch = new ResizeObserver(measure);
    measure(); watch.observe(row);
    return () => watch.disconnect();
  }, []);
  useLayoutEffect(() => { bar.current!.parentElement!.style.setProperty('--side', `${width}px`); }, [width]);
  // A smaller window only shows it narrower; what was chosen stays.
  const keep = (n: number) => { setWish(n); if (n === LEAST) localStorage.removeItem(KEPT); else localStorage.setItem(KEPT, String(n)); };
  const down = (e: PointerEvent<HTMLDivElement>) => { if (e.button) return; e.currentTarget.setPointerCapture(e.pointerId); from.current = {x: e.clientX, width}; };
  const at = (e: PointerEvent) => within(from.current!.width + from.current!.x - e.clientX);
  const move = (e: PointerEvent) => { if (from.current) setWish(at(e)); };
  const up = (e: PointerEvent) => { if (from.current && e.clientX !== from.current.x) keep(at(e)); from.current = null; };
  const cancel = () => { if (from.current) setWish(from.current.width); from.current = null; };
  const key = (e: KeyboardEvent) => {
    const to = {ArrowLeft: width + 20, ArrowRight: width - 20, Home: LEAST, End: most}[e.key];
    if (to === undefined) return;
    e.preventDefault(); keep(within(to));
  };
  return <div ref={bar} className="divider" role="separator" aria-orientation="vertical" aria-label={label} aria-valuemin={LEAST} aria-valuemax={Number.isFinite(most) ? most : undefined} aria-valuenow={width} tabIndex={0} title="拖动调整宽度，双击恢复默认"
    onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={cancel} onDoubleClick={() => keep(LEAST)} onKeyDown={key} />;
}
