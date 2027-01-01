import {useEffect, useRef, useState} from 'react';
import {renderAsync} from 'docx-preview';
import {Empty} from '@/ui/parts';
import {enlarge} from './enlarge';

/** Its own look reaches nothing else of the page, and nothing of the page reaches it: it is drawn in a shadow root. */
const FRAME = `:host { all: initial; display: block; } .docx-wrapper { display: flex; flex-direction: column; align-items: flex-start; gap: 10px; background: none !important; padding: 0 !important; }
  .docx-wrapper > section.docx { margin: 0 !important; box-shadow: none !important; flex: none; overflow: hidden; background: #fff; color: #000; } table { max-width: 100%; } a { cursor: pointer; }`;
/** Few of the fonts of Word are on a phone: then one of the same kind. */
const SERIF = /宋|仿宋|楷|song|sun|kai|ming|times|georgia|cambria|garamond|palatino|serif/i;
const fonts = (css: string) => css.replace(/(font-family:\s*)([^;}]+)/gi, (_, key: string, list: string) => `${key}${list.trim()}, ${SERIF.test(list) && !/sans/i.test(list) ? 'serif' : 'sans-serif'}`);

/** A Word file, page by page, as wide as there is room. `fingers`: on a screen that is touched it scrolls by itself and can be enlarged. */
export default function Word({blob, fingers}: {blob: Blob; fingers?: boolean}) {
  const box = useRef<HTMLDivElement>(null), room = useRef<HTMLDivElement>(null), host = useRef<HTMLDivElement>(null), [state, setState] = useState<'reading' | 'ready' | 'failed' | 'locked'>('reading');
  useEffect(() => {
    let on = true, leave = () => {};
    void (async () => {
      const begin = new Uint8Array(await blob.slice(0, 2).arrayBuffer());
      if (begin[0] === 0xd0) { if (on) setState('locked'); return; }
      const root = host.current!.shadowRoot ?? host.current!.attachShadow({mode: 'open'}), body = document.createElement('div'), own = document.createElement('div'), frame = document.createElement('style');
      // Pictures go in as they are, because nobody would say when their addresses are not needed any more.
      await renderAsync(blob, body, own, {inWrapper: true, ignoreFonts: true, renderAltChunks: false, renderChanges: false, renderComments: false, useBase64URL: true});
      if (!on) return;
      frame.textContent = FRAME;
      own.querySelectorAll('style').forEach(s => { s.textContent = fonts(s.textContent ?? ''); });
      body.querySelectorAll<HTMLElement>('[style*="font-family"]').forEach(e => e.setAttribute('style', fonts(e.getAttribute('style')!)));
      // Links lead to other pages or to a place in the file, never to a program.
      body.querySelectorAll('a').forEach(a => {
        const to = a.getAttribute('href') ?? '';
        if (to.startsWith('#')) a.addEventListener('click', e => { e.preventDefault(); root.getElementById(decodeURIComponent(to.slice(1)))?.scrollIntoView({block: 'start'}); });
        else if (/^(https?|mailto):/i.test(to)) { a.target = '_blank'; a.rel = 'noopener noreferrer'; } else a.removeAttribute('href');
      });
      root.replaceChildren(frame, own, body);
      const el = box.current!, inner = host.current!, pages = [...body.querySelectorAll<HTMLElement>('section.docx')];
      const wide = Math.max(1, ...pages.map(p => p.offsetWidth));
      let scale = 1;
      const set = (next: number) => { scale = next; inner.style.transform = `scale(${next})`; room.current!.style.width = `${wide * next}px`; room.current!.style.height = `${body.offsetHeight * next}px`; }, least = () => el.clientWidth / wide;
      inner.style.width = `${wide}px`;
      if (fingers) {
        const zoom = enlarge(el, {now: () => scale, least, set, under: () => inner});
        zoom.fit();
        leave = zoom.end;
      } else {
        const turned = new ResizeObserver(() => set(least()));
        turned.observe(el);
        leave = () => turned.disconnect();
      }
      setState('ready');
    })().catch(() => { if (on) setState('failed'); });
    return () => { on = false; leave(); };
  }, [blob, fingers]);
  const words = state === 'reading' ? '正在读取文件' : state === 'locked' ? '文件已加密或格式较旧，请下载后查看' : state === 'failed' ? '无法显示该文件，请下载后查看' : null;
  const sheet = <div ref={room} className="overflow-hidden" style={{visibility: state === 'ready' ? undefined : 'hidden', height: 0}}><div ref={host} role="document" style={{transformOrigin: '0 0'}} /></div>;
  return fingers ? <div className="relative min-h-0 flex-1">{words ? <Empty>{words}</Empty> : null}<div ref={box} className="sheets">{sheet}</div></div>
    : <>{words ? <Empty>{words}</Empty> : null}<div ref={box} className="overflow-hidden rounded-lg" style={{boxShadow: '0 0 0 1px var(--line)'}}>{sheet}</div></>;
}
