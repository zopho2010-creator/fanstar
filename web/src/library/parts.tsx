import {useMemo} from 'react';
import {useNavigate} from 'react-router-dom';
import {api, ApiError} from '@/api';
import type {Ability, Pack} from '@/protocol';
import {useStore} from '@/sync/store';
import {ask, attempt, notify} from '@/ui/popups';

export const UP = '/me/abilities';
export type Kind = Ability['kind'];
export const NAME: Record<Kind, string> = {skill: 'Skill', mcp: 'MCP'};

/** Whose skills and servers a page is about: all of mine, those of a pack, or those of a Bot, which may not have a pack yet. */
export interface Holder { at: string; pack?: Pack; bot?: string; mine?: boolean }

const there = (a?: Ability): a is Ability => Boolean(a && !a.removed && !a.proposed_by);
export function useHeld({pack, mine}: Holder, kind: Kind): Ability[] {
  const all = useStore(s => s.abilities);
  return useMemo(() => (mine ? Object.values(all) : (pack?.items ?? []).map(id => all[id])).filter(there).filter(a => a.kind === kind).sort((a, b) => a.name.localeCompare(b.name)), [all, pack, mine, kind]);
}
export const usePacks = () => { const packs = useStore(s => s.packs); return useMemo(() => Object.values(packs).filter(p => !p.removed).sort((a, b) => a.name.localeCompare(b.name)), [packs]); };
export const useUsers = (pack?: string) => { const bots = useStore(s => s.bots); return Object.values(bots).filter(b => pack && b.pack_id === pack && !b.archived && !b.deleted).length; };

export const newPack = (name: string) => api<{id: string}>('POST', '/packs', {name, items: []}).then(r => r.id);
export const savePack = (p: Pack, what: Partial<Pack>) => api('PATCH', `/packs/${p.id}`, {name: p.name, items: p.items, ...what});
/** What is in the library already goes into the pack. */
export const give = ({pack, bot}: Holder, ids: string[]) => (bot ? api('POST', `/bots/${bot}/abilities`, {ids}) : pack ? savePack(pack, {items: [...new Set([...pack.items, ...ids])]}) : Promise.resolve());

/** Somebody's text without a licence is only taken in when the owner says so. `false`: not taken in. */
export async function licensed(take: (unlicensed: boolean) => Promise<unknown>): Promise<boolean> {
  try { await take(false); return true; } catch (e) {
    if (!(e instanceof ApiError) || e.code !== 'no_license') { notify(e instanceof Error ? e.message : '操作失败', {tone: 'danger'}); return false; }
    return await ask({title: '未声明许可证', body: e.message, yes: '仍然添加', danger: false}) && attempt(take(true));
  }
}
export function useLeave() { const go = useNavigate(); return (to: string) => go(to, {replace: true}); }
