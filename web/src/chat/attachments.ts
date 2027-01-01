import {create} from 'zustand';
import {api, ApiError, fileUrl, randomId, useAuthMedia} from '@/api';
import {measure} from '@/device';
import {unsaved} from '@/lib/fresh';
import type {FilePart} from '@/protocol';
import {setFiles, useStore, type Attached} from '@/sync/store';
import {notify} from '@/ui/popups';

/** The files as this device has them, by their key, until they are sent; `src` shows a picture. */
const local = create<Record<string, {file: File; src?: string}>>(() => ({}));
unsaved.add(() => Object.values(useStore.getState().drafts).some(d => d.files?.some(f => !f.done)));
const MOST = 10, isImage = /^image\/(png|jpeg|gif|webp|avif)$/;
const largest = (file: File) => (isImage.test(file.type) ? 10 : 20);   // MB, as the gateway has it

export function attach(chat: string, files: File[]) {
  const room = MOST - (useStore.getState().drafts[chat]?.files?.length ?? 0);
  if (files.length > room) notify(`一次最多发 ${MOST} 个附件`, {tone: 'danger'});
  for (const file of files.slice(0, Math.max(0, room))) void one(chat, file);
}
/** `seconds`: how long it is, for a recording. */
export async function upload(chat: string, file: File, seconds?: number): Promise<FilePart> {
  if (file.size > largest(file) << 20) throw new ApiError(`“${file.name}”超出大小限制，最大 ${largest(file)} MB`, 413, 'too_large');
  const {width, height} = await measure(file), query = new URLSearchParams({chat_id: chat, name: file.name || '图片.png', ...(width && height ? {width: String(width), height: String(height)} : {}), ...(seconds ? {seconds: String(seconds)} : {})});
  return api<FilePart>('POST', `/files?${query}`, file);
}
async function one(chat: string, file: File) {
  if (file.size > largest(file) << 20) { notify(`“${file.name}”超出大小限制，最大 ${largest(file)} MB`, {tone: 'danger'}); return; }
  const key = randomId();
  local.setState({[key]: {file, src: file.type.startsWith('image/') ? URL.createObjectURL(file) : undefined}});
  setFiles(chat, list => [...list, {key, name: file.name, size: file.size, at: Date.now()}]);
  try {
    const done = await upload(chat, file);
    setFiles(chat, list => list.map(a => (a.key === key ? {...a, done} : a)));
  } catch (error) {
    detach(chat, key);
    notify(`“${file.name}”上传失败：${(error as Error).message}`, {tone: 'danger'});
  }
}
function forget(keys: string[]) {
  for (const key of keys) { const src = local.getState()[key]?.src; if (src) URL.revokeObjectURL(src); }
  local.setState(s => Object.fromEntries(Object.entries(s).filter(([key]) => !keys.includes(key))), true);
}
export function detach(chat: string, key: string) {
  setFiles(chat, list => list.filter(a => a.key !== key));
  forget([key]);
}
export function takeAttached(chat: string): FilePart[] {
  const files = useStore.getState().drafts[chat]?.files ?? [];
  setFiles(chat, () => []);
  forget(files.map(f => f.key));
  return files.flatMap(f => f.done ?? []);
}
/** What a picked picture is shown from: this device, or the server when it was picked before the page was opened. */
export function usePreview({key, done}: Attached): string | undefined {
  const here = local(s => s[key]?.src), there = useAuthMedia(!here && done && isImage.test(done.mime) ? fileUrl(done.id) : null);
  return here ?? there ?? undefined;
}
export const fileHere = (key: string) => local.getState()[key];
