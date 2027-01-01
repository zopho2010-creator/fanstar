// What differs between a browser and an app shell is kept here; the pages only call these.

import {getDeviceBridge, isNativeShell} from './native';

export interface Picked { file: File; width?: number; height?: number }

let picking = 0;
/** Gives up the picker that is still waited for. */
let left: (() => void) | null = null;
const pickListeners = new Set<() => void>();
const emitPicking = () => { pickListeners.forEach(fn => fn()); };

/** True while a native file picker is open so mobile history guards do not call `history.back()` mid-pick. */
export const isPickingFiles = () => picking > 0;
export function subscribePickingFiles(listener: () => void) {
  pickListeners.add(listener);
  return () => { pickListeners.delete(listener); };
}

/** `camera`: take a photo now instead of choosing one. */
export function pickFiles({accept = '', many = true, camera = false} = {}): Promise<File[]> {
  return new Promise(done => {
    const input = Object.assign(document.createElement('input'), {
      type: 'file', multiple: many, accept, tabIndex: -1, ...(camera ? {capture: 'environment'} : {}),
    });
    input.setAttribute('aria-hidden', 'true');
    // Keep the input attached to the DOM and strongly referenced: iOS Safari / WebKit drops `change`
    // on detached file inputs (especially on the first picker launch) when the native sheet takes over.
    Object.assign(input.style, {
      position: 'fixed', left: '-9999px', top: '0', width: '1px', height: '1px', opacity: '0', pointerEvents: 'none',
    });
    left?.();   // one that was dismissed without a word
    document.body.appendChild(input);
    picking += 1;
    emitPicking();

    let settled = false, away = true, focusTimer = 0;
    const back = () => { if (away) { away = false; picking -= 1; emitPicking(); } };
    const finish = (files: File[]) => {
      if (settled) return;
      settled = true;
      left = null;
      window.clearTimeout(focusTimer);
      window.removeEventListener('focus', onFocus);
      done(files);
      window.setTimeout(() => { input.remove(); back(); }, 0);
    };
    left = () => finish([]);
    const onChange = () => finish([...(input.files ?? [])]);
    const onCancel = () => finish([]);
    // Older iOS Safari says nothing when the picker is dismissed. The focus also comes back while a chosen video or HEIC is still
    // being prepared, which takes as long as it takes: so only the page is freed here, and a `change` that comes later still counts.
    const onFocus = () => {
      window.clearTimeout(focusTimer);
      focusTimer = window.setTimeout(back, 1000);
    };

    input.addEventListener('change', onChange, {once: true});
    input.addEventListener('cancel', onCancel, {once: true});
    window.addEventListener('focus', onFocus);
    try {
      input.click();
    } catch {
      finish([]);
    }
  });
}

export async function measure(file: File): Promise<Picked> {
  if (!file.type.startsWith('image/')) return {file};
  try {
    const image = await createImageBitmap(file), {width, height} = image;
    image.close();
    return {file, width, height};
  } catch { return {file}; }
}

/** A square picture of at most 256 px, cut from the middle. */
export async function squarePicture(file: File): Promise<Blob> {
  const image = await createImageBitmap(file), side = Math.min(image.width, image.height), size = Math.min(256, side);
  const canvas = Object.assign(document.createElement('canvas'), {width: size, height: size});
  canvas.getContext('2d')!.drawImage(image, (image.width - side) / 2, (image.height - side) / 2, side, side, 0, 0, size, size);
  image.close();
  return new Promise((done, fail) => canvas.toBlob(b => (b ? done(b) : fail(new Error('no picture'))), 'image/webp', .9));
}

/** An app always has the sharing of its system, a page only where the browser offers it. */
export const canShare = () => isNativeShell() || (typeof navigator.share === 'function' && touch());
export const share = (text: string, url: string) => getDeviceBridge().share({text, url});
export const touch = () => matchMedia('(pointer: coarse)').matches;
/** A device one holds in the hand, with a camera a page may use. */
export const canScan = () => touch() && Boolean(navigator.mediaDevices?.getUserMedia);

export {
  detectPlatform,
  getDeviceBridge,
  isNativeShell,
  type AppInfo,
  type DeviceBridge,
  type HapticStyle,
  type NativePlatform,
  type ShareInput,
} from './native';
