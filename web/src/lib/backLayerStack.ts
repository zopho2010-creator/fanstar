import {useCallback, useEffect, useRef, useState} from 'react';

export const LAYER_PANEL = 10;
export const LAYER_DIALOG = 30;
export const LAYER_MENU = 40;

interface LayerEntry {
  id: number;
  priority: number;
  blocksParentDismiss: boolean;
  close: () => void;
}

let seq = 0;
const entries: LayerEntry[] = [];
const listeners = new Set<() => void>();
let layerBackInterceptor: ((run: () => void) => boolean) | null = null;

function emit() {
  listeners.forEach(fn => fn());
}

export function isCoveredByLayer(selfId: number): boolean {
  const index = entries.findIndex(item => item.id === selfId);
  if (index < 0) return false;
  const self = entries[index];
  return entries.some(
    (item, i) =>
      item.id !== selfId &&
      item.blocksParentDismiss &&
      ((i > index && (item.priority >= self.priority || item.priority === LAYER_DIALOG)) ||
        item.priority > self.priority),
  );
}

/** Whether a page that was opened inside the popup `selfId` would be closed before it. */
function hasPageAbove(selfId: number): boolean {
  const self = entries.find(item => item.id === selfId);
  return Boolean(self) && entries.some(item => !item.blocksParentDismiss && item.priority > self!.priority && item.priority < LAYER_DIALOG);
}

export function registerBackLayerWithId(
  priority: number,
  close: () => void,
  opts?: {blocksParentDismiss?: boolean},
): {id: number; unregister: () => void} {
  const id = ++seq;
  entries.push({id, priority, blocksParentDismiss: Boolean(opts?.blocksParentDismiss), close});
  emit();
  return {
    id,
    unregister: () => {
      const index = entries.findIndex(item => item.id === id);
      if (index >= 0) {
        entries.splice(index, 1);
        emit();
      }
    },
  };
}

export function registerBackLayer(
  priority: number,
  close: () => void,
  opts?: {blocksParentDismiss?: boolean},
): () => void {
  return registerBackLayerWithId(priority, close, opts).unregister;
}

export function hasBackLayers(includeMenus = true): boolean {
  return includeMenus ? entries.length > 0 : entries.some(item => item.priority < LAYER_MENU);
}

/** Closes the highest-priority, most-recently-opened layer and removes it immediately so rapid back presses never race. */
export function closeTopBackLayer(): boolean {
  if (!entries.length) return false;
  let bestIndex = 0;
  for (let i = 1; i < entries.length; i++) {
    if (entries[i].priority >= entries[bestIndex].priority) bestIndex = i;
  }
  const [top] = entries.splice(bestIndex, 1);
  emit();
  top.close();
  return true;
}

/** On a phone an open menu is an entry of the history, taken away a moment after it closes. A page that is opened when the
 *  server has answered waits for that, or it would be left again at once. */
export async function menusGone() {
  for (let n = 0; n < 50 && globalThis.history?.state?.layer && !hasBackLayers(); n++) await new Promise(done => { setTimeout(done, 20); });
}

