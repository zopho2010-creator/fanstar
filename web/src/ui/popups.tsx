import {createContext, useContext, useEffect, useMemo, useRef, useState, type ReactElement, type ReactNode} from 'react';
import {create} from 'zustand';
import {AlertDialog} from '@base-ui/react/alert-dialog';
import {ContextMenu as ContextPrimitive} from '@base-ui/react/context-menu';
import {Dialog} from '@base-ui/react/dialog';
import {Drawer} from '@base-ui/react/drawer';
import {Menu as MenuPrimitive} from '@base-ui/react/menu';
import {Toast} from '@base-ui/react/toast';
import {ChevronLeft, Check, CircleAlert, CircleCheck, X, type LucideIcon} from 'lucide-react';
import {ApiError} from '@/api';
import {LAYER_DIALOG, LAYER_MENU, useBaseUiBackLayer} from '@/lib/backLayerStack';
import {useIsDesktop} from '@/lib/media';
import {cn} from '@/lib/utils';
import {Guard} from './Guard';
import {StarRing} from './Mark';
import {Btn, Ic} from './parts';

// Everything that opens above a page. Popups, menus and questions share one stack, so the back key closes the top one first.

// ---- popups: a sheet from below on phones, a window on computers

interface Shown { id: number; content: ReactNode; open: boolean }
const usePopups = create<{list: Shown[]}>(() => ({list: []}));
let last = 0;
const change = (id: number, open: boolean) => usePopups.setState(s => ({list: s.list.map(p => (p.id === id ? {...p, open} : p))}));
/** Shows a `<Popup>`. It stays drawn as it was until it has faded out. */
export function openPopup(content: ReactNode) {
  const id = ++last;
  usePopups.setState(s => ({list: [...s.list, {id, content, open: true}]}));
  return () => change(id, false);
}
const Here = createContext<{open: boolean; close: () => void; gone: () => void}>({open: false, close: () => {}, gone: () => {}});
export const useClose = () => useContext(Here).close;

export function PopupHost() {
  const list = usePopups(s => s.list);
  return list.map(({id, content, open}) => (
    <Here key={id} value={{open, close: () => change(id, false), gone: () => usePopups.setState(s => ({list: s.list.filter(p => p.id !== id)}))}}><Guard instead={<Lost />}>{content}</Guard></Here>
  ));
}
/** A popup that broke goes away; the page below stays. */
function Lost() {
  const {gone} = useContext(Here);
  useEffect(() => { gone(); notify('操作失败，请重试', {tone: 'danger'}); }, []);   // eslint-disable-line react-hooks/exhaustive-deps
  return null;
}

/** `back`: to where one was in the same popup. `action`: the one thing to do here, at the top right. Without it there is only a title. `card`: it has a head of its own. */
export function Popup({title, back, action, cancel = '取消', children, width, card, onGone}: {title: string; back?: () => void; action?: ReactNode; cancel?: string; children: ReactNode; width?: number; card?: boolean; onGone?: () => void}) {
  const {open, close, gone} = useContext(Here), wide = useIsDesktop();
  const layer = useBaseUiBackLayer<{close: () => void}, {reason?: string}>(LAYER_DIALOG, open, undefined, next => { if (!next) close(); }, undefined);
  const root = {open, onOpenChange: layer.onOpenChange as never, actionsRef: layer.actionsRef as never, onOpenChangeComplete: (now: boolean) => { if (!now) { gone(); onGone?.(); } }};
  const bar = (T: typeof Dialog.Title | typeof Drawer.Title) => card ? <><T className="sr-only">{title}</T><Ic icon={X} label="关闭" className="absolute! top-3 right-3 z-1" onClick={close} /></> : <div className="popbar">{back ? <Ic icon={ChevronLeft} label="返回" className="justify-self-start" onClick={back} /> : action === undefined ? <span /> : <Btn kind="text" className="justify-self-start" onClick={close}>{cancel}</Btn>}<T render={<b />}>{title}</T><span>{action}</span></div>;
  if (wide) return (
    <Dialog.Root {...root}><Dialog.Portal><Dialog.Backdrop forceRender className="scrim z-50" />
      <Dialog.Popup className="pop window z-50" style={{width}}>{bar(Dialog.Title)}<div className="popbody scrolls">{children}</div></Dialog.Popup>
    </Dialog.Portal></Dialog.Root>
  );
  return (
    <Drawer.Root {...root} swipeDirection="down"><Drawer.Portal><Drawer.Backdrop forceRender className="scrim z-50" />
      <Drawer.Viewport className="pointer-events-none fixed inset-0 z-50">
        <Drawer.Popup className="pop sheet pointer-events-auto"><div className="grab" /><Drawer.Content className="flex min-h-0 flex-col">{bar(Drawer.Title)}<div className="popbody">{children}</div></Drawer.Content></Drawer.Popup>
      </Drawer.Viewport>
    </Drawer.Portal></Drawer.Root>
  );
}

