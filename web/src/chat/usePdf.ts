import {useEffect, useState} from 'react';
import {getDocument, GlobalWorkerOptions, type PDFDocumentProxy, version} from 'pdfjs-dist/legacy/build/pdf.mjs';
import worker from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url';

GlobalWorkerOptions.workerSrc = worker;
const own = (folder: string) => `${import.meta.env.BASE_URL}assets/pdf-${version}/${folder}/`;   // see vite.config.ts

/** Opens a PDF. `ratio`: height by width of its first page. `error`: what to say when it cannot be shown. */
export function usePdf(blob: Blob) {
  const [state, setState] = useState<{pdf?: PDFDocumentProxy; ratio: number; error?: string}>({ratio: 1.414});
  useEffect(() => {
    let on = true, task: ReturnType<typeof getDocument> | undefined;
    void blob.arrayBuffer().then(async data => {
      if (!on) return;
      task = getDocument({data, cMapUrl: own('cmaps'), cMapPacked: true, standardFontDataUrl: own('standard_fonts'), wasmUrl: own('wasm'), iccUrl: own('iccs')});
      const pdf = await task.promise, {width, height} = (await pdf.getPage(1)).getViewport({scale: 1});
      if (on) setState({pdf, ratio: height / width});
    }).catch((e: Error) => { if (on) setState({ratio: 1.414, error: e.name === 'PasswordException' ? '文件已加密，请下载后查看' : '无法显示该 PDF，请下载后查看'}); });
    return () => { on = false; void task?.destroy(); };
  }, [blob]);
  return state;
}
