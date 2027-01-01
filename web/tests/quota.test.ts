import assert from 'node:assert/strict';
import {describe, it} from 'node:test';
import type {Bot, Machine, Quota} from '@/protocol';
import {filterQuotas, ownAccountTarget, ownQuota, shouldRefreshQuota} from '@/panel/quota';
import {fullTone, groupQuotas, isQuotaReset, leftOf, nextResetAt, quotaResetLine, shortResetText, toneOf, windowName, windowsOf} from '@/ui/quota';

const q = (patch: Partial<Quota> & {minutes: number; left: number}): Quota => ({
  group: '',
  models: [],
  resets_at: null,
  ...patch,
});

const bot = (patch: Partial<Bot> = {}): Bot => ({
  id: 'b_cc',
  owner_id: 'u_me',
  name: '书房的 Bot',
  face: {color: '#e66', eyes: 'round'},
  persona: '',
  machine_id: 'm_home',
  machine_name: 'HOME',
  harness: 'claude',
  account: null,
  api_id: null,
  api_name: null,
  model: 'claude-opus',
  effort: 'high',
  permission: 'full',
  directory: 'E:\\agent',
  context_limit: null,
  archived: false,
  deleted: false,
  online: true,
  lent: false,
  off: null,
  ...patch,
});

const machine = (quotas: Quota[], quota_at = 1_700_000_000_000): Machine => ({
  id: 'm_home',
  name: 'HOME',
  platform: 'windows',
  version: '1.0.0',
  protocol: 1,
  online: true,
  removed: false,
  harnesses: [{
    id: 'claude',
    name: 'Claude Code',
    state: 'ready',
    version: '2.1.0',
    note: '',
    models: [],
    permissions: ['read', 'ask', 'edits', 'full'],
    accounts: [
      {id: '', name: 'u***@example.com', state: 'ready', note: '', link: null, quotas, quota_at},
      {id: 'acc_2', name: 'b***@example.com', state: 'ready', note: '', link: null, quotas: [q({minutes: 300, left: 88})], quota_at: quota_at + 1000},
    ],
  }],
});

