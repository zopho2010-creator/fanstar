import {ApiError, fetchCredentials, headers, read} from '@/api';
import {catchDownloads, saveFile, type Saved} from '@/device/save';
import {fileSize} from '@/lib/time';
import {notify, progress} from './popups';

// The one way anything is downloaded, with what there is to say about it.

const SOON = 300;   // what is there by then needs no notice
const QUIET = 120_000;   // a computer on a poor line is asked several times before this

/** Reads a file, and says how far it is unless it is there at once. Null: taken back, or larger than `most`, which `tooLarge` hears. */
export async function readFile(url: string, name: string, most?: {bytes: number; tooLarge: (size: number) => void}): Promise<Blob | null> {
  const stop = new AbortController();
  let taken = false, timer = 0;
  let words = `正在下载 ${name}…`, part: number | null = null, shown: ReturnType<typeof progress> | null = null;
  const late = window.setTimeout(() => { shown = progress(words, () => { taken = true; stop.abort(); }, part); }, SOON);
  const wait = () => { clearTimeout(timer); timer = window.setTimeout(() => stop.abort(), QUIET); };
  let told = 0;
  try {
    wait();
    const response = await fetch(url, {credentials: fetchCredentials(), headers: headers(), signal: stop.signal});
    if (!response.ok) await read(response);
    const size = Number(response.headers.get('Content-Length')) || 0, pieces: Uint8Array<ArrayBuffer>[] = [], type = response.headers.get('Content-Type') ?? '';
    if (most && size > most.bytes) { stop.abort(); most.tooLarge(size); return null; }
    const reader = response.body!.getReader();
    for (let got = 0; ;) {
      const {done, value} = await reader.read();
      if (done) break;
      wait();
      got += value.length;
      if (most && got > most.bytes) { taken = true; stop.abort(); most.tooLarge(got); return null; }
      pieces.push(value);
      const now = Date.now();
      if (now - told >= 120 || (size > 0 && got >= size)) {
        told = now;
        if (size > 0) {
          part = Math.min(100, Math.floor(got / size * 100));
          words = `正在下载 ${name} ${part}%（${fileSize(got)} / ${fileSize(size)}）`;
        } else {
          words = `正在下载 ${name}（${fileSize(got)}）`;
        }
        (shown as ReturnType<typeof progress> | null)?.say(words, part);
      }
    }
    return new Blob(pieces, {type});
  } catch (error) {
    if (taken) return null;
    if (error instanceof ApiError) throw error;
    throw new ApiError('下载中断，请重新下载', 0, 'offline');
  } finally {
    clearTimeout(timer);
    clearTimeout(late);
    (shown as ReturnType<typeof progress> | null)?.close();
  }
}

async function say(work: Promise<Saved | null>) {
  try {
    const saved = await work;
    if (saved?.how === 'tap') notify('文件已就绪', {action: {label: '保存', on: () => void say(saved.save())}});
    if (saved?.how === 'kept') {
      const {open} = saved;
      notify('已保存到手机的“下载”文件夹', {tone: 'good', action: open && {label: '打开', on: () => void open().catch(() => notify('没有可以打开该文件的应用', {tone: 'danger'}))}});
    }
  } catch (error) { notify(error instanceof ApiError ? error.message : '文件保存失败', {tone: 'danger'}); }
}
export const saveBlob = (blob: Blob | Promise<Blob>, name: string) => say(Promise.resolve(blob).then(b => saveFile(b, name)));
export const download = (url: string, name: string) => say(readFile(url, name).then(blob => blob && saveFile(blob, name)));

export const startDownloads = () => catchDownloads((blob, name) => void saveBlob(blob, name));
