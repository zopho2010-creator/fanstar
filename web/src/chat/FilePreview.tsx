import {lazy, Suspense, useEffect, useMemo, useRef, useState} from 'react';
import {Copy, Download, WrapText} from 'lucide-react';
import {fetchCredentials, headers, read} from '@/api';
import {touch} from '@/device';
import {copy} from '@/lib/clipboard';
import {useIsDesktop} from '@/lib/media';
import {fileSize} from '@/lib/time';
import {Loading} from '@/ui/Mark';
import {Btn, Empty, Ic} from '@/ui/parts';
import {FullScreen, openPopup, Popup} from '@/ui/popups';
import {saveBlob} from '@/ui/save';
import {formatPreviewText, looksBinary, MAX_PREVIEW_BYTES, previewLabel, type PreviewKind} from './previewMeta';

const Markdown = lazy(() => import('./Markdown')), Pdf = lazy(() => import('./Pdf')), PdfTouch = lazy(() => import('./PdfTouch')), Word = lazy(() => import('@/office/Word')), Excel = lazy(() => import('@/office/Excel'));

export interface FilePreviewOptions {
  name: string;
  kind: Exclude<PreviewKind, 'image' | 'pdf' | 'word' | 'excel' | 'download'>;
  mime?: string;
  size?: number;
  /** Chat attachment URL (fetched with credentials & auth headers). */
  url?: string;
  /** Already-fetched bytes (e.g. from a Bot's computer). */
  blob?: Blob;
  /** The line to begin at. */
  line?: number;
  /** Called when the user presses Download. */
  onDownload: () => void;
}

export function openFilePreview(opts: FilePreviewOptions) {
  openPopup(<FilePreviewPopup {...opts} />);
}

export const openPdf = (blob: Blob, name: string) => { openPopup(<PdfPreview blob={blob} name={name} />); };
/** On a device that is touched it fills the screen and can be enlarged, also held sideways. */
function PdfPreview({blob, name}: {blob: Blob; name: string}) {
  const wide = useIsDesktop(), [full] = useState(touch() || !wide), [at, setAt] = useState(''), save = () => void saveBlob(blob, name), wait = <Loading compact text="正在加载 PDF…" />;
  if (full) return <FullScreen title={name} sub={at} action={<Ic icon={Download} label="下载" onClick={save} />}><Suspense fallback={wait}><PdfTouch blob={blob} onPage={(page, of) => setAt(`第 ${page} 页，共 ${of} 页`)} /></Suspense></FullScreen>;
  return <Popup title={name} width={920} action={<Btn size="sm" onClick={save}><Download className="i" />下载</Btn>}><div className="pb-2"><Suspense fallback={wait}><Pdf blob={blob} /></Suspense></div></Popup>;
}

export const openOffice = (blob: Blob, name: string, kind: 'word' | 'excel') => { openPopup(<OfficePreview blob={blob} name={name} kind={kind} />); };
function OfficePreview({blob, name, kind}: {blob: Blob; name: string; kind: 'word' | 'excel'}) {
  const wide = useIsDesktop(), [full] = useState(touch() || !wide), [sheets, setSheets] = useState(0), save = () => void saveBlob(blob, name), word = kind === 'word', wait = <Loading compact text="正在读取文件" />;
  const sub = `${previewLabel(kind)}，${sheets ? `${sheets} 个工作表` : fileSize(blob.size)}`;
  if (full) return <FullScreen title={name} sub={sub} action={<Ic icon={Download} label="下载" onClick={save} />}><Suspense fallback={wait}>{word ? <Word blob={blob} fingers /> : <Excel blob={blob} fingers onRead={setSheets} />}</Suspense></FullScreen>;
  return <Popup title={name} width={word ? 920 : 1080} action={<Btn size="sm" onClick={save}><Download className="i" />下载</Btn>}><Suspense fallback={wait}>{word ? <div className="pb-2"><Word blob={blob} /></div> : <div className="xlswin"><Excel blob={blob} /></div>}</Suspense></Popup>;
}

