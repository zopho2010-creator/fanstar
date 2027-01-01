// The one way the page talks to the gateway. In a Capacitor app shell, requests target SERVER_URL with a Bearer token.

import {useEffect, useState} from 'react';
import {detectPlatform, isNativeShell} from '@/device/native';
import {menusGone} from '@/lib/backLayerStack';

export class ApiError extends Error {
  constructor(message: string, readonly status: number, readonly code: string, readonly request = '', readonly detail?: string) { super(message); }
  /** The request may not have arrived: asking again with the same content is right. */
  get lost() { return this.status === 0 || this.status === 502 || this.status === 503 || this.status === 504; }
}

const TOKEN_KEY = 'fan.native.token';
const RAW_SERVER = String((import.meta as ImportMeta & {env?: Record<string, string | undefined>}).env?.VITE_FAN_SERVER_URL ?? '').trim();
/** Build-time gateway origin for native app builds (empty on web so requests stay same-origin). */
export const SERVER_URL = RAW_SERVER.replace(/\/+$/, '');
/** The address other people and computers can open; inside an app the page itself has none. */
export const SITE = SERVER_URL || location.origin;

export const isNativeApp = (): boolean => isNativeShell();
export const apiUrl = (path: string): string => `${SERVER_URL}/api${path}`;
/** Build a gateway URL for root-relative paths such as `/component/...` or `/api/...`. */
export const gatewayUrl = (path: string): string => (path.startsWith('http://') || path.startsWith('https://') ? path : `${SERVER_URL}${path}`);

/** UUIDv4 that works in plain-HTTP contexts where `crypto.randomUUID` is unavailable. */
export function randomId(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') return crypto.randomUUID();
  const bytes = new Uint8Array(16);
  if (typeof crypto !== 'undefined' && typeof crypto.getRandomValues === 'function') crypto.getRandomValues(bytes);
  else for (let i = 0; i < 16; i++) bytes[i] = Math.floor(Math.random() * 256);
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const h = Array.from(bytes, b => b.toString(16).padStart(2, '0')).join('');
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
}

export function getToken(): string {
  if (!isNativeApp()) return '';
  try { return localStorage.getItem(TOKEN_KEY) || ''; } catch { return ''; }
}

let tokenGen = 0;

export function setToken(token: string | null | undefined): void {
  if (!isNativeApp() || !token) return;
  tokenGen += 1;
  try { localStorage.setItem(TOKEN_KEY, token); } catch { /* ignore storage errors */ }
}

const authBlobCache = new Map<string, string>();
const authBlobPending = new Map<string, Promise<string>>();

export function clearToken(): void {
  tokenGen += 1;
  try { localStorage.removeItem(TOKEN_KEY); } catch { /* ignore */ }
  for (const blobUrl of authBlobCache.values()) URL.revokeObjectURL(blobUrl);
  authBlobCache.clear();
  authBlobPending.clear();
}

export function clientTag(): string {
  if (!isNativeApp()) return 'web/1';
  const platform = detectPlatform();
  return platform === 'ios' ? 'ios/1' : platform === 'android' ? 'android/1' : 'web/1';
}

/** Every request has a number of its own; the gateway and the computers write it into their logs. */
export const headers = (): Record<string, string> => {
  const token = getToken();
  return {
    'X-Fan': '1',
    'X-Fan-Client': clientTag(),
    'X-Request-Id': randomId(),
    ...(token ? {Authorization: `Bearer ${token}`} : {}),
  };
};

export const fetchCredentials = (): RequestCredentials => (isNativeApp() ? 'omit' : 'same-origin');

export async function read(response: Response) {
  const data = await response.json().catch(() => ({}));
  if (!response.ok) throw new ApiError(data.message || '请求失败，请稍后重试', response.status, data.code || 'failed', response.headers.get('X-Request-Id') ?? '', typeof data.detail === 'string' ? data.detail : undefined);
  return data;
}

export async function api<T = unknown>(method: string, path: string, body?: unknown): Promise<T> {
  const raw = body instanceof Blob;
  let response: Response;
  try {
    response = await fetch(apiUrl(path), {
      method,
      credentials: fetchCredentials(),
      headers: {...headers(), ...(body === undefined ? {} : {'Content-Type': raw ? body.type || 'application/octet-stream' : 'application/json'})},
      body: body === undefined ? undefined : raw ? body : JSON.stringify(body),
      signal: AbortSignal.timeout(raw ? 300_000 : 25_000),
    });
  } catch { throw new ApiError('网络连接中断，请稍后重试', 0, 'offline'); }
  const answer = await read(response) as T;
  if (method !== 'GET') await menusGone();   // what follows may open a page
  return answer;
}

export const avatarUrl = (key: string | null | undefined) => (key ? apiUrl(`/avatars/${key}`) : null);
/** `small`: a small picture is enough. `full`: only the file itself, also when the computer that has it is away. */
export const fileUrl = (id: string, how?: 'small' | 'full') => apiUrl(`/files/${id}${how ? `?${how}=true` : ''}`);
export const stickerUrl = (id: string) => apiUrl(`/stickers/${id}`);

/** What `loadMedia` has brought before. */
export const mediaHere = (url: string): string | undefined => authBlobCache.get(url);
/** Fetch an authenticated media URL as a cached blob: URL in native app shells (no-op on web). */
export const loadAuthMedia = async (url: string): Promise<string> => (isNativeApp() ? loadMedia(url) : url);
/** The same everywhere. `type`: what it is, where the answer only says that it is a file. */
export async function loadMedia(url: string, type?: string): Promise<string> {
  if (!url || url.startsWith('blob:') || url.startsWith('data:')) return url;
  const cached = authBlobCache.get(url);
  if (cached) return cached;
  const existing = authBlobPending.get(url);
  if (existing) return existing;
  const gen = tokenGen;
  const task = fetch(url, {credentials: fetchCredentials(), headers: headers(), signal: AbortSignal.timeout(180_000)})
    .then(async res => {
      if (!res.ok) await read(res);
      const blob = await res.blob(), objectUrl = URL.createObjectURL(type ? new Blob([blob], {type}) : blob);
      if (gen !== tokenGen) {
        URL.revokeObjectURL(objectUrl);
        throw new Error('media cancelled');
      }
      authBlobCache.set(url, objectUrl);
      if (authBlobCache.size > 160) {
        const oldest = authBlobCache.keys().next().value;
        if (oldest) {
          URL.revokeObjectURL(authBlobCache.get(oldest)!);
          authBlobCache.delete(oldest);
        }
      }
      return objectUrl;
    })
    .finally(() => { if (gen === tokenGen) authBlobPending.delete(url); });
  authBlobPending.set(url, task);
  return task;
}

/** Resolve an image/media src so it works seamlessly with Cookie auth (web) and Bearer auth (Capacitor). */
export function useAuthMedia(url: string | null | undefined): string | null {
  const native = isNativeApp();
  const needsFetch = Boolean(native && url && !url.startsWith('blob:') && !url.startsWith('data:'));
  const [resolved, setResolved] = useState<string | null>(() => {
    if (!url) return null;
    if (!needsFetch) return url;
    return authBlobCache.get(url) ?? null;
  });
  useEffect(() => {
    if (!url) { setResolved(null); return; }
    if (!needsFetch) { setResolved(url); return; }
    const cached = authBlobCache.get(url);
    if (cached) { setResolved(cached); return; }
    let active = true;
    setResolved(null);
    void loadAuthMedia(url).then(next => { if (active) setResolved(next); }).catch(() => { if (active) setResolved(null); });
    return () => { active = false; };
  }, [url, needsFetch]);
  return resolved;
}
