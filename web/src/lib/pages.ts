import {useCallback, useEffect, useRef, useState} from 'react';
import {api, ApiError} from '@/api';

const SIZE = 20;
/** A long list the server gives in pieces. What is shown stays until the new one is there. `null` as path: nothing to ask. */
export function usePages<T, R extends {items: T[]; total: number} = {items: T[]; total: number}>(path: string | null, idOf: (item: T) => string) {
  const [got, setGot] = useState<R | null>(null), [error, setError] = useState<ApiError | null>(null), [busy, setBusy] = useState<'' | 'first' | 'more'>(''), last = useRef(0), id = useRef(idOf);
  const load = useCallback(async (offset: number) => {
    if (!path) return;
    const n = ++last.current;
    setBusy(offset ? 'more' : 'first');
    try {
      const next = await api<R>('GET', `${path}${path.includes('?') ? '&' : '?'}limit=${SIZE}&offset=${offset}`);
      if (n !== last.current) return;
      setError(null);
      setGot(old => {
        if (!offset || !old) return next;
        const seen = new Set(old.items.map(id.current));
        return {...next, items: [...old.items, ...next.items.filter(x => !seen.has(id.current(x)))]};
      });
    } catch (wrong) {
      if (n === last.current) setError(wrong instanceof ApiError ? wrong : new ApiError('加载失败，请重试', 0, 'failed'));
    } finally { if (n === last.current) setBusy(''); }
  }, [path]);
  useEffect(() => { void load(0); return () => { last.current++; }; }, [load]);
  const items = got?.items ?? [];
  return {data: got, items, total: got?.total ?? 0, error, busy, reload: () => load(0), more: () => load(items.length)};
}
