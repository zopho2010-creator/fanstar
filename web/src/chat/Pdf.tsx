import {useEffect, useRef, useState} from 'react';
import type {PDFDocumentProxy, RenderTask} from 'pdfjs-dist/legacy/build/pdf.mjs';
import {Empty} from '@/ui/parts';
import {usePdf} from './usePdf';

/** The pages of a PDF below each other, in a window. Drawn here, because the viewer of a browser is not the same everywhere. */
export default function Pdf({blob}: {blob: Blob}) {
  const {pdf, ratio, error} = usePdf(blob);
  if (error) return <Empty>{error}</Empty>;
  if (!pdf) return <Empty>正在读取文件</Empty>;
  return <div className="flex flex-col gap-2.5">{Array.from({length: pdf.numPages}, (_, k) => <Sheet key={k} pdf={pdf} n={k + 1} ratio={ratio} />)}</div>;
}

/** Drawn while it is near the screen; its place is kept before and after, so that nothing moves and a long file does not fill the memory. */
function Sheet({pdf, n, ratio}: {pdf: PDFDocumentProxy; n: number; ratio: number}) {
  const box = useRef<HTMLDivElement>(null), canvas = useRef<HTMLCanvasElement>(null), [near, setNear] = useState(false), [own, setOwn] = useState(ratio);
  useEffect(() => {
    const seen = new IntersectionObserver(([e]) => setNear(e.isIntersecting), {rootMargin: '800px 0px'});
    seen.observe(box.current!);
    return () => seen.disconnect();
  }, []);
  useEffect(() => {
    if (!near) return;
    let on = true, task: RenderTask | undefined;
    void pdf.getPage(n).then(async page => {
      const el = canvas.current;
      if (!on || !el) return;
      const plain = page.getViewport({scale: 1}), viewport = page.getViewport({scale: box.current!.clientWidth * Math.min(devicePixelRatio, 2) / plain.width});
      setOwn(plain.height / plain.width);
      el.width = Math.round(viewport.width);
      el.height = Math.round(viewport.height);
      task = page.render({canvas: el, viewport});
      await task.promise;
    }).catch(() => {});   // left before it was drawn
    return () => { on = false; task?.cancel(); };
  }, [near, pdf, n]);
  return <div ref={box} className="overflow-hidden rounded-lg bg-white" style={{aspectRatio: `1 / ${own}`, boxShadow: '0 0 0 1px var(--line)'}}>{near ? <canvas ref={canvas} className="block h-full w-full" role="img" aria-label={`第 ${n} 页`} /> : null}</div>;
}
