import type {Person} from '@/protocol';
import {useStore} from '@/sync/store';
import type {S} from '@/sync/select';
import {BotFace, PersonFace} from '@/ui/Face';

/** What the pages here get along with their rows, to say who the ids in them are. */
export interface Named { people: Person[]; bots: Array<{id: string; name: string; shape: number; color: number; owner_id: string}> }
export function nameIn(from: Named | undefined, id: string | null | undefined): string {
  return from?.bots.find(b => b.id === id)?.name ?? from?.people.find(p => p.id === id)?.name ?? '用户';
}
export function FaceIn({from, id, size = 32}: {from: Named; id: string | null | undefined; size?: number}) {
  const bot = from.bots.find(b => b.id === id), person = from.people.find(p => p.id === id);
  return bot ? <BotFace shape={bot.shape} color={bot.color} size={size} still /> : <PersonFace name={person?.name ?? '用户'} avatar={person?.avatar} size={size} />;
}
/** The words of the chat know people from what this page is synced; here they are others. Nobody is "you". */
export function useWorld(from: Named | undefined): S {
  const s = useStore();
  return {...s, me: null, contacts: {}, people: Object.fromEntries((from?.people ?? []).map(p => [p.id, p])), bots: Object.fromEntries((from?.bots ?? []).map(b => [b.id, b])) as unknown as S['bots']};
}

export const STATES: Record<string, string> = {starting: '准备中', running: '进行中', waiting: '等待确认', done: '已完成', failed: '失败', stopped: '已停止', unknown: '状态未知'};
