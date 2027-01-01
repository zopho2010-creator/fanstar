import {useEffect, useRef, useState} from 'react';
import {api, type ApiError} from '@/api';
import {useLoad} from '@/lib/load';
import type {Memory} from '@/protocol';
import {chatName, nameOf, type S} from '@/sync/select';
import {useStore} from '@/sync/store';

/** The news only say that memories changed; what they say is read by the page that shows them. */
const useRev = () => useStore(s => [s.memory?.rev, s.me?.wishes, ...Object.values(s.chats).map(c => c.group?.goal)].join());

/** Something about memories, read again when any of them changed. */
export function useFresh<T>(path: string | null) {
  const got = useLoad<T>(path), rev = useRev(), seen = useRef(rev), {reload} = got;
  useEffect(() => { if (seen.current !== rev) { seen.current = rev; void reload(); } }, [rev, reload]);
  return got;
}
export interface Place { scope: Memory['scope']; place_id: string; count: number; pending: number }
export const useOverview = () => useFresh<{places: Place[]; pending: Memory[]}>('/memories/overview');

export interface Query { scope?: Memory['scope']; place?: string; find?: string }
/** A list of them, page by page; `null` asks for nothing. */
export function useMemories(of: Query | null) {
  const rev = useRev(), find = of?.find?.trim(), query = of && new URLSearchParams(Object.entries({...of, find}).flatMap(([k, v]) => (v ? [[k, String(v)]] : []))).toString();
  const [pages, setPages] = useState({query, n: 1}), n = pages.query === query ? pages.n : 1;
  const [again, setAgain] = useState(0), [got, setGot] = useState<{query: string; items: Memory[]; more: boolean; error?: ApiError} | null>(null);
  useEffect(() => {
    if (query === null) return;
    let on = true;
    const read = async () => {
      const items: Memory[] = [];
      let more = true;
      for (let k = 0; on && more && k < n; k++) {
        const page = await api<{items: Memory[]; more: boolean}>('GET', `/memories?${query}&skip=${items.length}`);
        items.push(...page.items);
        more = page.more;
      }
      if (on) setGot({query, items, more});
    };
    // Not for every letter that is typed.
    const timer = setTimeout(() => void read().catch((error: ApiError) => { if (on) setGot(old => ({...(old?.query === query ? old : {query, items: [], more: false}), error})); }), find ? 200 : 0);
    return () => { on = false; clearTimeout(timer); };
  }, [query, n, rev, find, again]);
  return {items: got?.items ?? [], more: Boolean(got?.more), error: got?.error, ready: got?.query === query, next: () => setPages({query, n: n + 1}), reload: () => { setGot(null); setAgain(k => k + 1); }};
}

/** Where it is kept, or shall be. */
export function placeName(s: S, m: Pick<Memory, 'scope' | 'place_id'>) {
  const [chat, bot] = m.place_id.split('/'), group = s.chats[chat] ? chatName(s, s.chats[chat]) : '群聊';
  return m.scope === 'user' ? '个人偏好' : m.scope === 'intro' ? `群简介，${group}` : m.scope === 'member' ? `${nameOf(s, bot)}，${group}` : nameOf(s, m.place_id);
}
