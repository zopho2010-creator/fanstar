import {useEffect, type RefObject} from 'react';

/** A message box as tall as its text, up to 200px; empty, it keeps the one-line height its classes give. */
export function useAutoHeight(box: RefObject<HTMLTextAreaElement | null>, text: string) {
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    if (!text) { el.style.height = ''; return; }
    el.style.height = 'auto';
    el.style.height = Math.min(el.scrollHeight, 200) + 'px';
  }, [box, text]);
}
