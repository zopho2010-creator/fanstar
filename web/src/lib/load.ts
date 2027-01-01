import {useCallback, useEffect, useRef, useState} from 'react';
import {api, ApiError} from '@/api';

/** Who shows which answer now: asked again in one place, it is new in all of them. */
const shown = new Map<string, Set<(data: unknown) => void>>();

/** Something that is asked for when a page shows it, not part of the news. `null` as path: nothing to ask; `body`: asked with POST. */
export function useLoad<T>(path: string | null, body?: unknown) {
  const sent = body === undefined ? '' : JSON.stringify(body), key = path && `${path} ${sent}`;
  const [got, setGot] = useState<{key: string; data?: T; error?: ApiError} | null>(null), last = useRef(0);
  const reload = useCallback(async () => {
    if (!key || !path) return;
    const n = ++last.current;
    try { const data = await api<T>(sent ? 'POST' : 'GET', path, sent ? JSON.parse(sent) : undefined); if (n === last.current) shown.get(key)?.forEach(tell => tell(data)); }
    catch (error) { if (n === last.current) setGot(old => ({key, data: old?.key === key ? old.data : undefined, error: error as ApiError})); }
  }, [key, path, sent]);
  useEffect(() => {
    if (!key) return;
    const tell = (data: unknown) => setGot({key, data: data as T}), all = shown.get(key) ?? new Set();
    shown.set(key, all.add(tell));
    void reload();
    return () => { last.current++; all.delete(tell); if (!all.size) shown.delete(key); };
  }, [key, reload]);
  const here = got?.key === key ? got : null;
  return {data: here?.data, error: here?.error, loading: !here && key !== null, reload};
}
