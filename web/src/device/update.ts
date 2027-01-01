import {create} from 'zustand';
import {api, SITE} from '@/api';
import {detectPlatform, getDeviceBridge, isNativeShell} from './native';

// The Android app replaces itself: it fetches the newer one from its server, the system installs it. A page is always the newest.

interface Updater {
  fetch(what: {url: string}): Promise<void>;
  fetched(): Promise<{version?: string}>;
  cancel(): Promise<void>;
  install(): Promise<void>;
  addListener(event: 'progress', told: (now: {done: number}) => void): unknown;
}
export interface Offer { version: string; size: number }
/** `here`: the version in use. `offer`: a newer one. */
export const useUpdate = create<{here: string; offer: Offer | null; state: 'offered' | 'fetching' | 'ready' | 'failed'; done: number}>(() => ({here: '', offer: null, state: 'offered', done: 0}));

const updater = () => (isNativeShell() && detectPlatform() === 'android' ? (window.Capacitor?.Plugins as {AppUpdate?: Updater} | undefined)?.AppUpdate : undefined);
export const canUpdate = () => updater() !== undefined;

/** 1.10 comes after 1.9. */
export function isNewer(one: string, other: string) {
  const [a, b] = [one, other].map(v => v.split('.').map(Number));
  for (let k = 0; k < Math.max(a.length, b.length); k++) if ((a[k] ?? 0) !== (b[k] ?? 0)) return (a[k] ?? 0) > (b[k] ?? 0);
  return false;
}

let asking: Promise<void> | null = null, asked = 0, heard = false;
/** Asks the server which version there is. */
export function checkUpdate(): Promise<void> {
  const app = updater();
  if (!app) return Promise.resolve();
  return asking ??= (async () => {
    const {version: here} = await getDeviceBridge().appVersion();
    useUpdate.setState({here});
    const {clients} = await api<{clients?: {android?: Offer | null}}>('GET', '/version'), offer = clients?.android;
    asked = Date.now();
    if (!offer || !isNewer(offer.version, here)) { useUpdate.setState({offer: null, state: 'offered'}); return; }
    const now = useUpdate.getState();
    if (now.offer?.version === offer.version) return;
    if (now.state === 'fetching') await app.cancel();
    const {version} = await app.fetched().catch(() => ({version: undefined}));
    useUpdate.setState({offer, state: version === offer.version ? 'ready' : 'offered', done: 0});
  })().finally(() => { asking = null; });
}

const TOLD = 'fan-update-told', PAUSE = 10 * 60_000;
/** When the app opens and when one comes back to it. `tell`: called once for every new version. */
export function watchUpdates(tell: () => void) {
  if (!canUpdate()) return;
  const look = () => {
    if (document.hidden || Date.now() - asked < PAUSE) return;
    void checkUpdate().then(() => {
      const version = useUpdate.getState().offer?.version;
      // Not while something is being written: it is said the next time.
      if (!version || localStorage.getItem(TOLD) === version || document.activeElement?.matches('input, textarea')) return;
      localStorage.setItem(TOLD, version);
      tell();
    }).catch(() => {});
  };
  look();
  document.addEventListener('visibilitychange', look);
  return () => document.removeEventListener('visibilitychange', look);
}

let turn = 0;
export async function fetchUpdate() {
  const app = updater(), mine = ++turn;
  if (!app) return;
  if (!heard) { heard = true; app.addListener('progress', ({done}) => useUpdate.setState({done})); }
  useUpdate.setState({state: 'fetching', done: 0});
  const state = await app.fetch({url: `${SITE}/install/android`}).then(() => 'ready' as const, () => 'failed' as const);
  if (mine === turn) useUpdate.setState({state});
}
export function cancelUpdate() {
  turn++;
  useUpdate.setState({state: 'offered', done: 0});
  void updater()?.cancel();
}
/** False: the system was not told that this app may install one. */
export const installUpdate = async () => {
  try { await updater()?.install(); return true; } catch (error) {
    if ((error as {code?: string} | null)?.code === 'NOT_ALLOWED') return false;
    throw error;
  }
};
