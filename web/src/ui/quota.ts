import type {Quota} from '@/protocol';

export type QuotaTone = 'good' | 'warn' | 'bad';

export const resetAtMs = (value?: number | null): number | null =>
  value ? (value > 1e11 ? value : value * 1000) : null;

export const isQuotaReset = (q: Pick<Quota, 'resets_at'>, now = Date.now()): boolean => {
  const at = resetAtMs(q.resets_at);
  return at !== null && at <= now;
};

export const leftOf = (q: Quota, now = Date.now()) =>
  isQuotaReset(q, now) ? 100 : Math.max(0, Math.min(100, Math.round(q.left)));

/** Remaining quota color semantics: >50% green, 20-50% orange, <20% red. */
export const toneOf = (left: number): QuotaTone => (left > 50 ? 'good' : left >= 20 ? 'warn' : 'bad');

/** Context occupancy semantics: >=85% red, >=65% orange, otherwise neutral. */
export const fullTone = (part: number): '' | 'warn' | 'bad' => (part >= 85 ? 'bad' : part >= 65 ? 'warn' : '');

export function windowName(minutes: number): string {
  if (!minutes) return '额度';
  if (minutes === 300) return '5 小时';
  if (minutes === 10_080) return '本周';
  if (minutes === 1440) return '每日';
  if (minutes === 43_200) return '30 天';
  if (minutes % 10_080 === 0) return `${minutes / 10_080} 周`;
  if (minutes % 1440 === 0) return `${minutes / 1440} 天`;
  if (minutes % 60 === 0) return `${minutes / 60} 小时`;
  return `${minutes} 分钟`;
}

export function shortResetText(value?: number | null, now = Date.now()): string {
  const at = resetAtMs(value);
  if (at === null) return '';
  const diff = at - now;
  if (diff <= 0) return '已重置';
  const mins = Math.ceil(diff / 60_000);
  if (mins < 60) return `${mins} 分钟后重置`;
  const hours = diff / 3_600_000;
  return hours < 24 ? `${Math.ceil(hours)} 小时后重置` : `${Math.ceil(hours / 24)} 天后重置`;
}

export function resetMoment(value: number, now = Date.now()): string {
  const when = new Date(resetAtMs(value) ?? value);
  const base = new Date(now);
  const hh = String(when.getHours()).padStart(2, '0');
  const mm = String(when.getMinutes()).padStart(2, '0');
  const time = `${hh}:${mm}`;
  const dayStart = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const days = Math.round((dayStart(when) - dayStart(base)) / 86_400_000);
  if (days === 0) return `今天 ${time}`;
  if (days === 1) return `明天 ${time}`;
  return `${when.getMonth() + 1}月${when.getDate()}日（周${'日一二三四五六'.charAt(when.getDay())}）${time}`;
}

export function quotaResetLine(q: Quota, now = Date.now()): {usedText: string; resetText: string} {
  if (isQuotaReset(q, now)) return {usedText: '未使用', resetText: '已重置'};
  const remain = leftOf(q, now);
  const used = Math.max(0, 100 - remain);
  const usedText = used === 0 && !q.resets_at ? '未使用' : `已用 ${used}%`;
  if (!q.resets_at) return {usedText, resetText: used === 0 ? '使用后开始计时' : ''};
  const countdown = shortResetText(q.resets_at, now);
  if (countdown === '已重置') return {usedText: '未使用', resetText: '已重置'};
  return {usedText, resetText: `${resetMoment(q.resets_at, now)} 重置 · ${countdown.replace(/重置$/, '').trim()}`};
}

/** Earliest future reset timestamp in ms, for scheduling a UI refresh right after the window resets. */
export function nextResetAt(quotas: Quota[], now = Date.now()): number | null {
  let soonest: number | null = null;
  for (const q of quotas) {
    const at = resetAtMs(q.resets_at);
    if (at !== null && at > now && (soonest === null || at < soonest)) soonest = at;
  }
  return soonest;
}

/** The shortest window outside, the longest inside; of several alike the one with the least left. */
export function windowsOf(quotas: Quota[], now = Date.now()): [Quota?, Quota?] {
  const least = new Map<number, Quota>();
  for (const q of quotas) if (!least.has(q.minutes) || leftOf(q, now) < leftOf(least.get(q.minutes)!, now)) least.set(q.minutes, q);
  const all = [...least.values()].sort((a, b) => a.minutes - b.minutes);
  return [all[0], all.length > 1 ? all.at(-1) : undefined];
}

export interface QuotaGroup {
  pool: string;
  items: Array<{quota: Quota; name: string}>;
}

/** Group quotas by model pool and order shorter windows (5h) before longer windows (weekly). */
export function groupQuotas(quotas: Quota[], now = Date.now()): QuotaGroup[] {
  const groups: QuotaGroup[] = [];
  const pools = new Set(quotas.map(q => q.group.trim()).filter(Boolean));
  const splitByPool = pools.size >= 2 || (pools.size === 1 && quotas.every(q => Boolean(q.group.trim())));

  for (const q of quotas) {
    const pool = splitByPool ? q.group.trim() : '';
    const sub = !splitByPool && q.group.trim() ? `${q.group.trim()} · ${windowName(q.minutes)}` : windowName(q.minutes);
    let g = groups.find(item => item.pool === pool);
    if (!g) groups.push(g = {pool, items: []});
    g.items.push({quota: q, name: sub});
  }
  for (const g of groups) {
    g.items.sort((a, b) => (a.quota.minutes || Infinity) - (b.quota.minutes || Infinity) || leftOf(a.quota, now) - leftOf(b.quota, now));
  }
  return groups;
}
