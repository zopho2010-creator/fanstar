import {api, ApiError, gatewayUrl} from '@/api';
import type {Item, Manifest} from '@/protocol';
import type {Version} from './library';

/** Use another version in one chat. When its contents have another form the new version converts them, in a frame like the one it runs in. */
export async function useVersion(placement: string, to: Version, confirmPermissions = false): Promise<void> {
  const extra = confirmPermissions ? {confirm_permissions: true} : {};
  try { await api('PATCH', `/placements/${placement}`, {version: to.version, ...extra}); }
  catch (error) {
    if (!(error instanceof ApiError) || error.code !== 'needs_conversion') throw error;
    const {items, manifest} = await api<{items: Item[]; manifest: Manifest}>('GET', `/placements/${placement}/items`);
    const converted = await convert(to.hash, items.map(({collection, id, body}) => ({collection, id, body})), manifest.format);
    await api('PATCH', `/placements/${placement}`, {version: to.version, converted, ...extra});
  }
}
type Plain = Pick<Item, 'collection' | 'id' | 'body'>;
function convert(hash: string, items: Plain[], from: number): Promise<Plain[]> {
  return new Promise((done, fail) => {
    const frame = Object.assign(document.createElement('iframe'), {src: gatewayUrl(`/component/${hash}`), hidden: true});
    frame.setAttribute('sandbox', 'allow-scripts');
    const end = (work: () => void) => { clearTimeout(timer); removeEventListener('message', hear); frame.remove(); work(); };
    const no = (why: string) => end(() => fail(new ApiError(`内容转换失败，已保留原版本。${why}`, 422, 'not_converted')));
    const hear = ({source, data: m}: MessageEvent) => {
      if (source !== frame.contentWindow || !m) return;
      if (m.loaded) frame.contentWindow!.postMessage({convert: {items, from}}, '*');
      else if (m.converted) end(() => done(m.converted));
      else if (m.failed) no(String(m.failed).slice(0, 200));
    };
    const timer = setTimeout(() => no('插件无响应'), 20_000);
    addEventListener('message', hear);
    document.body.append(frame);
  });
}
