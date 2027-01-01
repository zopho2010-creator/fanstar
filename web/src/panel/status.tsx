import {useCallback} from 'react';
import {useShallow} from 'zustand/react/shallow';
import {api} from '@/api';
import {pickModel} from '@/chat/pickers';
import {useLoad} from '@/lib/load';
import {apiNameOf, botsIn, lastRunOf, nameOf, settingsOf, stateOf, swappedOf, useBotState, useContext} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {Face} from '@/ui/Face';
import {fullTone, Meter, QuotaList, QuotaMeter, useQuotaNow} from '@/ui/Meter';
import {Card, Empty, Label, Row} from '@/ui/parts';
import type {TileSize} from '@/protocol';
import {windowsOf} from '@/ui/quota';
import {filterQuotas, ownAccountTarget, ownQuota, shouldRefreshQuota, type Left} from './quota';

// What the Bots of a chat do. The plugin that comes with fan: small on the desk, in full when it is opened.

const REFRESH_THROTTLE_MS = 30_000;
const recentRefreshes = new Map<string, number>();

/** Own computer subscriptions follow the live machine store; API balances and shared Bots load and can be reloaded on open. */
export function useLeftState(chat: Chat, id: string) {
  const local = useStore(useShallow(s => ownQuota(s, id)));
  const target = useStore(useShallow(s => ownAccountTarget(s, id)));
  const last = lastRunOf(chat, id), model = settingsOf(chat, id).model;
  const path = local ? null : `/chats/${chat.id}/bots/${id}/quota?after=${last ? `${last.id}-${last.state}-${last.ended_at ?? 0}` : ''}`;
  const {data, reload} = useLoad<Left>(path);
  const refreshOwn = useCallback(() => {
    if (!target || !shouldRefreshQuota(local)) return;
    const key = `${target.machineId}/${target.harness}/${target.account}`;
    const now = Date.now();
    if (now - (recentRefreshes.get(key) ?? 0) < REFRESH_THROTTLE_MS) return;
    recentRefreshes.set(key, now);
    void api('POST', `/machines/${target.machineId}/ask`, {
      op: 'account.read',
      args: {harness: target.harness, ...(target.account ? {account: target.account} : {})},
    }).catch(() => {});
  }, [local, target]);
  const raw = local ?? data;
  return {left: raw ? filterQuotas(raw, model) : undefined, reload: local ? (target ? refreshOwn : undefined) : reload};
}

export function useLeft(chat: Chat, id: string) {
  return useLeftState(chat, id).left;
}
export const balanceText = (b: NonNullable<Left['balance']>) => (b.left === null ? '不限' : `${b.left.toFixed(2)} ${b.unit}`.trim());

export function StatusCard({chat, size}: {chat: Chat; size: TileSize}) {
  const s = useStore(), bots = botsIn(chat);
  if (chat.kind === 'direct' && bots.length === 1) return <Alone chat={chat} id={bots[0].id} />;
  const most = size === 'large' ? 7 : size === 'small' ? 3 : bots.length > 2 ? 3 : 2;
  return (
    <>
      <span className="tilehead"><b>状态</b><span>{bots.length} 个 Bot</span></span>
      <span className="tilelist">{bots.slice(0, most).map(b => { const state = stateOf(s, b, chat); return (
        <span key={b.id}><Face id={b.id} chat={chat} size={24} /><span className="cut flex-1">{nameOf(s, b.id, chat)}</span>{size === 'small' ? null : <span className={`cut max-w-[55%] text-[13px] ${state.tone || 'dim'}`}>{state.text || '空闲'}</span>}</span>
      ); })}</span>
    </>
  );
}
function Alone({chat, id}: {chat: Chat; id: string}) {
  const own = useStore(s => Boolean(s.bots[id])), state = useBotState(chat.bots[id], chat), left = useLeft(chat, id), used = useContext(chat, id), via = useStore(s => apiNameOf(s, chat, id));
  const quotas = left?.quotas ?? [], now = useQuotaNow(quotas);
  const primary = left ? windowsOf(quotas, now)[0] : undefined;
  return (
    <>
      <span className="tilehead"><b>状态</b>{own ? <span className="cut">{settingsOf(chat, id).modelText}</span> : null}</span>
      <span className="flex min-h-0 flex-1 flex-col justify-evenly">
        <span className={`cut font-medium ${state.tone}`}>{state.text || '空闲'}</span>
        {own && used?.part != null ? <Meter name="上下文" part={used.part} text={used.text} tone={fullTone(used.part)} /> : null}
        {primary ? <QuotaMeter quota={primary} now={now} /> : left?.balance || (left?.shown && via) ? <span className="flex justify-between gap-2 text-[13px]"><span className="dim cut">{left.balance ? via || '余额' : '额度'}</span><span className={left.balance ? 'flex-none' : 'cut'}>{left.balance ? balanceText(left.balance) : via}</span></span> : null}
      </span>
    </>
  );
}

export function Status({chat}: {chat: Chat}) {
  const bots = botsIn(chat);
  return bots.length ? bots.map(b => <One key={b.id} chat={chat} id={b.id} alone={bots.length === 1} />) : <Empty>聊天中暂无 Bot</Empty>;
}
function One({chat, id, alone}: {chat: Chat; id: string; alone: boolean}) {
  const s = useStore(), bot = chat.bots[id], state = useBotState(bot, chat), own = Boolean(s.bots[id]), left = useLeft(chat, id), slot = chat.slots[id], used = useContext(chat, id), branch = slot?.branch, via = apiNameOf(s, chat, id);
  const now = useQuotaNow(left?.quotas ?? []);
  return (
    <div className={alone ? '' : 'pb-4'}>
      <Card>
        <Row s chev lead={<Face id={id} chat={chat} size={32} />} t={nameOf(s, id, chat)} sub={<span className={state.tone}>{state.text || '空闲'}</span>} to={chat.kind === 'group' ? `/chat/${chat.id}/bot/${id}` : `/bot/${id}`} />
        {own ? <Row s chev t="模型" sub={swappedOf(chat, id) || undefined} right={settingsOf(chat, id).modelText} onClick={() => pickModel(chat.id, id)} /> : null}
        {own ? <Row s t="上下文" right={used ? used.text : slot?.fresh !== false ? '未使用' : '无法读取'} /> : null}
        {bot.computer ? <Row s chev t="改动的文件" right={branch && (branch.files || branch.ahead) ? `${branch.files} 个未合并` : ''} to={`/chat/${chat.id}/changes/${id}`} /> : null}
      </Card>
      {left?.shown ? <><Label>{left.balance && !via ? '余额' : '额度'}</Label><Card>
        {left.quotas.length ? <QuotaList quotas={left.quotas} models={false} now={now} /> : null}
        {left.balance ? <Row s t={via || '剩余'} right={via ? `余额 ${balanceText(left.balance)}` : balanceText(left.balance)} /> : left.quotas.length ? null : <Row s t={via || <span className="dim">无法读取</span>} />}
      </Card></> : null}
    </div>
  );
}
