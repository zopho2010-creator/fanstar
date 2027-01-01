import {useEffect, useRef} from 'react';
import {AnnotationMode} from 'pdfjs-dist/legacy/build/pdf.mjs';
import {EventBus, PDFViewer} from 'pdfjs-dist/legacy/web/pdf_viewer.mjs';   // it needs the one above to be there already
import {enlarge} from '@/office/enlarge';
import {Empty} from '@/ui/parts';
import {usePdf} from './usePdf';

const REST = 250;   // the fingers rest this long before the pages are drawn anew at their size
/** The viewer would load its English words. The pages are named here. */
const silent = {getLanguage: () => 'zh-cn', getDirection: () => 'ltr', get: async () => '', translate: async () => {}, translateOnce: async () => {}, destroy: async () => {}, pause: () => {}, resume: () => {}} as never;

/** The pages of a PDF on a screen that is touched: two fingers or two taps enlarge them, one finger moves them any way. The viewer
 *  of pdf.js draws them, and of a large page only the part in sight. `onPage` hears which page is seen. */
export default function PdfTouch({blob, onPage}: {blob: Blob; onPage: (page: number, of: number) => void}) {
  const {pdf, error} = usePdf(blob), box = useRef<HTMLDivElement>(null), told = useRef(onPage);
  told.current = onPage;
  useEffect(() => {
    if (!pdf) return;
    const el = box.current!, end = new AbortController(), {signal} = end, eventBus = new EventBus();
    const view = new PDFViewer({container: el, eventBus, l10n: silent, removePageBorders: true, textLayerMode: 0, annotationMode: AnnotationMode.ENABLE, enableAutoLinking: false, abortSignal: signal} as never);
    const page = () => view.getPageView(view.currentPageNumber - 1);
    const zoom = enlarge(el, {
      now: () => view.currentScale,
      // A trace more, because the width of a page is rounded down.
      least: () => (view.pagesCount ? el.clientWidth / page().width * page().scale * 1.0004 : view.currentScale),
      set: (scale, whole) => { if (!view.pagesCount) return; if (whole) view.currentScale = scale; else view.updateScale({scaleFactor: scale / view.currentScale, drawingDelay: REST} as never); },
      under: (x, y) => document.elementFromPoint(x, y)?.closest<HTMLElement>('.page') ?? page().div,
    });

    eventBus.on('pagesinit', () => {
      for (let n = 1; n <= pdf.numPages; n++) { const {div} = view.getPageView(n - 1); div.setAttribute('role', 'img'); div.setAttribute('aria-label', `第 ${n} 页`); }
      zoom.fit();
      told.current(1, pdf.numPages);
    });
    eventBus.on('pagechanging', ({pageNumber}: {pageNumber: number}) => told.current(pageNumber, pdf.numPages));
    view.setDocument(pdf);
    return () => { zoom.end(); end.abort(); view.setDocument(null as never); };
  }, [pdf]);
  if (error) return <Empty>{error}</Empty>;
  return <div className="relative min-h-0 flex-1">{pdf ? null : <Empty>正在读取文件</Empty>}<div ref={box} className="sheets"><div className="pdfViewer" /></div></div>;
}
