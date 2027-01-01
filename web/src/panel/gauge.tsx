import {useEffect, useState, type ReactNode} from 'react';
import {Popover} from '@base-ui/react/popover';
import {Button} from '@base-ui/react/button';
import {ChevronRight} from 'lucide-react';
import {api} from '@/api';
import {compact, limitText, pickLimit} from '@/chat/compact';
import {pickModel, pickPermission} from '@/chat/pickers';
import {LAYER_MENU, useBaseUiBackLayer} from '@/lib/backLayerStack';
import {apiNameOf, PERMISSIONS, runOf, settingsOf, sizeIn, swappedOf, useContext} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {Bar, fullTone, leftOf, QuotaList, toneOf, useQuotaNow} from '@/ui/Meter';
import {Btn} from '@/ui/parts';
import {windowsOf} from '@/ui/quota';
import {attempt, useBusy} from '@/ui/popups';
import {openContents} from './context';
import {folderText, openFolder} from './folder';
import {balanceText, useLeftState} from './status';

// What is left and how full the context is, in one sign at the top of a chat with a Bot.

const ARC = 2 / 3;
/** `left` in percent; track stays neutral even at 0%. */
function Arc({r, left}: {r: number; left?: number}) {
  const round = 2 * Math.PI * r, span = round * ARC, line = {cx: 16, cy: 16, r, fill: 'none', strokeLinecap: 'round' as const, strokeWidth: left === undefined ? 2.1 : 2.7, transform: 'rotate(150 16 16)'};
  const fill = left === undefined ? 0 : span * Math.max(0, Math.min(100, left)) / 100;
  const color = left === undefined ? 'var(--ink)' : `var(--${toneOf(left)})`;
  return (
    <>
      <circle {...line} stroke="var(--fill2)" strokeDasharray={`${span} ${round}`} />
      {fill > 0.3 ? <circle {...line} stroke={color} strokeDasharray={`${fill} ${round}`} /> : null}
    </>
  );
}
const DOTS = [[9.6, 25.6], [13.8, 27.4], [18.2, 27.4], [22.4, 25.6]];
function Gauge({outer, inner, used}: {outer?: number; inner?: number; used: number | null}) {
  const lit = used ? Math.max(1, Math.ceil(used / 25)) : 0, tone = fullTone(used ?? 0);
  return (
    <svg viewBox="0 -.7 32 32" className="gauge" aria-hidden="true">
      <Arc r={12.6} left={outer} />{inner === undefined ? null : <Arc r={8.2} left={inner} />}
      {DOTS.map(([x, y], n) => <circle key={x} cx={x} cy={y} r={1.55} fill={n >= lit ? 'var(--fill2)' : tone ? `var(--${tone})` : 'var(--ink)'} />)}
    </svg>
  );
}
/** Only for those who may see any of it: the owner, and whoever the owner lets see the quota. */
export function GaugeButton({chat, id}: {chat: Chat; id: string}) {
  const mine = useStore(s => s.bots[id]), own = Boolean(mine), {left, reload} = useLeftState(chat, id), slot = chat.slots[id], context = useContext(chat, id), used = own ? context : null, [open, setOpen] = useState(false);
  const usual = chat.bots[id]?.context_limit, itself = chat.bots[id]?.harness?.shortens, size = useStore(s => sizeIn(s, chat, id)), via = useStore(s => apiNameOf(s, chat, id)), busy = useStore(s => Boolean(runOf(s.chats[chat.id] ?? chat, id)));
  const layer = useBaseUiBackLayer<{close: () => void}, {reason?: string}>(LAYER_MENU, open, undefined, setOpen, undefined);
  const [pressing, press] = useBusy();
  const quotas = left?.quotas ?? [], now = useQuotaNow(quotas, open);
  useEffect(() => { if (open && reload) void reload(); }, [open, reload]);
  if (!own && !left?.shown) return null;
  const then = (what: () => void) => { setOpen(false); what(); };
  const place = chat.kind === 'direct' && chat.bots[id]?.computer && mine && !mine.lent ? mine : null, moved = Boolean(slot?.directory && slot.directory !== mine?.directory), files = slot?.branch?.files;
  const [outer, inner] = windowsOf(quotas, now), part = used?.part ?? null;
  return (
    <Popover.Root open={open} onOpenChange={layer.onOpenChange as never} actionsRef={layer.actionsRef as never}>
      <Popover.Trigger render={<Button className="btn ic bare" aria-label="额度和上下文" title="额度和上下文" />}>
        <Gauge outer={outer && leftOf(outer, now)} inner={inner && leftOf(inner, now)} used={part} />
      </Popover.Trigger>
      <Popover.Portal><Popover.Positioner className="z-60" align="end" side="bottom" sideOffset={6} collisionPadding={10}>
        <Popover.Popup className="menu" style={{width: 320}} initialFocus={false}>
          <Popover.Title className="sr-only">额度和上下文</Popover.Title>
          {own ? <>
            <Choose name="当前模型" text={settingsOf(chat, id).modelText} note={swappedOf(chat, id)} on={() => then(() => pickModel(chat.id, id))} />
            {chat.bots[id]?.computer ? <Choose name="操作权限" text={PERMISSIONS[settingsOf(chat, id).permission][0]} on={() => then(() => pickPermission(chat.id, id))} /> : null}
            {place ? <Choose name="目录" text={folderText(slot?.directory ?? place.directory)} note={moved ? '不是默认目录' : undefined} more={files ? `${files} 个文件未合并` : undefined} on={() => then(() => openFolder(chat.id, id))} /> : null}
            <Line name="上下文" text={used ? used.text : slot?.fresh !== false ? '未使用' : '无法读取'} part={part} on={used ? () => then(() => openContents(chat.id, id)) : undefined} more={slot?.fresh === false ? <Btn size="sm" kind="soft" disabled={busy || pressing} onClick={() => void press(() => compact(chat, id))}>压缩</Btn> : undefined} />
            <Choose name="自动压缩" text={limitText(slot?.context_limit ?? usual, size, itself)} on={() => then(() => pickLimit({value: slot?.context_limit, usual, size, itself, save: context_limit => attempt(api('PATCH', `/chats/${chat.id}/bots/${id}`, {context_limit}))}))} />
          </> : null}
          {quotas.length ? <QuotaList quotas={quotas} models={false} now={now} /> : null}
          {left?.shown && !quotas.length && (via || !left.balance) ? <Line name="额度" text={via || '无法读取'} /> : null}
          {left?.balance ? <Line name="余额" text={balanceText(left.balance)} /> : null}
        </Popover.Popup>
      </Popover.Positioner></Popover.Portal>
    </Popover.Root>
  );
}
function Choose({name, text, note, more, on}: {name: string; text: string; note?: string; more?: string; on: () => void}) {
  return <button type="button" className="mi w-full" onClick={on}><span className="flex-none">{name}</span><span className="dim min-w-0 flex-1 text-right"><span className="cut block">{text}</span>{note ? <span className="small warn block">{note}</span> : null}{more ? <span className="small block">{more}</span> : null}</span><ChevronRight className="i -mr-1 text-ink3!" /></button>;
}
function Line({name, text, part = null, on, more}: {name: string; text: string; part?: number | null; on?: () => void; more?: ReactNode}) {
  const tone = part === null ? '' : fullTone(part);
  return (
    <div className="px-2.5 py-2">
      <div className="flex items-center justify-between gap-2 text-[14px]">{on ? <button type="button" className="-my-2 flex min-w-0 flex-1 items-center gap-1 py-2" onClick={on}><span className="mr-auto font-medium">{name}</span><span className={tone}>{text}</span><ChevronRight className="i text-ink3!" /></button> : <><span className="mr-auto flex-none font-medium">{name}</span><span className={`cut ${tone}`}>{text}</span></>}{more}</div>
      {part === null ? null : <div className="mt-1.5 flex"><Bar part={part} tone={tone} /></div>}
    </div>
  );
}
