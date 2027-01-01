import type {PushState} from '@/device/push';
import type {Api, Bot, Machine, SharedMachine} from '@/protocol';

// The way to the first Bot: what is still to be done, and where each of it begins.

interface Has { bots: Record<string, Bot>; machines: Record<string, Machine>; shared: Record<string, SharedMachine>; apis: Record<string, Api> }
export const hasBots = (s: Pick<Has, 'bots'>) => Object.values(s.bots).some(b => !b.deleted);

export const programPath = (machine: string) => `/start/program/${machine}`;
export const namePath = (on: {machine: string; harness: string} | {api: string}) => `/start/name?${new URLSearchParams(on)}`;
export const pastPath = (bot: string) => `/start/past/${bot}`;
const canUse = (a: Api) => !a.removed && a.enabled && a.models.some(m => !a.chosen || a.chosen.includes(m.id));
export const programsOf = (m: Machine | SharedMachine) => m.harnesses.filter(h => !h.hidden);

/** Somebody who has a computer or a model API already is not asked for one. */
export function firstPath(s: Has) {
  const there = (m: Machine | SharedMachine) => m.online && programsOf(m).length > 0;
  const own = Object.values(s.machines).find(m => !m.removed && there(m)), api = Object.values(s.apis).find(canUse), lent = Object.values(s.shared).find(m => !m.revoked && there(m));
  return own ? programPath(own.id) : api ? namePath({api: api.id}) : lent ? programPath(lent.id) : '/start';
}
/** Where a computer that was just added leads to: without a Bot there is one more thing to do. */
export const addedPath = (s: Pick<Has, 'bots'>, machine: string) => (hasBots(s) ? `/me/machines/${machine}` : programPath(machine));

/** A program that has conversations or memories from before, with the Bot that can take them. */
export function pastOf(s: Pick<Has, 'bots' | 'machines'>) {
  const with_past = Object.values(s.machines).filter(m => !m.removed).flatMap(m => programsOf(m).filter(h => h.state === 'ready' && (h.history || h.remembered)).map(h => ({machine: m.id, harness: h.id})));
  const bots = Object.values(s.bots).filter(b => !b.deleted && !b.archived);
  for (const p of with_past) { const bot = bots.find(b => b.machine_id === p.machine && b.harness === p.harness); if (bot) return {...p, bot: bot.id}; }
  return with_past[0] ? {...with_past[0], bot: null} : null;
}

/** `undefined`: never touched. It shows by itself only to who has no Bot yet, and stays until it is finished or put away. */
export type Guide = 'open' | 'closed' | 'done' | undefined;
export const guideOf = (preferences: Record<string, unknown> | undefined) => preferences?.guide as Guide;
export const isOpen = (guide: Guide, bots: boolean) => guide === 'open' || (guide === undefined && !bots);

/** The app for the device this is open on: `here` when it runs in it already, nothing when there is none. */
export type AppFor = 'here' | 'android' | 'iphone' | 'home' | null;
export interface Facts { bots: boolean; computers: boolean; past: boolean; brought: boolean; push: PushState; app: AppFor }
export type Step = 'computer' | 'bot' | 'past' | 'push' | 'app';
export function stepsOf({bots, computers, past, brought, push, app}: Facts): Array<{id: Step; done: boolean}> {
  return [
    {id: 'computer', done: computers},
    {id: 'bot', done: bots},
    // Whether there is anything from before is known once a computer is there.
    ...(past || brought ? [{id: 'past', done: brought} as const] : []),
    ...(push === 'missing' || push === 'checking' ? [] : [{id: 'push', done: push === 'on'} as const]),
    ...(app ? [{id: 'app', done: app === 'here'} as const] : []),
  ];
}
