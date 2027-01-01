import {useEffect, useState} from 'react';
import {api} from '@/api';

// Notifications of this device while no page is open. An app shell will bring its own way behind the same functions.

export type PushState = 'on' | 'off' | 'refused' | 'missing' | 'checking';
const can = () => 'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window;
const bytes = (text: string) => Uint8Array.from(atob(text.replace(/-/g, '+').replace(/_/g, '/')), c => c.charCodeAt(0));

export async function pushState(): Promise<PushState> {
  if (!can()) return 'missing';
  if (Notification.permission === 'denied') return 'refused';
  const worker = await navigator.serviceWorker.getRegistration();
  return Notification.permission === 'granted' && await worker?.pushManager.getSubscription() ? 'on' : 'off';
}
export async function pushOn(): Promise<PushState> {
  if (!can()) return 'missing';
  if (await Notification.requestPermission() !== 'granted') return pushState();
  const worker = await navigator.serviceWorker.ready, {key} = await api<{key: string}>('GET', '/push');
  const old = await worker.pushManager.getSubscription(), same = old?.options.applicationServerKey && btoa(String.fromCharCode(...new Uint8Array(old.options.applicationServerKey))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '') === key;
  if (old && !same) await old.unsubscribe();
  const now = (same ? old : null) ?? await worker.pushManager.subscribe({userVisibleOnly: true, applicationServerKey: bytes(key)});
  await api('POST', '/push', {endpoint: now.endpoint, keys: now.toJSON().keys});
  return 'on';
}
export async function pushOff(): Promise<PushState> {
  const now = await (await navigator.serviceWorker.getRegistration())?.pushManager.getSubscription();
  if (now) { await api('DELETE', '/push', {endpoint: now.endpoint}); await now.unsubscribe(); }
  return 'off';
}
/** At every start: the browser may have changed the address, and the login may be another. */
export const refreshPush = async () => { if (await pushState() === 'on') await pushOn(); };
export const startWorker = () => { if ('serviceWorker' in navigator && import.meta.env.PROD) void navigator.serviceWorker.register('/sw.js').catch(() => {}); };
export function usePushState() {
  const [state, setState] = useState<PushState>('checking');
  useEffect(() => { void pushState().then(setState, () => setState('missing')); }, []);
  return [state, setState] as const;
}
