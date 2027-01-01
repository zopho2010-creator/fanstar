import {useRef, type TouchEvent} from 'react';

/** A finger moved quickly to the left. Not on what scrolls sideways itself, and not while text is chosen. */
export function useSwipeLeft(on: () => void) {
  const from = useRef<{x: number; y: number; at: number} | null>(null);
  return {
    onTouchStart: (e: TouchEvent) => {
      let el = e.target as HTMLElement | null;
      for (; el && el !== e.currentTarget; el = el.parentElement) if (el.scrollWidth > el.clientWidth + 1 && /auto|scroll/.test(getComputedStyle(el).overflowX) || el.matches('input, textarea, [contenteditable]')) break;
      from.current = e.touches.length === 1 && el === e.currentTarget ? {x: e.touches[0].clientX, y: e.touches[0].clientY, at: e.timeStamp} : null;
    },
    onTouchEnd: (e: TouchEvent) => {
      const start = from.current, end = e.changedTouches[0];
      from.current = null;
      if (start && start.x - end.clientX > 70 && Math.abs(end.clientY - start.y) < 45 && e.timeStamp - start.at < 600 && !getSelection()?.toString()) on();
    },
  };
}