function FilePreviewPopup({name, kind, mime, size, url, blob, line, onDownload}: FilePreviewOptions) {
  const [state, setState] = useState<'loading' | 'ready' | 'too_large' | 'binary' | 'error'>('loading');
  const [pct, setPct] = useState<number | null>(null);
  const [text, setText] = useState('');
  const [truncated, setTruncated] = useState(false);
  const [errMsg, setErrMsg] = useState('');
  const [mode, setMode] = useState<'render' | 'source'>(!line && (kind === 'html' || kind === 'markdown') ? 'render' : 'source');
  const [wrap, setWrap] = useState(kind === 'text');
  const [loadedBlob, setLoadedBlob] = useState<Blob | null>(blob ?? null);

  useEffect(() => {
    const controller = new AbortController();
    let active = true;

    const load = async () => {
      if (size != null && size > MAX_PREVIEW_BYTES) {
        if (active) setState('too_large');
        return;
      }
      try {
        let dataBlob = blob ?? null;
        if (!dataBlob) {
          if (!url) throw new Error('文件地址无效');
          const res = await fetch(url, {credentials: fetchCredentials(), headers: headers(), signal: controller.signal});
          if (!res.ok) await read(res);
          const total = Number(res.headers.get('Content-Length')) || size || 0;
          if (res.body && total > 0) {
            const reader = res.body.getReader(), chunks: Uint8Array<ArrayBuffer>[] = [];
            for (let got = 0; ;) {
              const {done, value} = await reader.read();
              if (done) break;
              chunks.push(value);
              got += value.length;
              if (got > MAX_PREVIEW_BYTES) { controller.abort(); if (active) setState('too_large'); return; }
              if (active) setPct(Math.min(100, Math.round(got / total * 100)));
            }
            dataBlob = new Blob(chunks, {type: res.headers.get('Content-Type') ?? mime ?? ''});
          } else {
            dataBlob = await res.blob();
          }
        }
        if (!active) return;
        setLoadedBlob(dataBlob);
        if (dataBlob.size > MAX_PREVIEW_BYTES) {
          setState('too_large');
          return;
        }
        const bytes = new Uint8Array(await dataBlob.arrayBuffer());
        if (!active) return;
        if (looksBinary(bytes)) {
          setState('binary');
          return;
        }
        const raw = new TextDecoder('utf-8', {fatal: false}).decode(bytes);
        const prepared = formatPreviewText(raw, name, mime, line);
        setText(prepared.text);
        setTruncated(prepared.truncated);
        setState('ready');
      } catch (err) {
        if (!active || (err instanceof DOMException && err.name === 'AbortError')) return;
        setErrMsg(err instanceof Error ? err.message : '文件加载失败');
        setState('error');
      }
    };

    void load();
    return () => {
      active = false;
      controller.abort();
    };
  }, [blob, line, mime, name, size, url]);

  const download = () => {
    if (loadedBlob) void saveBlob(loadedBlob, name);
    else onDownload();
  };

  const canToggleMode = (kind === 'html' || kind === 'markdown') && state === 'ready';
  const showSize = loadedBlob?.size ?? size;

  return (
    <Popup
      title={name}
      width={920}
      action={
        <Btn size="sm" onClick={download}>
          <Download className="i" />下载
        </Btn>
      }
    >
      <div className="flex flex-col gap-2.5 pb-2">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="dim small">
            {showSize != null ? fileSize(showSize) : null}
            {kind === 'html' && mode === 'render' ? `${showSize != null ? '，' : ''}沙箱预览，无法访问登录态` : null}
            {truncated ? `${showSize != null ? '，' : ''}仅显示前 512 KB` : null}
          </div>
          {state === 'ready' ? (
            <div className="flex items-center gap-1.5">
              {canToggleMode ? (
                <>
                  <Btn size="sm" kind={mode === 'render' ? 'main' : 'plain'} onClick={() => setMode('render')}>
                    {kind === 'html' ? '预览' : '渲染'}
                  </Btn>
                  <Btn size="sm" kind={mode === 'source' ? 'main' : 'plain'} onClick={() => setMode('source')}>源码</Btn>
                </>
              ) : null}
              {mode === 'source' ? (
                <Btn size="sm" kind={wrap ? 'main' : 'plain'} onClick={() => setWrap(v => !v)}>
                  <WrapText className="i" />换行
                </Btn>
              ) : null}
              <Btn size="sm" onClick={() => void copy(text)}>
                <Copy className="i" />复制
              </Btn>
            </div>
          ) : null}
        </div>

        {state === 'loading' ? <Loading compact text="正在读取文件…" progress={pct} />
          : state === 'too_large' ? <Empty>文件超过 2 MB，请下载后查看</Empty>
          : state === 'binary' ? <Empty>这是二进制文件，请下载后查看</Empty>
          : state === 'error' ? <Empty>{errMsg || '文件加载失败'}</Empty>
          : kind === 'html' && mode === 'render' ? (
            <div className="card relative overflow-hidden" style={{height: 'min(68dvh, 640px)'}}>
              <iframe
                title={name}
                srcDoc={text}
                sandbox="allow-scripts"
                referrerPolicy="no-referrer"
                className="absolute inset-0 h-full w-full"
                style={{border: 0, background: '#fff'}}
              />
            </div>
          ) : kind === 'markdown' && mode === 'render' ? (
            <div className="box max-h-[68dvh] overflow-y-auto">
              <Suspense fallback={<div className="code">{text}</div>}>
                <Markdown text={text} />
              </Suspense>
            </div>
          ) : (
            <div className="box max-h-[68dvh] overflow-auto">
              <pre className={wrap ? 'code whitespace-pre-wrap' : 'code whitespace-pre overflow-x-auto overflow-y-hidden'}>{line ? <AtLine text={text} line={line} /> : text}</pre>
            </div>
          )}
      </div>
    </Popup>
  );
}

/** The text with one line marked and in view. */
function AtLine({text, line}: {text: string; line: number}) {
  const mark = useRef<HTMLElement>(null), lines = useMemo(() => text.split('\n'), [text]), at = Math.min(line, lines.length);
  // It gives back a promise in new browsers, which is no cleaning up.
  useEffect(() => { mark.current?.scrollIntoView({block: 'center'}); }, [text, line]);
  return <>{lines.slice(0, at - 1).map(l => `${l}\n`).join('')}<mark ref={mark} className="atline">{lines[at - 1] || ' '}</mark>{lines.slice(at).map(l => `\n${l}`).join('')}</>;
}
