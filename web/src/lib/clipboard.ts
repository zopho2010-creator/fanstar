import {notify} from '@/ui/popups';

export async function copyText(text: string) {
  if (navigator.clipboard && window.isSecureContext) return navigator.clipboard.writeText(text);
  // Plain-http deployments have no Clipboard API.
  const area = document.createElement('textarea');
  area.value = text; area.setAttribute('readonly', ''); area.style.cssText = 'position:fixed;top:-1000px;opacity:0';
  // An open dialog makes the rest of the page inert, so the text is selected inside it.
  ([...document.querySelectorAll('dialog[open]')].at(-1) || document.body).append(area); area.select();
  const ok = document.execCommand('copy'); area.remove();
  if (!ok) throw Error('copy failed');
}

/** Copies and says so (`done`: what to say; null when the button itself shows it). Whether it worked. */
export async function copy(text: string, done: string | null = '已复制'): Promise<boolean> {
  try { await copyText(text); } catch { notify('复制失败，请手动选择文字复制', {tone: 'danger'}); return false; }
  if (done) notify(done, {tone: 'good'});
  return true;
}
