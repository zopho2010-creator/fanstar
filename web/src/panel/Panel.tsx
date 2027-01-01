import {useState} from 'react';
import {useNavigate} from 'react-router-dom';
import {ChevronLeft, Download, Ellipsis, Expand, History, Info as InfoIcon, Shrink, Trash2} from 'lucide-react';
import {api, randomId} from '@/api';
import {useHasSide, useIsDesktop} from '@/lib/media';
import type {Placement} from '@/protocol';
import {chatName, closedOf} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {Pending} from '@/ui/Pending';
import {BackButton, Btn, Empty, Ic} from '@/ui/parts';
import {ask, attempt, Menu, notify, type Item} from '@/ui/popups';
import {askToMake} from './Add';
import {AppIcon, Lucide} from './AppIcon';
import {useContents, usePendingContents, writeItems} from './contents';
import {Frame, type BarButton} from './Frame';
import {Native} from './Native';
import {exportItems} from './values';

/** On computers a component takes the place of the right column, on phones it is a page. */
export const placePath = (chat: Chat, p: Placement, beside: boolean) => (beside ? `/chat/${chat.id}?c=${p.id}` : `/chat/${chat.id}/c/${p.id}`);
/** Whether I may decide which components there are. */
export const mayArrange = (chat: Chat, me?: string) => !chat.group?.panel_locked || chat.owner_id === me;

/** `side`: in the right column of a computer, else a page of its own. */
export function OpenPlacement({chat, placement: p, side}: {chat: Chat; placement: Placement; side?: {back: () => void}}) {
  const s = useStore(), go = useNavigate(), desktop = useIsDesktop(), beside = useHasSide(), held = useContents(p.disabled ? undefined : p), pending = usePendingContents(p.id), [bar, setBar] = useState<BarButton[]>([]), may = mayArrange(chat, s.me?.id) && !closedOf(s, chat), up = `/chat/${chat.id}`;
  const menu = (): Item[] => [
    !side && beside && {icon: Shrink, label: '在侧栏显示', on: () => go(`${up}?c=${p.id}`, {replace: true})},
    !p.native && !p.disabled && {icon: History, label: '改动记录', on: () => go(`${up}/c/${p.id}/history`)},
    !p.native && !p.disabled && held && {icon: Download, label: '导出内容', on: () => exportItems(p.name, held, s, chat)},
    {icon: InfoIcon, label: '插件介绍', on: () => go(`/components/${p.component_id}?at=${p.id}`)},
    may && '-',
    may && {icon: Trash2, label: '移除', danger: true, on: () => void removePlugin(p, () => (side ? side.back() : go(beside ? up : `${up}/desk`, {replace: true})))},
  ];
  const buttons = <>{p.disabled ? null : bar.map((b, k) => <Btn key={k} kind="bare" className="ic" aria-label={b.label} title={b.label} onClick={b.press}><Lucide name={b.icon} /></Btn>)}{side ? <Ic icon={Expand} label="放大" onClick={() => go(`${up}/c/${p.id}`)} /> : null}<Menu trigger={<Ic icon={Ellipsis} label="更多" />} items={menu} /></>;
  const title = <><AppIcon of={p} size={30} /><span className="rm"><span className="t">{p.name}</span>{side ? null : <span className="sub">{chatName(s, chat)}</span>}</span></>;
  const notices = !p.removed_at && !p.disabled && (p.listed_state === 'unlisted' || p.has_update) ? (
    <div className="flex flex-none flex-col gap-1.5 px-4 pb-2">
      {p.listed_state === 'unlisted' ? (
        <div className="rounded-xl px-3 py-2 text-[13px]" style={{background: 'var(--fill)', color: 'var(--ink2)'}}>已从市场下架，可继续使用</div>
      ) : null}
      {p.has_update ? (
        <div className="flex items-center justify-between gap-2 rounded-xl px-3 py-1.5 text-[13px]" style={{background: 'var(--soft)'}}>
          <span className="tint min-w-0">有新版本{p.latest_version ? ` v${p.latest_version}` : ''}</span>
          <Btn size="sm" kind="soft" onClick={() => go(`/components/${p.component_id}?at=${p.id}`)}>更新</Btn>
        </div>
      ) : null}
    </div>
  ) : null;
  return (
    <>
      {side ? <header className="flex h-14 flex-none items-center gap-2 pr-2 pl-1.5"><Ic icon={ChevronLeft} label="返回" onClick={side.back} />{title}<span className="flex">{buttons}</span></header>
        : <header className="hd pl-1.5!"><BackButton up={beside ? up : `${up}/desk`} />{title}<span className="flex">{buttons}</span></header>}
      {p.removed_at ? <Empty>该插件已移除，内容保留 30 天</Empty>
        : p.disabled ? (
          <div className="flex min-h-0 flex-1 flex-col items-center justify-center px-6 py-10 text-center">
            <div className="bad text-[16px] font-semibold">该插件已被管理员停用</div>
            <p className="dim mt-2 max-w-[360px] text-[14px]">{p.disabled_reason || '所有地方已停止运行，原有内容已保留。'}</p>
            <div className="mt-5 flex flex-wrap justify-center gap-2">
              <Btn size="sm" onClick={() => go(`/components/${p.component_id}?at=${p.id}`)}>查看详情</Btn>
              {may ? <Btn size="sm" kind="no" onClick={() => void removePlugin(p, () => (side ? side.back() : go(beside ? up : `${up}/desk`, {replace: true})))}>移除</Btn> : null}
            </div>
          </div>
        )
        : (
          <>
            {notices}
            {p.native ? <div className="scrolls min-h-0 flex-1 px-2 pb-6"><div className="mx-auto max-w-[640px]"><Native chat={chat} placement={p} /></div></div>
              : held ? <Frame key={held.hash} chat={chat} componentId={p.component_id} hash={held.hash} manifest={held.manifest} items={held.items} wide={!side && desktop} onBar={setBar} open={(_, id) => go(`${up}/c/${p.id}/i/${id}`)} write={edits => writeItems(p.id, edits)}
                  say={text => attempt(api('POST', `/chats/${chat.id}/messages`, {client_id: randomId(), text}))} fix={error => askToMake(chat, go, `插件“${p.name}”（${p.component_id}）出错了，帮我修好：\n${error.slice(0, 1500)}`)} /> : <Pending of={pending} />}
          </>
        )}
    </>
  );
}
export async function removePlugin(p: Placement, done?: () => void) {
  if (!await ask({title: `移除“${p.name}”？`, body: '移除后所有成员将无法查看。内容保留 30 天，可在“添加插件”中恢复。', yes: '移除'})) return;
  if (!await attempt(api('PATCH', `/placements/${p.id}`, {removed: true}))) return;
  done?.();
  notify('已移除', {tone: 'good', action: {label: '撤销', on: () => void attempt(api('PATCH', `/placements/${p.id}`, {removed: false}))}});
}
