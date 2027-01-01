import type {MouseEvent as ReactMouseEvent} from 'react';

const SOON = 400, NEAR = 24;
/**
 * From the click of a first tap: a second one right after it, at the same place, does `act`. The first is not held back for that, so what it
 * opened may lie there by now and must get nothing of the second. It goes by the pointer: Safari reports no click where nothing takes one.
 */
export function twice(first: ReactMouseEvent, act: () => void) {
  if (!first.detail || first.ctrlKey || first.metaKey || first.shiftKey) return;   // from the keyboard, or for a window of its own
  // By the time of the event: while the chat is being opened, clocks run late.
  const soon = (e: Event) => e.timeStamp - first.timeStamp < SOON;
  const near = (e: PointerEvent) => Math.hypot(e.clientX - first.clientX, e.clientY - first.clientY) < NEAR;
  const kinds = ['pointerdown', 'pointerup', 'pointercancel', 'mousedown', 'touchend', 'click'] as const;
  let at = 0, timer = setTimeout(() => end(), SOON);
  const end = () => { clearTimeout(timer); kinds.forEach(k => document.removeEventListener(k, see, true)); };
  const see = (e: Event) => {
    if (e.type === 'pointercancel' || (e.type === 'pointerdown' && (at || !soon(e) || (e as PointerEvent).button || !near(e as PointerEvent)))) { end(); return; }
    if (e.type === 'pointerdown') {
      at = e.timeStamp;
      clearTimeout(timer); timer = setTimeout(end, 2 * SOON);
    }
    if (!at) return;
    if (e.type === 'pointerup') {
      if (e.timeStamp - at > SOON || !near(e as PointerEvent)) { end(); return; }   // held or dragged
      act();
    }
    e.stopPropagation();
    if (e.type !== 'pointerdown' && e.cancelable) e.preventDefault();
  };
  kinds.forEach(k => document.addEventListener(k, see, true));
}
