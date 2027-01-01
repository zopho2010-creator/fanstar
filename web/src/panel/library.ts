import {useCallback, useEffect} from 'react';
import {create} from 'zustand';
import {api, type ApiError} from '@/api';
import type {Icon, Manifest} from '@/protocol';

export interface Place { chat_id: string; placement_id: string; version: number; latest?: number; has_update?: boolean; permissions_changed?: boolean; added_permissions?: string[]; added_hosts?: string[] }
export interface Mine extends Icon {
  id: string; version: number; latest: number; from_id: string | null; author_id: string; hash: string; chats: Place[];
  origin_author?: string | null; origin_source?: string | null; license?: string;
  disabled?: boolean; disabled_reason?: string | null; listed_state?: 'listed' | 'unlisted' | null;
  has_update?: boolean; permissions_changed?: boolean; added_permissions?: string[]; added_hosts?: string[];
}
export interface Own extends Icon { id: string; about: string; native: boolean }
export interface Version { version: number; hash: string; created_at: number; manifest: Manifest }
export interface Component {
  id: string; author_id: string | null; origin_id: string | null; origin_author_id: string | null;
  origin_author?: string | null; origin_source?: string | null;
  disabled?: boolean; disabled_at?: number | null; disabled_reason?: string | null;
  listed_state?: 'listed' | 'unlisted' | null; listed_version?: number | null; listed_category?: string | null; unlisted_at?: number | null;
  versions: Version[]; chats: Place[];
}

/** My components. Read when a page shows them, and again after something was done with them here. */
export const useLibrary = create<{items: Mine[]; own: Own[]; ready: boolean; error?: ApiError}>(() => ({items: [], own: [], ready: false}));
export async function readLibrary() { useLibrary.setState({...await api<{items: Mine[]; own: Own[]}>('GET', '/components'), ready: true}); }
export function useMyComponents() {
  const reload = useCallback(() => readLibrary().then(() => useLibrary.setState({error: undefined}), (error: ApiError) => useLibrary.setState({error})), []), got = useLibrary();
  useEffect(() => { void reload(); }, [reload]);
  return {...got, pending: {data: got.ready ? got.items : undefined, error: got.error, reload}};
}
export const PERMITS: Record<string, [string, string]> = {
  members: ['群成员', '名字和头像'], images: ['放图片', '由你选择'], remind: ['定时提醒', '向相关成员发送通知'], say: ['在聊天中发送消息', '每次发送前需你确认'],
};
