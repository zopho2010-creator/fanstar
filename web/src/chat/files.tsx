import {FileCode2, FileText, Table} from 'lucide-react';
import {ApiError, apiUrl, fileUrl, useAuthMedia} from '@/api';
import {fileSize} from '@/lib/time';
import type {FilePart, Part} from '@/protocol';
import {Row, Sq} from '@/ui/parts';
import type {Attached} from '@/sync/store';
import {notify} from '@/ui/popups';
import {download, readFile, saveBlob} from '@/ui/save';
import {viewPictures} from '@/ui/viewer';
import {fileHere} from './attachments';
import {isInlinePreviewable, isOffice, MAX_OFFICE_BYTES, MAX_PREVIEW_BYTES, previewKind, previewLabel} from './previewMeta';
import {openFilePreview, openOffice, openPdf} from './FilePreview';
import {Voice} from './Voice';

// Files of a chat, and files a Bot's computer still has.

export const isPicture = (mime: string) => /^image\/(png|jpe?g|gif|webp|avif)$/.test(mime);

/** Shown at its size from the start, so nothing moves when it arrives. */
export function Picture({file, all}: {file: FilePart; all: FilePart[]}) {
  const w = file.width ?? 230, h = file.height ?? 170, scale = Math.min(1, 260 / w, 300 / h);
  const src = useAuthMedia(fileUrl(file.id, file.held ? 'small' : undefined));
  const open = () => void viewPictures(all.map(f => ({src: fileUrl(f.id, f.held ? 'full' : undefined), small: f.held ? fileUrl(f.id, 'small') : undefined, name: f.name, mime: f.mime, width: f.width, height: f.height})), all.indexOf(file));
  return (
    <button type="button" data-hold={file.id} aria-label={`查看图片 ${file.name}`} onClick={open}>
      <img className="pic" src={src ?? undefined} alt={file.name} loading="lazy" width={Math.max(60, Math.round(w * scale))} height={Math.max(40, Math.round(h * scale))} style={{aspectRatio: `${w} / ${h}`}} />
    </button>
  );
}

/** The pictures, recordings and files of a message, whoever sent it. */
export function Files({parts}: {parts: Part[]}) {
  const files = parts.filter((p): p is FilePart => p.kind === 'file'), pictures = files.filter(f => isPicture(f.mime));
  return <>{files.map(f => (f.seconds ? <Voice key={f.id} file={f} /> : isPicture(f.mime) ? <Picture key={f.id} file={f} all={pictures} /> : <FileCard key={f.id} file={f} />))}</>;
}

/** Previews HTML, Markdown, code, and text inline; downloads everything else without navigating the WebView away. */
function openFile(file: FilePart) {
  const kind = previewKind(file.name, file.mime), url = fileUrl(file.id, file.held ? 'full' : undefined), save = () => void download(url, file.name);
  if (isInlinePreviewable(kind)) openFilePreview({name: file.name, kind, mime: file.mime, size: file.size, url, onDownload: save});
  else if (kind === 'pdf' || (isOffice(kind) && file.size <= MAX_OFFICE_BYTES)) void readFile(url, file.name).then(blob => { if (blob) { if (isOffice(kind)) openOffice(blob, file.name, kind); else openPdf(blob, file.name); } }).catch(told);
  else save();
}
export function FileCard({file}: {file: FilePart}) {
  const kind = previewKind(file.name, file.mime);
  const sub = [previewLabel(kind), fileSize(file.size)].filter(Boolean).join('，');
  const icon = kind === 'excel' ? Table : kind === 'html' || kind === 'code' || kind === 'markdown' ? FileCode2 : FileText;
  return <div data-hold={file.id} className="card w-[280px] max-w-full"><Row s lead={<Sq icon={icon} />} t={file.name} sub={sub} label={`打开 ${file.name}`} onClick={() => openFile(file)} /></div>;
}
/** Shows what is here already. False: it is of a kind that cannot be shown. */
function showBlob(blob: Blob, name: string, line?: number): boolean {
  const kind = previewKind(name, blob.type);
  if (kind === 'image' || isPicture(blob.type)) {
    const url = URL.createObjectURL(blob);
    void viewPictures([{src: url, name}]);
    setTimeout(() => URL.revokeObjectURL(url), 300_000);
  } else if (kind === 'pdf') openPdf(blob, name);
  else if (isOffice(kind) && blob.size <= MAX_OFFICE_BYTES) openOffice(blob, name, kind);
  else if (isInlinePreviewable(kind)) openFilePreview({name, kind, mime: blob.type, size: blob.size, blob, line, onDownload: () => void saveBlob(blob, name)});
  else return false;
  return true;
}
/** One of the files about to be sent: from this device, or from the server when it was picked before the page was opened. */
export function openPicked(file: Attached, all: Attached[]) {
  const picture = ({key, done}: Attached) => fileHere(key)?.src ?? (!fileHere(key) && done && isPicture(done.mime) ? fileUrl(done.id) : null);
  if (picture(file)) {
    const pictures = all.filter(picture);
    void viewPictures(pictures.map(f => ({src: picture(f)!, name: f.name})), pictures.indexOf(file));
    return;
  }
  const here = fileHere(file.key)?.file;
  if (here ? !showBlob(here, file.name) : file.done && previewKind(file.name, file.done.mime) === 'download') notify('暂不支持预览此类文件');
  else if (!here && file.done) openFile(file.done);
}

const told = (error: unknown) => notify(error instanceof ApiError ? error.message : '文件加载失败', {tone: 'danger'});
const machineFile = (chat: string, bot: string, path: string, only = false) =>
  apiUrl(`/chats/${chat}/bots/${bot}/file?${new URLSearchParams(only ? {path, download: 'true'} : {path})}`);

export async function openMachineFile(chat: string, bot: string, path: string, {only = false, line}: {only?: boolean; line?: number} = {}) {
  const name = path.split(/[\\/]/).at(-1) || path, save = () => void download(machineFile(chat, bot, path, true), name);
  if (only) return save();
  // What cannot be shown because of its size is not fetched for nothing.
  const guess = previewKind(name, ''), most = isInlinePreviewable(guess) ? {bytes: MAX_PREVIEW_BYTES, tooLarge: (size: number) => openFilePreview({name, kind: guess, size, onDownload: save})} : isOffice(guess) ? {bytes: MAX_OFFICE_BYTES, tooLarge: save} : undefined;
  try {
    const blob = await readFile(machineFile(chat, bot, path), name, most);
    if (!blob) return;
    if (!showBlob(blob, name, line)) await saveBlob(blob, name);
  } catch (error) { told(error); }
}
