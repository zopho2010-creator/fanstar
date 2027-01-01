// Handing a file to whoever uses the device: a browser saves it by itself, an iPhone shares it, the Android app writes it into the
// folder for downloads (SaveFilePlugin.java), because a page inside an app has no downloads of its own.

import {detectPlatform, isNativeShell} from './native';

interface Saver {
  begin(file: {name: string}): Promise<{id: string}>;
  write(piece: {id: string; data: string}): Promise<void>;
  end(file: {id: string}): Promise<{uri: string}>;
  drop(file: {id: string}): Promise<void>;
  open(file: {uri: string; name: string}): Promise<void>;
}
export type Saved =
  | {how: 'saved' | 'cancelled'}
  /** In the folder for downloads of a phone; `open` shows it. */
  | {how: 'kept'; open?: () => Promise<void>}
  /** An iPhone only shares right after a tap: `save` wants another one. */
  | {how: 'tap'; save: () => Promise<Saved>};

const PIECE = 768 << 10;
const saver = () => (isNativeShell() && detectPlatform() === 'android' ? (window.Capacitor?.Plugins as {SaveFile?: Saver} | undefined)?.SaveFile : undefined);
const base64 = (piece: Blob) => new Promise<string>((done, fail) => {
  const reader = new FileReader();
  reader.onload = () => done(String(reader.result).split(',', 2)[1] ?? '');
  reader.onerror = () => fail(reader.error ?? new Error('unreadable'));
  reader.readAsDataURL(piece);
});

async function keep(to: Saver, blob: Blob, name: string): Promise<Saved> {
  const {id} = await to.begin({name});
  try {
    for (let at = 0; at < blob.size; at += PIECE) await to.write({id, data: await base64(blob.slice(at, at + PIECE))});
    const {uri} = await to.end({id});
    // The system lets an app install others only with a right of its own, which this one does not ask for.
    return {how: 'kept', open: /\.apk$/i.test(name) ? undefined : () => to.open({uri, name})};
  } catch (error) {
    await to.drop({id}).catch(() => {});
    throw error;
  }
}

const isIPhone = () => /iP(?:hone|ad|od)/i.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
async function shareFile(file: File): Promise<Saved> {
  try { await navigator.share({files: [file]}); return {how: 'saved'}; } catch (error) {
    const why = (error as {name?: string} | null)?.name;
    if (why === 'AbortError') return {how: 'cancelled'};
    if (why === 'NotAllowedError') return {how: 'tap', save: () => shareFile(file)};
    throw error;
  }
}

export async function saveFile(blob: Blob, wanted: string): Promise<Saved> {
  const kind = /\.\w+$/.test(wanted) ? undefined : /^image\/(png|jpeg|gif|webp|avif)$/.exec(blob.type)?.[1];
  const name = (wanted.replace(/[\\/:*?"<>|]/g, '_') || 'download') + (kind ? `.${kind === 'jpeg' ? 'jpg' : kind}` : ''), android = saver();
  if (android) return keep(android, blob, name);
  if (isIPhone()) {
    const file = new File([blob], name, {type: blob.type || 'application/octet-stream'});
    if (navigator.canShare?.({files: [file]})) return shareFile(file);
  }
  const url = URL.createObjectURL(blob), link = Object.assign(document.createElement('a'), {href: url, download: name});
  link.style.display = 'none';
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
  return {how: 'saved'};
}

/** Tables, code and drawings in a reply bring a download of their own, which does nothing inside the Android app. */
export function catchDownloads(save: (blob: Promise<Blob>, name: string) => void) {
  if (!saver()) return;
  document.addEventListener('click', event => {
    const link = (event.target as Element | null)?.closest?.<HTMLAnchorElement>('a[download][href^="blob:"]');
    if (!link) return;
    event.preventDefault();
    save(fetch(link.href).then(r => r.blob()), link.download);   // read now: the address is taken back right after the click
  }, true);
}
