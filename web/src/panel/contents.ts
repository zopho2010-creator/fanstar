import {useEffect} from 'react';
import {create} from 'zustand';
import {api, type ApiError} from '@/api';
import type {Edit, Item, Manifest, Placement} from '@/protocol';

/** The contents of the components that were opened, by placement. Only what is newer is read again. */
export interface Contents { hash: string; manifest: Manifest; items: Map<string, Item>; rev: number }
const useAll = create<Record<string, Contents | undefined>>(() => ({}));
const reading = new Map<string, Promise<void>>();
export const itemKey = (i: Pick<Item, 'collection' | 'id'>) => `${i.collection} ${i.id}`;

async function read(id: string, fresh = false): Promise<void> {
  const held = fresh ? undefined : useAll.getState()[id];
  const got = await api<{items: Item[]; rev: number; hash: string; manifest?: Manifest}>('GET', `/placements/${id}/items?since=${held?.rev ?? 0}`);
  if (!got.manifest && got.hash !== held?.hash) return read(id, true);   // another version: another form
  const items = new Map(held?.items);
  for (const item of got.items) if (item.deleted) items.delete(itemKey(item)); else items.set(itemKey(item), item);
  useAll.setState({[id]: {hash: got.hash, manifest: got.manifest ?? held!.manifest, items, rev: got.rev}});
}
export function readContents(id: string): Promise<void> {
  const under = reading.get(id);
  if (under) return under;
  const work = read(id).finally(() => reading.delete(id));
  reading.set(id, work);
  return work;
}
/** Why the contents did not come. What the line lost is asked for again by itself. */
const useTrouble = create<Record<string, ApiError | undefined>>(() => ({}));
const readAndTell = (id: string) => readContents(id).then(() => { useTrouble.setState({[id]: undefined}); }, (error: ApiError) => { useTrouble.setState({[id]: error}); return error; });
/** For `Pending`, while there are none. */
export const usePendingContents = (id: string) => ({error: useTrouble(s => s[id]), reload: () => readAndTell(id)});
export function useContents(placement: Placement | undefined): Contents | undefined {
  const id = placement?.id ?? '', held = useAll(s => s[id]), stale = Boolean(placement && !placement.native && (!held || held.rev < placement.items_rev || held.hash !== placement.hash));
  useEffect(() => {
    if (!stale) return;
    let timer = 0, on = true;
    const again = () => void readAndTell(id).then(e => { if (on && e?.lost) timer = window.setTimeout(again, 2000); });
    again();
    return () => { on = false; clearTimeout(timer); };
  }, [id, stale, placement?.items_rev]);
  return held;
}
export const writeItems = (placement: string, edits: Edit[]) => api<{change: string}>('POST', `/placements/${placement}/items`, {edits});
