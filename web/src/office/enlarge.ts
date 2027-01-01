import {still} from '@/ui/Mark';

/** What is enlarged. Scales are its own; `least` is the one at which it is as wide as the screen. */
export interface Enlarged {
  now: () => number;
  least: () => number;
  /** `whole`: it fits again. */
  set: (scale: number, whole: boolean) => void;
  /** The part under a point, which grows together with its contents. */
  under: (x: number, y: number) => HTMLElement;
}
const MOST = 6, TWICE = 2.5;   // times the width of the screen: at most, and with two taps

/** Two fingers or two taps enlarge what is in `el`, and what is under them stays there. One finger moves it, as the browser does. */
export function enlarge(el: HTMLElement, view: Enlarged) {
  const end = new AbortController(), {signal} = end;
  let whole = true, frame = 0;
  const grip = (x: number, y: number) => { const part = view.under(x, y), r = part.getBoundingClientRect(); return {part, x, y, across: (x - r.left) / r.width, down: (y - r.top) / r.height}; };
  let held: ReturnType<typeof grip> | null = null;
  const put = () => {
    if (!held) return;
    const r = held.part.getBoundingClientRect();
    el.scrollBy({left: r.left + held.across * r.width - held.x, top: r.top + held.down * r.height - held.y, behavior: 'instant'});
  };
  const fit = () => { whole = true; view.set(view.least(), true); };
  const to = (scale: number) => {
    const low = view.least(), next = Math.max(low, Math.min(low * MOST, scale));
    if (next < low * 1.01) fit(); else { whole = false; view.set(next, false); }
    put();
    return next;
  };
  const glide = (x: number, y: number) => {
    const from = view.now(), goal = whole ? view.least() * TWICE : view.least(), begun = performance.now(), time = still() ? 1 : 220;
    const step = () => {
      const part = Math.min(1, (performance.now() - begun) / time);
      to(from * (goal / from) ** (1 - (1 - part) ** 3));
      if (part < 1) frame = requestAnimationFrame(step);
    };
    cancelAnimationFrame(frame);
    held = grip(x, y);
    frame = requestAnimationFrame(step);
  };

  interface Tap { x: number; y: number; at: number }
  let down: Tap | null = null, first: Tap | null = null, pair: {far: number; x: number; y: number; wanted: number} | null = null;
  const near = (a: Tap, b: Tap, far: number, long: number) => Math.hypot(a.x - b.x, a.y - b.y) < far && b.at - a.at < long;
  const two = ([a, b]: TouchList) => ({far: Math.max(1, Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY)), x: (a.clientX + b.clientX) / 2, y: (a.clientY + b.clientY) / 2});
  el.addEventListener('touchstart', e => {
    const [a] = e.touches, several = e.touches.length === 2;
    down = e.touches.length > 1 ? null : {x: a.clientX, y: a.clientY, at: e.timeStamp};
    pair = null;
    // The scale the fingers want is kept apart, because what shows it may round it.
    if (several) { cancelAnimationFrame(frame); const at = two(e.touches); held = grip(at.x, at.y); pair = {...at, wanted: view.now()}; }
  }, {signal, passive: true});
  el.addEventListener('touchmove', e => {
    if (!pair || e.touches.length !== 2) return;
    if (e.cancelable) e.preventDefault();
    const at = two(e.touches);
    if (held) { held.x += at.x - pair.x; held.y += at.y - pair.y; }
    pair = {...at, wanted: to(pair.wanted * at.far / pair.far)};
  }, {signal, passive: false});
  el.addEventListener('touchcancel', () => { down = first = pair = null; }, {signal});
  el.addEventListener('touchend', e => {
    const [t] = e.changedTouches, up = {x: t.clientX, y: t.clientY, at: e.timeStamp}, tap = down && near(down, up, 10, 300);
    down = pair = null;
    if (tap && first && near(first, up, 40, 400)) { e.preventDefault(); first = null; glide(up.x, up.y); } else first = tap ? up : null;   // prevented: no double click follows
  }, {signal});
  el.addEventListener('dblclick', e => glide(e.clientX, e.clientY), {signal});
  // Held the other way, it fits the new width.
  const turned = new ResizeObserver(() => { if (whole || view.now() < view.least()) fit(); });
  turned.observe(el);
  return {fit, end: () => { cancelAnimationFrame(frame); turned.disconnect(); end.abort(); }};
}