/** Over the whole screen and black, as pictures are: for what is looked at closely. Moving what is in it never closes it, only the cross and Back do. */
export function FullScreen({title, sub, action, children}: {title: string; sub?: string; action?: ReactNode; children: ReactNode}) {
  const {open, close, gone} = useContext(Here), box = useRef<HTMLDivElement>(null);
  const layer = useBaseUiBackLayer<{close: () => void}, {reason?: string}>(LAYER_DIALOG, open, undefined, next => { if (!next) close(); }, undefined);
  return (
    <Dialog.Root open={open} onOpenChange={layer.onOpenChange as never} actionsRef={layer.actionsRef as never} onOpenChangeComplete={now => { if (!now) gone(); }}>
      <Dialog.Portal><Dialog.Popup ref={box} initialFocus={box} className="full z-50">
        <header><div className="min-w-0 flex-1"><Dialog.Title className="truncate text-[16px] font-medium">{title}</Dialog.Title><p className="dim h-[18px] text-[13px] tabular-nums">{sub}</p></div>{action}<Ic icon={X} label="关闭" onClick={close} /></header>
        {children}
      </Dialog.Popup></Dialog.Portal>
    </Dialog.Root>
  );
}

// ---- a question before something that cannot be undone

interface Question { title: string; body?: ReactNode; yes: string; danger?: boolean }
/** Resolves whether it was confirmed. */
export const ask = (question: Question) => new Promise<boolean>(answer => { openPopup(<QuestionBox {...question} answer={answer} />); });
function QuestionBox({title, body, yes, danger = true, answer}: Question & {answer: (yes: boolean) => void}) {
  const {open, close, gone} = useContext(Here), done = useRef(false), box = useRef<HTMLDivElement>(null);
  const layer = useBaseUiBackLayer<{close: () => void}, {reason?: string}>(LAYER_DIALOG, open, undefined, next => { if (!next) finish(false); }, undefined);
  const finish = (value: boolean) => { if (!done.current) { done.current = true; answer(value); } close(); };
  return (
    <AlertDialog.Root open={open} onOpenChange={layer.onOpenChange as never} actionsRef={layer.actionsRef as never} onOpenChangeComplete={now => { if (!now) gone(); }}>
      <AlertDialog.Portal>
        <AlertDialog.Backdrop forceRender className="scrim z-50" onClick={() => finish(false)} />
        {/* A field in it would bring up the keyboard of a phone before anybody wants to write. */}
        <AlertDialog.Popup ref={box} initialFocus={() => (matchMedia('(pointer: coarse)').matches ? box.current : true)} className="pop window z-50" style={{width: 'min(340px, calc(100vw - 48px))'}}>
          <AlertDialog.Title className="px-1 text-[17px] font-semibold">{title}</AlertDialog.Title>
          {body ? <AlertDialog.Description render={<div />} className="dim mt-1.5 px-1 text-[14px]">{body}</AlertDialog.Description> : null}
          <div className="pairbtn mt-5"><Btn onClick={() => finish(false)}>取消</Btn><Btn kind={danger ? 'danger' : 'main'} onClick={() => finish(true)}>{yes}</Btn></div>
        </AlertDialog.Popup>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

// ---- menus

export type Item = {icon?: LucideIcon; label: string; on?: () => void; danger?: boolean; off?: boolean; chosen?: boolean} | '-' | false | null | undefined;
function Items({items}: {items: Item[]}) {
  return items.map((item, k) => (!item ? null : item === '-' ? <hr key={k} /> : (
    <MenuPrimitive.Item key={k} className={cn('mi', item.danger && 'bad')} onClick={item.on} disabled={item.off}>
      {item.icon ? <item.icon className="i" /> : null}<span className="flex-1">{item.label}</span>{item.chosen ? <Check className="i tint" /> : null}
    </MenuPrimitive.Item>
  )));
}
/** What a menu held stays while it fades away, else an empty strip is seen for a moment. It is made only when it is open. */
function useShown(open: boolean, make: () => ReactNode) {
  const last = useRef<ReactNode>(null);
  if (open) last.current = make();
  return last.current;
}
/** `trigger` is the button that opens it. The list is made when it opens. */
export function Menu({trigger, items, align = 'end', side = 'bottom'}: {trigger: ReactElement; items: () => Item[]; align?: 'start' | 'end'; side?: 'top' | 'bottom'}) {
  const [open, setOpen] = useState(false), shown = useShown(open, () => <Items items={items()} />);
  const layer = useBaseUiBackLayer<{close: () => void}, {reason?: string}>(LAYER_MENU, open, undefined, setOpen, undefined);
  return (
    <MenuPrimitive.Root open={open} onOpenChange={layer.onOpenChange as never} actionsRef={layer.actionsRef as never} modal={false}>
      <MenuPrimitive.Trigger render={trigger} />
      <MenuPrimitive.Portal><MenuPrimitive.Positioner className="z-60" align={align} side={side} sideOffset={6} collisionPadding={10}><MenuPrimitive.Popup className="menu">{shown}</MenuPrimitive.Popup></MenuPrimitive.Positioner></MenuPrimitive.Portal>
    </MenuPrimitive.Root>
  );
}
/** The same list beside something that was clicked and is no button of its own, such as what can also be dragged. */
export function MenuAt({anchor, items, onClose}: {anchor: HTMLElement | null; items: () => Item[]; onClose: () => void}) {
  const open = Boolean(anchor), shown = useShown(open, () => <Items items={items()} />), layer = useBaseUiBackLayer<{close: () => void}, {reason?: string}>(LAYER_MENU, open, undefined, on => { if (!on) onClose(); }, undefined);
  return (
    <MenuPrimitive.Root open={open} onOpenChange={layer.onOpenChange as never} actionsRef={layer.actionsRef as never} modal={false}>
      <MenuPrimitive.Portal><MenuPrimitive.Positioner className="z-60" anchor={anchor} align="end" side="bottom" sideOffset={-28} collisionPadding={10}><MenuPrimitive.Popup className="menu" style={{width: 180}}>{shown}</MenuPrimitive.Popup></MenuPrimitive.Positioner></MenuPrimitive.Portal>
    </MenuPrimitive.Root>
  );
}
/** The menu of a right click, or of a finger held down, on what is inside. `head`: small buttons above the list.
 *  `of` names what is held where there are several things; where it names nothing, nothing opens. `direct`: what is done at once instead. */
export function HoldMenu({items, head, of, direct, children, className}: {items: (held: string) => Item[]; head?: () => ReactNode; direct?: (held: string) => (() => void) | undefined; of?: (at: Element) => string | undefined; children: ReactNode; className?: string}) {
  const [open, change] = useState(false), [held, setHeld] = useState(''), latest = useRef(''), opened = useRef(false), done = useRef(0);
  const setOpen = (on: boolean) => {
    opened.current = on;
    const act = on ? direct?.(latest.current) : undefined;
    if (!act) { change(on); return; }
    if (Date.now() - done.current > 1000) act();   // Android reports one hold twice
    done.current = Date.now();
  };
  const hold = (e: {target: EventTarget; preventBaseUIHandler: () => void}) => { const what = of ? of(e.target as Element) : ''; if (what === undefined) e.preventBaseUIHandler(); else { latest.current = what; setHeld(what); } };
  const layer = useBaseUiBackLayer<{close: () => void}, {reason?: string}>(LAYER_MENU, open, undefined, setOpen, undefined);
  const shown = useShown(open, () => <>{head?.()}<Items items={items(held)} /></>);
  return (
    <ContextPrimitive.Root open={open} onOpenChange={layer.onOpenChange as never} actionsRef={layer.actionsRef as never}>
      <ContextPrimitive.Trigger className={className} onContextMenu={hold} onTouchStart={e => { opened.current = false; hold(e); }}
        onTouchEnd={e => { if (opened.current && e.cancelable) e.preventDefault(); }/* lifting the finger is no tap on what was held */}>{children}</ContextPrimitive.Trigger>
      <ContextPrimitive.Portal><ContextPrimitive.Positioner className="z-60" collisionPadding={10}><ContextPrimitive.Popup className="menu" style={{width: 200}}>{shown}</ContextPrimitive.Popup></ContextPrimitive.Positioner></ContextPrimitive.Portal>
    </ContextPrimitive.Root>
  );
}

// ---- short notices, always at the top

const toasts = Toast.createToastManager();
type Tone = 'good' | 'danger';
export function notify(text: string, {tone, icon, action}: {tone?: Tone; icon?: LucideIcon; action?: {label: string; on: () => void}} = {}) {
  const id = toasts.add({title: text, data: {tone, icon}, timeout: action ? 5000 : 3500, priority: tone === 'danger' ? 'high' : 'low',
    ...(action ? {actionProps: {children: action.label, onClick: () => { toasts.close(id); action.on(); }}} : {})});
  return () => toasts.close(id);
}
/** A notice that stays while something goes on, with the star-ring loader and optional progress percent. */
export function progress(text: string, cancel?: () => void, pct?: number | null) {
  const id = toasts.add({
    title: text,
    data: {loading: true, progress: pct ?? null},
    timeout: 0,
    ...(cancel ? {actionProps: {children: '取消', onClick: cancel}} : {}),
  });
  return {
    say: (now: string, nextPct?: number | null) =>
      toasts.update(id, {title: now, data: {loading: true, progress: nextPct === undefined ? null : nextPct}}),
    close: () => toasts.close(id),
  };
}
const LATE = 600;   // whoever pressed something wonders by then whether it did anything
/** Do something and say why when it fails. True when it worked. `doing`: said while it lasts, for what may take long; else only that
 *  something goes on, once it takes longer than one expects. */
export async function attempt(work: Promise<unknown>, done?: string, doing?: string): Promise<boolean> {
  let notice = doing ? progress(doing) : null;
  const late = notice ? 0 : window.setTimeout(() => { notice = progress('正在处理…'); }, LATE);
  try { await work.finally(() => { clearTimeout(late); notice?.close(); }); } catch (error) {
    if (!(error instanceof ApiError)) console.error(error);
    notify(error instanceof ApiError ? error.message : '操作失败，请重试', {tone: 'danger'});
    return false;
  }
  if (done) notify(done, {tone: 'good'});
  return true;
}
/** One thing at a time: `busy` while it runs, so a second tap does nothing. */
export function useBusy() {
  const [busy, setBusy] = useState(false), now = useRef(false);
  const run = useMemo(() => async (work: () => Promise<unknown>) => {
    if (now.current) return;
    now.current = true; setBusy(true);
    try { await work(); } finally { now.current = false; setBusy(false); }
  }, []);
  return [busy, run] as const;
}
function Toasts() {
  return Toast.useToastManager().toasts.map(toast => {
    const {tone, icon, loading, progress: pct} = (toast.data ?? {}) as {tone?: Tone; icon?: LucideIcon; loading?: boolean; progress?: number | null};
    const Icon = icon ?? (tone === 'danger' ? CircleAlert : tone === 'good' ? CircleCheck : null);
    const bar = pct == null ? null : Math.max(0, Math.min(100, Math.round(pct)));
    return (
      <Toast.Root key={toast.id} toast={toast} swipeDirection="up" className="toast">
        {loading ? <StarRing size={20} label={String(toast.title ?? '进行中')} /> : Icon ? <Icon className={cn('i', tone === 'danger' ? 'bad' : tone === 'good' ? 'good' : 'warn')} /> : null}
        <div className="min-w-0 flex-1">
          <Toast.Title render={<span className="block" />}>{toast.title}</Toast.Title>
          {bar != null ? <div className="meter mt-1.5 h-1! w-full min-w-[140px]" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={bar}><i style={{width: `${bar}%`, background: 'var(--ink)'}} /></div> : null}
        </div>
        <Toast.Action className="tint font-medium" />
      </Toast.Root>
    );
  });
}
export function ToastHost() {
  return (
    <Toast.Provider toastManager={toasts} limit={3}>
      <Toast.Portal><Toast.Viewport className="toasts pointer-events-none fixed inset-x-4 top-[calc(env(safe-area-inset-top)+62px)] z-70"><Toasts /></Toast.Viewport></Toast.Portal>
    </Toast.Provider>
  );
}