describe('panel/quota', () => {
  it('reads live quotas from the user machine store and reflects updates immediately', () => {
    const initial = [q({minutes: 300, left: 5}), q({minutes: 10080, left: 24})];
    const updated = [q({minutes: 300, left: 0}), q({minutes: 10080, left: 20})];
    const s1 = {bots: {b_cc: bot()}, machines: {m_home: machine(initial, 1000)}};
    const s2 = {bots: {b_cc: bot()}, machines: {m_home: machine(updated, 2000)}};

    assert.deepEqual(ownQuota(s1, 'b_cc'), {shown: true, quotas: initial, quota_at: 1000, balance: null});
    assert.deepEqual(ownQuota(s2, 'b_cc'), {shown: true, quotas: updated, quota_at: 2000, balance: null});
  });

  it('matches non-default account ids and returns null for API or lent Bots', () => {
    const s = {
      bots: {
        b_alt: bot({id: 'b_alt', account: 'acc_2'}),
        b_api: bot({id: 'b_api', api_id: 'api_1'}),
        b_lent: bot({id: 'b_lent', lent: true}),
      },
      machines: {m_home: machine([q({minutes: 300, left: 5})], 1000)},
    };
    assert.equal(ownQuota(s, 'b_alt')?.quotas[0]?.left, 88);
    assert.equal(ownQuota(s, 'b_api'), null);
    assert.equal(ownQuota(s, 'b_lent'), null);
    assert.equal(ownQuota(s, 'b_other'), null);
    // An account that is gone: the same empty list each time, or the page would draw itself without end.
    const gone = {...s, bots: {b_gone: bot({id: 'b_gone', account: 'acc_9'})}};
    assert.equal(ownQuota(gone, 'b_gone')?.quotas, ownQuota(gone, 'b_gone')?.quotas);
  });

  it('filters by model and picks shortest/longest windows consistently', () => {
    const quotas = [
      q({group: 'Opus', models: ['claude-opus'], minutes: 10080, left: 12}),
      q({group: 'Sonnet', models: ['claude-sonnet'], minutes: 10080, left: 90}),
      q({minutes: 300, left: 5}),
      q({minutes: 10080, left: 24}),
    ];
    const filtered = filterQuotas({shown: true, quotas, quota_at: 1, balance: null}, 'claude-opus');
    assert.equal(filtered.quotas.length, 3);
    const [outer, inner] = windowsOf(filtered.quotas);
    assert.equal(outer?.minutes, 300);
    assert.equal(outer?.left, 5);
    assert.equal(inner?.minutes, 10080);
    assert.equal(inner?.left, 12);

    const onlyScoped = [
      q({group: 'Gemini', models: ['gemini-4-neon'], minutes: 300, left: 97}),
      q({group: 'Claude 与 GPT', models: ['claude-opus-5-5'], minutes: 300, left: 100}),
    ];
    assert.equal(filterQuotas({shown: true, quotas: onlyScoped, quota_at: 1, balance: null}, 'default').quotas.length, 2);
    assert.equal(filterQuotas({shown: true, quotas: onlyScoped, quota_at: 1, balance: null}, 'unknown-alias').quotas.length, 2);
  });

  it('quota bar tone, ordering, pool grouping, and reset formatting', () => {
    assert.equal(toneOf(88), 'good');
    assert.equal(toneOf(51), 'good');
    assert.equal(toneOf(50), 'warn');
    assert.equal(toneOf(20), 'warn');
    assert.equal(toneOf(19), 'bad');
    assert.equal(toneOf(0), 'bad');
    assert.equal(fullTone(64), '');
    assert.equal(fullTone(65), 'warn');
    assert.equal(fullTone(85), 'bad');
    assert.equal(windowName(300), '5 小时');
    assert.equal(windowName(10080), '本周');
    assert.equal(windowName(43200), '30 天');

    const grouped = groupQuotas([
      q({group: 'Gemini', minutes: 10080, left: 74}),
      q({group: 'Gemini', minutes: 300, left: 97}),
      q({group: 'Claude 与 GPT', minutes: 10080, left: 99}),
      q({group: 'Claude 与 GPT', minutes: 300, left: 100}),
    ]);
    assert.deepEqual(grouped.map(g => g.pool), ['Gemini', 'Claude 与 GPT']);
    assert.deepEqual(grouped[0].items.map(i => i.name), ['5 小时', '本周']);
    assert.deepEqual(grouped[1].items.map(i => i.name), ['5 小时', '本周']);

    const now = new Date(2026, 11, 29, 14, 0, 0).getTime();
    assert.equal(shortResetText(now - 1000, now), '已重置');
    assert.equal(shortResetText(now + 25 * 60_000, now), '25 分钟后重置');
    assert.deepEqual(quotaResetLine(q({minutes: 300, left: 100, resets_at: null}), now), {
      usedText: '未使用',
      resetText: '使用后开始计时',
    });
    const expired = q({minutes: 300, left: 5, resets_at: now - 5000});
    assert.equal(isQuotaReset(expired, now), true);
    assert.equal(leftOf(expired, now), 100);
    assert.deepEqual(quotaResetLine(expired, now), {
      usedText: '未使用',
      resetText: '已重置',
    });
    // An expired 5% window counts as 100% left, so windowsOf picks the genuinely tighter non-expired window.
    const [tightest] = windowsOf([expired, q({minutes: 300, left: 42, resets_at: now + 60_000})], now);
    assert.equal(tightest?.left, 42);
    assert.equal(nextResetAt([expired, q({minutes: 300, left: 42, resets_at: now + 60_000}), q({minutes: 10080, left: 80, resets_at: now + 120_000})], now), now + 60_000);
    assert.equal(nextResetAt([expired], now), null);

    const future = quotaResetLine(q({minutes: 300, left: 82, resets_at: now + 3 * 3_600_000}), now);
    assert.equal(future.usedText, '已用 18%');
    assert.ok(future.resetText.includes('今天 17:00 重置') && future.resetText.includes('3 小时后'));
  });

  it('decides when own online machine quotas should silently refresh on popup open', () => {
    const now = 1_700_000_200_000;
    const online = {bots: {b_cc: bot()}, machines: {m_home: machine([q({minutes: 300, left: 5, resets_at: now - 10_000})], now - 5_000)}};
    assert.deepEqual(ownAccountTarget(online, 'b_cc'), {machineId: 'm_home', harness: 'claude', account: ''});
    const offline = {bots: {b_cc: bot()}, machines: {m_home: {...machine([], now - 5_000), online: false}}};
    assert.equal(ownAccountTarget(offline, 'b_cc'), null);

    // Fresh non-expired quota does not refresh.
    assert.equal(shouldRefreshQuota({shown: true, quotas: [q({minutes: 300, left: 50, resets_at: now + 100_000})], quota_at: now - 20_000, balance: null}, now), false);
    // Stale (>60s) refreshes.
    assert.equal(shouldRefreshQuota({shown: true, quotas: [q({minutes: 300, left: 50, resets_at: now + 100_000})], quota_at: now - 70_000, balance: null}, now), true);
    // Passed reset with unrefreshed 5% refreshes even within 60s.
    assert.equal(shouldRefreshQuota({shown: true, quotas: [q({minutes: 300, left: 5, resets_at: now - 10_000})], quota_at: now - 5_000, balance: null}, now), true);
    // Balance-only API bots never trigger machine account refresh.
    assert.equal(shouldRefreshQuota({shown: true, quotas: [], quota_at: null, balance: {left: 10, unit: 'USD', at: now - 5_000}}, now), false);
  });
});
