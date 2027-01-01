import type {Balance, Quota} from '@/protocol';
import type {S} from '@/sync/select';
import {resetAtMs} from '@/ui/quota';

export interface Left {
  shown: boolean;
  quotas: Quota[];
  quota_at: number | null;
  balance: Pick<Balance, 'left' | 'unit' | 'at'> | null;
}

export interface OwnAccountTarget {
  machineId: string;
  harness: string;
  account: string;
}

/** Always the same one: a new list each time would tell the page that something has changed, without end. */
const NONE: Quota[] = [];
/** Live quota from the user's own computer in the store, so chats stay in sync with the computer page. */
export function ownQuota(s: Pick<S, 'bots' | 'machines'>, id: string): Left | null {
  const bot = s.bots[id];
  if (!bot || bot.api_id || bot.lent || !bot.machine_id || !bot.harness) return null;
  const machine = s.machines[bot.machine_id];
  if (!machine) return null;
  const harness = machine.harnesses.find(h => h.id === bot.harness);
  const account = harness?.accounts?.find(a => a.id === (bot.account ?? ''));
  return {shown: true, quotas: account?.quotas ?? NONE, quota_at: account?.quota_at ?? null, balance: null};
}

/** The online own-machine account to ask for a fresh quota reading when a popup opens with stale or reset data. */
export function ownAccountTarget(s: Pick<S, 'bots' | 'machines'>, id: string): OwnAccountTarget | null {
  const bot = s.bots[id];
  if (!bot || bot.api_id || bot.lent || !bot.machine_id || !bot.harness) return null;
  const machine = s.machines[bot.machine_id];
  if (!machine || machine.removed || !machine.online) return null;
  const harness = machine.harnesses.find(h => h.id === bot.harness);
  if (!harness || harness.hidden) return null;
  const accountId = bot.account ?? '';
  const account = harness.accounts?.find(a => a.id === accountId);
  if (account?.state === 'signing_in') return null;
  return {machineId: machine.id, harness: harness.id, account: accountId};
}

const STALE_AFTER_MS = 60_000;

/** Whether the cached subscription quota is stale or has a passed reset window that warrants a background refresh. */
export function shouldRefreshQuota(left: Left | null | undefined, now = Date.now()): boolean {
  if (!left || !left.shown || left.balance) return false;
  if (!left.quota_at || now - left.quota_at >= STALE_AFTER_MS) return true;
  return left.quotas.some(q => {
    const at = resetAtMs(q.resets_at);
    return at !== null && at <= now && (q.left < 99.5 || left.quota_at! < at);
  });
}

export function filterQuotas(left: Left, model: string | null | undefined): Left {
  const chosen = model && model !== 'default' ? model : null;
  if (!chosen) return left;
  const matched = left.quotas.filter(q => !q.models.length || q.models.includes(chosen));
  return {...left, quotas: matched.length ? matched : left.quotas};
}