export function subscribeBackLayers(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Registers a single interceptor used by `ReplaceRouter` to pop an active mobile layer sentinel before replacing the URL. */
export function setLayerBackInterceptor(fn: ((run: () => void) => boolean) | null) {
  layerBackInterceptor = fn;
}

export function runAfterDroppingLayerSentinel(run: () => void): boolean {
  return layerBackInterceptor ? layerBackInterceptor(run) : false;
}

export function useBackLayer(
  open: boolean,
  priority: number,
  close: () => void,
  opts?: {blocksParentDismiss?: boolean},
) {
  const latest = useRef(close);
  latest.current = close;
  const blocksParentDismiss = Boolean(opts?.blocksParentDismiss);
  const idRef = useRef<number | null>(null);
  useEffect(() => {
    if (!open) {
      idRef.current = null;
      return;
    }
    const handle = registerBackLayerWithId(priority, () => latest.current(), {blocksParentDismiss});
    idRef.current = handle.id;
    return () => {
      if (idRef.current === handle.id) idRef.current = null;
      handle.unregister();
    };
  }, [open, priority, blocksParentDismiss]);
  return idRef;
}

export interface CloseableActions {
  close: () => void;
}

/**
 * A press outside an open popup only closes it: the click that ends that same press must not reach what lies under the finger.
 * Only that click is taken: the guard ends 120 ms after the finger is up (or, when the popup closed on the release itself,
 * after 400 ms), so the next press, however soon, works as usual.
 */
function swallowNextClick(event?: Event) {
  if (typeof window === 'undefined') return;
  const pressed = /down|start/.test(event?.type || '');
  const at = (event as TouchEvent | MouseEvent | undefined && ((event as TouchEvent).touches?.[0] || (event as TouchEvent).changedTouches?.[0] || (event as MouseEvent))) as {clientX?: number; clientY?: number} | undefined;
  let timer = 0;
  const stop = (clicked: Event) => {
    // Another place on the screen is another press (what a script or a second finger does): it works as usual.
    const click = clicked as MouseEvent;
    if (at?.clientX !== undefined && at.clientY !== undefined && Math.hypot(click.clientX - at.clientX, click.clientY - at.clientY) > 24) return;
    clicked.preventDefault();
    clicked.stopPropagation();
    cleanup();
  };
  const up = () => {
    window.clearTimeout(timer);
    timer = window.setTimeout(cleanup, 120);
  };
  function cleanup() {
    window.clearTimeout(timer);
    window.removeEventListener('click', stop, true);
    for (const type of ['pointerup', 'touchend', 'mouseup']) window.removeEventListener(type, up, true);
  }
  timer = window.setTimeout(cleanup, pressed ? 1500 : 400);
  window.addEventListener('click', stop, true);
  if (pressed) for (const type of ['pointerup', 'touchend', 'mouseup']) window.addEventListener(type, up, true);
}

/**
 * Hooks any Base UI popup root (Dialog, AlertDialog, Drawer, ContextMenu, DropdownMenu) into the back-layer stack
 * using Base UI's own `onOpenChange` event and `actionsRef.current.close()` without custom DOM observers.
 */
export function useBaseUiBackLayer<TActions extends CloseableActions, TDetails>(
  priority: number,
  openProp: boolean | undefined,
  defaultOpen: boolean | undefined,
  onOpenChangeProp: ((open: boolean, eventDetails: TDetails) => void) | undefined,
  externalActionsRef: React.RefObject<TActions | null> | undefined,
) {
  const [uncontrolledOpen, setUncontrolledOpen] = useState(Boolean(defaultOpen));
  const isOpen = openProp !== undefined ? openProp : uncontrolledOpen;
  const internalActionsRef = useRef<TActions | null>(null);
  const actionsRef = externalActionsRef || internalActionsRef;

  const layerIdRef = useRef<number | null>(null);

  const onOpenChange = useCallback(
    (nextOpen: boolean, details: TDetails) => {
      const reason = (details as {reason?: string} | undefined)?.reason;
      if (
        !nextOpen &&
        (reason === 'outside-press' || reason === 'escape-key') &&
        layerIdRef.current !== null &&
        isCoveredByLayer(layerIdRef.current)
      ) {
        // Ignore outside presses and Escape while a newer/higher layer sits above this popup.
        (details as {cancel?: () => void} | undefined)?.cancel?.();
        return;
      }
      if (!nextOpen && reason === 'escape-key' && layerIdRef.current !== null && hasPageAbove(layerIdRef.current)) {
        // A page inside this popup (a machine's sharing in the settings window): Escape leaves that page, as Back does.
        (details as {cancel?: () => void} | undefined)?.cancel?.();
        closeTopBackLayer();
        return;
      }
      if (!nextOpen && reason === 'outside-press') swallowNextClick((details as {event?: Event} | undefined)?.event);
      if (openProp === undefined) setUncontrolledOpen(nextOpen);
      onOpenChangeProp?.(nextOpen, details);
    },
    [openProp, onOpenChangeProp],
  );

  const activeLayerIdRef = useBackLayer(
    isOpen,
    priority,
    () => {
      actionsRef.current?.close();
    },
    {blocksParentDismiss: true},
  );
  layerIdRef.current = activeLayerIdRef.current;
  useEffect(() => {
    layerIdRef.current = activeLayerIdRef.current;
  });

  return {actionsRef, onOpenChange};
}
