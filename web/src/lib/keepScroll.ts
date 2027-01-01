import {useLayoutEffect, useRef} from 'react';

const kept = new Map<string, number>();
/** A list is where it was when one comes back to it. */
export function useKeepScroll(key: string) {
  const box = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    el.scrollTop = kept.get(key) ?? 0;
    const note = () => kept.set(key, el.scrollTop);
    el.addEventListener('scroll', note, {passive: true});
    return () => el.removeEventListener('scroll', note);
  }, [key]);
  return box;
}
